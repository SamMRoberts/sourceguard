use super::{
    ConfigError, Document, Invalid, Policy, decode, digest, read_policy, resolve, validate_header,
    validate_profiles, validate_rules,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub file: String,
    pub sha256: String,
}

const MAX_DOCUMENTS: usize = 8;

impl Reference {
    fn path(&self, child: &Path) -> Result<PathBuf, ConfigError> {
        if !self
            .file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            || !self.file.ends_with(".yml") && !self.file.ends_with(".yaml")
        {
            return Err(Invalid("parent must be an adjacent YAML file"));
        }
        Ok(child.with_file_name(&self.file))
    }

    fn read(&self, path: &Path, seen: &[PathBuf]) -> Result<(PathBuf, String), ConfigError> {
        let parent = self.path(path)?;
        if seen.contains(&parent) {
            return Err(Invalid("policy inheritance cycle"));
        }
        if seen.len() >= MAX_DOCUMENTS {
            return Err(Invalid("policy chain exceeds eight documents"));
        }
        // Only a missing top-level default may fall back during discovery.
        let bytes =
            read_policy(&parent).map_err(|_| Invalid("cannot read pinned parent policy"))?;
        self.verify(&bytes)?;
        Ok((parent, bytes))
    }

    fn verify(&self, text: &str) -> Result<(), ConfigError> {
        let actual = Sha256::digest(text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if self.sha256 != actual {
            return Err(Invalid("parent SHA-256 pin mismatch"));
        }
        Ok(())
    }
}

pub(super) fn load(path: &Path) -> Result<Policy, ConfigError> {
    let text = read_policy(path)?;
    resolve_chain(path, &text, &mut Vec::new())
}

fn resolve_chain(path: &Path, text: &str, seen: &mut Vec<PathBuf>) -> Result<Policy, ConfigError> {
    let mut doc = decode(text)?;
    validate_header(&doc)?;
    let Some(reference) = doc.extends.take() else {
        return resolve(doc, text);
    };
    seen.push(path.to_owned());
    let (parent, bytes) = reference.read(path, seen)?;
    let mut policy = resolve_chain(&parent, &bytes, seen)?;
    tighten(&mut policy, doc)?;
    policy.parents.push(reference);
    // The leaf commits to every ancestor through verified content pins.
    policy.digest = digest(text);
    Ok(policy)
}

fn tighten(policy: &mut Policy, doc: Document) -> Result<(), ConfigError> {
    if doc.languages.is_some()
        || doc.rule_packs.is_some()
        || doc.exclude.is_some()
        || doc.analyzers.is_some()
    {
        return Err(Invalid(
            "inherited policy permits only rule and profile overrides",
        ));
    }
    tighten_rules(policy, doc.rules.unwrap_or_default())?;
    tighten_profiles(policy, doc.profiles.unwrap_or_default())
}

fn tighten_rules(
    policy: &mut Policy,
    rules: super::BTreeMap<super::RuleId, super::Rule>,
) -> Result<(), ConfigError> {
    for (id, rule) in rules {
        let old = policy
            .rules
            .get_mut(&id)
            .ok_or(Invalid("rule outside inherited catalog"))?;
        if rule.max > old.max || rule.severity < old.severity {
            return Err(Invalid("cannot weaken inherited rule"));
        }
        *old = rule;
    }
    validate_rules(&policy.rules)
}

fn tighten_profiles(
    policy: &mut Policy,
    profiles: super::BTreeMap<String, super::Profile>,
) -> Result<(), ConfigError> {
    for (name, profile) in profiles {
        let old = policy
            .profiles
            .get_mut(&name)
            .ok_or(Invalid("unknown inherited profile"))?;
        if profile.scope != old.scope
            || profile.baseline != old.baseline
            || profile.baseline_file != old.baseline_file
            || profile.fail_on > old.fail_on
        {
            return Err(Invalid("only stricter profile gates are permitted"));
        }
        *old = profile;
    }
    validate_profiles(&policy.profiles)
}
