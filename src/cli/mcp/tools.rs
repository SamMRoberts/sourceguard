use crate::{
    analyzers::{Tools, process::Process},
    application::{self, Category, Request},
    catalog, config,
    domain::RuleId,
    packs, report, scope,
};
use serde_json::{Value, json};
use std::{
    fs::File,
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(super) struct Root {
    path: PathBuf,
    directory: File,
}

impl Root {
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.is_dir() {
            return Err(io::Error::other("expected a directory"));
        }
        let root = Self {
            path: path.into(),
            directory: File::open(path)?,
        };
        root.verify()?;
        Ok(root)
    }
    fn verify(&self) -> io::Result<()> {
        let original = self.directory.metadata()?;
        let current = self.path.symlink_metadata()?;
        if !current.is_dir() || (original.dev(), original.ino()) != (current.dev(), current.ino()) {
            return Err(io::Error::other("invalid or replaced root"));
        }
        match self.path.join(".git").symlink_metadata() {
            Ok(info) if info.is_dir() => Ok(()),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && scope::git_root(&self.path).is_ok_and(|r| r.is_none()) =>
            {
                Ok(())
            }
            _ => Err(io::Error::other("use a standalone repository root")),
        }
    }
}

const TOOLS: [(&str, &str, Option<&str>); 7] = [
    (
        "scan_repository",
        "Scan all eligible working files using the CI policy.",
        None,
    ),
    (
        "scan_changed",
        "Scan changed working files using the local policy.",
        None,
    ),
    (
        "scan_file",
        "Scan one relative working file using the local policy.",
        Some("path"),
    ),
    (
        "evaluate_policy",
        "Run a fresh gate using the named profile and its configured scope.",
        Some("profile"),
    ),
    (
        "effective_policy",
        "Inspect validated settings and parent pins.",
        None,
    ),
    (
        "explain_rule",
        "Explain an effective rule and its remediation.",
        Some("rule_id"),
    ),
    (
        "analyzer_capabilities",
        "Verify pinned engines and list configured rule coverage.",
        None,
    ),
];

pub(super) fn list() -> Value {
    let tools: Vec<_> = TOOLS.iter().map(|(name, description, key)| {
        let mut properties = json!({});
        if let Some(key) = key {
            properties[*key] = json!({"type":"string","minLength":1,"maxLength":4096});
        }
        json!({"name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"additionalProperties":false,"required":key.iter().collect::<Vec<_>>()},
            "annotations":{"readOnlyHint":true,"openWorldHint":false}})
    }).collect();
    json!({"tools":tools})
}

pub(super) struct Call {
    name: &'static str,
    arg: String,
}
pub(super) fn parse(params: &Value) -> Option<Call> {
    let &(name, _, key) = TOOLS.iter().find(|t| params["name"] == t.0)?;
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty).as_object()?;
    if args.len() != usize::from(key.is_some()) {
        return None;
    }
    let arg = match key {
        None => String::new(),
        Some(key) => {
            let s = args.get(key)?.as_str()?;
            if s.is_empty() || s.len() > 4096 || s.contains('\0') {
                return None;
            }
            s.into()
        }
    };
    Some(Call { name, arg })
}

type Data = Result<Value, &'static str>;
pub(super) fn run(root: &Root, runner: &Process, call: Call) -> Data {
    root.verify().map_err(|_| "invalid_root")?;
    let path = root.path.join("sourceguard.yml");
    match call.name {
        "effective_policy" | "explain_rule" | "analyzer_capabilities" => {
            let policy = config::load(&path).map_err(|_| "configuration")?;
            inspect(runner, &policy, call)
        }
        _ => scan(root, runner, &path, call),
    }
}

fn inspect(runner: &Process, policy: &config::Policy, call: Call) -> Data {
    match call.name {
        "effective_policy" => serde_json::to_value(policy).map_err(|_| "configuration"),
        "analyzer_capabilities" => {
            let tools = Tools::discover_for(runner, policy.cognitive()).map_err(|_| "toolchain")?;
            let rules: Vec<_> = policy.rules.iter().map(|(&id, rule)| {
                json!({"id":id,"engine":id.engine(),"language":id.language(),"severity":rule.severity,"pack":packs::owner(id)})
            }).collect();
            Ok(json!({"versions":tools.versions,"languages":policy.languages,"rules":rules}))
        }
        _ => {
            let id: RuleId = serde_json::from_value(call.arg.into()).map_err(|_| "unknown_rule")?;
            let rule = policy.rules.get(&id).ok_or("unknown_rule")?;
            let details = catalog::explain(id);
            Ok(
                json!({"rule_id":id,"rule":rule,"engine":id.engine(),"pack":packs::owner(id),
                "intent":catalog::intent(id),"guidance":catalog::guidance(id),
                "detection":details.detection,"example":details.example,"limitations":details.limitations}),
            )
        }
    }
}

fn scan(root: &Root, runner: &Process, config: &Path, call: Call) -> Data {
    let mut paths = Vec::new();
    let mut mode = None;
    let profile = match call.name {
        "scan_repository" => "ci",
        "scan_changed" => {
            mode = Some(scope::GitScope::Changed);
            "local"
        }
        "scan_file" => {
            let file = PathBuf::from(call.arg);
            scope::require_file(&root.directory, &file).map_err(|_| "invalid_file")?;
            paths.push(file);
            "local"
        }
        "evaluate_policy" => &call.arg,
        _ => return Err("unknown_tool"),
    };
    let request = Request {
        root: &root.path,
        config,
        profile,
        paths: &paths,
        category: Category::All,
    };
    let result = application::scan_scoped(runner, &request, mode);
    let mut out = io::Cursor::new(vec![0; super::MAX_RESULT]);
    report::agent(&result, &mut out).map_err(|_| "output_limit")?;
    serde_json::from_slice(&out.get_ref()[..out.position() as usize]).map_err(|_| "output_limit")
}
