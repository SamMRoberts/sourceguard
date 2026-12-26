use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Rust,
    Python,
    Typescript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    Lizard,
    AstGrep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RuleId {
    Cc001,
    Fn001,
    Pa001,
    #[serde(rename = "AP-RUST-001")]
    RustUnwrap,
    #[serde(rename = "AP-PY-001")]
    PythonPass,
    #[serde(rename = "AP-TS-001")]
    TypescriptCatch,
}
impl RuleId {
    pub fn language(self) -> Option<Language> {
        match self {
            Self::RustUnwrap => Some(Language::Rust),
            Self::PythonPass => Some(Language::Python),
            Self::TypescriptCatch => Some(Language::Typescript),
            Self::Cc001 | Self::Fn001 | Self::Pa001 => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Off,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Range {
    pub start_line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_column: Option<u32>,
    pub end_line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Metric {
    pub name: String,
    pub actual: u32,
    pub maximum: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Finding {
    pub path: String,
    pub range: Range,
    pub rule_id: RuleId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub analyzer: Engine,
    pub severity: Severity,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<Metric>,
    pub guidance: String,
    pub acceptance: String,
}
