use super::{RULES, Runner, Tools};
use crate::analyzers::process::RunError;
use std::{fs, io, path::Path};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegressionError {
    #[error("cannot stage ast-grep tests: {0}")]
    Io(#[from] io::Error),
    #[error("ast-grep tests: {0}")]
    Process(#[from] RunError),
    #[error("ast-grep rule test failed for {0}")]
    Failed(&'static str),
    #[error("ast-grep rule tests failed or returned incomplete results")]
    Incomplete,
}

// Stage the same embedded YAML used for scans. No project configuration or
// custom language libraries participate in this command.
const CASES_PER_SUITE: usize = 5;
const SUITES: [(&str, &str, &str); 3] = [
    (
        "AP-RUST-001",
        include_str!("../../../rule-tests/rust.yml"),
        include_str!("../../../rule-tests/__snapshots__/AP-RUST-001-snapshot.yml"),
    ),
    (
        "AP-PY-001",
        include_str!("../../../rule-tests/python.yml"),
        include_str!("../../../rule-tests/__snapshots__/AP-PY-001-snapshot.yml"),
    ),
    (
        "AP-TS-001",
        include_str!("../../../rule-tests/typescript.yml"),
        include_str!("../../../rule-tests/__snapshots__/AP-TS-001-snapshot.yml"),
    ),
];

fn stage(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir.join("rules"))?;
    fs::write(dir.join("rules/catalog.yml"), RULES)?;
    fs::write(
        dir.join("sgconfig.yml"),
        include_str!("../../../sgconfig.yml"),
    )?;
    let tests = dir.join("rule-tests");
    let snapshots = tests.join("__snapshots__");
    fs::create_dir_all(&snapshots)?;
    for (id, cases, snapshot) in SUITES {
        fs::write(tests.join(format!("{id}.yml")), cases)?;
        fs::write(snapshots.join(format!("{id}-snapshot.yml")), snapshot)?;
    }
    Ok(())
}

pub fn test_rules(
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<Vec<&'static str>, RegressionError> {
    let dir = tempfile::tempdir()?;
    stage(dir.path())?;
    let result = runner.run(
        &tools.ast_grep,
        &["test", "-c", "sgconfig.yml", "--color", "never"],
        dir.path(),
    )?;
    verify(result)
}

fn verify(result: std::process::Output) -> Result<Vec<&'static str>, RegressionError> {
    let output = std::str::from_utf8(&result.stdout).map_err(|_| RegressionError::Incomplete)?;
    let mut passed = Vec::new();
    for (id, _, _) in SUITES {
        let failure = format!("FAIL {id} ");
        if output.lines().any(|s| s.starts_with(&failure)) {
            return Err(RegressionError::Failed(id));
        }
        // The pinned CLI reports a dot per successful fixture, including
        // snapshot checks. Zero suites also exit 0, so demand full coverage.
        let expected = format!("PASS {id}  {}", ".".repeat(CASES_PER_SUITE));
        if output.lines().any(|s| s == expected) {
            passed.push(id);
        }
    }
    let summary = format!("test result: ok. {} passed; 0 failed;\n", SUITES.len());
    if !result.status.success()
        || !result.stderr.is_empty()
        || passed.len() != SUITES.len()
        || !output.ends_with(&summary)
    {
        return Err(RegressionError::Incomplete);
    }
    Ok(passed)
}
