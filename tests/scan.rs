use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Output},
};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.arg("scan").arg("--root").arg(root);
    cmd
}
fn scan(root: &Path, args: &[&str], code: i32) -> Value {
    let out = command(root)
        .args(["--format", "json"])
        .args(args)
        .output()
        .unwrap();
    document(out, code)
}
fn document(out: Output, code: i32) -> Value {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["schema_version"], 1);
    value
}
fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("sourceguard.yml"), "version: 1").unwrap();
    root
}
fn metric_fixture(dir: &Path, ccn: u32, nloc: u32, params: u32) {
    fs::write(dir.join("x.py"), include_str!("fixtures/metrics/sample.py")).unwrap();
    fs::write(dir.join("sourceguard.yml"),format!("version: 1\nrules:\n  CC001: {{max: {ccn}, severity: error}}\n  FN001: {{max: {nloc}, severity: warning}}\n  PA001: {{max: {params}, severity: warning}}\n")).unwrap();
}
#[test]
fn thresholds_and_determinism() {
    let root = project();
    let dir = root.path();
    metric_fixture(dir, 2, 4, 2);
    let clean = scan(dir, &[], 0);
    assert_eq!(clean["status"], "passed");
    assert_eq!(clean["findings"], json!([]));
    assert_eq!(clean["analyzers"].as_array().unwrap().len(), 2);
    metric_fixture(dir, 1, 3, 1);
    let a = command(dir).args(["--format", "json"]).output().unwrap();
    let b = command(dir).args(["--format", "json"]).output().unwrap();
    assert_eq!(a.stdout, b.stdout);
    let fail = document(a, 1);
    assert_eq!(fail["status"], "policy_failed");
    let rows = fail["findings"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, (id, actual)) in rows.iter().zip([("CC001", 2), ("FN001", 4), ("PA001", 2)]) {
        assert_eq!(row["rule_id"], id);
        assert_eq!(row["metric"]["actual"], actual);
        assert_eq!(row["metric"]["maximum"], actual - 1);
    }
}
#[test]
fn warning_profile_disabled_and_categories() {
    let root = project();
    let dir = root.path();
    let name = "a\n\u{1b}é.rs";
    fs::write(dir.join(name), "fn f(){ x.unwrap(); }").unwrap();
    let policy = dir.join("sourceguard.yml");
    fs::write(
        &policy,
        "version: 1\nprofiles:\n  strict: {scope: repository, baseline: off, fail_on: warning}",
    )
    .unwrap();
    let warning = scan(dir, &["--profile", "ci"], 0);
    assert_eq!(warning["findings"][0]["path"], name);
    assert_eq!(
        scan(dir, &["--profile", "strict"], 1)["status"],
        "policy_failed"
    );
    let limited = scan(dir, &["--only", "complexity", name], 0);
    assert_eq!(limited["scope"]["category"], "complexity");
    assert_eq!(limited["scope"]["kind"], "explicit");
    assert_eq!(limited["findings"], json!([]));
    let out = command(dir)
        .arg("--only")
        .arg("antipatterns")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("AP-RUST-001") && !text.contains('\u{1b}') && text.contains("antipatterns")
    );
    fs::write(policy, "version: 1\nrules:\n  AP-RUST-001: {severity: off}").unwrap();
    let disabled = scan(dir, &[], 0);
    assert_eq!(disabled["findings"], json!([]));
    assert_eq!(disabled["disabled"], json!(["AP-RUST-001"]));
    assert_eq!(disabled["analyzers"][1]["status"], "not_applicable");
}
#[test]
fn empty_invalid_and_incomplete() {
    let root = project();
    let dir = root.path();
    assert_eq!(scan(dir, &[], 0)["scope"]["empty"], true);
    assert_eq!(scan(dir, &["missing.rs"], 3)["status"], "incomplete");
    assert_eq!(
        scan(dir, &["--profile", "missing"], 2)["status"],
        "incomplete"
    );
    let out = command(dir)
        .args(["--format", "json"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(document(out, 2)["errors"][0]["code"], "toolchain");
    fs::write(dir.join("sourceguard.yml"), "version: 42").unwrap();
    assert_eq!(scan(dir, &[], 2)["errors"][0]["code"], "configuration");
}
#[test]
fn writes_only_new_reports() {
    let root = project();
    let dir = root.path();
    let path = dir.join("result.json");
    let mut cmd = command(dir);
    cmd.args(["--format", "json", "--output"]).arg(&path);
    let out = cmd.output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty());
    let original = fs::read(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&original).unwrap()["status"],
        "passed"
    );
    assert_eq!(cmd.output().unwrap().status.code(), Some(3));
    assert_eq!(fs::read(&path).unwrap(), original);
    let link = dir.join("link");
    symlink(dir.join("sourceguard.yml"), &link).unwrap();
    assert_eq!(
        command(dir)
            .arg("--output")
            .arg(link)
            .output()
            .unwrap()
            .status
            .code(),
        Some(3)
    );
    assert_eq!(
        fs::read_to_string(dir.join("sourceguard.yml")).unwrap(),
        "version: 1"
    );
}

#[test]
fn operational_failure_takes_precedence_with_provenance() {
    let root = project();
    let dir = root.path();
    metric_fixture(dir, 1, 3, 1);
    fs::write(
        dir.join("bad.ts"),
        concat!("// ast-grep", "-ignore\ntry {} catch {}"),
    )
    .unwrap();
    let result = scan(dir, &[], 3);
    assert_eq!(result["status"], "incomplete");
    assert_eq!(result["errors"][0]["code"], "analyzer");
    assert_eq!(result["scope"]["files_selected"], 2);
    assert_eq!(result["analyzers"][0]["version"], "1.26.2");
    assert_eq!(result["analyzers"][1]["status"], "incomplete");
    assert_eq!(result["findings"], json!([]));
}

#[test]
fn rejects_unsupported_formats() {
    let root = project();
    let out = command(root.path()).arg("--format=xml").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!out.stderr.is_empty());
}
