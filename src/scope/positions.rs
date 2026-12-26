use super::{ScopeError, Snapshot};
use crate::domain::{Finding, Range};
use std::collections::BTreeMap;

impl Snapshot {
    pub(crate) fn unicode_ranges(&self, findings: &[Finding]) -> Result<Vec<Range>, ScopeError> {
        let sources: BTreeMap<_, _> = self.sources().collect();
        let mut locations = Vec::with_capacity(findings.len());
        // Findings are sorted by path. Keep at most one file's line index.
        for group in findings.chunk_by(|a, b| a.path == b.path) {
            let Some(first) = group.first() else { continue };
            let text = sources.get(first.path.as_str()).ok_or(ScopeError::Path)?;
            let lines: Vec<_> = text.split('\n').collect();
            for item in group {
                let mut r = item.range.clone();
                r.start_column = column(&lines, r.start_line, r.start_column)?;
                r.end_column = column(&lines, r.end_line, r.end_column)?;
                locations.push(r);
            }
        }
        Ok(locations)
    }
}

fn column(lines: &[&str], line: u32, bytes: Option<u32>) -> Result<Option<u32>, ScopeError> {
    let Some(bytes) = bytes else { return Ok(None) };
    let index = line.checked_sub(1).ok_or(ScopeError::Encoding)?;
    let offset = bytes.checked_sub(1).ok_or(ScopeError::Encoding)?;
    let prefix = lines
        .get(index as usize)
        .and_then(|s| s.get(..offset as usize))
        .ok_or(ScopeError::Encoding)?;
    Ok(Some(prefix.chars().count() as u32 + 1))
}
