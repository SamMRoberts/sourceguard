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
