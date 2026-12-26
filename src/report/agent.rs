use crate::domain::{
    BaselineState, EngineReport, ErrorCode, Finding, Metric, Range, RuleId, ScanResult,
    ScopeReport, Severity, Status,
};
use serde::Serialize;
use serde_json::{Serializer, ser::Formatter};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

#[derive(Serialize)]
struct Action<'a> {
    intent: &'static str,
    guidance: &'a str,
    acceptance: &'a str,
}

#[derive(Serialize)]
struct Occurrence<'a> {
    rule_id: RuleId,
    severity: Severity,
    path: &'a str,
    range: &'a Range,
    #[serde(skip_serializing_if = "Option::is_none")]
    symbol: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metric: Option<&'a Metric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline_state: Option<BaselineState>,
}

impl<'a> From<&'a Finding> for Occurrence<'a> {
    fn from(f: &'a Finding) -> Self {
        Self {
            rule_id: f.rule_id,
            severity: f.severity,
            path: &f.path,
            range: &f.range,
            symbol: f.symbol.as_deref(),
            metric: f.metric.as_ref(),
            baseline_state: (f.baseline_state != BaselineState::NotEvaluated)
                .then_some(f.baseline_state),
        }
    }
}

fn intent(id: RuleId) -> &'static str {
    match id {
        RuleId::Cc001 => "Keep decision paths easy to test.",
        RuleId::Fn001 => "Keep functions short enough to review.",
        RuleId::Pa001 => "Keep function inputs easy to distinguish.",
        RuleId::RustUnwrap => "Avoid unexpected panics from unchecked unwrap calls.",
        RuleId::PythonPass => "Avoid losing failures in pass-only exception handlers.",
        RuleId::TypescriptCatch => "Avoid silently discarding errors in empty catch blocks.",
    }
}

#[derive(Serialize)]
struct AgentReport<'a> {
    status: Status,
    scope: Option<&'a ScopeReport>,
    profile: Option<&'a str>,
    fail_on: Option<Severity>,
    policy_digest: Option<&'a str>,
    analyzers: &'a [EngineReport],
    errors: Vec<ErrorCode>,
    rules: BTreeMap<RuleId, Action<'a>>,
    untrusted_fields: [&'static str; 2],
    findings: Vec<Occurrence<'a>>,
}

pub fn agent(report: &ScanResult, mut out: impl Write) -> io::Result<()> {
    let mut rules = BTreeMap::new();
    for f in &report.findings {
        rules.entry(f.rule_id).or_insert_with(|| Action {
            intent: intent(f.rule_id),
            guidance: &f.guidance,
            acceptance: &f.acceptance,
        });
    }
    let doc = AgentReport {
        status: report.status,
        scope: report.scope.as_ref(),
        profile: report.profile.as_deref(),
        fail_on: report.fail_on,
        policy_digest: report.policy_digest.as_deref(),
        analyzers: &report.analyzers,
        errors: report.errors.iter().map(|e| e.code).collect(),
        rules,
        untrusted_fields: ["path", "symbol"],
        findings: report.findings.iter().map(Occurrence::from).collect(),
    };
    doc.serialize(&mut Serializer::with_formatter(&mut out, SafeStrings))?;
    writeln!(out)
}

// JSON already escapes ASCII controls. Preserve other control, line and
// directional characters as data without letting them change the display.
struct SafeStrings;
impl Formatter for SafeStrings {
    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        out: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        if fragment.is_ascii() && !fragment.contains('\u{7f}') {
            return out.write_all(fragment.as_bytes());
        }
        for c in fragment.chars() {
            match c as u32 {
                0x7f..=0x9f | 0x61c | 0x200e..=0x200f | 0x2028..=0x202e | 0x2066..=0x2069 => {
                    write!(out, "\\u{:04x}", c as u32)?
                }
                _ => out.write_all(c.encode_utf8(&mut [0; 4]).as_bytes())?,
            }
        }
        Ok(())
    }
}
