use sourceguard::{
    analyzers::{Tools, ast_grep, process::Process},
    domain::RuleId,
};
use std::path::Path;
#[test]
fn real_patterns_and_clean_files() {
    let runner = Process::default();
    let tools = Tools::discover(&runner).unwrap();
    let dir = Path::new("tests/fixtures/patterns");
    let mut hits =
        ast_grep::analyze(&runner, &tools, dir, &["hit.rs", "hit.py", "hit.ts"]).unwrap();
    hits.sort_by_key(|h| h.rule_id);
    assert_eq!(
        hits.iter().map(|h| h.rule_id).collect::<Vec<_>>(),
        [
            RuleId::RustUnwrap,
            RuleId::PythonPass,
            RuleId::TypescriptCatch
        ]
    );
    assert_eq!(hits[0].range.start_column, Some(25));
    assert_eq!(hits[0].range.end_column, Some(42));
    assert!(
        ast_grep::analyze(
            &runner,
            &tools,
            Path::new("tests/fixtures/metrics"),
            &["sample.rs", "sample.py", "sample.ts"]
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn rejects_invalid_json_paths_and_ranges() {
    let cwd = Path::new("tests/fixtures/patterns");
    let names = ["hit.py", "hit.rs", "hit.ts"];
    let golden = include_str!("golden/patterns.json");
    assert_eq!(
        ast_grep::decode(golden.as_bytes(), cwd, &names)
            .unwrap()
            .len(),
        3
    );
    for bad in [
        "[".to_string(),
        golden.replace("hit.py", "../hit.py"),
        golden.replace("\"start\":24", "\"start\":17"),
        golden.replace("AP-TS-001", "FAKE"),
        golden.replace("\"line\":2", "\"line\":8"),
    ] {
        assert!(ast_grep::decode(bad.as_bytes(), cwd, &names).is_err());
    }
}

#[test]
fn empty_and_suppressed_are_distinct() {
    let runner = Process::default();
    let tools = Tools::discover(&runner).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("input.rs");
    std::fs::write(&file, "").unwrap();
    assert!(
        ast_grep::analyze(&runner, &tools, dir.path(), &["input.rs"])
            .unwrap()
            .is_empty()
    );
    std::fs::write(file, concat!("// ast-grep", "-ignore\nfn f(){x.unwrap();}")).unwrap();
    assert!(ast_grep::analyze(&runner, &tools, dir.path(), &["input.rs"]).is_err());
}

#[test]
fn zero_exit_without_coverage_or_crash_is_incomplete() {
    use sourceguard::analyzers::process::{RunError, Runner};
    use std::{
        os::unix::process::ExitStatusExt,
        process::{ExitStatus, Output},
    };
    struct Broken(i32);
    impl Runner for Broken {
        fn run(&self, _: &Path, _: &[&str], _: &Path) -> Result<Output, RunError> {
            Ok(Output {
                stdout: b"[]".to_vec(),
                stderr: vec![],
                status: ExitStatus::from_raw(self.0),
            })
        }
    }
    let tools = Tools::discover(&Process::default()).unwrap();
    for code in [0, 9, 256] {
        assert!(
            ast_grep::analyze(
                &Broken(code),
                &tools,
                Path::new("tests/fixtures/metrics"),
                &["sample.py"]
            )
            .is_err()
        );
    }
}
