use crate::{
    analyzers::{Tools, ast_grep, process::Process},
    config,
    domain::RuleId,
    report,
};
use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

pub(super) fn policy(path: &Path) -> ExitCode {
    let policy = match config::load(path) {
        Ok(policy) => policy,
        Err(e) => return super::simple(Err(e.to_string())),
    };
    let mut out = io::stdout().lock();
    finish(
        serde_json::to_writer_pretty(&mut out, &policy)
            .map_err(io::Error::other)
            .and_then(|_| writeln!(out)),
    )
}

pub(super) fn describe(path: &Path, explicit: bool, id: Option<&str>) -> ExitCode {
    let policy = match config::load(path) {
        Err(config::ConfigError::Io(e)) if !explicit && e.kind() == io::ErrorKind::NotFound => {
            config::parse(config::DEFAULT)
        }
        result => result,
    };
    let policy = match policy {
        Ok(policy) => policy,
        Err(e) => return super::simple(Err(e.to_string())),
    };
    let selected = match id {
        Some(name) => {
            let Ok(rule) = serde_json::from_value::<RuleId>(name.into()) else {
                return super::simple(Err(format!(
                    "unknown rule ID '{}', use sourceguard rules list",
                    name.escape_debug()
                )));
            };
            if !policy.rules.contains_key(&rule) {
                return super::simple(Err("rule outside configured languages".into()));
            }
            Some(rule)
        }
        None => None,
    };
    finish(report::rules::describe(
        &policy,
        selected,
        io::stdout().lock(),
    ))
}

fn finish(result: io::Result<()>) -> ExitCode {
    if let Err(error) = result {
        eprintln!("rule output failed: {error}");
        return ExitCode::from(3);
    }
    ExitCode::SUCCESS
}

pub(super) fn test(runner: &Process, explicit: bool) -> ExitCode {
    if explicit {
        return super::simple(Err(
            "rules test uses bundled fixtures and does not accept --config".into(),
        ));
    }
    let tools = match Tools::discover(runner) {
        Ok(tools) => tools,
        Err(_) if runner.interrupted() => return ExitCode::from(130),
        Err(e) => return super::simple(Err(e.to_string())),
    };
    let suites = match ast_grep::test_rules(runner, &tools) {
        Ok(suites) => suites,
        Err(_) if runner.interrupted() => return ExitCode::from(130),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(3);
        }
    };
    let mut out = io::stdout().lock();
    finish(suites.iter().try_for_each(|id| writeln!(out, "PASS {id}")))
}
