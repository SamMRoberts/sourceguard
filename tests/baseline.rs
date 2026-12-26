use serde_json::Value;
use std::{fs, path::Path, process::Command};

const POLICY: &str = "version: 1
rules:
  CC001: {max: 1, severity: warning}
profiles:
  ci: {scope: repository, fail_on: warning, baseline: enforce, baseline_file: approved.json}
  strict: {scope: repository, fail_on: warning, baseline: off}
  edit: {scope: changed, fail_on: warning, baseline: off}
";
const CREATE: &[&str] = &["baseline", "create", "--output", "approved.json"];
const CHECK: &[&str] = &["check", "--format=json"];
const BAD: &str = include_str!("fixtures/metrics/sample.py");

fn project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("sourceguard.yml"), POLICY).unwrap();
    d
}
fn run(d: &Path, args: &[&str], exit: i32) -> Vec<u8> {
    let o = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(d)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(exit), "{args:?} {o:?}");
    o.stdout
}
fn check(d: &Path, exit: i32) -> Value {
    serde_json::from_slice(&run(d, CHECK, exit)).unwrap()
}
fn state(d: &Path, exit: i32) -> Value {
    check(d, exit)["findings"][0]["baseline_state"].clone()
}

#[test]
fn full_only_explicit_creation_never_overwrites_or_records_failures() {
    let temp = project();
    let d = temp.path();
    let dest = d.join("approved.json");
    fs::write(d.join("x.py"), BAD).unwrap();
    run(d, &["baseline", "create"], 2);
    for (profile, exit) in [("strict", 1), ("edit", 2), ("ci", 2)] {
        run(d, &[CREATE, &["--profile", profile]].concat(), exit);
        assert!(!dest.exists());
    }
    fs::write(d.join("bad.rs"), [0xff]).unwrap();
    run(d, CREATE, 3);
    assert!(!dest.exists());
    fs::remove_file(d.join("bad.rs")).unwrap();
    run(d, CREATE, 0);
    let bytes = fs::read(&dest).unwrap();
    run(d, CREATE, 3);
    assert_eq!(bytes, fs::read(dest).unwrap());
}

#[test]
fn unchanged_improved_and_worse_follow_stable_signature() {
    let temp = project();
    let d = temp.path();
    let file = d.join("x.py");
    let extra = "    if a == b:\n        return a\n";
    let original = BAD.replace("    if", &format!("{extra}    if"));
    fs::write(&file, &original).unwrap();
    run(d, CREATE, 0);
    let approved = fs::read(d.join("approved.json")).unwrap();
    fs::write(&file, format!("\n\n{original}")).unwrap();
    assert_eq!(state(d, 0), "unchanged");
    fs::write(&file, BAD).unwrap();
    assert_eq!(state(d, 0), "improved");
    fs::write(&file, original.replace(extra, &extra.repeat(2))).unwrap();
    assert_eq!(state(d, 1), "worsened");
    fs::write(&file, BAD.replace("(a, b)", "(a, b, c)")).unwrap();
    assert_eq!(state(d, 1), "new");
    fs::rename(&file, d.join("y.py")).unwrap();
    fs::write(d.join("y.py"), BAD).unwrap();
    assert_eq!(state(d, 1), "new");
    assert_eq!(approved, fs::read(d.join("approved.json")).unwrap());
}

#[test]
fn structural_occurrences_consume_individual_entries_and_keep_context() {
    let temp = project();
    let d = temp.path();
    let file = d.join("x.rs");
    let body = "fn f(){\n    x.unwrap();\n}\n";
    fs::write(&file, body).unwrap();
    run(d, CREATE, 0);
    fs::write(&file, "\nfn f(){\n    x.unwrap();\n    x.unwrap();\n}\n").unwrap();
    let r = check(d, 1);
    assert_eq!(r["findings"][0]["baseline_state"], "unchanged");
    assert_eq!(r["findings"][1]["baseline_state"], "new");
    for changed in [body.replace("x.", "y."), body.replace("f()", "g()")] {
        fs::write(&file, changed).unwrap();
        assert_eq!(state(d, 1), "new");
    }
}

#[test]
fn ambiguous_metrics_never_forgive_a_different_overload() {
    let temp = project();
    let d = temp.path();
    let file = d.join("x.py");
    fs::write(
        &file,
        format!("{BAD}\n{}", BAD.replace("(a, b)", "(a, b, c)")),
    )
    .unwrap();
    run(d, CREATE, 0);
    assert_eq!(state(d, 0), "unchanged");
    fs::write(&file, BAD.repeat(2)).unwrap();
    let r = check(d, 1);
    assert!(
        r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["baseline_state"] == "new")
    );
}

#[test]
fn corrupt_missing_or_stale_approval_fails_closed() {
    let temp = project();
    let d = temp.path();
    assert_eq!(check(d, 2)["errors"][0]["code"], "baseline");
    fs::write(d.join("x.py"), BAD).unwrap();
    run(d, CREATE, 0);
    let path = d.join("approved.json");
    let original = fs::read_to_string(&path).unwrap();
    for invalid in [
        "{}".into(),
        original.replace("1.26.2", "1.25.0"),
        original.replace("\"actual\":2", "\"actual\":9"),
    ] {
        assert_ne!(invalid, original);
        fs::write(&path, invalid).unwrap();
        assert_eq!(check(d, 2)["errors"][0]["code"], "baseline");
    }
    fs::write(&path, original).unwrap();
    fs::write(
        d.join("sourceguard.yml"),
        POLICY.replace("max: 1", "max: 2"),
    )
    .unwrap();
    assert_eq!(check(d, 2)["errors"][0]["code"], "baseline");
}

#[test]
fn only_full_scan_can_report_resolutions() {
    let temp = project();
    let d = temp.path();
    assert!(
        Command::new("git")
            .current_dir(d)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(d.join("x.py"), BAD).unwrap();
    run(d, CREATE, 0);
    fs::remove_file(d.join("x.py")).unwrap();
    let limited: Value = serde_json::from_slice(&run(
        d,
        &["scan", "--profile=ci", "--changed", "--format=json"],
        0,
    ))
    .unwrap();
    assert!(limited["baseline_resolved"].is_null());
    assert_eq!(check(d, 0)["baseline_resolved"], 1);
}

#[test]
fn approvals_remain_visible_in_terminal_and_workflow() {
    let temp = project();
    let d = temp.path();
    fs::write(d.join("x.py"), BAD).unwrap();
    run(d, CREATE, 0);
    let agent: Value =
        serde_json::from_slice(&run(d, &["check", "--format=agent"], 0)).expect("agent report");
    assert_eq!(agent["findings"][0]["baseline_state"], "unchanged");
    assert_eq!(agent["status"], "passed");
    for format in ["terminal", "github"] {
        let report = run(d, &["check", "--format", format], 0);
        assert!(String::from_utf8(report).unwrap().contains("[unchanged]"));
    }
}

#[test]
fn a_symlink_cannot_substitute_an_approval() {
    let temp = project();
    let d = temp.path();
    run(d, CREATE, 0);
    fs::rename(d.join("approved.json"), d.join("other.json")).unwrap();
    std::os::unix::fs::symlink("other.json", d.join("approved.json")).unwrap();
    assert_eq!(check(d, 2)["errors"][0]["code"], "baseline");
}
