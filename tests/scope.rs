use sourceguard::{
    analyzers::{Tools, process::Process},
    application::{Category, dispatch},
    config,
    scope::{self, Snapshot},
};
use std::{fs, os::unix::fs::symlink, path::Path, process::Command};

fn capture(root: &Path, paths: &[&str]) -> Result<Snapshot, scope::ScopeError> {
    let policy = config::parse("version: 1").unwrap();
    scope::capture(
        &Process::default(),
        root,
        &paths.iter().map(Into::into).collect::<Vec<_>>(),
        &policy,
    )
}
#[test]
fn shared_bytes_unusual_paths_and_category() {
    let root = tempfile::tempdir().unwrap();
    let path = "café, \"file\n.rs";
    let file = root.path().join(path);
    fs::write(&file, "fn f() { value.unwrap(); }").unwrap();
    fs::create_dir(root.path().join("target")).unwrap();
    fs::write(root.path().join("target/a.py"), "").unwrap();
    fs::write(root.path().join("unknown.txt"), "").unwrap();
    let snap = capture(root.path(), &[]).unwrap();
    assert_eq!(
        (
            snap.coverage.eligible,
            snap.coverage.excluded,
            snap.coverage.unknown
        ),
        (1, 1, 1)
    );
    fs::write(&file, "").unwrap();
    let runner = Process::default();
    let tools = Tools::discover(&runner).unwrap();
    let full = dispatch(&runner, &tools, &snap, Category::All).unwrap();
    assert_eq!(full.functions[0].file, path);
    assert_eq!(full.hits[0].file, path);
    let limited = dispatch(&runner, &tools, &snap, Category::Antipatterns).unwrap();
    assert_eq!(limited.category, Category::Antipatterns);
    assert!(limited.functions.is_empty());
    assert_eq!(limited.hits.len(), 1);
    let limited = dispatch(&runner, &tools, &snap, Category::Complexity).unwrap();
    assert_eq!(limited.functions.len(), 1);
    assert!(limited.hits.is_empty());
    assert_eq!(fs::read(file).unwrap(), b"");
}

#[test]
fn git_selection() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(dir)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    fs::write(dir.join("tracked.rs"), "").unwrap();
    git(&["add", "tracked.rs"]);
    fs::write(dir.join(".gitignore"), "*.rs\n").unwrap();
    fs::write(dir.join("ignored.rs"), "").unwrap();
    fs::write(dir.join("new.py"), "").unwrap();
    assert_eq!(capture(dir, &[]).unwrap().coverage.eligible, 2);
    assert_eq!(
        capture(dir, &["tracked.rs", "tracked.rs"])
            .unwrap()
            .coverage
            .eligible,
        1
    );
    fs::remove_file(dir.join("tracked.rs")).unwrap();
    assert_eq!(capture(dir, &[]).unwrap().coverage.eligible, 1);
    assert!(capture(dir, &["tracked.rs"]).is_err());
}
#[test]
fn containment_and_encoding() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    assert_eq!(capture(dir, &[]).unwrap().coverage.eligible, 0);
    assert!(capture(dir, &["../file.rs"]).is_err());
    assert!(capture(dir, &["/etc/passwd"]).is_err());
    symlink("/etc", dir.join("link")).unwrap();
    assert!(capture(dir, &["link/passwd"]).is_err());
    fs::write(dir.join("bad.rs"), [255]).unwrap();
    assert!(capture(dir, &["bad.rs"]).is_err());
}

#[test]
fn disappearing_git_input_is_not_a_deletion() {
    use sourceguard::analyzers::process::{RunError, Runner};
    struct Race;
    impl Runner for Race {
        fn run(
            &self,
            program: &Path,
            args: &[&str],
            dir: &Path,
        ) -> Result<std::process::Output, RunError> {
            let out = Process::default().run(program, args, dir)?;
            if args.contains(&"--others") {
                fs::remove_file(dir.join("new.rs"))?;
            }
            Ok(out)
        }
    }
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    fs::write(dir.join("new.rs"), "fn f(){}").unwrap();
    let policy = config::parse("version: 1").unwrap();
    assert!(scope::capture(&Race, dir, &[], &policy).is_err());
}
#[test]
fn rejects_symlink_source_and_non_utf8_names() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    symlink("/etc/passwd", dir.join("escape.rs")).unwrap();
    assert!(capture(dir, &[]).is_err());
    fs::remove_file(dir.join("escape.rs")).unwrap();
    let bad = OsStr::from_bytes(b"x\xff.rs");
    let policy = config::parse("version: 1").unwrap();
    assert!(matches!(
        scope::capture(&Process::default(), dir, &[bad.into()], &policy),
        Err(scope::ScopeError::Path)
    ));
    #[cfg(target_os = "linux")]
    {
        fs::write(dir.join(bad), "").unwrap();
        assert!(capture(dir, &[]).is_err());
    }
}
