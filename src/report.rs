mod agent;
pub(crate) mod organization;
pub use agent::agent;
pub(crate) mod rules;
pub mod sarif;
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
        message(item)?
    )
}
fn message(item: &crate::domain::Finding) -> io::Result<String> {
    if item.baseline_state == crate::domain::BaselineState::NotEvaluated {
        return Ok(item.message.clone());
    }
    Ok(format!(
        "[{}] {}",
        label(&item.baseline_state)?,
        item.message
    ))
}
fn label(value: &impl serde::Serialize) -> io::Result<String> {
    Ok(serde_json::to_string(value)?.trim_matches('"').to_string())
}

pub fn github(report: &ScanResult, mut out: impl Write) -> io::Result<()> {
    header(report, &mut out)?;
    for item in &report.findings {
        annotation(item, &mut out)?;
    }
    for error in &report.errors {
        writeln!(
            out,
            "::error title={}::{}",
            label(&error.code)?,
            escape(&error.message, false)
        )?;
    }
    Ok(())
}

fn annotation(item: &crate::domain::Finding, mut out: impl Write) -> io::Result<()> {
    use crate::domain::Severity;
    let level = match item.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info | Severity::Off => "notice",
    };
    writeln!(
        out,
        "::{level} file={},line={},endLine={},title={}::{}",
        escape(&item.path, true),
        item.range.start_line,
        item.range.end_line,
        label(&item.rule_id)?,
        escape(&message(item)?, false)
    )
}

fn escape(text: &str, property: bool) -> String {
    let mut encoded = String::new();
    for c in text.chars() {
        if c.is_control() || c == '%' || (property && matches!(c, ',' | ':')) {
            encoded.push_str(&format!("%{:02X}", c as u32));
        } else {
            encoded.push(c);
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    #[test]
    fn command_data_cannot_start_a_second_annotation() {
        assert_eq!(
            super::escape("x%0A\r\n::warning::\u{1b}", false),
            "x%250A%0D%0A::warning::%1B"
        );
    }
}
