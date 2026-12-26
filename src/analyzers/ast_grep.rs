use super::{AnalysisError as Error, Runner, Tools, source};
use crate::domain::{Range, RuleId, Severity};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

use regression::{SUITES, Suite};

pub(crate) struct Rules(Vec<&'static Suite>);
impl Rules {
    pub(crate) fn selected(ids: impl Iterator<Item = RuleId>) -> Self {
        let ids = ids.collect::<std::collections::BTreeSet<_>>();
        Self(SUITES.iter().filter(|s| ids.contains(&s.id)).collect())
    }

    pub(crate) fn standard() -> Self {
        Self(
            SUITES
                .iter()
                .filter(|s| s.id != RuleId::PytestRaises)
                .collect(),
        )
    }

    pub(crate) fn yaml(&self) -> String {
        self.0
            .iter()
            .map(|s| s.yaml)
            .collect::<Vec<_>>()
            .join("---\n")
    }
}
type Inputs = BTreeMap<String, String>;

pub use crate::domain::Hit;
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

fn identity(file: &str) -> Result<(&'static str, crate::domain::Language), Error> {
    use crate::domain::Language;
    match file.rsplit('.').next() {
        Some("rs") => Ok(("Rust", Language::Rust)),
        Some("ts") => Ok(("TypeScript", Language::Typescript)),
        Some("py") => Ok(("Python", Language::Python)),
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
    analyze_with(runner, tools, cwd, names, &Rules::standard())
}
pub(crate) fn analyze_with(
    runner: &dyn Runner,
    tools: &Tools,
    cwd: &Path,
    names: &[&str],
    rules: &Rules,
) -> Result<Vec<Hit>, Error> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let inputs = inputs(cwd, names)?;
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("sgconfig.yml");
    std::fs::write(&config, "ruleDirs: []\n")?;
    let yaml = rules.yaml();
    let mut args = vec![
        "scan",
        "--config",
        config.to_str().ok_or(Error::Input)?,
        "--inline-rules",
        &yaml,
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
    coverage(&out.stderr, &inputs, rules)?;
    parse(&out.stdout, &inputs, rules)
}

fn coverage(stderr: &[u8], inputs: &Inputs, rules: &Rules) -> Result<(), Error> {
    let trace = std::str::from_utf8(stderr).map_err(|_| Error::Invalid)?;
    let mut expected = Vec::new();
    for suite in &rules.0 {
        let id = suite.label;
        expected.push(format!("sg: entity|rule|{id}: finalSeverity=Warning"));
    }
    let mut empty = 0;
    for (file, text) in inputs {
        let detail = if text.is_empty() {
            empty += 1;
            "skipped=emptyFile".into()
        } else {
            let (name, lang) = identity(file)?;
            let count = rules
                .0
                .iter()
                .filter(|s| s.id.language() == Some(lang))
                .count();
            format!("language={name},appliedRuleCount={count}")
        };
        expected.push(format!("sg: entity|file|{file}: {detail}"));
    }
    expected.push(format!(
        "sg: summary|file: scannedFileCount={},skippedFileCount={empty}",
        inputs.len()
    ));
    expected.push(format!(
        "sg: summary|rule: effectiveRuleCount={},skippedRuleCount=0",
        rules.0.len()
    ));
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
    parse(data, &inputs(cwd, names)?, &Rules::standard())
}
fn parse(data: &[u8], inputs: &Inputs, rules: &Rules) -> Result<Vec<Hit>, Error> {
    let rows: Vec<Raw> = serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
    rows.into_iter()
        .map(|raw| normalize(raw, inputs, rules))
        .collect()
}
fn validate_identity(raw: &Raw, rules: &Rules) -> Result<RuleId, Error> {
    let (name, lang) = identity(&raw.file)?;
    let id = raw.rule_id;
    if raw.language != name
        || id.language() != Some(lang)
        || raw.severity != Severity::Warning
        || !rules.0.iter().any(|s| s.id == id)
    {
        return Err(Error::Invalid);
    }
    Ok(id)
}
fn normalize(raw: Raw, inputs: &Inputs, rules: &Rules) -> Result<Hit, Error> {
    let text = inputs.get(&raw.file).ok_or(Error::Invalid)?;
    let id = validate_identity(&raw, rules)?;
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

mod regression;
pub use regression::{RegressionError, test_rules};
