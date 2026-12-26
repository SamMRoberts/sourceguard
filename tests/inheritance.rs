use sha2::{Digest, Sha256};
use sourceguard::config;
use std::{
    fs,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Output},
};

const BASE: &str = "version: 1
languages: [python]
rule_packs: [common, python, pytest@1.0.0]
rules:
  CC001: {max: 5, severity: error}
  AP-PYTEST-001: {severity: error}
profiles:
  ci: {scope: repository, fail_on: warning, baseline: off}
";
fn child(file: &str, parent: &str) -> String {
    let digest = Sha256::digest(parent)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    format!("version: 1\nextends: {{file: '{file}', sha256: '{digest}'}}\n")
}
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}
#[test]
fn protected_chain_is_explainable_and_reusable() {
    let team = child("org.yml", BASE) + "rules:\n  CC001: {max: 3, severity: error}\n";
    let repo = child("team.yml", &team) + "rules:\n  CC001: {max: 1, severity: error}\n";
    let mut results = Vec::new();
    for _ in 0..2 {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("org.yml"), BASE).unwrap();
        fs::write(d.join("team.yml"), &team).unwrap();
        fs::write(d.join("sourceguard.yml"), &repo).unwrap();
        fs::write(d.join("a.py"), include_str!("fixtures/metrics/sample.py")).unwrap();
        let show = run(d, &["policy"]);
        assert!(show.status.success(), "{show:?}");
        let data: serde_json::Value = serde_json::from_slice(&show.stdout).unwrap();
        assert_eq!(data["parents"][0]["file"], "org.yml");
        assert_eq!(data["parents"][1]["file"], "team.yml");
        assert_eq!(data["rules"]["CC001"]["max"], 1);
        assert_eq!(data["rules"]["AP-PYTEST-001"]["severity"], "error");
        let gate = run(d, &["check", "--format", "json"]);
        assert_eq!(gate.status.code(), Some(1));
        let report: serde_json::Value = serde_json::from_slice(&gate.stdout).unwrap();
        assert_eq!(report["policy_digest"], data["digest"]);
        assert_eq!(report["fail_on"], "warning");
        results.push(gate.stdout);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn tightening_is_transitive_and_cannot_be_bypassed() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("org.yml"), BASE).unwrap();
    let team = child("org.yml", BASE) + "rules:\n  CC001: {max: 3, severity: error}\n";
    fs::write(d.join("team.yml"), &team).unwrap();
    let path = d.join("sourceguard.yml");
    let prefix = child("team.yml", &team);
    fs::write(
        &path,
        format!(
            "{prefix}profiles:\n  local: {{scope: repository, fail_on: warning, baseline: off}}"
        ),
    )
    .unwrap();
    assert!(config::load(&path).is_ok());
    for bad in [
        "rules:\n  CC001: {max: 4, severity: error}",
        "rules:\n  CC001: {max: 1, severity: warning}",
        "rules:\n  AP-PYTEST-001: {severity: off}",
        "rules:\n  AP-TS-001: {severity: error}",
        "rule_packs: [common, python]",
        "languages: [rust]",
        "exclude: ['**/*.py']",
        "profiles:\n  ci: {scope: repository, fail_on: error, baseline: off}",
        "profiles:\n  local: {scope: changed, fail_on: warning, baseline: off}",
        "profiles:\n  ci: {scope: repository, fail_on: warning, baseline: enforce, baseline_file: x.json}",
        "extends: null",
    ] {
        fs::write(&path, format!("{prefix}{bad}")).unwrap();
        assert!(config::load(&path).is_err(), "{bad}");
    }
}

#[test]
fn invalid_references_fail_even_for_discovery() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let path = d.join("sourceguard.yml");
    fs::write(d.join("org.yml"), BASE).unwrap();
    symlink("org.yml", d.join("link.yml")).unwrap();
    fs::write(d.join("old.yml"), "version: 2").unwrap();
    for invalid in [
        child("missing.yml", BASE),
        child("org.yml", "tampered"),
        child("link.yml", BASE),
        child("../org.yml", BASE),
        child("https://example.org/org.yml", BASE),
        child("old.yml", "version: 2"),
        "version: 1\nextends: {file: org.yml}".into(),
    ] {
        fs::write(&path, &invalid).unwrap();
        assert_eq!(
            run(d, &["rules", "list"]).status.code(),
            Some(2),
            "{invalid}"
        );
    }
    let cycle = child("sourceguard.yml", "dummy");
    fs::write(d.join("cycle.yml"), &cycle).unwrap();
    fs::write(&path, child("cycle.yml", &cycle)).unwrap();
    let out = run(d, &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr).unwrap().contains("cycle"));
}

#[test]
fn chain_limit_and_pin_changes_are_enforced() {
    let tmp = tempfile::tempdir().unwrap();
    let mut text = BASE.to_string();
    for n in 1..=9 {
        let name = format!("policy-{n}.yml");
        let path = tmp.path().join(&name);
        fs::write(&path, &text).unwrap();
        assert_eq!(config::load(&path).is_ok(), n <= 8);
        text = child(&name, &text);
    }
    let path = tmp.path().join("policy-2.yml");
    let old = config::load(&path).unwrap();
    let revised = format!("{BASE}\n");
    fs::write(tmp.path().join("policy-1.yml"), &revised).unwrap();
    assert!(config::load(&path).is_err());
    fs::write(&path, child("policy-1.yml", &revised)).unwrap();
    assert_ne!(config::load(&path).unwrap().digest, old.digest);
}
