mod history;
mod mcp;
mod organization;
mod rules;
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
    /// Aggregate named checkouts and saved reports against a central policy.
    Organization(organization::Organization),
    /// Record and compare local quality history as JSON.
    History(history::History),
    /// Serve read-only MCP tools on stdio for one explicit --root.
    #[command(
        override_usage = "sourceguard mcp --root <ROOT>",
        after_help = "An explicit root is required. MCP always reads sourceguard.yml there and rejects --config."
    )]
    Mcp,
    #[command(flatten)]
    Configuration(Configuration),
    /// Evaluate selected root-relative paths or the whole repository.
    Scan(Scan),
    /// Enforce a profile with both engines (defaults to ci).
    Check(Options),
    /// Explain a rule using the effective policy or built-in defaults.
    Explain { rule_id: String },
    /// Discover rules and verify bundled structural checks.
    #[command(subcommand)]
    Rules(Rules),
    /// Prepare an approval for a complete repository scan.
    #[command(subcommand)]
    Baseline(Baseline),
}
#[derive(Subcommand)]
enum Configuration {
    /// Create a policy without overwriting an existing file.
    Init,
    /// Show the effective policy and verified parents as JSON.
    Policy,
    /// Validate the policy and pinned analyzer versions.
    Doctor,
}
#[derive(Subcommand)]
enum Rules {
    /// List configured rules or the built-in catalog.
    List,
    /// Run the bundled ast-grep regression suites and snapshots.
    Test,
}
#[derive(Subcommand)]
enum Baseline {
    /// Record a passing full scan in a new file for review.
    Create {
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "local")]
        profile: String,
    },
}
#[derive(Args)]
#[command(group(clap::ArgGroup::new("scope").args(["paths","changed","staged","base"])))]
struct Scan {
    /// Reuse observations in an existing private directory outside the project.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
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
    /// Also retain a SARIF copy of this scan in a new file.
    #[arg(long)]
    sarif_output: Option<PathBuf>,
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
    Sarif,
    Agent,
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
        self.execute(&runner)
    }
    fn execute(self, runner: &Process) -> ExitCode {
        if matches!(self.command, Command::Mcp) && (self.root.is_none() || self.config.is_some()) {
            return simple(Err(
                "mcp requires --root and does not accept --config".into()
            ));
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
        self.command.execute(runner, &root, self.config)
    }
}

impl Command {
    fn execute(self, runner: &Process, root: &Path, config: Option<PathBuf>) -> ExitCode {
        let explicit = config.is_some();
        let path = config.unwrap_or_else(|| root.join("sourceguard.yml"));
        match self {
            Command::Organization(org) => org.run(runner, &path),
            Command::History(history) => history.run(runner, root, &path),
            Command::Mcp => mcp::serve(root, runner),
            Command::Explain { rule_id } => rules::describe(&path, explicit, Some(&rule_id)),
            Command::Rules(command) => command.execute(runner, &path, explicit),
            Command::Scan(scan) => scan.execute(runner, root, &path),
            Command::Check(options) => {
                let request = Request {
                    root,
                    config: &path,
                    paths: &[],
                    profile: options.profile.as_deref().unwrap_or("ci"),
                    category: Category::All,
                };
                options.evaluate(runner, &request, None, None)
            }
            Command::Baseline(Baseline::Create { output, profile }) => {
                let request = Request {
                    root,
                    config: &path,
                    paths: &[],
                    profile: &profile,
                    category: Category::All,
                };
                create(runner, &request, &output)
            }
            Command::Configuration(command) => command.execute(runner, &path),
        }
    }
}

impl Configuration {
    fn execute(self, runner: &Process, path: &Path) -> ExitCode {
        match self {
            Self::Init => simple(config::init(path).map_err(|e| e.to_string())),
            Self::Policy => rules::policy(path),
            Self::Doctor => simple(doctor(runner, path)),
        }
    }
}

impl Rules {
    fn execute(self, runner: &Process, path: &Path, explicit: bool) -> ExitCode {
        match self {
            Self::List => rules::describe(path, explicit, None),
            Self::Test => rules::test(runner, explicit),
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
    let policy = config::load(path).map_err(|e| e.to_string())?;
    let v = Tools::discover_for(runner, policy.cognitive())
        .map_err(|e| e.to_string())?
        .versions;
    writeln!(
        io::stdout().lock(),
        "Python {}  Lizard {}  ast-grep {}{}",
        v.python,
        v.lizard,
        v.ast_grep,
        v.complexipy
            .map(|s| format!("  Complexipy {s}"))
            .unwrap_or_default()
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
        self.options
            .evaluate(runner, &request, mode, self.cache_dir.as_deref())
    }
}
impl Options {
    fn evaluate(
        &self,
        runner: &Process,
        request: &Request<'_>,
        mode: Option<scope::GitScope<'_>>,
        cache_dir: Option<&Path>,
    ) -> ExitCode {
        let mut cache = match cache_dir
            .map(|d| application::Cache::new(d, request.root))
            .transpose()
        {
            Ok(cache) => cache,
            Err(e) => {
                return self.finish(ScanResult::incomplete(
                    ErrorCode::Configuration,
                    format!("invalid cache directory: {e}"),
                ));
            }
        };
        let mut ranges = Vec::new();
        let unicode = matches!(self.format, Format::Sarif) || self.sarif_output.is_some();
        let result = application::scan_for_cli(
            runner,
            request,
            mode,
            cache.as_mut(),
            unicode.then_some(&mut ranges),
        );
        if let Some(cache) = cache {
            eprintln!("cache {}", cache.status);
        }
        if runner.interrupted() {
            return self.finish(ScanResult::incomplete(
                ErrorCode::Interrupted,
                "interrupted".into(),
            ));
        }
        self.render(result, &ranges)
    }
    fn finish(&self, result: ScanResult) -> ExitCode {
        self.render(result, &[])
    }
    fn render(&self, result: ScanResult, ranges: &[crate::domain::Range]) -> ExitCode {
        for error in &result.errors {
            eprintln!("{}", error.message.escape_debug())
        }
        if let Err(e) = self.write(&result, ranges) {
            eprintln!("report output failed: {e}");
            return ExitCode::from(3);
        }
        exit(&result)
    }
    fn write(&self, result: &ScanResult, ranges: &[crate::domain::Range]) -> io::Result<()> {
        if let Some(file) = &self.sarif_output {
            report::sarif::companion(file, result, ranges)?;
        }
        let mut out: Box<dyn Write> = match &self.output {
            Some(path) => Box::new(File::create_new(path)?),
            None => Box::new(io::stdout().lock()),
        };
        match self.format {
            Format::Terminal => report::terminal(result, &mut out),
            Format::Sarif => report::sarif::write(result, ranges, &mut out),
            Format::Github => report::github(result, &mut out),
            Format::Json => report::json(result, &mut out),
            Format::Agent => report::agent(result, &mut out),
        }?;
        out.flush()
    }
}
fn exit(result: &ScanResult) -> ExitCode {
    let code = match result.status {
        Status::Passed => 0,
        Status::PolicyFailed => 1,
        Status::Incomplete => match result.errors.first().map(|e| e.code) {
            Some(ErrorCode::Configuration | ErrorCode::Toolchain | ErrorCode::Baseline) => 2,
            Some(ErrorCode::Interrupted) => 130,
            _ => 3,
        },
    };
    ExitCode::from(code)
}

fn create(runner: &Process, request: &Request<'_>, output: &Path) -> ExitCode {
    let (report, bytes) = application::prepare_baseline(runner, request);
    if runner.interrupted() {
        return ExitCode::from(130);
    }
    if let Some(bytes) = bytes
        && let Err(error) = publish(output, &bytes)
    {
        eprintln!("cannot create baseline: {error}");
        return ExitCode::from(3);
    }
    Options {
        profile: None,
        format: Format::Terminal,
        output: None,
        sarif_output: None,
    }
    .finish(report)
}

fn publish(output: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.persist_noclobber(output)?;
    Ok(())
}
