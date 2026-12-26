mod selection;
use crate::{
    analyzers::process::{RunError, Runner},
    config::Policy,
    domain::Language,
};
use rustix::fs::{Mode, OFlags, openat};
pub use selection::git_root;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScopeError {
    #[error("invalid or unsafe source path")]
    Path,
    #[error("source changed while capturing snapshot")]
    Changed,
    #[error("source scope exceeds limit")]
    Limit,
    #[error("source must be UTF-8 without NUL bytes")]
    Encoding,
    #[error("Git enumeration failed")]
    Git,
    #[error(transparent)]
    Process(#[from] RunError),
    #[error("scope I/O: {0}")]
    Io(#[from] io::Error),
}
use ScopeError as Error;

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Coverage {
    pub eligible: usize,
    pub excluded: usize,
    pub unknown: usize,
    pub empty_files: usize,
    pub not_configured: usize,
}
pub struct Snapshot {
    dir: tempfile::TempDir,
    pub coverage: Coverage,
    files: BTreeMap<String, Entry>,
}
struct Entry {
    path: String,
    text: String,
    metadata: Metadata,
}

const FILE_BYTES: u64 = 2 * 1024 * 1024;
const TOTAL_BYTES: usize = 64 * 1024 * 1024;
const FILE_COUNT: usize = 10_000;

fn open_relative(root: &File, path: &Path) -> io::Result<File> {
    let mut file = root.try_clone()?;
    for part in path.components() {
        let Component::Normal(name) = part else {
            return Err(io::Error::other("unsafe path"));
        };
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        file = File::from(openat(&file, name, flags, Mode::empty())?);
    }
    Ok(file)
}
fn stable(before: &Metadata, after: &Metadata) -> bool {
    (
        before.dev(),
        before.ino(),
        before.len(),
        before.ctime(),
        before.ctime_nsec(),
    ) == (
        after.dev(),
        after.ino(),
        after.len(),
        after.ctime(),
        after.ctime_nsec(),
    )
}
fn read(root: &File, path: String) -> Result<Entry, Error> {
    let file = open_relative(root, Path::new(&path))?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(Error::Path);
    }
    let mut data = Vec::new();
    file.take(FILE_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > FILE_BYTES {
        return Err(Error::Limit);
    }
    if data.contains(&0) {
        return Err(Error::Encoding);
    }
    let text = String::from_utf8(data).map_err(|_| Error::Encoding)?;
    Ok(Entry {
        path,
        text,
        metadata,
    })
}
fn extension<'a>(path: &'a str, policy: &Policy, coverage: &mut Coverage) -> Option<&'a str> {
    if policy.exclusions.is_match(path) {
        coverage.excluded += 1;
        return None;
    }
    let ext = path
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default();
    let language = match ext {
        "rs" => Language::Rust,
        "py" => Language::Python,
        "ts" => Language::Typescript,
        _ => {
            coverage.unknown += 1;
            return None;
        }
    };
    if !policy.languages.contains(&language) {
        coverage.not_configured += 1;
        return None;
    }
    Some(ext)
}
impl Snapshot {
    pub(crate) fn dir(&self) -> &Path {
        self.dir.path()
    }
    pub(crate) fn names(&self) -> Vec<&str> {
        self.files.keys().map(String::as_str).collect()
    }
    pub(crate) fn original(&self, name: &str) -> Result<String, Error> {
        self.files
            .get(name)
            .map(|e| e.path.clone())
            .ok_or(Error::Path)
    }
    pub(crate) fn verify(&self) -> Result<(), Error> {
        for (name, entry) in &self.files {
            if fs::read(self.dir.path().join(name))? != entry.text.as_bytes() {
                return Err(Error::Changed);
            }
        }
        Ok(())
    }
    fn stage(&mut self, name: String, entry: Entry) -> Result<(), Error> {
        let destination = self.dir.path().join(&name);
        fs::write(&destination, &entry.text)?;
        let mut permissions = destination.metadata()?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(destination, permissions)?;
        self.coverage.eligible += 1;
        self.coverage.empty_files += usize::from(entry.text.is_empty());
        self.files.insert(name, entry);
        Ok(())
    }
}
pub fn capture(
    runner: &dyn Runner,
    root: &Path,
    paths: &[PathBuf],
    policy: &Policy,
) -> Result<Snapshot, Error> {
    let root = root.canonicalize()?;
    let dir = File::open(&root)?;
    let selected = selection::select(runner, &root, &dir, paths)?;
    let mut snap = Snapshot {
        dir: tempfile::tempdir()?,
        coverage: Coverage::default(),
        files: BTreeMap::new(),
    };
    stage_selected(&mut snap, &dir, selected, policy)?;
    verify_worktree(&snap, &dir)?;
    Ok(snap)
}
fn stage_selected(
    snap: &mut Snapshot,
    dir: &File,
    selected: std::collections::BTreeSet<String>,
    policy: &Policy,
) -> Result<(), Error> {
    let mut bytes = 0;
    for path in selected {
        let Some(ext) = extension(&path, policy, &mut snap.coverage) else {
            continue;
        };
        let name = format!("f{:05}.{ext}", snap.files.len());
        let entry = read(dir, path)?;
        bytes += entry.text.len();
        if bytes > TOTAL_BYTES || snap.files.len() >= FILE_COUNT {
            return Err(Error::Limit);
        }
        snap.stage(name, entry)?;
    }
    Ok(())
}
fn verify_worktree(snap: &Snapshot, dir: &File) -> Result<(), Error> {
    for entry in snap.files.values() {
        let file = open_relative(dir, Path::new(&entry.path))?;
        if !stable(&entry.metadata, &file.metadata()?) {
            return Err(Error::Changed);
        }
    }
    Ok(())
}
