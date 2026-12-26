use crate::{
    analyzers::{
        AnalysisError, Tools,
        ast_grep::{self, Hit},
        complexipy,
        lizard::{self, Function},
        process::Runner,
    },
    baseline,
    domain::Cognitive,
    scope::{ScopeError, Snapshot},
};
use thiserror::Error;

mod cache;
pub(crate) mod history;
pub(crate) mod organization;
mod storage;
pub use crate::domain::Category;
pub(crate) use cache::Cache;
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Observations {
    pub category: Category,
    pub functions: Vec<Function>,
    pub hits: Vec<Hit>,
}
#[derive(Debug, Error)]
pub enum DispatchError {
    #[error(transparent)]
    Scope(#[from] ScopeError),
    #[error("Lizard: {0}")]
    Lizard(AnalysisError),
    #[error("ast-grep: {0}")]
    AstGrep(AnalysisError),
    #[error("Complexipy: {0}")]
    Complexipy(AnalysisError),
}
pub fn dispatch(
    runner: &dyn Runner,
    tools: &Tools,
    snap: &Snapshot,
    category: Category,
) -> Result<Observations, DispatchError> {
    Ok(
        dispatch_detailed(runner, tools, snap, category, &ast_grep::Rules::standard())?
            .observations,
    )
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Detailed {
    observations: Observations,
    signatures: Vec<String>,
    cognitive: Vec<Cognitive>,
}
fn dispatch_detailed(
    runner: &dyn Runner,
    tools: &Tools,
    snap: &Snapshot,
    category: Category,
    rules: &ast_grep::Rules,
) -> Result<Detailed, DispatchError> {
    let mut batch = Detailed {
        observations: Observations {
            category,
            functions: vec![],
            hits: vec![],
        },
        signatures: vec![],
        cognitive: vec![],
    };
    snap.verify()?;
    for names in snap.names().chunks(256) {
        if category != Category::Antipatterns {
            batch.metrics(runner, tools, snap.dir(), names)?;
        }
        if category != Category::Complexity {
            let hits = ast_grep::analyze_with(runner, tools, snap.dir(), names, rules)
                .map_err(DispatchError::AstGrep)?;
            batch.observations.hits.extend(hits);
        }
    }
    snap.verify()?;
    remap(snap, &mut batch)?;
    Ok(batch)
}
impl Detailed {
    fn metrics(
        &mut self,
        runner: &dyn Runner,
        tools: &Tools,
        dir: &Path,
        names: &[&str],
    ) -> Result<(), DispatchError> {
        if tools.versions.complexipy.is_some() {
            self.cognitive.extend(
                complexipy::analyze(runner, tools, dir, names)
                    .map_err(DispatchError::Complexipy)?,
            );
        }
        let functions =
            lizard::detailed(runner, tools, dir, names).map_err(DispatchError::Lizard)?;
        for (row, signature) in functions {
            self.observations.functions.push(row);
            self.signatures.push(signature);
        }
        Ok(())
    }
}
fn remap(snap: &Snapshot, batch: &mut Detailed) -> Result<(), ScopeError> {
    for item in &mut batch.cognitive {
        item.file = snap.original(&item.file)?;
    }
    let result = &mut batch.observations;
    for row in &mut result.functions {
        row.file = snap.original(&row.file)?;
    }
    for row in &mut result.hits {
        row.file = snap.original(&row.file)?;
    }
    Ok(())
}

use crate::{
    analyzers::{ToolError, Versions},
    config::{self, Policy},
    domain::{
        Coverage, Diagnostic, Engine, EngineReport, EngineStatus, ErrorCode, Kind, Language,
        ScanResult, ScopeReport, Severity, Status,
    },
    policy, scope,
};
use std::path::{Path, PathBuf};

pub struct Request<'a> {
    pub root: &'a Path,
    pub config: &'a Path,
    pub paths: &'a [PathBuf],
    pub profile: &'a str,
    pub category: Category,
}

pub fn scan(runner: &dyn Runner, request: &Request<'_>) -> ScanResult {
    scan_scoped(runner, request, None)
}
pub fn scan_scoped(
    runner: &dyn Runner,
    request: &Request<'_>,
    scope: Option<scope::GitScope<'_>>,
) -> ScanResult {
    scan_for_cli(runner, request, scope, None, None)
}
pub(crate) fn prepare_baseline(
    runner: &dyn Runner,
    request: &Request<'_>,
) -> (ScanResult, Option<Vec<u8>>) {
    execute(
        runner,
        request,
        None,
        Intent {
            history: None,
            create: true,
            cache: None,
            ranges: None,
        },
    )
}
use crate::domain::Range;

struct Intent<'a> {
    history: Option<&'a mut Option<history::Evidence>>,
    create: bool,
    cache: Option<&'a mut Cache>,
    ranges: Option<&'a mut Vec<Range>>,
}
pub(crate) fn scan_for_cli(
    runner: &dyn Runner,
    request: &Request<'_>,
    scope: Option<scope::GitScope<'_>>,
    cache: Option<&mut Cache>,
    ranges: Option<&mut Vec<Range>>,
) -> ScanResult {
    execute(
        runner,
        request,
        scope,
        Intent {
            history: None,
            create: false,
            cache,
            ranges,
        },
    )
    .0
}

type Failure = (ErrorCode, String);
type Outcome = (ScanResult, Option<Vec<u8>>);
fn execute(
    runner: &dyn Runner,
    request: &Request<'_>,
    scope: Option<scope::GitScope<'_>>,
    intent: Intent<'_>,
) -> Outcome {
    match run_scan(runner, request, scope, intent) {
        Ok(result) => result,
        Err((code, message)) => (ScanResult::incomplete(code, message), None),
    }
}

fn run_scan(
    runner: &dyn Runner,
    request: &Request<'_>,
    scope: Option<scope::GitScope<'_>>,
    mut intent: Intent<'_>,
) -> Result<Outcome, Failure> {
    let policy =
        config::load(request.config).map_err(|e| (ErrorCode::Configuration, e.to_string()))?;
    let profile = policy
        .profiles
        .get(request.profile)
        .ok_or((ErrorCode::Configuration, "unknown profile".into()))?;
    let scope = effective_scope(request, profile, scope);
    let tools = Tools::discover_for(runner, policy.cognitive()).map_err(tool_failure)?;
    let kind = kind(request, scope);
    let rules = ast_grep::Rules::selected(policy.rules.keys().copied());
    let plan = BaselinePlan::prepare(request, profile, &kind, &intent, (&policy, &tools.versions))?;
    let snap = scope::capture_scoped(runner, request.root, request.paths, &policy, scope)
        .map_err(|e| (ErrorCode::Scope, e.to_string()))?;
    let fresh = || dispatch_detailed(runner, &tools, &snap, request.category, &rules);
    let outcome = if let Some(cache) = intent.cache.take() {
        let key = cache::key(
            &snap,
            request,
            &policy,
            &tools.versions,
            &rules.yaml(),
            cache::SCHEMA,
        );
        cache.run(&snap, key, fresh)
    } else {
        fresh()
    };
    let mut evaluation = Evaluation::new(kind, profile.fail_on);
    let output = plan.evaluate(&mut evaluation, outcome.as_ref(), &snap, &policy)?;
    intent.capture(
        &outcome,
        &snap,
        (&policy, &tools.versions),
        &evaluation.findings,
    )?;
    Ok((
        assemble(request, policy, &tools.versions, snap.coverage, evaluation),
        output,
    ))
}

impl Intent<'_> {
    fn capture(
        self,
        outcome: &Result<Detailed, DispatchError>,
        snap: &Snapshot,
        (policy, versions): (&Policy, &Versions),
        findings: &[crate::domain::Finding],
    ) -> Result<(), Failure> {
        if let (Some(slot), Ok(batch)) = (self.history, outcome) {
            *slot = Some(history::Evidence::capture(
                policy, versions, batch, snap, findings,
            )?);
        }
        if let Some(ranges) = self.ranges {
            *ranges = snap
                .unicode_ranges(findings)
                .map_err(|e| (ErrorCode::Scope, e.to_string()))?;
        }
        Ok(())
    }
}
fn effective_scope<'a>(
    request: &Request<'_>,
    profile: &config::Profile,
    explicit: Option<scope::GitScope<'a>>,
) -> Option<scope::GitScope<'a>> {
    explicit.or(match (&profile.scope, request.paths.is_empty()) {
        (config::Scope::Changed, true) => Some(scope::GitScope::Changed),
        (config::Scope::Staged, true) => Some(scope::GitScope::Staged),
        _ => None,
    })
}

enum BaselinePlan {
    Off,
    Create(baseline::Provenance),
    Enforce {
        previous: Vec<baseline::Entry>,
        full: bool,
    },
}
impl BaselinePlan {
    fn prepare(
        request: &Request<'_>,
        profile: &config::Profile,
        kind: &Kind,
        intent: &Intent<'_>,
        (policy, versions): (&Policy, &Versions),
    ) -> Result<Self, Failure> {
        let full = matches!(kind, Kind::Repository) && request.category == Category::All;
        let approval = profile
            .baseline_file
            .as_ref()
            .map(|name| request.config.with_file_name(name));
        Self::resolve(intent.create, full, approval, policy, versions)
    }

    fn resolve(
        creating: bool,
        full: bool,
        file: Option<PathBuf>,
        policy: &Policy,
        versions: &Versions,
    ) -> Result<Self, Failure> {
        if !creating && file.is_none() {
            return Ok(Self::Off);
        }
        let provenance = baseline::Provenance::new(policy, versions).map_err(baseline_failure)?;
        match (creating, file) {
            (true, None) if full => Ok(Self::Create(provenance)),
            (false, Some(name)) => Ok(Self::Enforce {
                previous: provenance.load(&name).map_err(baseline_failure)?,
                full,
            }),
            _ => Err((
                ErrorCode::Configuration,
                "creation requires a full profile with baseline off".into(),
            )),
        }
    }

    fn evaluate(
        self,
        evaluation: &mut Evaluation,
        outcome: Result<&Detailed, &DispatchError>,
        snap: &Snapshot,
        policy: &Policy,
    ) -> Result<Option<Vec<u8>>, Failure> {
        match outcome {
            Ok(Detailed {
                observations,
                signatures,
                cognitive,
            }) => {
                (evaluation.status, evaluation.findings) = policy::evaluate_with_cognitive(
                    policy,
                    evaluation.fail_on,
                    &observations.functions,
                    &observations.hits,
                    cognitive,
                );
                self.apply(
                    evaluation,
                    snap,
                    (&observations.functions, signatures, cognitive),
                )
                .map_err(baseline_failure)
            }
            Err(error) => {
                evaluation.errors.push(Diagnostic {
                    code: ErrorCode::Analyzer,
                    message: error.to_string(),
                });
                Ok(None)
            }
        }
    }

    fn apply(
        self,
        result: &mut Evaluation,
        snap: &Snapshot,
        (functions, signatures, cognitive): (&[Function], &[String], &[Cognitive]),
    ) -> Result<Option<Vec<u8>>, baseline::Error> {
        let entries = || {
            baseline::entries(
                snap.sources(),
                functions,
                signatures,
                cognitive,
                &result.findings,
            )
        };
        match self {
            Self::Create(provenance) if result.status == Status::Passed => {
                Ok(Some(provenance.encode(entries()?)?))
            }
            Self::Enforce { previous, full } => {
                let current = entries()?;
                let resolved = baseline::compare(&mut result.findings, current, previous);
                if full {
                    result.resolved = resolved;
                }
                result.status = policy::gate(&result.findings, result.fail_on);
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}
fn baseline_failure(error: baseline::Error) -> Failure {
    (ErrorCode::Baseline, error.to_string())
}

fn kind(request: &Request<'_>, scope: Option<scope::GitScope<'_>>) -> Kind {
    match scope {
        Some(scope::GitScope::Changed) => Kind::Changed,
        Some(scope::GitScope::Staged) => Kind::Staged,
        Some(scope::GitScope::Base(_)) => Kind::Base,
        None if request.paths.is_empty() => Kind::Repository,
        None => Kind::Explicit,
    }
}
impl Evaluation {
    fn new(kind: Kind, fail_on: Severity) -> Self {
        Self {
            fail_on,
            kind,
            status: Status::Incomplete,
            findings: vec![],
            errors: vec![],
            resolved: None,
        }
    }
}
struct Evaluation {
    fail_on: Severity,
    resolved: Option<usize>,
    kind: Kind,
    status: Status,
    findings: Vec<crate::domain::Finding>,
    errors: Vec<Diagnostic>,
}
fn assemble(
    request: &Request<'_>,
    policy: Policy,
    versions: &Versions,
    coverage: Coverage,
    evaluation: Evaluation,
) -> ScanResult {
    let Evaluation {
        fail_on,
        resolved,
        kind,
        status,
        findings,
        errors,
    } = evaluation;
    let mut analyzers = engines(&policy, versions, &coverage, request.category);
    if status == Status::Incomplete {
        for engine in &mut analyzers {
            if !matches!(engine.status, EngineStatus::NotSelected) {
                engine.status = EngineStatus::Incomplete;
                engine.submitted = None;
                engine.evidence = "dispatch incomplete".into();
            }
        }
    }
    let disabled = policy
        .rules
        .iter()
        .filter(|(_, r)| r.severity == Severity::Off)
        .map(|(id, _)| *id)
        .collect();
    ScanResult {
        schema_version: 1,
        status,
        scope: Some(ScopeReport {
            kind,
            category: request.category,
            files_selected: coverage.eligible,
            empty: coverage.eligible == 0,
        }),
        profile: Some(request.profile.into()),
        policy_digest: Some(policy.digest),
        fail_on: Some(fail_on),
        rule_packs: policy.rule_packs,
        exclude: policy.exclude,
        disabled,
        analyzers,
        coverage: Some(coverage),
        baseline_resolved: resolved,
        findings,
        errors,
    }
}
fn tool_failure(e: ToolError) -> Failure {
    let code = match e {
        ToolError::Missing(_) | ToolError::Version(_) | ToolError::Manifest => ErrorCode::Toolchain,
        _ => ErrorCode::Analyzer,
    };
    (code, e.to_string())
}
fn applicable(policy: &Policy, c: &Coverage) -> (usize, usize) {
    let mut metrics = 0;
    let mut patterns = 0;
    let mut counted = std::collections::BTreeSet::new();
    for (id, rule) in &policy.rules {
        if rule.severity == Severity::Off || id.engine() == Engine::Complexipy {
            continue;
        }
        if !counted.insert(id.language()) {
            continue;
        }
        match id.language() {
            None => metrics = c.eligible,
            Some(Language::Rust) => patterns += c.rust,
            Some(Language::Python) => patterns += c.python,
            Some(Language::Typescript) => patterns += c.typescript,
        }
    }
    (metrics, patterns)
}
fn engines(
    policy: &Policy,
    versions: &Versions,
    c: &Coverage,
    category: Category,
) -> Vec<EngineReport> {
    let (metrics, patterns) = applicable(policy, c);
    let engine =
        |id, version: String, selected: bool, count, submitted, evidence: &str| EngineReport {
            id,
            version,
            status: if !selected {
                EngineStatus::NotSelected
            } else if count == 0 {
                EngineStatus::NotApplicable
            } else {
                EngineStatus::Complete
            },
            submitted: Some(if selected { submitted } else { 0 }),
            applicable: count,
            evidence: if selected && submitted > 0 {
                evidence.into()
            } else {
                "no files submitted".into()
            },
        };
    let mut reports = vec![
        engine(
            Engine::Lizard,
            versions.lizard.clone(),
            category != Category::Antipatterns,
            metrics,
            c.eligible,
            "CSV cannot confirm files without functions",
        ),
        engine(
            Engine::AstGrep,
            versions.ast_grep.clone(),
            category != Category::Complexity,
            patterns,
            c.eligible,
            "per-file trace verified",
        ),
    ];
    if let Some(version) = &versions.complexipy {
        reports.push(engine(
            Engine::Complexipy,
            version.clone(),
            category != Category::Antipatterns,
            c.python,
            c.python,
            "Python only, per-file responses verified",
        ));
    }
    reports
}
