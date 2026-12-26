use crate::{
    analyzers::{
        AnalysisError, Tools,
        ast_grep::{self, Hit},
        lizard::{self, Function},
        process::Runner,
    },
    scope::{ScopeError, Snapshot},
};
use thiserror::Error;

pub use crate::domain::Category;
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
}
pub fn dispatch(
    runner: &dyn Runner,
    tools: &Tools,
    snap: &Snapshot,
    category: Category,
) -> Result<Observations, DispatchError> {
    let mut result = Observations {
        category,
        functions: Vec::new(),
        hits: Vec::new(),
    };
    snap.verify()?;
    for names in snap.names().chunks(256) {
        if category != Category::Antipatterns {
            let functions =
                lizard::analyze(runner, tools, snap.dir(), names).map_err(DispatchError::Lizard)?;
            result.functions.extend(functions);
        }
        if category != Category::Complexity {
            let hits = ast_grep::analyze(runner, tools, snap.dir(), names)
                .map_err(DispatchError::AstGrep)?;
            result.hits.extend(hits);
        }
    }
    snap.verify()?;
    remap(snap, &mut result)?;
    Ok(result)
}
fn remap(snap: &Snapshot, result: &mut Observations) -> Result<(), ScopeError> {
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
    match run_scan(runner, request, scope) {
        Ok(result) => result,
        Err((code, message)) => ScanResult::incomplete(code, message),
    }
}
type Failure = (ErrorCode, String);

fn run_scan(
    runner: &dyn Runner,
    request: &Request<'_>,
    scope: Option<scope::GitScope<'_>>,
) -> Result<ScanResult, Failure> {
    let policy =
        config::load(request.config).map_err(|e| (ErrorCode::Configuration, e.to_string()))?;
    let profile = policy
        .profiles
        .get(request.profile)
        .ok_or((ErrorCode::Configuration, "unknown profile".into()))?;
    let scope = scope.or(match (&profile.scope, request.paths.is_empty()) {
        (config::Scope::Changed, true) => Some(scope::GitScope::Changed),
        (config::Scope::Staged, true) => Some(scope::GitScope::Staged),
        _ => None,
    });
    let tools = Tools::discover(runner).map_err(tool_failure)?;
    let snap = scope::capture_scoped(runner, request.root, request.paths, &policy, scope)
        .map_err(|e| (ErrorCode::Scope, e.to_string()))?;
    let outcome = dispatch(runner, &tools, &snap, request.category);
    let (status, findings, errors) = match outcome {
        Ok(observations) => {
            let (status, findings) = policy::evaluate(
                &policy,
                profile.fail_on,
                &observations.functions,
                &observations.hits,
            );
            (status, findings, vec![])
        }
        Err(error) => (
            Status::Incomplete,
            vec![],
            vec![Diagnostic {
                code: ErrorCode::Analyzer,
                message: error.to_string(),
            }],
        ),
    };
    Ok(assemble(
        request,
        policy,
        &tools.versions,
        snap.coverage,
        Evaluation {
            kind: kind(request, scope),
            status,
            findings,
            errors,
        },
    ))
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
struct Evaluation {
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
        fail_on: policy.profiles.get(request.profile).map(|p| p.fail_on),
        rule_packs: policy.rule_packs,
        exclude: policy.exclude,
        disabled,
        analyzers,
        coverage: Some(coverage),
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
    for (id, rule) in &policy.rules {
        if rule.severity == Severity::Off {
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
    let engine = |id, version: String, selected: bool, count, evidence: &str| EngineReport {
        id,
        version,
        status: if !selected {
            EngineStatus::NotSelected
        } else if count == 0 {
            EngineStatus::NotApplicable
        } else {
            EngineStatus::Complete
        },
        submitted: Some(if selected { c.eligible } else { 0 }),
        applicable: count,
        evidence: if selected && c.eligible > 0 {
            evidence.into()
        } else {
            "no files submitted".into()
        },
    };
    vec![
        engine(
            Engine::Lizard,
            versions.lizard.clone(),
            category != Category::Antipatterns,
            metrics,
            "CSV cannot confirm files without functions",
        ),
        engine(
            Engine::AstGrep,
            versions.ast_grep.clone(),
            category != Category::Complexity,
            patterns,
            "per-file trace verified",
        ),
    ]
}
