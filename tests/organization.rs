use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::SystemTime};
type Test = Result<(), Box<dyn std::error::Error>>;
const CENTRAL: &str = "version: 1\nrules:\n  CC001: {max: 1, severity: error}\n";
fn run(dir: &Path, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("launch");
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    String::from_utf8(out.stdout).expect("UTF-8")
}
fn project(root: &Path) -> Test {
    fs::write(root.join("sourceguard.yml"), CENTRAL)?;
    for name in ["one", "two"] {
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        fs::write(dir.join("sourceguard.yml"), "version: 1")?;
        fs::write(dir.join("a.py"), "try: f()\nexcept: pass\n")?;
    }
    Ok(())
}
fn save(root: &Path) -> Test {
    let bytes = run(
        root,
        &[
            "check",
            "--root",
            "one",
            "--config",
            "sourceguard.yml",
            "--format",
            "json",
        ],
        0,
    );
    fs::write(root.join("old.json"), bytes)?;
    Ok(())
}
#[test]
fn report_and_live_scan_share_central_gate_and_traceable_trends() -> Test {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    project(d)?;
    save(d)?;
    fs::write(
        d.join("one/a.py"),
        "def f(x):\n    if x: return 1\ntry: f()\nexcept: pass\n",
    )?;
    fs::write(
        d.join("two.json"),
        run(
            d,
            &[
                "check",
                "--root",
                "two",
                "--config",
                "sourceguard.yml",
                "--format",
                "json",
            ],
            0,
        ),
    )?;
    let args = [
        "organization",
        "two=two.json",
        "one=one",
        "--previous",
        "one=old.json",
        "--format",
        "json",
    ];
    let doc = run(d, &args, 1);
    assert_eq!(doc, run(d, &args, 1));
    let v: Value = serde_json::from_str(&doc)?;
    assert_eq!(v["status"], "policy_failed");
    assert_eq!(v["summary"]["passed"], 1);
    assert_eq!(v["summary"]["policy_failed"], 1);
    assert_eq!(v["summary"]["findings"], 3);
    assert_eq!(v["recurring"]["AP-PY-001"], 2);
    let one = &v["repositories"]["one"];
    assert_eq!(one["trend"]["finding_delta"], 1);
    assert_eq!(one["trend"]["previous_status"], "passed");
    assert_eq!(one["hotspots"][0]["path"], "a.py");
    assert_eq!(one["hotspots"][0]["language"], "python");
    assert_eq!(one["hotspots"][0]["actual"], 2);
    assert!(one["report_id"].as_str().is_some_and(|s| s.len() == 64));
    assert_eq!(one["findings"][0]["rule_id"], "CC001");
    Ok(())
}

fn create_gaps(d: &Path) -> Test {
    let valid: Value = serde_json::from_str(&fs::read_to_string(d.join("old.json"))?)?;
    for (key, pointer, value) in [
        ("policy", "/policy_digest", json!("wrong")),
        ("version", "/analyzers/0/version", json!("different")),
        ("partial", "/scope/kind", json!("changed")),
        ("gap", "/analyzers", json!([])),
        ("wrong", "/status", json!("policy_failed")),
    ] {
        let mut v = valid.clone();
        *v.pointer_mut(pointer).expect("field") = value;
        fs::write(d.join(key), serde_json::to_vec(&v)?)?;
    }
    fs::File::options()
        .write(true)
        .open(d.join("old.json"))?
        .set_modified(SystemTime::UNIX_EPOCH)?;
    fs::write(d.join("bad"), b"truncated")?;
    Ok(())
}
#[test]
fn gaps_never_pass_or_enter_comparable_totals() -> Test {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    project(d)?;
    save(d)?;
    create_gaps(d)?;
    let report = run(
        d,
        &[
            "organization",
            "--format",
            "json",
            "absent=missing",
            "old=old.json",
            "broken=bad",
            "part=partial",
            "conflict=policy",
            "pin=version",
            "gap=gap",
            "wrong=wrong",
            "ok=one",
        ],
        3,
    );
    let v: Value = serde_json::from_str(&report)?;
    assert_eq!(v["status"], "incomplete");
    assert_eq!(v["summary"]["passed"], 1);
    assert_eq!(v["summary"]["unavailable"], 8);
    assert_eq!(v["summary"]["findings"], 1);
    for (repo, state) in [
        ("absent", "missing"),
        ("old", "stale"),
        ("broken", "incomplete"),
        ("part", "incomplete"),
        ("conflict", "incompatible"),
        ("pin", "incompatible"),
        ("gap", "incomplete"),
        ("wrong", "incomplete"),
    ] {
        assert_eq!(v["repositories"][repo]["state"], state, "{repo}");
    }
    Ok(())
}
#[test]
fn human_formats_escape_paths_and_reject_ambiguous_inputs() -> Test {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    project(d)?;
    fs::rename(d.join("one/a.py"), d.join("one/<tag>|\nfile.py"))?;
    for format in ["terminal", "markdown"] {
        let text = run(
            d,
            &[
                "organization",
                "--format",
                format,
                "first=one",
                "second=two",
            ],
            0,
        );
        assert!(text.contains("AP-PY-001") && text.contains("first") && text.contains("second"));
        assert!(!text.contains("|\nfile"));
        if format == "markdown" {
            assert!(!text.contains("<tag>"))
        }
    }
    run(d, &["organization", "same=one", "same=two"], 2);
    run(
        d,
        &["organization", "first=one", "--previous", "other=old.json"],
        2,
    );
    Ok(())
}
#[test]
fn invalid_history_does_not_hide_current_violations() -> Test {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    project(d)?;
    fs::write(d.join("one/a.py"), "def f(x):\n    if x: return 1\n")?;
    let report = run(
        d,
        &[
            "organization",
            "--format",
            "json",
            "first=one",
            "--previous",
            "first=missing",
        ],
        3,
    );
    let v: Value = serde_json::from_str(&report)?;
    assert_eq!(v["repositories"]["first"]["state"], "policy_failed");
    assert_eq!(v["repositories"]["first"]["trend_error"], "missing");
    assert_eq!(v["summary"]["policy_failed"], 1);
    run(d, &["organization", "first=one", "alias=./one"], 2);
    Ok(())
}
#[test]
fn history_exports_preserve_checkout_and_language_boundaries() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    project(d)?;
    fs::create_dir(d.join("store"))?;
    fs::set_permissions(d.join("store"), fs::Permissions::from_mode(0o700))?;
    let raw = run(
        d,
        &[
            "history",
            "--root",
            "one",
            "--config",
            "sourceguard.yml",
            "--dir",
            "store",
            "record",
        ],
        0,
    );
    fs::write(d.join("history.json"), raw)?;
    run(d, &["organization", "one=history.json"], 0);
    run(
        d,
        &["organization", "one=one", "--previous", "one=history.json"],
        0,
    );
    run(
        d,
        &["organization", "two=two", "--previous", "two=history.json"],
        3,
    );
    fs::write(d.join("one/new.rs"), "fn f() {}")?;
    run(
        d,
        &["organization", "one=one", "--previous", "one=history.json"],
        3,
    );
    Ok(())
}
