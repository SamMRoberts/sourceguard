use crate::{
    config::ConfigError::{self, Invalid},
    domain::{Language, RuleId},
};
use std::collections::BTreeSet;

struct Pack {
    pin: &'static str,
    legacy: Option<&'static str>,
    requires: Option<&'static str>,
    ids: &'static [RuleId],
}

const PACKS: &[Pack] = &[
    Pack {
        pin: "common@1.0.0",
        legacy: Some("common"),
        requires: None,
        ids: &[RuleId::Cc001, RuleId::Fn001, RuleId::Pa001],
    },
    Pack {
        pin: "rust@1.0.0",
        legacy: Some("rust"),
        requires: Some("common@1.0.0"),
        ids: &[RuleId::RustUnwrap],
    },
    Pack {
        pin: "python@1.0.0",
        legacy: Some("python"),
        requires: Some("common@1.0.0"),
        ids: &[RuleId::PythonPass],
    },
    Pack {
        pin: "typescript@1.0.0",
        legacy: Some("typescript"),
        requires: Some("common@1.0.0"),
        ids: &[RuleId::TypescriptCatch],
    },
    Pack {
        pin: "python-cognitive@1.0.0",
        legacy: None,
        requires: Some("python@1.0.0"),
        ids: &[RuleId::Cg001],
    },
    Pack {
        pin: "pytest@1.0.0",
        legacy: None,
        requires: Some("python@1.0.0"),
        ids: &[RuleId::PytestRaises],
    },
];

fn lookup(name: &str) -> Result<&'static Pack, ConfigError> {
    PACKS
        .iter()
        .find(|p| p.pin == name || p.legacy == Some(name))
        .ok_or(Invalid("unknown pack or unsupported release"))
}

pub(crate) fn owner(id: RuleId) -> Option<&'static str> {
    PACKS.iter().find(|p| p.ids.contains(&id)).map(|p| p.pin)
}

pub(crate) fn select(
    names: &[String],
    languages: &[Language],
) -> Result<BTreeSet<RuleId>, ConfigError> {
    let packs = names
        .iter()
        .map(|name| lookup(name))
        .collect::<Result<Vec<_>, _>>()?;
    let ids = collect_ids(&packs, languages)?;
    if !ids.contains(&RuleId::Cc001)
        || languages
            .iter()
            .any(|l| !ids.iter().any(|id| id.language() == Some(*l)))
    {
        return Err(Invalid("missing common or language pack"));
    }
    Ok(ids)
}

fn collect_ids(packs: &[&Pack], languages: &[Language]) -> Result<BTreeSet<RuleId>, ConfigError> {
    let mut ids = BTreeSet::new();
    for pack in packs {
        if let Some(required) = pack.requires
            && !packs.iter().any(|p| p.pin == required)
        {
            return Err(Invalid("missing pinned pack dependency"));
        }
        for &id in pack.ids {
            if !ids.insert(id) {
                return Err(Invalid("duplicate or conflicting rule ID"));
            }
            if pack.legacy.is_none() && id.language().is_some_and(|l| !languages.contains(&l)) {
                return Err(Invalid("pack outside selected languages"));
            }
        }
    }
    ids.retain(|id| id.language().is_none_or(|l| languages.contains(&l)));
    Ok(ids)
}
