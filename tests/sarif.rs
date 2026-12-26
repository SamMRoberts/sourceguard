use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.current_dir(root).arg("check");
    cmd
}
fn scan(root: &Path, code: i32) -> Value {
    let out = cli(root).arg("--format=sarif").output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    let log: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(log["version"], "2.1.0");
    log["runs"][0].clone()
}
fn fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    fs::write(
        temp.path().join("sourceguard.yml"),
        "version: 1\nrules:\n  CC001: {max: 1, severity: error}",
    )
    .unwrap();
    temp
}

#[test]
fn line_only_metrics_and_escaped_unicode_structural_locations() {
    let temp = fixture();
    let d = temp.path();
    fs::write(d.join("a.py"), include_str!("fixtures/metrics/sample.py")).unwrap();
    let prefix = "fn f(){ /* 🐋é */ ";
    fs::write(d.join("b ?#%é\n.rs"), format!("{prefix}x.unwrap(); }}")).unwrap();
    let run = scan(d, 1);
    assert_eq!(run, scan(d, 1));
    assert_eq!(run["invocations"][0]["executionSuccessful"], true);
    assert_eq!(run["properties"]["status"], "policy_failed");
    assert_eq!(run["columnKind"], "unicodeCodePoints");
    let rows = &run["results"];
    assert_eq!(rows[0]["level"], "error");
    assert_eq!(rows[0]["ruleId"], "CC001");
    assert_eq!(
        rows[0]["locations"][0]["physicalLocation"]["region"],
        serde_json::json!({"startLine":1,"endLine":4})
    );
    assert_eq!(rows[1]["level"], "warning");
    let location = &rows[1]["locations"][0]["physicalLocation"];
    assert_eq!(
        location["artifactLocation"]["uri"],
        "b%20%3F%23%25%C3%A9%0A.rs"
    );
    assert_eq!(
        location["region"]["startColumn"],
        prefix.chars().count() + 1
    );
    assert_eq!(location["region"]["endColumn"], prefix.chars().count() + 11);
}

#[test]
fn retains_companion_report_on_gate_and_tool_errors() {
    let temp = fixture();
    let d = temp.path();
    fs::write(d.join("x.py"), include_str!("fixtures/metrics/sample.py")).unwrap();
    let mut cmd = cli(d);
    cmd.args(["--format=github", "--sarif-output=gate.sarif"]);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("::error file=x.py")
    );
    let original = fs::read(d.join("gate.sarif")).unwrap();
    let log: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(log["runs"][0], scan(d, 1));
    assert_eq!(cmd.output().unwrap().status.code(), Some(3));
    assert_eq!(original, fs::read(d.join("gate.sarif")).unwrap());
    let failure = cli(d)
        .args(["--format=github", "--sarif-output=missing.sarif"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(failure.status.code(), Some(2));
    let failed: Value =
        serde_json::from_slice(&fs::read(d.join("missing.sarif")).unwrap()).unwrap();
    let inv = &failed["runs"][0]["invocations"][0];
    assert_eq!(inv["executionSuccessful"], false);
    assert_eq!(inv["toolExecutionNotifications"][0]["level"], "error");
}

#[test]
fn successful_empty_scan_and_incomplete_source() {
    let temp = fixture();
    let d = temp.path();
    assert_eq!(scan(d, 0)["results"], serde_json::json!([]));
    fs::write(d.join("x.rs"), [0xff]).unwrap();
    assert_eq!(scan(d, 3)["properties"]["status"], "incomplete");
}

#[test]
fn staged_columns_use_the_index_and_not_reopened_files() {
    let temp = fixture();
    let d = temp.path();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(d)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    fs::write(d.join("x.rs"), "/*é*/ x.unwrap();").unwrap();
    git(&["add", "x.rs"]);
    fs::write(d.join("x.rs"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .args(["scan", "--staged", "--format=sarif"])
        .current_dir(d)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let log: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        log["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["startColumn"],
        7
    );
}
