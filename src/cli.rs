use crate::{
    analyzers::{Tools, process::Process},
    config,
};
use clap::{Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,
    #[arg(long, global = true)]
    config: Option<PathBuf>,
}
#[derive(Subcommand)]
enum Command {
    /// Create the default policy without overwriting a file.
    Init,
    /// Validate policy and pinned analyzer versions.
    Doctor,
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
        let path = self
            .config
            .unwrap_or_else(|| self.root.join("sourceguard.yml"));
        let result = match self.command {
            Command::Init => config::init(&path).map_err(|e| e.to_string()),
            Command::Doctor => config::load(&path)
                .map_err(|e| e.to_string())
                .and_then(|_| {
                    let tools = Tools::discover(&runner).map_err(|e| e.to_string())?;
                    let v = tools.versions;
                    println!(
                        "Python {}  Lizard {}  ast-grep {}",
                        v.python, v.lizard, v.ast_grep
                    );
                    Ok(())
                }),
        };
        if runner.interrupted() {
            return ExitCode::from(130);
        }
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(2)
            }
        }
    }
}
