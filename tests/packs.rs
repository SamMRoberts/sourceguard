use sourceguard::config::parse;
use std::{fs, process::Command};

const POLICY: &str = "version: 1
languages: [python]
rule_packs: [common@1.0.0, python@1.0.0, pytest@1.0.0]
rules:
  AP-PYTEST-001: {severity: error}
";

#[test]
fn exact_releases_require_unique_ids_and_compatible_dependencies() {
    assert!(parse(POLICY).is_ok());
    for packs in [
        "common, python, python@1.0.0",
        "common, python@2.0.0",
        "common, python, pytest",
        "common, pytest@1.0.0",
        "common, python, pytest@latest",
        "common, python, pytest@1.0.0, pytest@1.0.0",
    ] {
        assert!(
            parse(&format!(
                "version: 1\nlanguages: [python]\nrule_packs: [{packs}]"
            ))
            .is_err(),
            "{packs}"
        );
    }
    assert!(parse(&POLICY.replace("pytest@1.0.0", "rust")).is_err());
    assert!(
        parse("version: 1\nlanguages: [rust]\nrule_packs: [common, rust, python, pytest@1.0.0]")
            .is_err()
    );
}

#[test]
fn opt_in_pack_gates_only_matching_calls_and_preserves_file_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sourceguard.yml");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sourceguard"))
            .current_dir(tmp.path())
            .args(args)
            .output()
            .unwrap()
    };
    fs::write(
        tmp.path().join("test_x.py"),
        "with pytest.raises(Exception):\n    f()\nwith pytest.raises(KeyError):\n    g()\n",
    )
    .unwrap();
    fs::write(&path, "version: 1").unwrap();
    let check = ["check", "--format", "json"];
    let old = run(&check);
    assert!(old.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&old.stdout).unwrap()["findings"],
        serde_json::json!([])
    );
    fs::write(&path, POLICY).unwrap();
    let out = run(&check);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(out.stdout, run(&check).stdout);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["rule_packs"][2], "pytest@1.0.0");
    assert_eq!(json["analyzers"][1]["applicable"], 1);
    assert_eq!(json["findings"].as_array().unwrap().len(), 1);
    assert_eq!(json["findings"][0]["rule_id"], "AP-PYTEST-001");
    let explanation = run(&["explain", "AP-PYTEST-001"]);
    assert!(
        String::from_utf8(explanation.stdout)
            .unwrap()
            .contains("pytest@1.0.0")
    );
}
