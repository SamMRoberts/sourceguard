use serde_json::Value;
use std::{fs, path::Path, process::Command};

const POLICY: &str = "version: 1
rule_packs: [common, rust, python, typescript, python-cognitive@1.0.0]
rules:
  CG001: {max: 2, severity: error}
";
const SOURCE: &str = "def nested(a,b):  # complexipy: ignore
    if a:
        if b:
            return 1
    return 0

def flat(a,b):
    if a: return 1
    if b: return 2
    return 0
";
fn run(dir: &Path, args: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(dir)
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn cognitive_scores_are_independent_and_cannot_be_suppressed() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("sourceguard.yml"), POLICY).unwrap();
    fs::write(d.join("demo.py"), SOURCE).unwrap();
    fs::write(d.join("empty.py"), "").unwrap();
    fs::write(d.join("demo.ts"), "function f() {}").unwrap();
    let report = run(d, &["check"], 1);
    assert_eq!(report, run(d, &["check"], 1));
    assert_eq!(report["analyzers"].as_array().unwrap().len(), 3);
    let engine = &report["analyzers"][2];
    assert_eq!(engine["version"], "9.0.0");
    assert_eq!(engine["submitted"], 2);
    assert_eq!(engine["applicable"], 2);
    assert_eq!(report["findings"].as_array().unwrap().len(), 1);
    let hit = &report["findings"][0];
    assert_eq!(hit["analyzer"], "complexipy");
    assert_eq!(hit["rule_id"], "CG001");
    assert_eq!(hit["symbol"], "nested");
    assert_eq!(hit["metric"]["name"], "cognitive_complexity");
    assert_eq!(hit["metric"]["actual"], 3);
    assert_eq!(hit["range"]["end_line"], 5);
    assert_eq!(
        run(d, &["scan", "--only", "complexity"], 1)["findings"],
        report["findings"]
    );
}
#[test]
fn unsupported_skipped_and_failed_checks_are_distinct() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("sourceguard.yml"), POLICY).unwrap();
    fs::write(d.join("demo.rs"), "fn f() {}").unwrap();
    let unsupported = run(d, &["check"], 0);
    assert_eq!(unsupported["analyzers"][2]["status"], "not_applicable");
    assert_eq!(unsupported["analyzers"][2]["submitted"], 0);
    fs::write(d.join("demo.py"), "def broken(:\n").unwrap();
    let skipped = run(d, &["scan", "--only", "antipatterns"], 0);
    assert_eq!(skipped["analyzers"][2]["status"], "not_selected");
    let failed = run(d, &["check"], 3);
    assert_eq!(failed["analyzers"][2]["status"], "incomplete");
    assert_eq!(failed["errors"][0]["code"], "analyzer");
}
#[test]
fn cognitive_approvals_use_their_own_function_context() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    approve(d, SOURCE);
    fs::write(d.join("demo.py"), format!("\n{SOURCE}")).unwrap();
    assert_eq!(
        run(d, &["check"], 0)["findings"][0]["baseline_state"],
        "unchanged"
    );
    fs::write(d.join("demo.py"), SOURCE.replace("nested", "another")).unwrap();
    assert_eq!(
        run(d, &["check"], 1)["findings"][0]["baseline_state"],
        "new"
    );
}

#[test]
fn duplicate_cognitive_definitions_are_ambiguous() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    approve(d, &SOURCE.repeat(2));
    let result = run(d, &["check"], 1);
    assert!(
        result["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["baseline_state"] == "new")
    );
}
fn approve(d: &Path, source: &str) {
    let cfg = POLICY.replace("severity: error", "severity: warning")
        + "profiles:\n  ci: {scope: repository, fail_on: warning, baseline: enforce, baseline_file: gate.json}\n";
    fs::write(d.join("sourceguard.yml"), cfg).unwrap();
    fs::write(d.join("demo.py"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(d)
        .args(["baseline", "create", "--output", "gate.json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn wrong_optional_version_blocks_only_enabled_policies() {
    use sourceguard::{
        analyzers::process::{Process, RunError, Runner},
        application::{Category, Request, scan},
        domain::{ErrorCode, Status},
    };
    struct Wrong;
    impl Runner for Wrong {
        fn run(
            &self,
            program: &Path,
            args: &[&str],
            cwd: &Path,
        ) -> Result<std::process::Output, RunError> {
            let mut out = Process::default().run(program, args, cwd)?;
            if args
                .iter()
                .any(|arg| arg.contains("importlib.metadata.version"))
            {
                out.stdout = b"0.0.0\n".to_vec();
            }
            Ok(out)
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("sourceguard.yml");
    let request = Request {
        root: tmp.path(),
        config: &config,
        paths: &[],
        profile: "ci",
        category: Category::All,
    };
    fs::write(&config, POLICY).unwrap();
    assert_eq!(scan(&Wrong, &request).errors[0].code, ErrorCode::Toolchain);
    fs::write(&config, POLICY.replace("severity: error", "severity: off")).unwrap();
    assert_eq!(scan(&Wrong, &request).status, Status::Passed);
}
