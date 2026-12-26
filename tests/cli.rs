use std::process::Command;

#[test]
fn help_and_version_are_successful() {
    for (flag, expected) in [
        ("--help", "Usage: sourceguard"),
        ("--version", env!("CARGO_PKG_VERSION")),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains(expected));
        assert!(out.stderr.is_empty());
    }
}

#[test]
fn init_creates_policy_once() {
    let root = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.arg("init").arg("--root").arg(root.path());
    assert!(cmd.output().unwrap().status.success());
    let file = root.path().join("sourceguard.yml");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        include_str!("../sourceguard.yml")
    );
    std::fs::write(&file, "custom").unwrap();
    assert_eq!(cmd.output().unwrap().status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "custom");
}

#[test]
fn doctor_checks_pins_and_missing_tools() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.arg("doctor");
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("1.26.2") && text.contains("0.51.4"));
    let missing = cmd.env("PATH", "").output().unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("install"));
}
