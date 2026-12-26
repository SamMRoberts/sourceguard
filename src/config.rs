use crate::domain::{Engine, Language, RuleId, Severity};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, Read, Write},
    path::Path,
};
use thiserror::Error;

mod inheritance;
pub use inheritance::Reference;

pub const DEFAULT: &str = include_str!("default.yml");

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot access policy: {0}")]
    Io(#[from] io::Error),
    #[error("invalid policy YAML: check keys, duplicates, types and enum values")]
    Syntax,
    #[error("invalid policy: {0}")]
    Invalid(&'static str),
}
use ConfigError::Invalid;

fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    enabled: bool,
}
#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Repository,
    Changed,
    Staged,
}
#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Baseline {
    Off,
    Enforce,
}
#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub scope: Scope,
    pub fail_on: Severity,
    pub baseline: Baseline,
    #[serde(default, deserialize_with = "present")]
    pub baseline_file: Option<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(default, deserialize_with = "present")]
    pub max: Option<u32>,
    pub severity: Severity,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    #[serde(default, deserialize_with = "present")]
    extends: Option<Reference>,
    #[serde(default, deserialize_with = "present")]
    analyzers: Option<BTreeMap<Engine, Tool>>,
    #[serde(default, deserialize_with = "present")]
    languages: Option<Vec<Language>>,
    #[serde(default, deserialize_with = "present")]
    rules: Option<BTreeMap<RuleId, Rule>>,
    #[serde(default, deserialize_with = "present")]
    rule_packs: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    exclude: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    profiles: Option<BTreeMap<String, Profile>>,
}

#[derive(Serialize)]
pub struct Policy {
    pub parents: Vec<Reference>,
    pub digest: String,
    pub languages: Vec<Language>,
    pub rules: BTreeMap<RuleId, Rule>,
    pub profiles: BTreeMap<String, Profile>,
    pub exclude: Vec<String>,
    #[serde(skip)]
    pub exclusions: GlobSet,
    pub rule_packs: Vec<String>,
}

impl Policy {
    pub(crate) fn cognitive(&self) -> bool {
        self.rules
            .get(&RuleId::Cg001)
            .is_some_and(|r| r.severity != Severity::Off)
    }
}
fn unique<T: Ord>(items: &[T]) -> bool {
    items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
fn validate_rules(rules: &BTreeMap<RuleId, Rule>) -> Result<(), ConfigError> {
    for (&id, rule) in rules {
        match (id.engine(), rule.max) {
            (Engine::AstGrep, None) => (),
            (Engine::Lizard | Engine::Complexipy, Some(max)) if max > 0 || id == RuleId::Pa001 => {}
            _ => return Err(Invalid("invalid or missing rule maximum")),
        }
    }
    Ok(())
}
fn validate_baseline(profile: &Profile) -> Result<(), ConfigError> {
    match (&profile.baseline, profile.baseline_file.as_deref()) {
        (Baseline::Off, None) => Ok(()),
        (Baseline::Enforce, Some(name))
            if name.ends_with(".json") && Path::new(name).file_name() == Some(name.as_ref()) =>
        {
            Ok(())
        }
        _ => Err(Invalid(
            "enforce requires an adjacent .json baseline file, off forbids it",
        )),
    }
}
fn validate_profiles(profiles: &BTreeMap<String, Profile>) -> Result<(), ConfigError> {
    for (name, profile) in profiles {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(Invalid("invalid profile name"));
        }
        validate_baseline(profile)?;
        if name == "ci" && !matches!(profile.scope, Scope::Repository) {
            return Err(Invalid("ci requires repository scope"));
        }
        if !matches!(profile.fail_on, Severity::Warning | Severity::Error) {
            return Err(Invalid("fail_on must be warning or error"));
        }
    }
    Ok(())
}
fn exclusions(patterns: &[String]) -> Result<GlobSet, ConfigError> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        if pattern.is_empty()
            || pattern.starts_with('/')
            || pattern.split('/').any(|part| part == "..")
        {
            return Err(Invalid("expected relative exclusion"));
        }
        builder.add(Glob::new(pattern).map_err(|_| Invalid("invalid exclusion pattern"))?);
    }
    builder.build().map_err(|_| Invalid("invalid exclusions"))
}
fn decode(text: &str) -> Result<Document, ConfigError> {
    serde_saphyr::from_str(text).map_err(|_| ConfigError::Syntax)
}
pub fn parse(text: &str) -> Result<Policy, ConfigError> {
    let doc = decode(text)?;
    validate_header(&doc)?;
    if doc.extends.is_some() {
        return Err(Invalid("inheritance requires a policy file"));
    }
    resolve(doc, text)
}
fn validate_header(doc: &Document) -> Result<(), ConfigError> {
    if doc.version != 1 {
        return Err(Invalid("expected version 1"));
    }
    if let Some(tools) = &doc.analyzers
        && (tools.len() != 2
            || tools.contains_key(&Engine::Complexipy)
            || tools.values().any(|tool| !tool.enabled))
    {
        return Err(Invalid("both analyzers are required"));
    }
    Ok(())
}
fn resolve_rules(
    languages: &[Language],
    rule_packs: &[String],
    mut rules: BTreeMap<RuleId, Rule>,
    overrides: BTreeMap<RuleId, Rule>,
) -> Result<BTreeMap<RuleId, Rule>, ConfigError> {
    if languages.is_empty() || !unique(languages) {
        return Err(Invalid("expected distinct languages"));
    }
    let ids = crate::packs::select(rule_packs, languages)?;
    rules.retain(|id, _| ids.contains(id));
    for id in ids {
        rules.entry(id).or_insert(Rule {
            max: (id == RuleId::Cg001).then_some(15),
            severity: Severity::Warning,
        });
    }
    for (id, rule) in overrides {
        if rules.insert(id, rule).is_none() {
            return Err(Invalid("rule outside selected languages"));
        }
    }
    validate_rules(&rules)?;
    Ok(rules)
}
fn resolve(doc: Document, text: &str) -> Result<Policy, ConfigError> {
    let defaults = decode(DEFAULT)?;
    let languages = doc.languages.or(defaults.languages).unwrap_or_default();
    let rule_packs = doc.rule_packs.or(defaults.rule_packs).unwrap_or_default();
    let rules = resolve_rules(
        &languages,
        &rule_packs,
        defaults.rules.unwrap_or_default(),
        doc.rules.unwrap_or_default(),
    )?;
    let mut profiles = defaults.profiles.unwrap_or_default();
    profiles.extend(doc.profiles.unwrap_or_default());
    validate_profiles(&profiles)?;
    let exclude = doc.exclude.or(defaults.exclude).unwrap_or_default();
    Ok(Policy {
        parents: Vec::new(),
        digest: digest(text),
        languages,
        rules,
        profiles,
        exclusions: exclusions(&exclude)?,
        exclude,
        rule_packs,
    })
}
fn digest(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::new()
        .chain_update(DEFAULT)
        .chain_update([0])
        .chain_update(text)
        .finalize();
    format!(
        "sha256:{}",
        hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}
pub fn load(path: &Path) -> Result<Policy, ConfigError> {
    inheritance::load(path)
}
fn read_policy(path: &Path) -> Result<String, ConfigError> {
    let mut text = String::new();
    use std::os::unix::fs::OpenOptionsExt;
    let file = File::options()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW).bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Invalid("expected regular policy file"));
    }
    file.take(1_048_577).read_to_string(&mut text)?;
    if text.len() > 1_048_576 {
        return Err(Invalid("policy exceeds 1 MiB"));
    }
    Ok(text)
}
pub fn init(path: &Path) -> Result<(), ConfigError> {
    File::create_new(path)?.write_all(DEFAULT.as_bytes())?;
    Ok(())
}
