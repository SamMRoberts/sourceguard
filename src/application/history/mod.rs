//! Opt-in historical evidence. Nothing here participates in current policy decisions.
mod store;
use super::{Detailed, Failure, Intent, Policy, Request, Snapshot, Versions};
use crate::{
    analyzers::{ast_grep, process::Runner},
    baseline,
    domain::{BaselineState, Engine, ErrorCode, Finding, Kind, RuleId, ScanResult, Status},
    packs, scope,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub(crate) use store::Store;

#[derive(Default, Serialize, Deserialize)]
struct Distribution {
    count: u64,
    sum: u64,
    max: u32,
}
impl Distribution {
    fn add(&mut self, value: u32) {
        self.count += 1;
        self.sum += u64::from(value);
        self.max = self.max.max(value);
    }
}
pub(super) fn digest(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
type Metrics = BTreeMap<String, BTreeMap<String, Distribution>>;
fn metrics(batch: &Detailed) -> Metrics {
    let mut result = Metrics::new();
    for f in &batch.observations.functions {
        let language = match f.file.rsplit_once('.').map(|(_, ext)| ext) {
            Some("rs") => "rust",
            Some("ts") => "typescript",
            _ => "python",
        };
        let group = result.entry(language.into()).or_default();
        for (name, value) in [
            ("ccn", f.ccn),
            ("nloc", f.nloc),
            ("parameters", f.parameters),
        ] {
            group.entry(name.into()).or_default().add(value);
        }
    }
    for score in &batch.cognitive {
        result
            .entry("python".into())
            .or_default()
            .entry("cognitive_complexity".into())
            .or_default()
            .add(score.score);
    }
    result
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Evidence {
    policy: Value,
    versions: Versions,
    releases: BTreeSet<String>,
    rule_digest: String,
    metrics: Metrics,
    entries: Vec<baseline::Entry>,
}
impl Evidence {
    pub(super) fn capture(
        policy: &Policy,
        versions: &Versions,
        batch: &Detailed,
        snap: &Snapshot,
        findings: &[Finding],
    ) -> Result<Self, Failure> {
        let ids = policy.rules.keys().copied();
        let rules = ast_grep::Rules::selected(ids.clone());
        let entries = baseline::entries(
            snap.sources(),
            &batch.observations.functions,
            &batch.signatures,
            &batch.cognitive,
            findings,
        )
        .map_err(super::baseline_failure)?;
        Ok(Self {
            policy: serde_json::to_value(policy)
                .map_err(|e| (ErrorCode::Configuration, e.to_string()))?,
            versions: versions.clone(),
            releases: ids.filter_map(packs::owner).map(String::from).collect(),
            rule_digest: digest(rules.yaml()),
            metrics: metrics(batch),
            entries,
        })
    }
}

pub(crate) fn scan(
    runner: &dyn Runner,
    request: &Request<'_>,
    changed: bool,
) -> (ScanResult, Option<Evidence>) {
    let mut history = None;
    let intent = Intent {
        history: Some(&mut history),
        cache: None,
        ranges: None,
        create: false,
    };
    let (report, _) = super::execute(
        runner,
        request,
        changed.then_some(scope::GitScope::Changed),
        intent,
    );
    (report, history)
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Record {
    pub id: i64,
    pub repository: String,
    pub commit: Option<String>,
    pub recorded_at: u64,
    pub full: bool,
    pub report: ScanResult,
    #[serde(flatten)]
    evidence: Evidence,
}
impl Record {
    pub(super) fn matches(&self, policy: &Policy, pins: &Versions) -> bool {
        let ids = policy.rules.keys().copied();
        let rules = ast_grep::Rules::selected(ids.clone());
        self.full
            && &self.evidence.versions == pins
            && self.evidence.releases == ids.filter_map(packs::owner).map(String::from).collect()
            && self.evidence.rule_digest == digest(rules.yaml())
            && serde_json::to_value(policy).is_ok_and(|v| self.evidence.policy == v)
    }
    fn summary(&self) -> Value {
        let mut patterns = BTreeMap::<RuleId, usize>::new();
        for f in &self.report.findings {
            if f.analyzer == Engine::AstGrep {
                *patterns.entry(f.rule_id).or_default() += 1;
            }
        }
        json!({"id":self.id,"commit":self.commit,"recorded_at":self.recorded_at,
        "status":self.report.status,"scope":self.report.scope,"full":self.full,
        "metrics":self.evidence.metrics,"patterns":patterns,"findings":self.report.findings.len()})
    }
    pub(crate) fn incompatible(&self, other: &Self) -> Vec<&'static str> {
        let (a, b) = (&self.evidence, &other.evidence);
        let mut reasons = Vec::new();
        if !self.full || !other.full {
            reasons.push("scope")
        }
        if a.policy != b.policy || self.report.profile != other.report.profile {
            reasons.push("policy")
        }
        if a.versions != b.versions {
            reasons.push("analyzers")
        }
        if a.releases != b.releases || a.rule_digest != b.rule_digest {
            reasons.push("rules")
        }
        reasons
    }
}

pub(crate) fn compare(before: Record, mut after: Record) -> (Value, bool) {
    let reasons = before.incompatible(&after);
    if !reasons.is_empty() {
        return (json!({"incompatible":reasons}), false);
    }
    let mut report =
        json!({"repository":after.repository,"before":before.summary(),"after":after.summary()});
    let resolved = baseline::compare(
        &mut after.report.findings,
        after.evidence.entries,
        before.evidence.entries,
    );
    let count = |state| {
        after
            .report
            .findings
            .iter()
            .filter(|f| f.baseline_state == state)
            .count()
    };
    report["new"] = json!(count(BaselineState::New));
    report["worsened"] = json!(count(BaselineState::Worsened));
    report["resolved"] = json!(resolved);
    (report, true)
}
