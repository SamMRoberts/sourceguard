use sourceguard::{
    config::parse,
    domain::{RuleId, Severity},
};

const DEFAULT: &str = include_str!("../sourceguard.yml");

#[test]
fn validates_catalog_and_limits() {
    let policy = parse(&DEFAULT.replace("max: 5", "max: 0")).unwrap();
    assert_eq!(policy.rules[&RuleId::Pa001].max, Some(0));
    assert_eq!(policy.rules[&RuleId::Cc001].severity, Severity::Error);
    assert_eq!(parse("version: 1").unwrap().rules.len(), 6);
}

#[test]
fn rejects_invalid_policies() {
    for (from, to) in [
        ("version: 1", "version: 2"),
        ("version: 1", "version: 1\nversion: 1"),
        ("version: 1", "version: 1\nextra: true"),
        ("max: 10", "max: 0"),
        ("max: 10", "max: 10, max: 1"),
        ("max: 10", "maximum: 10"),
        ("FN001", "CC001"),
        ("FN001", "FAKE"),
        ("error", "fatal"),
        ("local:", "ci:"),
        ("local:", "'bad name':"),
        ("repository", "unknown"),
        ("AP-PY-001: {", "AP-PY-001: {max: 4, "),
        ("rust, python", "rust, rust"),
        ("rust, python", "rust, java"),
        ("**/target/**", "["),
        ("**/target/**", "../secret"),
        ("enabled: true", "enabled: false"),
        ("common, rust", "common"),
        ("baseline: off", "baseline: enforce"),
    ] {
        assert!(parse(&DEFAULT.replacen(from, to, 1)).is_err(), "{to}");
    }
}

#[test]
fn rejects_explicit_null_settings() {
    for field in [
        "languages",
        "rules",
        "profiles",
        "analyzers",
        "exclude",
        "rule_packs",
    ] {
        assert!(
            parse(&format!("version: 1\n{field}: null")).is_err(),
            "{field}"
        );
    }
}

#[test]
fn required_ci_profile_cannot_narrow_scope() {
    assert!(
        parse("version: 1\nprofiles:\n  ci: {scope: changed, fail_on: error, baseline: off}")
            .is_err()
    );
}

#[test]
fn approvals_are_siblings_of_the_policy() {
    for file in [
        "../file.json",
        "/tmp/file.json",
        "file.txt",
        "sub/file.json",
        "./file.json",
    ] {
        let cfg = format!(
            "version: 1\nprofiles:\n  ci: {{scope: repository, baseline: enforce, baseline_file: '{file}', fail_on: warning}}"
        );
        assert!(parse(&cfg).is_err());
    }
    assert!(parse("version: 1\nprofiles:\n  local: {scope: repository, baseline: off, baseline_file: x.json, fail_on: warning}").is_err());
}
