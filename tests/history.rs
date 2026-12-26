use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
type Test = Result<(), Box<dyn std::error::Error>>;
const POLICY: &str = "version: 1
rule_packs: [common, rust, python, typescript, python-cognitive@1.0.0]
rules:
  CC001: {max: 1, severity: error}
";
fn history(root: &Path, dir: &Path, args: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(root)
        .args(["history", "--dir"])
        .arg(dir)
        .args(args)
        .output()
        .expect("history");
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    if out.stdout.is_empty() {
        return Value::Null;
    }
    serde_json::from_slice(&out.stdout).expect("one document")
}
fn private() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("directory");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).expect("private");
    dir
}
#[test]
fn records_real_metrics_and_compares_completed_gates() -> Test {
    let (tmp, store) = (private(), private());
    let (root, dir) = (tmp.path(), store.path());
    fs::write(root.join("sourceguard.yml"), POLICY)?;
    let file = root.join("x.py");
    fs::write(&file, "def f(x,y):\n    return x\n# PRIVATE_BODY\n")?;
    let first = history(root, dir, &["record"], 0);
    assert_eq!(first["report"]["status"], "passed");
    assert_eq!(first["metrics"]["python"]["ccn"]["max"], 1);
    assert_eq!(first["metrics"]["python"]["parameters"]["max"], 2);
    assert_eq!(first["metrics"]["python"]["nloc"]["max"], 2);
    assert_eq!(first["metrics"]["python"]["cognitive_complexity"]["max"], 0);
    assert_eq!(first["policy"]["rules"]["CC001"]["max"], 1);
    assert_eq!(first["versions"]["complexipy"], "9.0.0");
    assert!(first["recorded_at"].as_u64().is_some());
    assert_eq!(history(root, dir, &["show", "1"], 0), first);
    fs::write(
        &file,
        "def f(x,y):\n    if x: return y\ntry: f(0,1)\nexcept: pass\n",
    )?;
    history(root, dir, &["record"], 1);
    let diff = history(root, dir, &["compare", "1", "2"], 0);
    assert_eq!(diff["new"], 2);
    assert_eq!(diff["after"]["patterns"]["AP-PY-001"], 1);
    assert_eq!(diff["after"]["status"], "policy_failed");
    fs::write(&file, "def f(x,y):\n    if x and y: return y\n")?;
    history(root, dir, &["record"], 1);
    let delta = history(root, dir, &["compare", "2", "3"], 0);
    assert_eq!(delta["worsened"], 1);
    assert_eq!(delta["resolved"], 1);
    assert_eq!(delta["after"]["metrics"]["python"]["ccn"]["max"], 3);
    assert!(
        !String::from_utf8_lossy(&fs::read(dir.join("history.sqlite3"))?).contains("PRIVATE_BODY")
    );
    Ok(())
}
#[test]
fn retention_deletion_and_incomplete_scans_are_isolated() -> Test {
    let (tmp, store, other) = (private(), private(), private());
    let (root, dir) = (tmp.path(), store.path());
    fs::write(root.join("sourceguard.yml"), "version: 1")?;
    fs::write(root.join("a.py"), [255])?;
    assert_eq!(history(root, dir, &["record"], 3)["status"], "incomplete");
    fs::write(root.join("a.py"), "pass")?;
    history(root, dir, &["record"], 0);
    history(root, dir, &["record", "--keep", "1"], 0);
    assert_eq!(
        history(root, dir, &["list"], 0)
            .as_array()
            .expect("rows")
            .len(),
        1
    );
    history(root, dir, &["show", "1"], 2);
    history(other.path(), dir, &["show", "2"], 2);
    history(other.path(), dir, &["delete", "--all"], 0);
    history(root, dir, &["show", "2"], 0);
    history(root, dir, &["delete", "--all"], 0);
    assert_eq!(history(root, dir, &["list"], 0), serde_json::json!([]));
    history(root, root, &["record"], 2);
    history(root, dir, &["record", "--keep", "0"], 2);
    Ok(())
}
#[test]
fn git_provenance_and_comparability() -> Test {
    let (tmp, store) = (private(), private());
    let (root, dir) = (tmp.path(), store.path());
    fs::write(root.join("sourceguard.yml"), "version: 1")?;
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.email=fixture@example.org",
            "-c",
            "user.name=Fixture",
            "commit",
            "-qm",
            "initial",
        ],
    ] {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .status()?
                .success()
        );
    }
    fs::write(root.join("a.py"), "pass")?;
    let record = history(root, dir, &["record"], 0);
    let head = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "HEAD"])
        .output()?;
    assert_eq!(record["commit"], String::from_utf8(head.stdout)?.trim());
    assert_eq!(record["full"], true);
    assert_eq!(
        history(root, dir, &["record", "--changed"], 0)["full"],
        false
    );
    assert_eq!(
        history(root, dir, &["compare", "1", "2"], 2)["incompatible"][0],
        "scope"
    );
    fs::write(root.join("sourceguard.yml"), POLICY)?;
    history(root, dir, &["record"], 0);
    let diff = history(root, dir, &["compare", "1", "3"], 2);
    for reason in ["policy", "analyzers", "rules"] {
        assert!(
            diff["incompatible"]
                .as_array()
                .expect("reasons")
                .iter()
                .any(|r| r == reason)
        );
    }
    Ok(())
}

#[test]
fn history_cannot_change_live_gate_or_accept_damaged_data() -> Test {
    let (root, dir) = (private(), private());
    let (root, dir) = (root.path(), dir.path());
    fs::write(root.join("sourceguard.yml"), POLICY)?;
    fs::write(root.join("a.py"), "def f(x):\n    if x: return 1\n")?;
    let check = || {
        Command::new(env!("CARGO_BIN_EXE_sourceguard"))
            .current_dir(root)
            .args(["check", "--format", "json"])
            .output()
    };
    let original = check()?;
    assert_eq!(original.status.code(), Some(1));
    assert_eq!(fs::read_dir(dir)?.count(), 0);
    let stored = history(root, dir, &["record"], 1);
    assert_eq!(
        stored["report"],
        serde_json::from_slice::<Value>(&original.stdout)?
    );
    history(root, dir, &["delete"], 2);
    let db = rusqlite::Connection::open(dir.join("history.sqlite3"))?;
    assert_eq!(db.execute("UPDATE history SET data=X'00'", [])?, 1);
    history(root, dir, &["show", "1"], 2);
    let fresh = check()?;
    assert_eq!(fresh.stdout, original.stdout);
    assert_eq!(fresh.status.code(), Some(1));
    Ok(())
}
