use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) -> String {
    let result = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "{args:?}: {result:?}");
    String::from_utf8(result.stdout).unwrap()
}
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init", "-q", "-b", "main"]);
    fs::write(
        root.path().join("sourceguard.yml"),
        "version: 1\nrules:\n  CC001: {max: 1, severity: error}",
    )
    .unwrap();
    root
}
fn scan(dir: &Path, args: &[&str], exit: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
        .current_dir(dir)
        .args(["scan", "--format", "json"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(exit), "{args:?}: {result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}
const BAD: &str = include_str!("fixtures/metrics/sample.py");
const GOOD: &str = "def choose(a,b):\n    return a\n";
#[test]
fn unborn_index_and_worktree_diverge() {
    let root = repo();
    let d = root.path();
    let name = "sp ace,é\n.py";
    fs::write(d.join(name), BAD).unwrap();
    git(d, &["add", name]);
    let index = fs::read(d.join(".git/index")).unwrap();
    fs::write(d.join(name), GOOD).unwrap();
    let staged = scan(d, &["--staged"], 1);
    assert_eq!(staged["scope"]["kind"], "staged");
    assert_eq!(staged["findings"][0]["path"], name);
    assert_eq!(scan(d, &["--changed"], 0)["scope"]["files_selected"], 1);
    fs::remove_file(d.join(name)).unwrap();
    assert_eq!(scan(d, &["--staged"], 1), staged);
    assert_eq!(scan(d, &["--changed"], 0)["scope"]["empty"], true);
    assert_eq!(index, fs::read(d.join(".git/index")).unwrap());
}

#[test]
fn changed_union_and_entire_functions() {
    let root = repo();
    let d = root.path();
    fs::write(d.join(".gitignore"), "ignored.py\n").unwrap();
    for name in ["old.py", "edit.py", "gone.py"] {
        fs::write(d.join(name), GOOD).unwrap();
    }
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "initial"]);
    git(d, &["mv", "old.py", "renamed.py"]);
    git(d, &["rm", "gone.py"]);
    fs::write(d.join("staged.py"), BAD).unwrap();
    git(d, &["add", "staged.py"]);
    for name in ["ignored.py", "new.py", "edit.py"] {
        fs::write(d.join(name), BAD).unwrap();
    }
    let changed = scan(d, &["--changed"], 1);
    assert_eq!(changed["scope"]["kind"], "changed");
    assert_eq!(changed["scope"]["files_selected"], 4);
    assert_eq!(changed["findings"][0]["range"]["start_line"], 1);
    assert_eq!(changed["findings"], scan(d, &[], 1)["findings"]);
    assert_eq!(scan(d, &["--staged"], 1)["scope"]["files_selected"], 2);
}

#[test]
fn base_uses_merge_base_and_head_blobs() {
    let root = repo();
    let d = root.path();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "initial"]);
    git(d, &["switch", "-qc", "other"]);
    fs::write(d.join("other.py"), BAD).unwrap();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "other"]);
    git(d, &["switch", "-q", "main"]);
    fs::write(d.join("file.py"), BAD).unwrap();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "head"]);
    fs::write(d.join("file.py"), GOOD).unwrap();
    git(d, &["add", "."]);
    let report = scan(d, &["--base", "other"], 1);
    assert_eq!(report["scope"]["kind"], "base");
    assert_eq!(report["scope"]["files_selected"], 1);
    assert_eq!(report["findings"][0]["path"], "file.py");
    assert_eq!(scan(d, &["--base", "missing"], 3)["status"], "incomplete");
    let clone = tempfile::tempdir().unwrap();
    git(
        d,
        &[
            "clone",
            "-q",
            "--depth=1",
            &format!("file://{}", d.display()),
            clone.path().to_str().unwrap(),
        ],
    );
    assert_eq!(
        scan(clone.path(), &["--base", "HEAD"], 3)["status"],
        "incomplete"
    );
}

#[test]
fn git_scopes_require_git_and_exclude_other_scopes() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    fs::write(d.join("sourceguard.yml"), "version: 1").unwrap();
    assert_eq!(scan(d, &["--changed"], 3)["errors"][0]["code"], "scope");
    for args in [
        ["--changed", "--staged"],
        ["--base=HEAD", "file.rs"],
        ["--staged", "."],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_sourceguard"))
            .current_dir(d)
            .arg("scan")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
    }
}

#[test]
fn rewriting_identical_bytes_is_not_a_change() {
    let root = repo();
    let d = root.path();
    fs::write(d.join("same.py"), BAD).unwrap();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "initial"]);
    fs::rename(d.join("same.py"), d.join("parked")).unwrap();
    fs::write(d.join("same.py"), BAD).unwrap();
    assert_eq!(scan(d, &["--changed"], 0)["scope"]["empty"], true);
}

#[test]
fn renamed_index_blob_uses_destination_and_full_body() {
    let root = repo();
    let d = root.path();
    fs::write(d.join("old.py"), BAD).unwrap();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "initial"]);
    git(d, &["mv", "--", "old.py", "--new.py"]);
    fs::write(d.join("--new.py"), GOOD).unwrap();
    let staged = scan(d, &["--staged"], 1);
    assert_eq!(staged["findings"][0]["path"], "--new.py");
    assert_eq!(staged["scope"]["files_selected"], 1);
}

#[test]
fn changed_fails_closed_on_local_clean_filters() {
    let root = repo();
    let d = root.path();
    git(d, &["config", "filter.local.clean", "false"]);
    assert_eq!(scan(d, &["--changed"], 3)["errors"][0]["code"], "scope");
}

#[test]
fn structural_checks_use_index_and_head_with_a_clean_worktree_override() {
    let root = repo();
    let d = root.path();
    git(d, &["add", "sourceguard.yml"]);
    git(d, &["commit", "-qm", "policy"]);
    let name = "pattern.ts";
    fs::write(d.join(name), include_str!("fixtures/patterns/hit.ts")).unwrap();
    git(d, &["add", name]);
    let staged = scan(d, &["--staged"], 0);
    assert_eq!(staged["findings"][0]["rule_id"], "AP-TS-001");
    git(d, &["commit", "-qm", "pattern"]);
    fs::write(d.join(name), "function clean() { return 1 }").unwrap();
    let base = scan(d, &["--base", "HEAD~1"], 0);
    assert_eq!(staged["findings"], base["findings"]);
    assert_eq!(base["analyzers"][1]["submitted"], 1);
    assert_eq!(
        scan(d, &["--changed"], 0)["findings"],
        serde_json::json!([])
    );
}

#[test]
fn staged_and_committed_symlinks_cannot_substitute_external_bytes() {
    let root = repo();
    let d = root.path();
    git(d, &["add", "sourceguard.yml"]);
    git(d, &["commit", "-qm", "policy"]);
    std::os::unix::fs::symlink("../outside.py", d.join("alias.py")).unwrap();
    git(d, &["add", "alias.py"]);
    assert_eq!(scan(d, &["--staged"], 3)["errors"][0]["code"], "scope");
    git(d, &["commit", "-qm", "link"]);
    assert_eq!(
        scan(d, &["--base", "HEAD~1"], 3)["errors"][0]["code"],
        "scope"
    );
}

#[test]
fn choose_profile_scope_or_override_with_scan_selectors() {
    let root = repo();
    let d = root.path();
    fs::write(d.join("sourceguard.yml"),"version: 1\nprofiles:\n  local: {scope: staged, fail_on: warning, baseline: off}\n  edit: {scope: changed, fail_on: error, baseline: off}").unwrap();
    fs::write(d.join("x.rs"), "fn f(){ x.unwrap(); }").unwrap();
    git(d, &["add", "x.rs"]);
    fs::write(d.join("x.rs"), "fn f(){}").unwrap();
    assert_eq!(scan(d, &[], 1)["scope"]["kind"], "staged");
    assert_eq!(scan(d, &["--profile=edit"], 0)["scope"]["kind"], "changed");
    assert_eq!(scan(d, &["--changed"], 0)["scope"]["kind"], "changed");
    assert_eq!(scan(d, &["x.rs"], 0)["scope"]["kind"], "explicit");
}
