mod identity;

use crate::{
    analyzers::{Versions, ast_grep},
    domain::{BaselineState, Finding, RuleId, Severity},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, io::Read, os::unix::fs::OpenOptionsExt, path::Path};
use thiserror::Error;

pub(crate) use identity::entries;
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum Error {
    #[error("cannot read required baseline: {0}")]
    Read(#[from] std::io::Error),
    #[error("invalid baseline data")]
    Invalid(#[from] serde_json::Error),
    #[error("incompatible or corrupt baseline, review and reapprove")]
    Incompatible,
    #[error("baseline must be a regular file up to 16 MiB")]
    Size,
    #[error("cannot establish baseline identity")]
    Identity,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    path: String,
    rule_id: RuleId,
    fingerprint: String,
    ambiguous: bool,
    actual: Option<u32>,
    severity: Severity,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    data: Data,
    checksum: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    provenance: Provenance,
    entries: Vec<Entry>,
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    version: u8,
    scope: String,
    status: String,
    policy_digest: String,
    toolchain_digest: String,
    catalog_digest: String,
    python: String,
    lizard: String,
    ast_grep: String,
}

fn digest(value: &impl Serialize) -> Result<String, Error> {
    let bytes = Sha256::digest(serde_json::to_vec(value)?);
    Ok(format!(
        "sha256:{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

impl Provenance {
    pub fn new(policy: &crate::config::Policy, v: &Versions) -> Result<Self, Error> {
        // Preserve v1 approvals, including those for a subset of languages.
        let catalog = if policy.rules.contains_key(&RuleId::PytestRaises) {
            ast_grep::Rules::selected(policy.rules.keys().copied())
        } else {
            ast_grep::Rules::standard()
        };
        Ok(Self {
            version: 1,
            scope: "repository/all".into(),
            status: "passed".into(),
            policy_digest: policy.digest.clone(),
            toolchain_digest: digest(v)?,
            catalog_digest: digest(&catalog.yaml())?,
            python: v.python.clone(),
            lizard: v.lizard.clone(),
            ast_grep: v.ast_grep.clone(),
        })
    }
    pub fn encode(self, entries: Vec<Entry>) -> Result<Vec<u8>, Error> {
        let data = Data {
            provenance: self,
            entries,
        };
        let doc = Document {
            checksum: digest(&data)?,
            data,
        };
        let mut bytes = serde_json::to_vec(&doc)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > LIMIT {
            return Err(Error::Size);
        }
        Ok(bytes)
    }
    pub fn load(&self, path: &Path) -> Result<Vec<Entry>, Error> {
        let flags = rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW;
        let file = File::options()
            .read(true)
            .custom_flags(flags.bits() as i32)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::Size);
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(Error::Size);
        }
        let doc: Document = serde_json::from_slice(&bytes)?;
        if doc.data.provenance != *self || doc.checksum != digest(&doc.data)? {
            return Err(Error::Incompatible);
        }
        Ok(doc.data.entries)
    }
}

fn classify(current: &Entry, previous: &Entry) -> BaselineState {
    use BaselineState::*;
    if current.severity > previous.severity || current.actual > previous.actual {
        Worsened
    } else if current.severity < previous.severity || current.actual < previous.actual {
        Improved
    } else {
        Unchanged
    }
}

pub fn compare(
    findings: &mut [Finding],
    current: Vec<Entry>,
    previous: Vec<Entry>,
) -> Option<usize> {
    let certain = !current.iter().chain(&previous).any(|e| e.ambiguous);
    let mut available = BTreeMap::<_, Vec<_>>::new();
    for entry in &previous {
        if !entry.ambiguous {
            available.entry(&entry.fingerprint).or_default().push(entry);
        }
    }
    for (item, now) in findings.iter_mut().zip(current) {
        item.baseline_state = BaselineState::New;
        if !now.ambiguous
            && let Some(old) = available.get_mut(&now.fingerprint).and_then(Vec::pop)
        {
            item.baseline_state = classify(&now, old);
        }
    }
    certain.then(|| available.values().map(Vec::len).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn higher_severity_wins_over_metric_improvement() {
        let entry = |severity, actual| Entry {
            path: "x.rs".into(),
            rule_id: RuleId::Cc001,
            fingerprint: "same".into(),
            ambiguous: false,
            severity,
            actual: Some(actual),
        };
        assert_eq!(
            classify(&entry(Severity::Error, 11), &entry(Severity::Warning, 12)),
            BaselineState::Worsened
        );
    }
}
