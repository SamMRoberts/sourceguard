use super::State;
use crate::{
    analyzers::{Versions, process::Process},
    application::{self, Category, Request, history::Record},
    config::{Baseline, Policy},
    domain::{
        BaselineState, Engine, EngineStatus, Finding, Kind, RuleId, ScanResult, Severity, Status,
    },
    policy,
};
use rustix::fs::OFlags;
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, State>;
const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub(super) struct Input {
    pub report: ScanResult,
    pub timestamp: Option<u64>,
    pub repository: Option<String>,
}
pub(super) struct Context<'a> {
    pub policy: &'a Policy,
    pub config: &'a Path,
    pub pins: Versions,
    pub runner: &'a Process,
    pub max_age: u64,
}
impl Context<'_> {
    pub fn load(&self, path: &Path, previous: bool) -> Result<Input> {
        let meta = path.symlink_metadata().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => State::Missing,
            _ => State::Incomplete,
        })?;
        let input = if meta.is_dir() && !previous {
            let request = Request {
                root: path,
                config: self.config,
                profile: "ci",
                paths: &[],
                category: Category::All,
            };
            Input {
                report: application::scan(self.runner, &request),
                timestamp: None,
                repository: Some(super::history_id(path)?),
            }
        } else if meta.is_file() {
            self.saved(path, previous)?
        } else {
            return Err(State::Incomplete);
        };
        self.validate(&input.report)?;
        Ok(input)
    }
    fn saved(&self, path: &Path, previous: bool) -> Result<Input> {
        let (bytes, modified) = read(path).map_err(|_| State::Incomplete)?;
        let (report, time, repository) = match serde_json::from_slice::<ScanResult>(&bytes) {
            Ok(v) => (v, modified, None),
            Err(_) => {
                let record: Record =
                    serde_json::from_slice(&bytes).map_err(|_| State::Incomplete)?;
                if !record.matches(self.policy, &self.pins) {
                    return Err(State::Incompatible);
                }
                (record.report, record.recorded_at, Some(record.repository))
            }
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| State::Incomplete)?
            .as_secs();
        let age = now.checked_sub(time).ok_or(State::Incomplete)?;
        if !previous && age > self.max_age {
            return Err(State::Stale);
        }
        Ok(Input {
            report,
            timestamp: Some(time),
            repository,
        })
    }
    fn validate(&self, r: &ScanResult) -> Result<()> {
        let profile = self.policy.profiles.get("ci").ok_or(State::Incompatible)?;
        if r.status == Status::Incomplete || !r.errors.is_empty() {
            return Err(State::Incomplete);
        }
        self.coverage(r)?;
        self.check_policy(r, profile)?;
        let enforce = profile.baseline == Baseline::Enforce;
        if policy::gate(&r.findings, profile.fail_on) != r.status
            || !r.findings.iter().all(|f| self.valid_finding(f, enforce))
        {
            return Err(State::Incomplete);
        }
        Ok(())
    }
    fn check_policy(&self, r: &ScanResult, profile: &crate::config::Profile) -> Result<()> {
        if r.policy_digest.as_ref() != Some(&self.policy.digest)
            || r.rule_packs != self.policy.rule_packs
            || r.exclude != self.policy.exclude
        {
            return Err(State::Incompatible);
        }
        if r.profile.as_deref() != Some("ci") || r.fail_on != Some(profile.fail_on) {
            return Err(State::Incompatible);
        }
        let disabled = self
            .policy
            .rules
            .iter()
            .filter(|(_, r)| r.severity == Severity::Off)
            .map(|(id, _)| id);
        if !disabled.eq(r.disabled.iter()) {
            return Err(State::Incompatible);
        }
        Ok(())
    }
    fn coverage(&self, r: &ScanResult) -> Result<()> {
        let c = r.coverage.as_ref().ok_or(State::Incomplete)?;
        let scope = r.scope.as_ref().ok_or(State::Incomplete)?;
        if !matches!(scope.kind, Kind::Repository) || scope.empty || scope.category != Category::All
        {
            return Err(State::Incomplete);
        }
        if c.eligible == 0 || c.eligible != scope.files_selected || c.eligible > 10_000 {
            return Err(State::Incomplete);
        }
        if c.rust
            .checked_add(c.python)
            .and_then(|n| n.checked_add(c.typescript))
            != Some(c.eligible)
        {
            return Err(State::Incomplete);
        }
        self.engines(r, c)
    }
    fn engines(&self, r: &ScanResult, c: &crate::domain::Coverage) -> Result<()> {
        let expected = application::engines(self.policy, &self.pins, c, Category::All);
        if r.analyzers.len() != expected.len() {
            return Err(State::Incomplete);
        }
        for (got, want) in r.analyzers.iter().zip(expected) {
            if got.id != want.id || got.version != want.version {
                return Err(State::Incompatible);
            }
            let valid = matches!(
                (&got.status, want.status),
                (EngineStatus::Complete, EngineStatus::Complete)
                    | (EngineStatus::NotApplicable, EngineStatus::NotApplicable)
            );
            if !valid || got.submitted != want.submitted || got.applicable != want.applicable {
                return Err(State::Incomplete);
            }
        }
        Ok(())
    }
    fn valid_finding(&self, f: &Finding, enforce: bool) -> bool {
        let Some(rule) = self.policy.rules.get(&f.rule_id) else {
            return false;
        };
        if f.severity == Severity::Off
            || f.severity != rule.severity
            || f.analyzer != f.rule_id.engine()
        {
            return false;
        }
        if enforce == (f.baseline_state == BaselineState::NotEvaluated)
            || f.range.start_line == 0
            || f.range.end_line < f.range.start_line
        {
            return false;
        }
        valid_location(f, self.policy) && valid_metric(f, rule.max)
    }
}
fn valid_location(f: &Finding, policy: &Policy) -> bool {
    let Some(language) = super::language(&f.path) else {
        return false;
    };
    f.path.len() <= 4096
        && !policy.exclusions.is_match(&f.path)
        && policy.languages.contains(&language)
        && f.rule_id.language().is_none_or(|l| l == language)
        && Path::new(&f.path)
            .components()
            .all(|p| matches!(p, std::path::Component::Normal(_)))
}
fn valid_metric(f: &Finding, max: Option<u32>) -> bool {
    let Some(metric) = &f.metric else {
        return f.analyzer == Engine::AstGrep;
    };
    let name = match f.rule_id {
        RuleId::Cc001 => "ccn",
        RuleId::Cg001 => "cognitive_complexity",
        RuleId::Fn001 => "nloc",
        RuleId::Pa001 => "parameters",
        _ => return false,
    };
    metric.name == name && Some(metric.maximum) == max && metric.actual > metric.maximum
}
fn read(path: &Path) -> io::Result<(Vec<u8>, u64)> {
    let file = File::options()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(io::Error::other("invalid report file"));
    }
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 != meta.len() {
        return Err(io::Error::other("report changed"));
    }
    let modified = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    Ok((data, modified))
}
