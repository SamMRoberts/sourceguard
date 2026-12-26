use serde::{Deserialize, Serialize};

#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Rust,
    Python,
    Typescript,
}

#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    Lizard,
    AstGrep,
    Complexipy,
}

#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize,
)]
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
    #[serde(rename = "AP-PYTEST-001")]
    PytestRaises,
    Cg001,
}
impl RuleId {
    pub fn engine(self) -> Engine {
        match self {
            Self::Cg001 => Engine::Complexipy,
            Self::Cc001 | Self::Fn001 | Self::Pa001 => Engine::Lizard,
            _ => Engine::AstGrep,
        }
    }
    pub fn language(self) -> Option<Language> {
        match self {
            Self::RustUnwrap => Some(Language::Rust),
            Self::Cg001 | Self::PythonPass | Self::PytestRaises => Some(Language::Python),
            Self::TypescriptCatch => Some(Language::Typescript),
            Self::Cc001 | Self::Fn001 | Self::Pa001 => None,
        }
    }
}
#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Off,
    Info,
    Warning,
    Error,
}

#[derive(
    schemars::JsonSchema, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Range {
    pub start_line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_column: Option<u32>,
    pub end_line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
}
#[derive(
    schemars::JsonSchema, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Metric {
    pub name: String,
    pub actual: u32,
    pub maximum: u32,
}
#[derive(
    schemars::JsonSchema, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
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
    pub baseline_state: BaselineState,
    pub guidance: String,
    pub acceptance: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Function {
    pub file: String,
    pub symbol: String,
    pub range: Range,
    pub nloc: u32,
    pub ccn: u32,
    pub parameters: u32,
}

#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct Cognitive {
    pub file: String,
    pub symbol: String,
    pub range: Range,
    pub score: u32,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Hit {
    pub file: String,
    pub rule_id: RuleId,
    pub range: Range,
    pub message: String,
    pub severity: Severity,
}

#[derive(schemars::JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    All,
    Complexity,
    Antipatterns,
}

#[derive(schemars::JsonSchema, Default, Debug, Clone, Serialize, Deserialize)]
pub struct Coverage {
    pub rust: usize,
    pub python: usize,
    pub typescript: usize,
    pub eligible: usize,
    pub excluded: usize,
    pub unknown: usize,
    pub empty_files: usize,
    pub not_configured: usize,
}

#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum BaselineState {
    NotEvaluated,
    New,
    Worsened,
    Unchanged,
    Improved,
}

#[derive(schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Passed,
    PolicyFailed,
    Incomplete,
}

#[derive(schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Configuration,
    Baseline,
    Toolchain,
    Scope,
    Analyzer,
    Interrupted,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineStatus {
    Incomplete,
    Complete,
    NotApplicable,
    NotSelected,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
pub struct EngineReport {
    pub id: Engine,
    pub version: String,
    pub status: EngineStatus,
    pub submitted: Option<usize>,
    pub applicable: usize,
    pub evidence: String,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Changed,
    Staged,
    Base,
    Repository,
    Explicit,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
pub struct ScopeReport {
    pub kind: Kind,
    pub category: Category,
    pub files_selected: usize,
    pub empty: bool,
}

#[derive(schemars::JsonSchema, Debug, Serialize, Deserialize)]
pub struct ScanResult {
    #[serde(deserialize_with = "version_one")]
    #[schemars(range(min = 1, max = 1))]
    pub schema_version: u8,
    pub status: Status,
    pub scope: Option<ScopeReport>,
    pub profile: Option<String>,
    pub policy_digest: Option<String>,
    pub fail_on: Option<Severity>,
    pub rule_packs: Vec<String>,
    pub exclude: Vec<String>,
    pub disabled: Vec<RuleId>,
    pub analyzers: Vec<EngineReport>,
    pub coverage: Option<Coverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_resolved: Option<usize>,
    pub findings: Vec<Finding>,
    pub errors: Vec<Diagnostic>,
}

fn version_one<'de, D: serde::Deserializer<'de>>(de: D) -> Result<u8, D::Error> {
    match u8::deserialize(de)? {
        1 => Ok(1),
        _ => Err(serde::de::Error::custom("unsupported report version")),
    }
}
impl ScanResult {
    pub fn incomplete(code: ErrorCode, message: String) -> Self {
        Self {
            schema_version: 1,
            status: Status::Incomplete,
            scope: None,
            profile: None,
            policy_digest: None,
            fail_on: None,
            rule_packs: vec![],
            exclude: vec![],
            disabled: vec![],
            analyzers: vec![],
            coverage: None,
            baseline_resolved: None,
            findings: vec![],
            errors: vec![Diagnostic { code, message }],
        }
    }
}
