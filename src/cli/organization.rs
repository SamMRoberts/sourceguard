use crate::{
    analyzers::process::Process,
    application::organization::{self, Sources},
    domain::Status,
    report,
};
use clap::{Args, ValueEnum};
use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
#[derive(Args)]
pub(super) struct Organization {
    /// Explicit repository directories or saved JSON reports.
    #[arg(required = true, value_name = "NAME=PATH")]
    inputs: Vec<String>,
    /// Optional earlier report for a named repository.
    #[arg(long, value_name = "NAME=FILE")]
    previous: Vec<String>,
    #[arg(long,default_value_t=30,value_parser=clap::value_parser!(u32).range(1..=36500))]
    max_age_days: u32,
    #[arg(long, value_enum, default_value = "terminal")]
    format: Format,
}
#[derive(Clone, ValueEnum)]
enum Format {
    Terminal,
    Json,
    Markdown,
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn sources(args: Vec<String>) -> Result<Sources> {
    let mut inputs = Sources::new();
    for arg in args {
        let (name, path) = arg.split_once('=').ok_or("expected NAME=PATH")?;
        if name.is_empty()
            || path.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return Err("invalid repository label or empty path".into());
        }
        if inputs.insert(name.to_owned(), path.into()).is_some() {
            return Err("duplicate repository label".into());
        }
    }
    Ok(inputs)
}
impl Organization {
    pub(super) fn run(self, runner: &Process, config: &Path) -> ExitCode {
        let outcome = self.execute(runner, config);
        if runner.interrupted() {
            return ExitCode::from(130);
        }
        match outcome {
            Ok(code) => code,
            Err(e) => super::simple(Err(format!("organization: {e}"))),
        }
    }
    fn execute(self, runner: &Process, config: &Path) -> Result<ExitCode> {
        let org = organization::aggregate(
            runner,
            config,
            sources(self.inputs)?,
            sources(self.previous)?,
            u64::from(self.max_age_days) * 86400,
        )?;
        self.format.render(&org)?;
        Ok(match org.status {
            Status::Passed => ExitCode::SUCCESS,
            Status::PolicyFailed => ExitCode::from(1),
            Status::Incomplete => ExitCode::from(3),
        })
    }
}
impl Format {
    fn render(self, org: &organization::Organization) -> Result<()> {
        let mut out = io::stdout().lock();
        match self {
            Format::Json => {
                serde_json::to_writer(&mut out, org)?;
                writeln!(out)?;
            }
            format => {
                report::organization::write(org, matches!(format, Format::Markdown), &mut out)?
            }
        }
        out.flush()?;
        Ok(())
    }
}
