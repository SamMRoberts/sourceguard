use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

struct Client(Child, BufReader<ChildStdout>);
impl Client {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
            .args(["mcp", "--root"])
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("server");
        let reader = BufReader::new(child.stdout.take().expect("stdout"));
        let mut client = Self(child, reader);
        client.send(json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}));
        let hello = client.read();
        assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
        assert!(hello["result"]["capabilities"]["tools"].is_object());
        client.send(json!({"method":"notifications/initialized"}));
        client
    }
    fn send(&mut self, mut request: Value) {
        request["jsonrpc"] = json!("2.0");
        writeln!(self.0.stdin.as_mut().expect("stdin"), "{request}").expect("send");
    }
    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.1.read_line(&mut line).expect("read");
        let v: Value = serde_json::from_str(&line).expect("JSON-RPC response");
        assert_eq!(v["jsonrpc"], "2.0");
        v
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.send(
            json!({"id":"call","method":"tools/call","params":{"name":name,"arguments":args}}),
        );
        let reply = self.read();
        assert_eq!(reply["id"], "call");
        reply
    }
    fn data(&mut self, name: &str, args: Value) -> Value {
        let reply = self.call(name, args);
        let result = &reply["result"];
        let data = &result["structuredContent"];
        assert_eq!(result["isError"], data["status"] == "incomplete", "{reply}");
        assert_eq!(
            data,
            &serde_json::from_str::<Value>(result["content"][0]["text"].as_str().expect("text"))
                .expect("json")
        );
        data.clone()
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        self.0.wait().expect("server exit");
    }
}
type Test = Result<(), Box<dyn std::error::Error>>;
fn create_project(root: &Path) -> Test {
    assert!(
        Command::new("git")
            .current_dir(root)
            .args(["init", "-q"])
            .status()?
            .success()
    );
    fs::write(
        root.join("sourceguard.yml"),
        "version: 1\nrules:\n  CC001: {max: 1, severity: error}\n",
    )?;
    fs::write(
        root.join("one.py"),
        include_str!("fixtures/metrics/sample.py"),
    )?;
    Ok(())
}

#[test]
fn tools_share_cli_policy_and_distinguish_failure_from_incomplete() -> Test {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    create_project(root)?;
    let mut c = Client::start(root);
    c.send(json!({"id":2,"method":"tools/list"}));
    assert_eq!(
        c.read()["result"]["tools"].as_array().expect("tools").len(),
        7
    );
    let full = c.data("scan_repository", json!({}));
    assert_eq!(full["status"], "policy_failed");
    assert_eq!(full, c.data("scan_repository", json!({})));
    let cli = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(root)
        .args(["check", "--format", "agent"])
        .output()?;
    assert_eq!(cli.status.code(), Some(1));
    assert_eq!(full, serde_json::from_slice::<Value>(&cli.stdout)?);
    assert_eq!(
        c.data("scan_changed", json!({}))["scope"]["kind"],
        "changed"
    );
    assert_eq!(
        c.data("scan_file", json!({"path":"one.py"}))["scope"]["kind"],
        "explicit"
    );
    assert_eq!(
        c.data("evaluate_policy", json!({"profile":"local"}))["status"],
        "policy_failed"
    );
    assert_eq!(
        c.data("effective_policy", json!({}))["digest"],
        full["policy_digest"]
    );
    assert_eq!(
        c.data("explain_rule", json!({"rule_id":"CC001"}))["rule"]["max"],
        1
    );
    assert_eq!(
        c.data("analyzer_capabilities", json!({}))["versions"]["lizard"],
        "1.26.2"
    );
    fs::write(root.join("one.py"), [255])?;
    assert_eq!(c.data("scan_repository", json!({}))["status"], "incomplete");
    Ok(())
}
#[test]
fn root_and_tool_authority_cannot_be_extended_by_client() -> Test {
    let temp = tempfile::tempdir()?;
    let d = temp.path();
    let binary = env!("CARGO_BIN_EXE_sourceguard");
    for args in [
        vec!["mcp"],
        vec!["mcp", "--root", ".", "--config", "elsewhere"],
    ] {
        assert_eq!(
            Command::new(binary).args(args).output()?.status.code(),
            Some(2)
        );
    }
    fs::write(d.join("sourceguard.yml"), "version: 1")?;
    std::os::unix::fs::symlink("/etc", d.join("outside"))?;
    let mut c = Client::start(d);
    for path in [
        "../secret.py",
        "/etc/passwd",
        ".",
        "outside/passwd",
        ".git/config",
    ] {
        let reply = c.call("scan_file", json!({"path":path}));
        assert!(
            reply["error"].is_object() || reply["result"]["isError"] == true,
            "{reply}"
        );
    }
    for (tool, args) in [
        ("scan_repository", json!({"root":".."})),
        ("exec", json!({})),
        ("scan_file", json!({"path":"a","output":"x"})),
    ] {
        assert_eq!(c.call(tool, args)["error"]["code"], -32602);
    }
    Ok(())
}
#[test]
fn busy_and_cancel_do_not_poison_following_calls() -> Test {
    let temp = tempfile::tempdir()?;
    fs::write(temp.path().join("sourceguard.yml"), "version: 1")?;
    let mut c = Client::start(temp.path());
    for id in [3, 4] {
        c.send(json!({"id":id,"method":"tools/call","params":{"name":"scan_repository"}}));
    }
    c.send(json!({"method":"notifications/cancelled","params":{"requestId":3}}));
    let busy = c.read();
    assert_eq!(busy["id"], 4);
    assert_eq!(busy["result"]["isError"], true);
    c.send(json!({"id":5,"method":"ping"}));
    assert_eq!(c.read()["id"], 5);
    Ok(())
}
#[test]
fn oversized_frames_and_replaced_root_fail_closed() -> Test {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("dir");
    fs::create_dir(&dir)?;
    let mut c = Client::start(&dir);
    fs::rename(&dir, temp.path().join("old"))?;
    fs::create_dir(&dir)?;
    fs::write(dir.join("sourceguard.yml"), "version: 1")?;
    assert_eq!(
        c.data("effective_policy", json!({}))["errors"][0],
        "invalid_root"
    );
    c.send(json!({"id":3,"method":"ping","params":{"huge":"x".repeat(65536)}}));
    assert_eq!(c.0.wait()?.code(), Some(3));
    Ok(())
}
