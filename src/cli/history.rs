use crate::{
    analyzers::process::Process,
    application::{
        Category, Request,
        history::{self, Store},
    },
    scope,
};
use clap::{Args, Subcommand};
use serde_json::json;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Args)]
pub(super) struct History {
    /// Private directory outside the scanned checkout.
    #[arg(long)]
    dir: PathBuf,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Run fresh analysis and save only completed scans.
    Record {
        #[arg(long, default_value = "ci")]
        profile: String,
        #[arg(long)]
        changed: bool,
        #[arg(long,default_value_t=50,value_parser=clap::value_parser!(u32).range(1..=1000))]
        keep: u32,
    },
    List,
    Show {
        id: i64,
    },
    Compare {
        before: i64,
        after: i64,
    },
    /// Delete history for this checkout only.
    Delete {
        #[arg(long, required = true)]
        all: bool,
    },
}

impl History {
    pub(super) fn run(self, runner: &Process, root: &Path, path: &Path) -> ExitCode {
        match self.execute(runner, root, path) {
            Ok(code) => code,
            Err(e) => super::simple(Err(format!("history: {e}"))),
        }
    }
    fn execute(self, runner: &Process, root: &Path, path: &Path) -> Result<ExitCode> {
        let mut store = Store::open(&self.dir, root)?;
        match self.command {
            Action::List => write(&store.list()?, ExitCode::SUCCESS),
            Action::Show { id } => write(&store.get(id)?, ExitCode::SUCCESS),
            Action::Delete { .. } => write(&json!({"deleted":store.delete()?}), ExitCode::SUCCESS),
            Action::Compare { before, after } => compare(&store, before, after),
            Action::Record {
                profile,
                changed,
                keep,
            } => {
                let request = Request {
                    root,
                    config: path,
                    paths: &[],
                    profile: &profile,
                    category: Category::All,
                };
                record(runner, &request, &mut store, changed, keep)
            }
        }
    }
}

fn compare(store: &Store, before: i64, after: i64) -> Result<ExitCode> {
    let (report, compatible) = history::compare(store.get(before)?, store.get(after)?);
    write(
        &report,
        if compatible {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(2)
        },
    )
}

fn record(
    runner: &Process,
    request: &Request<'_>,
    store: &mut Store,
    changed: bool,
    keep: u32,
) -> Result<ExitCode> {
    let commit = scope::head(runner, request.root)?;
    let (report, evidence) = history::scan(runner, request, changed);
    if runner.interrupted() {
        return Ok(ExitCode::from(130));
    }
    let code = super::exit(&report);
    let Some(evidence) = evidence else {
        return write(&report, code);
    };
    if commit != scope::head(runner, request.root)? {
        return Err("HEAD changed during scan".into());
    }
    write(&store.save(report, evidence, commit, keep)?, code)
}
fn write(value: &impl serde::Serialize, code: ExitCode) -> Result<ExitCode> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    out.flush()?;
    Ok(code)
}
