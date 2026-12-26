use crate::{
    config::Policy,
    domain::{BaselineState, Engine, Finding, Function, Hit, Metric, RuleId, Severity, Status},
};

pub fn evaluate(
    policy: &Policy,
    fail_on: Severity,
    functions: &[Function],
    hits: &[Hit],
) -> (Status, Vec<Finding>) {
    evaluate_with_cognitive(policy, fail_on, functions, hits, &[])
}
pub(crate) fn evaluate_with_cognitive(
    policy: &Policy,
    fail_on: Severity,
    functions: &[Function],
    hits: &[Hit],
    scores: &[crate::domain::Cognitive],
) -> (Status, Vec<Finding>) {
    let mut findings = Vec::new();
    for s in scores {
        findings.extend(metric(
            policy,
            (&s.file, &s.symbol, &s.range),
            (RuleId::Cg001, "cognitive_complexity", s.score),
        ));
    }
    for function in functions {
        metrics(policy, function, &mut findings);
    }
    findings.extend(hits.iter().filter_map(|hit| structural(policy, hit)));
    findings.sort();
    (gate(&findings, fail_on), findings)
}

pub(crate) fn gate(findings: &[Finding], fail_on: Severity) -> Status {
    let failed = findings.iter().any(|f| {
        f.severity >= fail_on
            && !matches!(
                f.baseline_state,
                BaselineState::Improved | BaselineState::Unchanged
            )
    });
    if failed {
        Status::PolicyFailed
    } else {
        Status::Passed
    }
}

fn metrics(policy: &Policy, f: &Function, findings: &mut Vec<Finding>) {
    let checks = [
        (RuleId::Cc001, "ccn", f.ccn),
        (RuleId::Fn001, "nloc", f.nloc),
        (RuleId::Pa001, "parameters", f.parameters),
    ];
    for (id, name, actual) in checks {
        findings.extend(metric(
            policy,
            (&f.file, &f.symbol, &f.range),
            (id, name, actual),
        ));
    }
}
fn metric(
    policy: &Policy,
    (path, symbol, range): (&str, &str, &crate::domain::Range),
    (id, name, actual): (RuleId, &str, u32),
) -> Option<Finding> {
    let rule = policy.rules.get(&id)?;
    let maximum = rule.max?;
    if rule.severity == Severity::Off || actual <= maximum {
        return None;
    }
    Some(Finding {
        path: path.to_owned(),
        range: range.clone(),
        rule_id: id,
        symbol: Some(symbol.to_owned()),
        analyzer: id.engine(),
        severity: rule.severity,
        message: format!("{name} {actual} exceeds {maximum}."),
        metric: Some(Metric {
            name: name.into(),
            actual,
            maximum,
        }),
        baseline_state: BaselineState::NotEvaluated,
        guidance: crate::catalog::guidance(id).into(),
        acceptance: format!("{name} <= {maximum} with behavior preserved."),
    })
}

fn structural(policy: &Policy, hit: &Hit) -> Option<Finding> {
    let severity = policy.rules.get(&hit.rule_id)?.severity;
    if severity == Severity::Off {
        return None;
    }
    let message = match hit.rule_id {
        RuleId::RustUnwrap => "Unchecked unwrap expression.",
        RuleId::PytestRaises => "Broad pytest exception assertion.",
        RuleId::PythonPass => "Pass-only exception handler.",
        RuleId::TypescriptCatch => "Empty catch block.",
        _ => return None,
    };
    Some(Finding {
        path: hit.file.clone(),
        range: hit.range.clone(),
        rule_id: hit.rule_id,
        symbol: None,
        analyzer: Engine::AstGrep,
        severity,
        message: message.into(),
        metric: None,
        baseline_state: BaselineState::NotEvaluated,
        guidance: crate::catalog::guidance(hit.rule_id).into(),
        acceptance: if hit.rule_id == RuleId::PytestRaises {
            "Verify the intended exception passes and unrelated exceptions fail.".into()
        } else {
            "Review intent and verify failure behavior with tests.".into()
        },
    })
}
