use super::{AnalysisError as Error, Runner, Tools, source};
use crate::domain::{Range, RuleId, Severity};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

const RULES: &str = concat!(
    include_str!("../../rules/rust/unwrap.yml"),
    "---\n",
    include_str!("../../rules/python/pass.yml"),
    "---\n",
    include_str!("../../rules/typescript/catch.yml")
);
type Inputs = BTreeMap<String, String>;

#[derive(Debug)]
pub struct Hit {
    pub file: String,
    pub rule_id: RuleId,
    pub range: Range,
    pub message: String,
    pub severity: Severity,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    file: String,
    rule_id: RuleId,
    message: String,
    severity: Severity,
    text: String,
    range: Span,
    language: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Span {
    byte_offset: Offsets,
    start: Position,
    end: Position,
}
#[derive(Deserialize)]
struct Offsets {
    start: usize,
    end: usize,
}
#[derive(Deserialize)]
struct Position {
    line: u32,
    column: usize,
}

fn identity(file: &str) -> Result<(&'static str, RuleId), Error> {
    match file.rsplit('.').next() {
        Some("rs") => Ok(("Rust", RuleId::RustUnwrap)),
        Some("ts") => Ok(("TypeScript", RuleId::TypescriptCatch)),
        Some("py") => Ok(("Python", RuleId::PythonPass)),
        _ => Err(Error::Input),
    }
}
fn inputs(cwd: &Path, names: &[&str]) -> Result<Inputs, Error> {
    let mut inputs = Inputs::new();
    for name in names {
        let text = source(cwd, name)?;
        if text.contains(concat!("ast-grep", "-ignore")) {
            return Err(Error::Suppression);
        }
        inputs.insert((*name).into(), text);
    }
    Ok(inputs)
}
pub fn analyze(
    runner: &dyn Runner,
    tools: &Tools,
    cwd: &Path,
    names: &[&str],
) -> Result<Vec<Hit>, Error> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let inputs = inputs(cwd, names)?;
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("sgconfig.yml");
    std::fs::write(&config, "ruleDirs: []\n")?;
    let mut args = vec![
        "scan",
        "--config",
        config.to_str().ok_or(Error::Input)?,
        "--inline-rules",
        RULES,
        "--inspect",
        "entity",
        "--json=compact",
        "-j",
        "1",
        "--no-ignore",
        "parent",
        "--no-ignore",
        "global",
    ];
    args.extend_from_slice(names);
    let out = runner.run(&tools.ast_grep, &args, cwd)?;
    if !out.status.success() {
        return Err(Error::Failed);
    }
    coverage(&out.stderr, &inputs)?;
    parse(&out.stdout, &inputs)
}

fn coverage(stderr: &[u8], inputs: &Inputs) -> Result<(), Error> {
    let trace = std::str::from_utf8(stderr).map_err(|_| Error::Invalid)?;
    let mut expected = Vec::new();
    for id in ["AP-RUST-001", "AP-PY-001", "AP-TS-001"] {
        expected.push(format!("sg: entity|rule|{id}: finalSeverity=Warning"));
    }
    let mut empty = 0;
    for (file, text) in inputs {
        let detail = if text.is_empty() {
            empty += 1;
            "skipped=emptyFile".into()
        } else {
            format!("language={},appliedRuleCount=1", identity(file)?.0)
        };
        expected.push(format!("sg: entity|file|{file}: {detail}"));
    }
    expected.push(format!(
        "sg: summary|file: scannedFileCount={},skippedFileCount={empty}",
        inputs.len()
    ));
    expected.push("sg: summary|rule: effectiveRuleCount=3,skippedRuleCount=0".into());
    let mut lines = trace.lines();
    if !lines
        .next()
        .is_some_and(|s| s.starts_with("sg: summary|project: isProject=true,projectDir="))
    {
        return Err(Error::Failed);
    }
    let mut actual = lines.collect::<Vec<_>>();
    expected.sort();
    actual.sort();
    if actual != expected {
        return Err(Error::Failed);
    }
    Ok(())
}

pub fn decode(data: &[u8], cwd: &Path, names: &[&str]) -> Result<Vec<Hit>, Error> {
    parse(data, &inputs(cwd, names)?)
}
fn parse(data: &[u8], inputs: &Inputs) -> Result<Vec<Hit>, Error> {
    let rows: Vec<Raw> = serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
    rows.into_iter().map(|raw| normalize(raw, inputs)).collect()
}
fn normalize(raw: Raw, inputs: &Inputs) -> Result<Hit, Error> {
    let text = inputs.get(&raw.file).ok_or(Error::Invalid)?;
    let (lang, id) = identity(&raw.file)?;
    if raw.language != lang || raw.rule_id != id || raw.severity != Severity::Warning {
        return Err(Error::Invalid);
    }
    let Span {
        start,
        end,
        byte_offset: offsets,
    } = raw.range;
    if raw.text.is_empty() || text.get(offsets.start..offsets.end) != Some(raw.text.as_str()) {
        return Err(Error::Invalid);
    }
    let range = Range {
        start_column: Some(column(text, offsets.start, &start)?),
        end_column: Some(column(text, offsets.end, &end)?),
        start_line: start.line + 1,
        end_line: end.line + 1,
    };
    Ok(Hit {
        file: raw.file,
        rule_id: id,
        range,
        message: raw.message,
        severity: raw.severity,
    })
}
fn column(text: &str, offset: usize, pos: &Position) -> Result<u32, Error> {
    let prefix = text.get(..offset).ok_or(Error::Invalid)?;
    let line = prefix.rsplit('\n').next().ok_or(Error::Invalid)?;
    if prefix.bytes().filter(|b| *b == b'\n').count() != pos.line as usize
        || line.chars().count() != pos.column
    {
        return Err(Error::Invalid);
    }
    u32::try_from(line.len() + 1).map_err(|_| Error::Invalid)
}
