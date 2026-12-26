//! Compare only complete, current observations under one central CI policy.
mod input;
use super::history;
use crate::{
    analyzers::{Versions, process::Process},
    config,
    domain::{BaselineState, Engine, Language, RuleId, Severity, Status},
};
use input::{Context, Input};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub(crate) type Sources = BTreeMap<String, PathBuf>;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_FINDINGS: usize = 50_000;

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Passed,
    PolicyFailed,
    Missing,
    Stale,
    Incomplete,
    Incompatible,
}
#[derive(Serialize)]
pub(crate) struct Organization {
    pub status: Status,
    pub policy_digest: String,
    pub repositories: BTreeMap<String, Row>,
    pub summary: Summary,
    pub recurring: BTreeMap<RuleId, usize>,
}
#[derive(Default, Serialize)]
pub(crate) struct Summary {
    pub passed: usize,
    pub policy_failed: usize,
    pub unavailable: usize,
    pub unavailable_trends: usize,
    pub findings: usize,
}
#[derive(Serialize)]
pub(crate) struct Row {
    pub state: State,
    pub report_id: Option<String>,
    pub files: Option<usize>,
    pub findings: Vec<Location>,
    pub hotspots: Vec<Hotspot>,
    pub trend: Option<Trend>,
    pub trend_error: Option<State>,
}
#[derive(Serialize)]
pub(crate) struct Location {
    pub path: String,
    pub line: u32,
    pub rule_id: RuleId,
    pub severity: Severity,
    pub baseline_state: BaselineState,
}
#[derive(Serialize)]
pub(crate) struct Hotspot {
    pub language: Language,
    pub path: String,
    pub line: u32,
    pub rule_id: RuleId,
    pub actual: u32,
    pub maximum: u32,
}
#[derive(Serialize)]
pub(crate) struct Trend {
    pub previous_report_id: String,
    pub previous_status: Status,
    pub finding_delta: i64,
}

fn history_id(path: &Path) -> std::result::Result<String, State> {
    let root = path.canonicalize().map_err(|_| State::Incomplete)?;
    Ok(history::digest(root.as_os_str().as_encoded_bytes()))
}
fn language(path: &str) -> Option<Language> {
    match path.rsplit_once('.')?.1 {
        "py" => Some(Language::Python),
        "rs" => Some(Language::Rust),
        "ts" => Some(Language::Typescript),
        _ => None,
    }
}
impl Input {
    fn id(&self) -> std::result::Result<String, State> {
        serde_json::to_vec(&self.report)
            .map(history::digest)
            .map_err(|_| State::Incomplete)
    }
    fn languages(&self) -> Option<[bool; 3]> {
        self.report
            .coverage
            .as_ref()
            .map(|c| [c.rust > 0, c.python > 0, c.typescript > 0])
    }
    fn trend(&self, previous: Self) -> std::result::Result<Trend, State> {
        if self.languages() != previous.languages() {
            return Err(State::Incompatible);
        }
        if let (Some(a), Some(b)) = (&self.repository, &previous.repository)
            && a != b
        {
            return Err(State::Incompatible);
        }
        if let (Some(now), Some(old)) = (self.timestamp, previous.timestamp)
            && old > now
        {
            return Err(State::Incompatible);
        }
        Ok(Trend {
            previous_report_id: previous.id()?,
            previous_status: previous.report.status,
            finding_delta: self.report.findings.len() as i64
                - previous.report.findings.len() as i64,
        })
    }
}
impl Row {
    fn unavailable(state: State) -> Self {
        Self {
            state,
            report_id: None,
            files: None,
            findings: vec![],
            hotspots: vec![],
            trend: None,
            trend_error: None,
        }
    }
    fn collect(
        ctx: &Context<'_>,
        path: &Path,
        prior: Option<&PathBuf>,
        remaining: usize,
    ) -> std::result::Result<Self, State> {
        let current = ctx.load(path, false)?;
        if current.report.findings.len() > remaining {
            return Err(State::Incomplete);
        }
        let (trend, trend_error) =
            match prior.map(|p| current.trend(ctx.load(p, true)?)).transpose() {
                Ok(trend) => (trend, None),
                Err(gap) => (None, Some(gap)),
            };
        let state = match current.report.status {
            Status::Passed => State::Passed,
            Status::PolicyFailed => State::PolicyFailed,
            Status::Incomplete => return Err(State::Incomplete),
        };
        let mut row = Self {
            state,
            report_id: Some(current.id()?),
            files: current.report.coverage.map(|c| c.eligible),
            findings: vec![],
            hotspots: vec![],
            trend,
            trend_error,
        };
        row.locations(current.report.findings)?;
        Ok(row)
    }
    fn locations(
        &mut self,
        findings: Vec<crate::domain::Finding>,
    ) -> std::result::Result<(), State> {
        for f in findings {
            if let Some(metric) = f.metric {
                self.hotspots.push(Hotspot {
                    language: language(&f.path).ok_or(State::Incomplete)?,
                    path: f.path.clone(),
                    line: f.range.start_line,
                    rule_id: f.rule_id,
                    actual: metric.actual,
                    maximum: metric.maximum,
                });
            }
            self.findings.push(Location {
                path: f.path,
                line: f.range.start_line,
                rule_id: f.rule_id,
                severity: f.severity,
                baseline_state: f.baseline_state,
            });
        }
        Ok(())
    }
}
impl Organization {
    fn add(&mut self, name: String, row: Row) {
        match row.state {
            State::Passed => self.summary.passed += 1,
            State::PolicyFailed => self.summary.policy_failed += 1,
            _ => self.summary.unavailable += 1,
        }
        self.summary.unavailable_trends += usize::from(row.trend_error.is_some());
        self.summary.findings += row.findings.len();
        let mut seen = BTreeSet::new();
        for f in &row.findings {
            if f.rule_id.engine() == Engine::AstGrep && seen.insert(f.rule_id) {
                *self.recurring.entry(f.rule_id).or_default() += 1;
            }
        }
        self.repositories.insert(name, row);
    }
    fn finish(mut self) -> Self {
        self.recurring.retain(|_, repositories| *repositories >= 2);
        self.status = if self.summary.unavailable > 0 || self.summary.unavailable_trends > 0 {
            Status::Incomplete
        } else if self.summary.policy_failed > 0 {
            Status::PolicyFailed
        } else {
            Status::Passed
        };
        self
    }
}
pub(crate) fn aggregate(
    runner: &Process,
    config: &Path,
    sources: Sources,
    previous: Sources,
    max_age: u64,
) -> Result<Organization> {
    if sources.is_empty()
        || sources.len() > 100
        || previous.keys().any(|k| !sources.contains_key(k))
    {
        return Err("provide 1 to 100 named inputs and matching previous labels".into());
    }
    reject_aliases(&sources)?;
    let policy = config::load(config)?;
    let mut pins: Versions = serde_json::from_str(include_str!("../../../tools/versions.json"))?;
    if !policy.cognitive() {
        pins.complexipy = None;
    }
    let ctx = Context {
        policy: &policy,
        config,
        pins,
        runner,
        max_age,
    };
    let mut report = Organization {
        policy_digest: policy.digest.clone(),
        status: Status::Incomplete,
        repositories: BTreeMap::new(),
        summary: Summary::default(),
        recurring: BTreeMap::new(),
    };
    for (name, path) in sources {
        if runner.interrupted() {
            return Err("interrupted".into());
        }
        let remaining = MAX_FINDINGS - report.summary.findings;
        let row = Row::collect(&ctx, &path, previous.get(&name), remaining)
            .unwrap_or_else(Row::unavailable);
        report.add(name, row);
    }
    Ok(report.finish())
}

fn reject_aliases(sources: &Sources) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let mut seen = BTreeSet::new();
    for path in sources.values() {
        // Missing and unreadable inputs get explicit rows during collection.
        if let Ok(meta) = path.symlink_metadata()
            && !seen.insert((meta.dev(), meta.ino()))
        {
            return Err("duplicate repository or report path".into());
        }
    }
    Ok(())
}
