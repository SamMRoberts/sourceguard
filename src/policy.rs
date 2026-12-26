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
    let mut findings = Vec::new();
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
        (
            RuleId::Cc001,
            "ccn",
            f.ccn,
            "Simplify branching or split independent responsibilities.",
        ),
        (
            RuleId::Fn001,
            "nloc",
            f.nloc,
            "Extract cohesive operations into named functions.",
        ),
        (
            RuleId::Pa001,
            "parameters",
            f.parameters,
            "Group related inputs where they form a coherent value.",
        ),
    ];
    for (id, name, actual, guidance) in checks {
        let Some(rule) = policy.rules.get(&id) else {
            continue;
        };
        let Some(maximum) = rule.max else { continue };
        if rule.severity == Severity::Off || actual <= maximum {
            continue;
        }
        findings.push(Finding {
            path: f.file.clone(),
            range: f.range.clone(),
            rule_id: id,
            symbol: Some(f.symbol.clone()),
            analyzer: Engine::Lizard,
            severity: rule.severity,
            message: format!("{name} {actual} exceeds {maximum}."),
            metric: Some(Metric {
                name: name.into(),
                actual,
                maximum,
            }),
            baseline_state: BaselineState::NotEvaluated,
            guidance: guidance.into(),
            acceptance: format!("{name} <= {maximum} with behavior preserved."),
        });
    }
}

fn structural(policy: &Policy, hit: &Hit) -> Option<Finding> {
    let severity = policy.rules.get(&hit.rule_id)?.severity;
    if severity == Severity::Off {
        return None;
    }
    let (message, guidance) = match hit.rule_id {
        RuleId::RustUnwrap => (
            "Unchecked unwrap expression.",
            "Review failure assumptions and handle missing values where appropriate.",
        ),
        RuleId::PythonPass => (
            "Pass-only exception handler.",
            "Check the intended exception types and handle or propagate failures.",
        ),
        RuleId::TypescriptCatch => (
            "Empty catch block.",
            "Review the recovery path or propagate the error.",
        ),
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
        guidance: guidance.into(),
        acceptance: "Review intent and verify failure behavior with tests.".into(),
    })
}
