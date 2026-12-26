use super::label;
use crate::{
    catalog,
    config::Policy,
    domain::{Engine, Language, RuleId},
};
use std::io::{self, Write};

fn language_name(language: Language) -> &'static str {
    match language {
        Language::Rust => "Rust",
        Language::Python => "Python",
        Language::Typescript => "TypeScript",
    }
}

fn engine_name(engine: Engine) -> &'static str {
    match engine {
        Engine::AstGrep => "ast-grep",
        Engine::Lizard => "Lizard",
        Engine::Complexipy => "Complexipy",
    }
}
pub(crate) fn describe(
    policy: &Policy,
    selected: Option<RuleId>,
    mut out: impl Write,
) -> io::Result<()> {
    for (&id, rule) in &policy.rules {
        if selected.is_some_and(|wanted| id != wanted) {
            continue;
        }
        let engine = engine_name(id.engine());
        let title = label(&id)?;
        let severity = label(&rule.severity)?;
        if selected.is_some() {
            writeln!(out, "{title}  {engine}  Severity {severity}")?;
            details(policy, id, rule.max, &mut out)?;
        } else {
            writeln!(
                out,
                "{title}  {engine}  {severity}  {}",
                catalog::intent(id)
            )?;
        }
    }
    Ok(())
}

fn details(policy: &Policy, id: RuleId, max: Option<u32>, mut out: impl Write) -> io::Result<()> {
    let explanation = catalog::explain(id);
    if let Some(pack) = crate::packs::owner(id) {
        writeln!(out, "Pack       {pack}")?;
    }
    let languages = match id.language() {
        Some(language) => language_name(language).to_string(),
        None => policy
            .languages
            .iter()
            .copied()
            .map(language_name)
            .collect::<Vec<_>>()
            .join(", "),
    };
    writeln!(out, "Languages  {languages}")?;
    writeln!(out, "Purpose    {}", catalog::intent(id))?;
    let limit = max.map(|limit| format!(" > {limit}")).unwrap_or_default();
    writeln!(out, "Detection  {}{limit}", explanation.detection)?;
    writeln!(out, "Example    {}", explanation.example)?;
    writeln!(out, "Remediation  {}", catalog::guidance(id))?;
    writeln!(out, "Limitations  {}", explanation.limitations)
}
