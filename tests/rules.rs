use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn cli(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.current_dir(dir).args(args);
    cmd
}

fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).expect("UTF-8")
}

#[test]
fn discover_and_explain_the_entire_catalog_without_a_project() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    let languages = "Rust, Python, TypeScript";
    let list = success(cli(d, &["rules", "list"]).output()?);
    for (id, engine, severity, criterion, language) in [
        ("CC001", "Lizard", "error", "ccn > 10", languages),
        ("FN001", "Lizard", "warning", "nloc > 60", languages),
        ("PA001", "Lizard", "warning", "parameters > 5", languages),
        ("AP-PY-001", "ast-grep", "warning", "pass", "Python"),
        ("AP-TS-001", "ast-grep", "warning", "catch", "TypeScript"),
        ("AP-RUST-001", "ast-grep", "warning", ".unwrap()", "Rust"),
    ] {
        assert_eq!(list.matches(id).count(), 1);
        let explanation = success(cli(d, &["explain", id]).output()?);
        for required in [
            id,
            engine,
            severity,
            criterion,
            language,
            "Purpose",
            "Detection",
            "Example",
            "Remediation",
            "Limitations",
        ] {
            assert!(
                explanation.contains(required),
                "{required} absent from {explanation}"
            );
        }
    }
    Ok(())
}

#[test]
fn explanation_uses_effective_thresholds_and_rejects_bad_config() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    let policy = d.join("sourceguard.yml");
    fs::write(
        &policy,
        "version: 1\nrules:\n  CC001: {max: 4, severity: info}\n",
    )?;
    let mut cmd = cli(d, &["explain", "CC001"]);
    let output = success(cmd.output()?);
    assert!(
        output.contains("ccn > 4") && output.contains("info"),
        "{output}"
    );
    fs::write(&policy, "version: 9")?;
    assert_eq!(cmd.output()?.status.code(), Some(2));
    Ok(())
}

#[test]
fn explanations_are_scoped_to_the_configured_languages() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    let policy = d.join("sourceguard.yml");
    let mut cmd = cli(d, &["explain", "CC001"]);
    fs::write(&policy, "version: 1\nlanguages: [python]\n")?;
    assert!(!success(cmd.output()?).contains("TypeScript"));
    let outside = cli(d, &["explain", "AP-RUST-001"]).output()?;
    assert_eq!(outside.status.code(), Some(2));
    assert!(String::from_utf8(outside.stderr)?.contains("outside configured languages"));
    Ok(())
}

#[test]
fn invalid_ids_and_unsupported_operations_fail_clearly() -> TestResult {
    let tmp = tempfile::tempdir()?;
    for (args, message) in [
        (["explain", "UNKNOWN"], "unknown rule ID"),
        (["rules", "update"], "unrecognized subcommand"),
    ] {
        let out = cli(tmp.path(), &args).output()?;
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr)?.contains(message));
    }
    Ok(())
}

#[test]
fn installed_cli_runs_pinned_suites_ignoring_foreign_ast_grep_configuration() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let d = tmp.path();
    fs::write(d.join("sgconfig.yml"), "invalid: [")?;
    let mut cmd = cli(d, &["rules", "test"]);
    let result = success(cmd.output()?);
    for id in ["AP-RUST-001", "AP-PY-001", "AP-TS-001", "AP-PYTEST-001"] {
        assert!(result.contains(&format!("PASS {id}")), "{result}");
    }
    assert_eq!(fs::read_dir(d)?.count(), 1);
    let custom = cli(d, &["rules", "test", "--config", "foreign.yml"]).output()?;
    assert_eq!(custom.status.code(), Some(2));
    assert!(String::from_utf8(custom.stderr)?.contains("--config"));
    let missing = cmd.env("PATH", "").output()?;
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8(missing.stderr)?.contains("install"));
    Ok(())
}

#[test]
fn failed_snapshot_and_empty_success_do_not_pass() -> TestResult {
    use sourceguard::analyzers::{
        Tools, ast_grep,
        process::{Process, RunError, Runner},
    };
    struct Fault {
        empty: bool,
    }
    impl Runner for Fault {
        fn run(&self, program: &Path, args: &[&str], cwd: &Path) -> Result<Output, RunError> {
            let snapshot = cwd.join("rule-tests/__snapshots__/AP-RUST-001-snapshot.yml");
            if !self.empty {
                let text = fs::read_to_string(&snapshot)?;
                fs::write(snapshot, text.replace("start: 9", "start: 1"))?;
            }
            let mut output = Process::default().run(program, args, cwd)?;
            if self.empty {
                assert!(output.status.success());
                output.stdout.clear();
            }
            Ok(output)
        }
    }
    let tools = Tools::discover(&Process::default())?;
    let err = ast_grep::test_rules(&Fault { empty: false }, &tools).expect_err("changed snapshot");
    assert!(err.to_string().contains("AP-RUST-001"), "{err}");
    assert!(ast_grep::test_rules(&Fault { empty: true }, &tools).is_err());
    Ok(())
}
