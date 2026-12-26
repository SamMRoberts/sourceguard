use crate::domain::ScanResult;
use std::io::{self, Write};

pub fn json(report: &ScanResult, mut out: impl Write) -> io::Result<()> {
    serde_json::to_writer(&mut out, report)?;
    writeln!(out)
}

pub fn terminal(report: &ScanResult, mut out: impl Write) -> io::Result<()> {
    header(report, &mut out)?;
    for engine in &report.analyzers {
        engine_line(engine, &mut out)?;
    }
    for item in &report.findings {
        finding_line(item, &mut out)?;
    }
    Ok(())
}
fn header(report: &ScanResult, mut out: impl Write) -> io::Result<()> {
    if let Some(scope) = &report.scope {
        writeln!(
            out,
            "{}  {}  {}  {} files{}",
            label(&report.status)?,
            label(&scope.kind)?,
            label(&scope.category)?,
            scope.files_selected,
            if scope.empty { " (empty)" } else { "" }
        )?;
    } else {
        writeln!(out, "incomplete")?
    }
    Ok(())
}
fn engine_line(engine: &crate::domain::EngineReport, mut out: impl Write) -> io::Result<()> {
    writeln!(
        out,
        "{} {}  {}  {} applicable  {}",
        label(&engine.id)?,
        engine.version,
        label(&engine.status)?,
        engine.applicable,
        engine.evidence
    )
}
fn finding_line(item: &crate::domain::Finding, mut out: impl Write) -> io::Result<()> {
    writeln!(
        out,
        "{}:{}-{}  {} {}  {}",
        item.path.escape_debug(),
        item.range.start_line,
        item.range.end_line,
        label(&item.severity)?,
        label(&item.rule_id)?,
        item.message
    )
}
fn label(value: &impl serde::Serialize) -> io::Result<String> {
    Ok(serde_json::to_string(value)?.trim_matches('"').to_string())
}
