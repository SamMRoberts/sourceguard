use crate::{
    analyzers::{Tools, process::Process},
    application::{self, Category, Request},
    config,
    domain::{ErrorCode, ScanResult, Status},
    report, scope,
};
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Scan root (defaults to Git root or current directory).
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    /// Policy file (defaults to sourceguard.yml in the root).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
}
#[derive(Subcommand)]
enum Command {
    /// Create a policy without overwriting an existing file.
    Init,
    /// Validate the policy and pinned analyzer versions.
    Doctor,
    /// Evaluate selected root-relative paths or the whole repository.
    Scan(Scan),
    /// Enforce a profile with both engines (defaults to ci).
    Check(Options),
}
#[derive(Args)]
#[command(group(clap::ArgGroup::new("scope").args(["paths","changed","staged","base"])))]
struct Scan {
    /// Scan staged, unstaged and nonignored untracked working files.
    #[arg(long)]
    changed: bool,
    /// Scan index blobs relative to HEAD.
    #[arg(long)]
    staged: bool,
    /// Scan HEAD blobs changed since the merge base with REF.
    #[arg(long, value_name = "REF")]
    base: Option<String>,
    paths: Vec<PathBuf>,
    #[arg(long, value_enum)]
    only: Option<Only>,
    #[command(flatten)]
    options: Options,
}
#[derive(Args)]
struct Options {
    #[arg(long)]
    profile: Option<String>,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
    /// Write to a new file instead of stdout.
    #[arg(long)]
    output: Option<PathBuf>,
}
#[derive(Clone, ValueEnum)]
enum Only {
    Complexity,
    Antipatterns,
}
#[derive(Clone, ValueEnum)]
enum Format {
    Terminal,
    Json,
    Github,
}

impl Cli {
    pub fn run(self) -> ExitCode {
        let runner = Process::default();
        let cancelled = runner.cancellation();
        if let Err(e) =
            ctrlc::set_handler(move || cancelled.store(true, std::sync::atomic::Ordering::Relaxed))
        {
            eprintln!("signal setup: {e}");
            return ExitCode::from(3);
        }
        let root = match resolve(self.root) {
            Ok(path) => path,
            Err(e) => {
                let options = match self.command {
                    Command::Scan(scan) => Some(scan.options),
                    Command::Check(options) => Some(options),
                    _ => None,
                };
                if let Some(options) = options {
                    return options.finish(ScanResult::incomplete(ErrorCode::Scope, e.to_string()));
                }
                eprintln!("{e}");
                return ExitCode::from(3);
            }
        };
        let path = self.config.unwrap_or_else(|| root.join("sourceguard.yml"));
        match self.command {
            Command::Scan(scan) => scan.execute(&runner, &root, &path),
            Command::Check(options) => {
                let request = Request {
                    root: &root,
                    config: &path,
                    paths: &[],
                    profile: options.profile.as_deref().unwrap_or("ci"),
                    category: Category::All,
                };
                options.evaluate(&runner, &request, None)
            }
            Command::Init => simple(config::init(&path).map_err(|e| e.to_string())),
            Command::Doctor => simple(doctor(&runner, &path)),
        }
    }
}

fn resolve(root: Option<PathBuf>) -> io::Result<PathBuf> {
    if let Some(path) = root {
        return path.canonicalize();
    }
    let cwd = std::env::current_dir()?;
    Ok(scope::git_root(&cwd)
        .map_err(io::Error::other)?
        .unwrap_or(cwd))
}
fn simple(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
fn doctor(runner: &Process, path: &Path) -> Result<(), String> {
    config::load(path).map_err(|e| e.to_string())?;
    let v = Tools::discover(runner).map_err(|e| e.to_string())?.versions;
    writeln!(
        io::stdout().lock(),
        "Python {}  Lizard {}  ast-grep {}",
        v.python,
        v.lizard,
        v.ast_grep
    )
    .map_err(|e| e.to_string())
}
impl Scan {
    fn execute(self, runner: &Process, root: &Path, path: &Path) -> ExitCode {
        let category = match self.only {
            Some(Only::Complexity) => Category::Complexity,
            Some(Only::Antipatterns) => Category::Antipatterns,
            None => Category::All,
        };
        let request = Request {
            root,
            config: path,
            paths: &self.paths,
            profile: self.options.profile.as_deref().unwrap_or("local"),
            category,
        };
        let mode = if self.changed {
            Some(scope::GitScope::Changed)
        } else if self.staged {
            Some(scope::GitScope::Staged)
        } else {
            self.base.as_deref().map(scope::GitScope::Base)
        };
        self.options.evaluate(runner, &request, mode)
    }
}
impl Options {
    fn evaluate(
        &self,
        runner: &Process,
        request: &Request<'_>,
        mode: Option<scope::GitScope<'_>>,
    ) -> ExitCode {
        let result = application::scan_scoped(runner, request, mode);
        if runner.interrupted() {
            return self.finish(ScanResult::incomplete(
                ErrorCode::Interrupted,
                "interrupted".into(),
            ));
        }
        self.finish(result)
    }
    fn finish(&self, result: ScanResult) -> ExitCode {
        for error in &result.errors {
            eprintln!("{}", error.message.escape_debug())
        }
        if let Err(e) = self.write(&result) {
            eprintln!("report output failed: {e}");
            return ExitCode::from(3);
        }
        exit(&result)
    }
    fn write(&self, result: &ScanResult) -> io::Result<()> {
        let mut out: Box<dyn Write> = match &self.output {
            Some(path) => Box::new(File::create_new(path)?),
            None => Box::new(io::stdout().lock()),
        };
        match self.format {
            Format::Terminal => report::terminal(result, &mut out)?,
            Format::Github => report::github(result, &mut out)?,
            Format::Json => report::json(result, &mut out)?,
        }
        out.flush()
    }
}
fn exit(result: &ScanResult) -> ExitCode {
    let code = match result.status {
        Status::Passed => 0,
        Status::PolicyFailed => 1,
        Status::Incomplete => match result.errors.first().map(|e| e.code) {
            Some(ErrorCode::Configuration | ErrorCode::Toolchain) => 2,
            Some(ErrorCode::Interrupted) => 130,
            _ => 3,
        },
    };
    ExitCode::from(code)
}
