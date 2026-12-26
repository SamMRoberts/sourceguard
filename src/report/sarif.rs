use crate::domain::{BaselineState, Finding, Range, ScanResult, Severity, Status};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

const SCHEMA: &str =
    "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json";

pub fn write(report: &ScanResult, ranges: &[Range], mut out: impl Write) -> io::Result<()> {
    if ranges.len() != report.findings.len() {
        return Err(io::Error::other("missing SARIF locations"));
    }
    let mut rules = BTreeMap::new();
    let mut results = Vec::new();
    for (f, r) in report.findings.iter().zip(ranges) {
        rules.entry(f.rule_id).or_insert_with(|| {
            json!({
                "id":f.rule_id,"help":{"text":f.guidance}
            })
        });
        results.push(result(f, r));
    }
    let document = json!({
        "$schema":SCHEMA,"version":"2.1.0",
        "runs":[{
            "tool":{"driver":{"name":"SourceGuard","version":env!("CARGO_PKG_VERSION"),
                "rules":rules.into_values().collect::<Vec<_>>()}},
            "columnKind":"unicodeCodePoints",
            "invocations":[invocation(report)],
            "properties":{"status":report.status,"profile":report.profile,"scope":report.scope,
                "policyDigest":report.policy_digest,"analyzers":report.analyzers},
            "results":results
        }]
    });
    serde_json::to_writer(&mut out, &document)?;
    writeln!(out)
}

fn invocation(report: &ScanResult) -> Value {
    let errors: Vec<_> = report
        .errors
        .iter()
        .map(|e| {
            json!({
                "level":"error","message":{"text":e.message},"descriptor":{"id":e.code}
            })
        })
        .collect();
    json!({"executionSuccessful": report.status!=Status::Incomplete,
        "toolExecutionNotifications":errors})
}

fn result(f: &Finding, r: &Range) -> Value {
    let level = match f.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "note",
        Severity::Off => "none",
    };
    let mut region = json!({"startLine":r.start_line,"endLine":r.end_line});
    if let (Some(start), Some(end)) = (r.start_column, r.end_column) {
        region["startColumn"] = start.into();
        region["endColumn"] = end.into();
    }
    let mut row = json!({
        "ruleId":f.rule_id,"level":level,"message":{"text":f.message},
        "locations":[{"physicalLocation":{"artifactLocation":{"uri":uri(&f.path)},"region":region}}],
        "properties":{"baselineState":f.baseline_state,"metric":f.metric}
    });
    match f.baseline_state {
        BaselineState::NotEvaluated => (),
        BaselineState::New => row["baselineState"] = "new".into(),
        BaselineState::Unchanged => row["baselineState"] = "unchanged".into(),
        BaselineState::Worsened | BaselineState::Improved => {
            row["baselineState"] = "updated".into()
        }
    }
    row
}

fn uri(path: &str) -> String {
    let mut result = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            result.push(b as char);
        } else {
            result.push_str(&format!("%{b:02X}"));
        }
    }
    result
}

pub(crate) fn companion(
    path: &std::path::Path,
    result: &ScanResult,
    ranges: &[Range],
) -> io::Result<()> {
    let mut side = io::BufWriter::new(std::fs::File::create_new(path)?);
    write(result, ranges, &mut side)?;
    side.flush()
}
