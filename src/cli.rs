use crate::config;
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
}
impl Cli {
    pub fn run(self) -> ExitCode {
        let path = self
            .config
            .unwrap_or_else(|| self.root.join("sourceguard.yml"));
        let result = match self.command {
            Command::Init => config::init(&path),
        };
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(2)
            }
        }
    }
}
