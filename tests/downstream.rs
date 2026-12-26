use serde_json::Value;
use std::{fs, path::Path, process::Command};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const POLICY: &str = "version: 1\nrules:\n  AP-PY-001: {severity: error}\n";
const BEFORE: &str = "def parse_count(text):
    try:
        return int(text)
    except ValueError:
        pass
";
const AFTER: &str = "def parse_count(text):
    try:
        return int(text)
    except ValueError:
        return None
";
const TESTS: &str = "import unittest
from counts import parse_count

class Counts(unittest.TestCase):
    def test_valid(self):
        self.assertEqual(parse_count('42'), 42)

    def test_invalid(self):
        self.assertIsNone(parse_count('oops'))
";

fn run(root: &Path, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .args(args)
        .current_dir(root)
        .output()
        .expect("run CLI");
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    String::from_utf8(out.stdout).expect("UTF-8")
}

fn scan(root: &Path, args: &[&str], code: i32) -> Value {
    let out = run(root, args, code);
    serde_json::from_str(&out).expect("one report")
}

fn behavior(root: &Path) -> TestResult {
    let out = Command::new("python")
        .args(["-B", "-m", "unittest", "test_counts"])
        .current_dir(root)
        .output()?;
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8(out.stderr)?.contains("Ran 2 tests"));
    Ok(())
}

#[test]
fn documented_checkpoints_and_inputs_match_the_replay() -> TestResult {
    let template = fs::read_to_string("examples/downstream/AGENTS.md")?;
    for cmd in [
        "sourceguard scan --changed --format agent",
        "sourceguard scan --staged --format agent",
        "sourceguard check --profile ci",
    ] {
        assert!(template.contains(cmd), "{cmd}");
    }
    let guide = fs::read_to_string("docs/coding-agents.md")?;
    for snippet in [POLICY, BEFORE, AFTER, TESTS] {
        assert!(guide.contains(snippet), "missing example: {snippet}");
    }
    Ok(())
}

fn failing_change(root: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    fs::write(root.join("counts.py"), BEFORE)?;
    behavior(root)?;
    let agent = scan(root, &["scan", "--changed", "--format", "agent"], 1);
    let human = run(root, &["scan", "--changed"], 1);
    assert_eq!(agent["status"], "policy_failed");
    assert_eq!(agent["scope"]["kind"], "changed");
    assert_eq!(agent["findings"][0]["rule_id"], "AP-PY-001");
    assert_eq!(agent["findings"][0]["range"]["start_line"], 4);
    assert!(human.contains("policy_failed") && human.contains("counts.py:4-5  error AP-PY-001"));
    let explanation = run(root, &["explain", "AP-PY-001"], 0);
    let guidance = agent["rules"]["AP-PY-001"]["guidance"]
        .as_str()
        .expect("remediation");
    assert!(explanation.contains(guidance));
    let gate = scan(root, &["check", "--profile", "ci", "--format=json"], 1);
    assert_eq!(agent["policy_digest"], gate["policy_digest"]);
    Ok(agent["policy_digest"].clone())
}

fn full_gate(root: &Path, digest: Value) {
    let args = ["check", "--profile", "ci", "--format=agent"];
    let passed = scan(root, &args, 0);
    assert_eq!(passed["scope"]["kind"], "repository");
    assert_eq!(passed["scope"]["category"], "all");
    assert_eq!(passed["scope"]["files_selected"], 2);
    assert_eq!(passed["status"], "passed");
    assert_eq!(passed["policy_digest"], digest);
    assert_eq!(passed["findings"], serde_json::json!([]));
    assert_eq!(passed["analyzers"][0]["status"], "complete");
    assert_eq!(passed["analyzers"][1]["status"], "complete");
    assert!(run(root, &["check", "--profile", "ci"], 0).starts_with("passed"));
}

#[test]
fn incomplete_blocks_both_agent_and_human_validation() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let args = ["check", "--profile", "ci", "--format=agent"];
    fs::write(root.join("sourceguard.yml"), POLICY)?;
    fs::write(root.join("invalid.py"), [0xff])?;
    let broken = scan(root, &args, 3);
    assert_eq!(broken["status"], "incomplete");
    assert_eq!(broken["errors"][0], "scope");
    assert!(run(root, &["check", "--profile", "ci"], 3).starts_with("incomplete"));
    Ok(())
}

fn project() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()?
            .success()
    );
    fs::copy("examples/downstream/AGENTS.md", root.join("AGENTS.md"))?;
    fs::write(root.join("sourceguard.yml"), POLICY)?;
    fs::write(root.join("test_counts.py"), TESTS)?;
    Ok(tmp)
}

#[test]
fn downstream_agent_remediates_and_passes_the_same_full_gate() -> TestResult {
    let tmp = project()?;
    let root = tmp.path();
    let digest = failing_change(root)?;
    fs::write(root.join("counts.py"), AFTER)?;
    assert_eq!(
        scan(root, &["scan", "--changed", "--format", "agent"], 0)["status"],
        "passed"
    );
    behavior(root)?;
    assert!(
        Command::new("git")
            .args(["add", "counts.py", "test_counts.py"])
            .current_dir(root)
            .status()?
            .success()
    );
    assert_eq!(
        scan(root, &["scan", "--staged", "--format", "agent"], 0)["scope"]["files_selected"],
        2
    );
    full_gate(root, digest);
    assert_eq!(fs::read_to_string(root.join("sourceguard.yml"))?, POLICY);
    Ok(())
}
