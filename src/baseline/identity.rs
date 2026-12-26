use super::{Entry, Error, digest};
use crate::domain::{Finding, Function, Range};
use std::collections::BTreeMap;

struct FileContext<'a> {
    text: &'a str,
    offsets: Vec<usize>,
    functions: Vec<(&'a Function, &'a str)>,
    signatures: BTreeMap<(&'a str, &'a str), usize>,
}
impl<'a> FileContext<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            offsets: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
            functions: vec![],
            signatures: BTreeMap::new(),
        }
    }
    fn offset(&self, line: u32, column: Option<u32>) -> Option<usize> {
        let start = self.offsets.get(line.checked_sub(1)? as usize)?;
        start.checked_add(column?.checked_sub(1)? as usize)
    }
    fn matched(&self, r: &Range) -> Option<String> {
        let start = self.offset(r.start_line, r.start_column)?;
        let end = self.offset(r.end_line, r.end_column)?;
        Some(self.text.get(start..end)?.replace("\r\n", "\n"))
    }
    fn entry(&self, item: &Finding) -> Result<Entry, Error> {
        let mut owners = self.functions.iter().filter(|(f, _)| covers(f, item));
        let owner = owners.next().map(|(f, s)| (f.symbol.as_str(), *s));
        let ambiguous = owners.next().is_some()
            || owner.is_some_and(|key| self.signatures.get(&key) != Some(&1) || key.1.is_empty());
        let context = match item.metric {
            Some(_) if owner.is_none() => return Err(Error::Identity),
            Some(_) => None,
            None => Some(self.matched(&item.range).ok_or(Error::Identity)?),
        };
        Ok(Entry {
            path: item.path.clone(),
            rule_id: item.rule_id,
            fingerprint: digest(&(&item.path, item.rule_id, owner, context))?,
            actual: item.metric.as_ref().map(|m| m.actual),
            severity: item.severity,
            ambiguous,
        })
    }
}

fn covers(f: &Function, item: &Finding) -> bool {
    if let Some(symbol) = &item.symbol {
        return *symbol == f.symbol && item.range == f.range;
    }
    f.range.start_line <= item.range.start_line && item.range.end_line <= f.range.end_line
}

pub fn entries<'a>(
    sources: impl Iterator<Item = (&'a str, &'a str)>,
    functions: &'a [Function],
    signatures: &'a [String],
    findings: &[Finding],
) -> Result<Vec<Entry>, Error> {
    let mut files: BTreeMap<_, _> = sources
        .map(|(path, text)| (path, FileContext::new(text)))
        .collect();
    for (f, s) in functions.iter().zip(signatures) {
        let file = files.get_mut(f.file.as_str()).ok_or(Error::Identity)?;
        file.functions.push((f, s));
        *file.signatures.entry((&f.symbol, s)).or_default() += 1;
    }
    findings
        .iter()
        .map(|item| {
            files
                .get(item.path.as_str())
                .ok_or(Error::Identity)?
                .entry(item)
        })
        .collect()
}
