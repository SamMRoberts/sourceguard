use super::label;
use crate::application::organization::{Organization, Row};
use std::io::{self, Write};

pub(crate) fn write(org: &Organization, markdown: bool, out: &mut impl Write) -> io::Result<()> {
    let heading = if markdown { "# " } else { "" };
    summary(org, heading, out)?;
    for (name, row) in &org.repositories {
        repository(out, name, row, markdown)?;
    }
    Ok(())
}
fn summary(org: &Organization, heading: &str, out: &mut impl Write) -> io::Result<()> {
    let s = &org.summary;
    writeln!(
        out,
        "{heading}Organization quality — {}\n",
        label(&org.status)?
    )?;
    writeln!(out, "Policy {}\n", org.policy_digest)?;
    writeln!(
        out,
        "{} passed, {} failed policy, {} unavailable, {} findings\n",
        s.passed, s.policy_failed, s.unavailable, s.findings
    )?;
    for (id, count) in &org.recurring {
        writeln!(out, "- Recurring {} in {count} repositories", label(id)?)?;
    }
    Ok(())
}
fn repository(out: &mut impl Write, name: &str, row: &Row, markdown: bool) -> io::Result<()> {
    let heading = if markdown { "## " } else { "" };
    writeln!(out, "\n{heading}{name} — {}\n", label(&row.state)?)?;
    if let Some(id) = &row.report_id {
        writeln!(
            out,
            "- Report {id}, {} files, {} findings",
            row.files.unwrap_or_default(),
            row.findings.len()
        )?;
    }
    trend(out, row)?;
    findings(out, row, markdown)?;
    hotspots(out, row, markdown)
}
fn trend(out: &mut impl Write, row: &Row) -> io::Result<()> {
    if let Some(gap) = row.trend_error {
        writeln!(out, "- Trend unavailable ({})", label(&gap)?)?;
    }
    if let Some(t) = &row.trend {
        writeln!(
            out,
            "- Findings {:+} since {} ({})",
            t.finding_delta,
            t.previous_report_id,
            label(&t.previous_status)?
        )?;
    }
    Ok(())
}
fn findings(out: &mut impl Write, row: &Row, markdown: bool) -> io::Result<()> {
    for f in &row.findings {
        writeln!(
            out,
            "- {} {} {}:{} ({})",
            label(&f.rule_id)?,
            label(&f.severity)?,
            escape(&f.path, markdown),
            f.line,
            label(&f.baseline_state)?
        )?;
    }
    Ok(())
}
fn hotspots(out: &mut impl Write, row: &Row, markdown: bool) -> io::Result<()> {
    for h in &row.hotspots {
        writeln!(
            out,
            "- Hotspot {} {} {}:{} measured {} (limit {})",
            label(&h.language)?,
            label(&h.rule_id)?,
            escape(&h.path, markdown),
            h.line,
            h.actual,
            h.maximum
        )?;
    }
    Ok(())
}
fn escape(text: &str, markdown: bool) -> String {
    let safe = text.escape_debug().to_string();
    if !markdown {
        return safe;
    }
    let mut escaped = String::new();
    for c in safe.chars() {
        if c.is_ascii_punctuation() {
            escaped.push('\\')
        }
        escaped.push(c);
    }
    escaped
}
