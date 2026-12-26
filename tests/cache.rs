use std::{
    fs,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Output},
};

const POLICY: &str = "version: 1
rule_packs: [common, rust, python, typescript, pytest@1.0.0, python-cognitive@1.0.0]
rules:
  CG001: {max: 1, severity: error}
  AP-PYTEST-001: {severity: error}
";
const HIT: &str = "def f(a,b):
    if a:
        if b:
            return 1
    with pytest.raises(Exception): f(1,2)
";
fn scan(dir: &Path, cache: Option<&Path>, args: &[&str], code: i32) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sourceguard"));
    cmd.current_dir(dir)
        .args(["scan", "--format", "json"])
        .args(args);
    if let Some(cache) = cache {
        cmd.arg("--cache-dir").arg(cache);
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    out
}
fn compare(dir: &Path, cache: &Path, args: &[&str], code: i32) {
    let fresh = scan(dir, None, args, code);
    let cold = scan(dir, Some(cache), args, code);
    assert_eq!(fresh.stdout, cold.stdout);
    assert!(
        String::from_utf8_lossy(&cold.stderr).contains("cache miss"),
        "{cold:?}"
    );
    let warm = scan(dir, Some(cache), args, code);
    assert_eq!(fresh.stdout, warm.stdout);
    assert!(
        String::from_utf8_lossy(&warm.stderr).contains("cache hit"),
        "{warm:?}"
    );
}
#[test]
fn complete_results_repeat_and_invalidate_on_every_input_change() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    let cfg = d.join("sourceguard.yml");
    fs::write(&cfg, POLICY).unwrap();
    let file = d.join("a.py");
    fs::write(&file, "pass\n").unwrap();
    compare(d, c, &[], 0);
    fs::write(&file, HIT).unwrap();
    compare(d, c, &[], 1);
    fs::rename(file, d.join("b.py")).unwrap();
    compare(d, c, &[], 1);
    compare(d, c, &["--only", "complexity"], 1);
    fs::write(&cfg, POLICY.replace("severity: error", "severity: warning")).unwrap();
    compare(d, c, &[], 0);
    fs::write(&cfg, "version: 1").unwrap();
    compare(d, c, &[], 0);
}
#[test]
fn corrupt_cache_cannot_erase_findings_or_hide_errors() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    fs::write(d.join("sourceguard.yml"), POLICY).unwrap();
    fs::write(d.join("a.py"), HIT).unwrap();
    compare(d, c, &[], 1);
    let db = c.join("sourceguard.sqlite3");
    let bytes = fs::read(&db).unwrap();
    assert!(bytes.starts_with(b"SQLite format 3"));
    fs::write(&db, "broken").unwrap();
    assert_eq!(
        scan(d, None, &[], 1).stdout,
        scan(d, Some(c), &[], 1).stdout
    );
    fs::write(d.join("a.py"), "def broken(:\n").unwrap();
    for _ in 0..2 {
        assert_eq!(
            scan(d, None, &[], 3).stdout,
            scan(d, Some(c), &[], 3).stdout
        );
    }
}
#[test]
fn cache_is_private_and_outside_the_scan() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    fs::write(d.join("sourceguard.yml"), "version: 1").unwrap();
    fs::write(d.join("a.py"), "pass").unwrap();
    scan(d, Some(d), &[], 2);
    assert!(!d.join("sourceguard.sqlite3").exists());
    let target = d.join("a.py");
    symlink(&target, c.join("sourceguard.sqlite3")).unwrap();
    scan(d, Some(c), &[], 2);
    assert_eq!(fs::read_to_string(target).unwrap(), "pass");
}

fn private_cache() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}

#[test]
fn foreign_database_and_damaged_rows_fall_back_to_real_analysis() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    fs::write(d.join("sourceguard.yml"), POLICY).unwrap();
    fs::write(d.join("x.py"), HIT).unwrap();
    compare(d, c, &[], 1);
    let path = c.join("sourceguard.sqlite3");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("UPDATE observations SET data=x'7b7d'", [])
        .unwrap();
    let damaged = scan(d, Some(c), &[], 1);
    assert_eq!(scan(d, None, &[], 1).stdout, damaged.stdout);
    assert!(String::from_utf8_lossy(&damaged.stderr).contains("corrupt"));
    db.execute_batch("PRAGMA application_id=123;").unwrap();
    fs::write(d.join("x.py"), "pass\n").unwrap();
    let unrelated = scan(d, Some(c), &[], 0);
    assert!(String::from_utf8_lossy(&unrelated.stderr).contains("unavailable"));
    assert_eq!(
        db.query_row("SELECT count(*) FROM observations", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn incomplete_dispatch_is_never_cached_and_entries_are_bounded() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    fs::write(d.join("sourceguard.yml"), POLICY).unwrap();
    let source = d.join("x.py");
    fs::write(&source, "def broken(:\n").unwrap();
    for _ in 0..2 {
        let out = scan(d, Some(c), &[], 3);
        assert_eq!(
            out.stderr.split(|b| *b == b'\n').next(),
            Some(&b"cache miss"[..])
        );
    }
    let db = rusqlite::Connection::open(c.join("sourceguard.sqlite3")).unwrap();
    let count = || {
        db.query_row("SELECT count(*) FROM observations", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!(count(), 0);
    for n in 0..6 {
        fs::write(&source, format!("x = {n}\n")).unwrap();
        scan(d, Some(c), &[], 0);
    }
    assert_eq!(count(), 4);
    let out = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(d)
        .args(["check", "--cache-dir"])
        .arg(c)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn cache_hits_still_require_an_approved_baseline() {
    let temp = tempfile::tempdir().unwrap();
    let cache = private_cache();
    let (d, c) = (temp.path(), cache.path());
    let config = "version: 1\nprofiles:\n  ci: {scope: repository, fail_on: warning, baseline: enforce, baseline_file: approved.json}\n";
    fs::write(d.join("sourceguard.yml"), config).unwrap();
    fs::write(d.join("test.rs"), "fn f() { x.unwrap(); }").unwrap();
    let approval = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(d)
        .args(["baseline", "create", "--output", "approved.json"])
        .output()
        .unwrap();
    assert!(approval.status.success());
    compare(d, c, &["--profile", "ci"], 0);
    fs::write(d.join("approved.json"), "invalid").unwrap();
    let out = scan(d, Some(c), &["--profile", "ci"], 2);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["errors"][0]["code"],
        "baseline"
    );
}
