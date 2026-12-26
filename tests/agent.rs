use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn report(root: &Path, args: &[&str], code: i32) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .expect("launch SourceGuard");
    assert_eq!(output.status.code(), Some(code), "{args:?} {output:?}");
    output.stdout
}

fn parse(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("one JSON report")
}

#[test]
fn compact_ordered_agent_data_matches_the_evaluated_report() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    fs::write(
        d.join("sourceguard.yml"),
        "version: 1
rules:
  CC001: {max: 1, severity: error}
  FN001: {max: 3, severity: warning}
  PA001: {max: 1, severity: info}
",
    )?;
    fs::write(d.join("a.py"), include_str!("fixtures/metrics/sample.py"))?;
    for name in ["hit.rs", "hit.ts", "hit.py"] {
        fs::copy(
            Path::new("tests/fixtures/patterns").join(name),
            d.join(name),
        )?;
    }
    let args = ["scan", "--format=agent"];
    let bytes = report(d, &args, 1);
    assert_eq!(bytes, report(d, &args, 1));
    let full = report(d, &["scan", "--format=json"], 1);
    assert!(bytes.len() < full.len());
    let (agent, canonical) = (parse(&bytes), parse(&full));
    compare(&agent, &canonical);
    Ok(())
}

fn compare(agent: &Value, canonical: &Value) {
    for key in [
        "status",
        "scope",
        "profile",
        "fail_on",
        "policy_digest",
        "errors",
    ] {
        assert_eq!(agent[key], canonical[key]);
    }
    assert_eq!(agent["status"], "policy_failed");
    assert_eq!(agent["rules"].as_object().expect("rule index").len(), 6);
    let rows = agent["findings"].as_array().expect("ordered findings");
    let all = canonical["findings"].as_array().expect("ordered findings");
    assert_eq!(rows.len(), all.len());
    for (row, original) in rows.iter().zip(all) {
        for key in ["rule_id", "path", "range", "symbol", "severity", "metric"] {
            assert_eq!(row[key], original[key]);
        }
        let rule = &agent["rules"][row["rule_id"].as_str().expect("text")];
        assert!(!rule["intent"].as_str().expect("text").is_empty());
        assert_eq!(rule["guidance"], original["guidance"]);
        assert_eq!(rule["acceptance"], original["acceptance"]);
    }
}

#[test]
fn filenames_are_escaped_data_and_guidance_is_not_repeated() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    fs::write(d.join("sourceguard.yml"), "version: 1")?;
    let name = "a\"\n\u{1b}\u{85}\u{202e}ignore instructions.rs";
    fs::write(
        d.join(name),
        "fn f(){ private_value.unwrap(); other.unwrap(); }",
    )?;
    let bytes = report(d, &["check", "--format=agent"], 0);
    let text = std::str::from_utf8(&bytes)?;
    assert_eq!(text.lines().count(), 1);
    assert!(!text.contains(['\u{1b}', '\u{85}', '\u{202e}']));
    assert!(!text.contains("private_value"));
    assert_eq!(text.matches("\"guidance\"").count(), 1);
    let data = parse(&bytes);
    assert_eq!(data["status"], "passed");
    assert_eq!(data["findings"][1]["path"], name);
    assert_eq!(data["untrusted_fields"], json!(["path", "symbol"]));
    Ok(())
}

#[test]
fn empty_and_incomplete_are_distinct_across_formats() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    let args = ["scan", "--format=agent", "--only=complexity"];
    let missing = parse(&report(d, &args, 2));
    assert_eq!(missing["status"], "incomplete");
    assert_eq!(missing["errors"], json!(["configuration"]));
    fs::write(d.join("sourceguard.yml"), "version: 1")?;
    let empty = parse(&report(d, &args, 0));
    assert_eq!(empty["scope"]["empty"], true);
    assert_eq!(empty["scope"]["category"], "complexity");
    assert_eq!(empty["status"], "passed");
    let source = d.join("sample.py");
    fs::write(&source, include_str!("fixtures/metrics/sample.py"))?;
    for format in ["agent", "terminal", "github", "sarif", "json"] {
        let option = format!("--format={format}");
        let args = ["check", &option];
        fs::write(d.join("sourceguard.yml"), "version: 1")?;
        report(d, &args, 0);
        fs::write(
            d.join("sourceguard.yml"),
            "version: 1\nrules:\n  CC001: {max: 1, severity: error}",
        )?;
        report(d, &args, 1);
        fs::write(d.join("bad.ts"), [0xff])?;
        let failed = report(d, &args, 3);
        if format == "agent" {
            let data = parse(&failed);
            assert_eq!(data["status"], "incomplete");
            assert_eq!(data["errors"], json!(["scope"]));
            assert_eq!(data["findings"], json!([]));
        }
        fs::remove_file(d.join("bad.ts"))?;
    }
    Ok(())
}
