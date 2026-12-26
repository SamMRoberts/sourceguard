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
