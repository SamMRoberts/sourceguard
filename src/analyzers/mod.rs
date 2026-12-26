pub(crate) mod complexipy;
pub mod process;
use process::{RunError, Runner};
use serde::{Deserialize, Serialize};
use std::{
    env, io,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Versions {
    pub python: String,
    pub lizard: String,
    pub ast_grep: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complexipy: Option<String>,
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
        Self::discover_for(runner, false)
    }
    pub(crate) fn discover_for(runner: &dyn Runner, cognitive: bool) -> Result<Self, ToolError> {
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
        let mut versions: Versions =
            serde_json::from_str(include_str!("../../tools/versions.json"))
                .map_err(|_| ToolError::Manifest)?;
        if cognitive && versions.complexipy.is_none() {
            return Err(ToolError::Manifest);
        }
        if !cognitive {
            versions.complexipy = None;
        }
        let tools = Self {
            python,
            ast_grep,
            versions,
        };
        tools.verify_versions(runner, cwd.path())?;
        Ok(tools)
    }
    fn verify_versions(&self, runner: &dyn Runner, cwd: &Path) -> Result<(), ToolError> {
        if let Some(expected) = &self.versions.complexipy {
            let script = "import complexipy, importlib.metadata; print(importlib.metadata.version('complexipy'))";
            verify(
                runner.run(&self.python, &["-I", "-B", "-c", script], cwd)?,
                "Complexipy",
                expected,
            )?;
        }
        verify(
            runner.run(&self.python, &["-I", "--version"], cwd)?,
            "Python",
            &format!("Python {}", self.versions.python),
        )?;
        verify(
            runner.run(
                &self.python,
                &["-I", "-B", "-m", "lizard", "--version"],
                cwd,
            )?,
            "Lizard",
            &self.versions.lizard,
        )?;
        verify(
            runner.run(&self.ast_grep, &["--version"], cwd)?,
            "ast-grep",
            &format!("ast-grep {}", self.versions.ast_grep),
        )?;
        Ok(())
    }
}
pub mod lizard;

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error(transparent)]
    Process(#[from] RunError),
    #[error("analyzer I/O: {0}")]
    Io(#[from] io::Error),
    #[error("invalid analyzer output")]
    Invalid,
    #[error("analyzer failed or wrote diagnostics")]
    Failed,
    #[error("invalid snapshot input")]
    Input,
    #[error("possible analyzer suppression directive")]
    Suppression,
}
fn source(cwd: &Path, name: &str) -> Result<String, AnalysisError> {
    if name.starts_with('-') || Path::new(name).file_name() != Some(name.as_ref()) {
        return Err(AnalysisError::Input);
    }
    let file = cwd.join(name);
    if !file.symlink_metadata()?.is_file() {
        return Err(AnalysisError::Input);
    }
    Ok(std::fs::read_to_string(file)?)
}
fn checked(output: std::process::Output) -> Result<Vec<u8>, AnalysisError> {
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(AnalysisError::Failed);
    }
    Ok(output.stdout)
}
pub mod ast_grep;
