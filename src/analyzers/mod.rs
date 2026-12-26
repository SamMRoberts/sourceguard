pub mod process;
use process::{RunError, Runner};
use serde::{Deserialize, Serialize};
use std::{
    env, io,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Deserialize, Serialize)]
pub struct Versions {
    pub python: String,
    pub lizard: String,
    pub ast_grep: String,
}
#[derive(Debug, Error)]
pub enum ToolError {
    #[error("install the pinned {0} on PATH (see README)")]
    Missing(&'static str),
    #[error("incompatible {0}, install the pinned version (see README)")]
    Version(&'static str),
    #[error("invalid built-in toolchain manifest")]
    Manifest,
    #[error(transparent)]
    Run(#[from] RunError),
    #[error("toolchain I/O: {0}")]
    Io(#[from] io::Error),
}
pub struct Tools {
    pub python: PathBuf,
    pub ast_grep: PathBuf,
    pub versions: Versions,
}
fn resolve(name: &'static str) -> Result<PathBuf, ToolError> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .ok_or(ToolError::Missing(name))
}
fn verify(
    output: std::process::Output,
    name: &'static str,
    expected: &str,
) -> Result<(), ToolError> {
    if !output.status.success()
        || !output.stderr.is_empty()
        || output.stdout.trim_ascii() != expected.as_bytes()
    {
        return Err(ToolError::Version(name));
    }
    Ok(())
}
impl Tools {
    pub fn discover(runner: &dyn Runner) -> Result<Self, ToolError> {
        let cwd = tempfile::tempdir()?;
        let python = resolve("python")?;
        let ast_grep = resolve("ast-grep")?;
        if !python
            .parent()
            .and_then(Path::parent)
            .is_some_and(|dir| dir.join("pyvenv.cfg").is_file())
        {
            return Err(ToolError::Missing("Python virtual environment"));
        }
        let versions: Versions = serde_json::from_str(include_str!("../../tools/versions.json"))
            .map_err(|_| ToolError::Manifest)?;
        verify(
            runner.run(&python, &["-I", "--version"], cwd.path())?,
            "Python",
            &format!("Python {}", versions.python),
        )?;
        verify(
            runner.run(
                &python,
                &["-I", "-B", "-m", "lizard", "--version"],
                cwd.path(),
            )?,
            "Lizard",
            &versions.lizard,
        )?;
        verify(
            runner.run(&ast_grep, &["--version"], cwd.path())?,
            "ast-grep",
            &format!("ast-grep {}", versions.ast_grep),
        )?;
        Ok(Self {
            python,
            ast_grep,
            versions,
        })
    }
}
