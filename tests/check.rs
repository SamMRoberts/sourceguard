use std::{fs, path::Path, process::Command};

fn cli(dir: &Path, verb: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.arg(verb).arg("--root").arg(dir);
    cmd
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("sourceguard.yml"),
        "version: 1\nprofiles:\n  ci: {scope: repository, fail_on: warning, baseline: off}",
    )
    .unwrap();
    fs::write(
        dir.path().join("a%,:\r\n::error::\u{1b}.rs"),
        "fn f(){ x.unwrap(); }",
    )
    .unwrap();
    dir
}

#[test]
fn check_defaults_to_ci_and_uses_scan_evaluation() {
    let dir = project();
    let check = cli(dir.path(), "check")
        .arg("--format=json")
        .output()
        .unwrap();
    let scan = cli(dir.path(), "scan")
        .args(["--profile=ci", "--format=json"])
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    assert_eq!(scan.status, check.status);
    assert_eq!(scan.stdout, check.stdout);
    let local = cli(dir.path(), "check")
        .arg("--profile=local")
        .output()
        .unwrap();
    assert!(local.status.success());
    for arg in ["--changed", "--only=complexity", "src"] {
        assert_eq!(
            cli(dir.path(), "check")
                .arg(arg)
                .output()
                .unwrap()
                .status
                .code(),
            Some(2)
        );
    }
}

#[test]
fn escapes_annotation_properties_and_retains_gate_failure() {
    let dir = project();
    let result = cli(dir.path(), "check")
        .arg("--format=github")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("::warning file=a%25%2C%3A%0D%0A%3A%3Aerror%3A%3A%1B.rs,line=1,endLine=1,title=AP-RUST-001::"),"{text}");
    assert_eq!(text.matches("::warning ").count(), 1);
    assert!(!text.contains("::error"));
    assert!(text.contains("policy_failed  repository  all"));
}

#[test]
fn github_blocks_tool_and_dispatch_errors() {
    let dir = project();
    let mut command = cli(dir.path(), "check");
    command.arg("--format=github");
    fs::write(
        dir.path().join("bad.ts"),
        concat!("// ast-grep", "-ignore\ntry {} catch {}"),
    )
    .unwrap();
    let bad = command.output().unwrap();
    assert_eq!(bad.status.code(), Some(3));
    assert!(
        String::from_utf8(bad.stdout)
            .unwrap()
            .contains("::error title=analyzer::")
    );
    let missing = command.env("PATH", "").output().unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        String::from_utf8(missing.stdout)
            .unwrap()
            .contains("::error title=toolchain::")
    );
}
