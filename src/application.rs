use crate::{
    analyzers::{
        AnalysisError, Tools,
        ast_grep::{self, Hit},
        lizard::{self, Function},
        process::Runner,
    },
    scope::{ScopeError, Snapshot},
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    All,
    Complexity,
    Antipatterns,
}

pub struct Observations {
    pub category: Category,
    pub functions: Vec<Function>,
    pub hits: Vec<Hit>,
}
#[derive(Debug, Error)]
pub enum DispatchError {
    #[error(transparent)]
    Scope(#[from] ScopeError),
    #[error("Lizard: {0}")]
    Lizard(AnalysisError),
    #[error("ast-grep: {0}")]
    AstGrep(AnalysisError),
}
pub fn dispatch(
    runner: &dyn Runner,
    tools: &Tools,
    snap: &Snapshot,
    category: Category,
) -> Result<Observations, DispatchError> {
    let mut result = Observations {
        category,
        functions: Vec::new(),
        hits: Vec::new(),
    };
    snap.verify()?;
    for names in snap.names().chunks(256) {
        if category != Category::Antipatterns {
            let functions =
                lizard::analyze(runner, tools, snap.dir(), names).map_err(DispatchError::Lizard)?;
            result.functions.extend(functions);
        }
        if category != Category::Complexity {
            let hits = ast_grep::analyze(runner, tools, snap.dir(), names)
                .map_err(DispatchError::AstGrep)?;
            result.hits.extend(hits);
        }
    }
    snap.verify()?;
    remap(snap, &mut result)?;
    Ok(result)
}
fn remap(snap: &Snapshot, result: &mut Observations) -> Result<(), ScopeError> {
    for row in &mut result.functions {
        row.file = snap.original(&row.file)?;
    }
    for row in &mut result.hits {
        row.file = snap.original(&row.file)?;
    }
    Ok(())
}
