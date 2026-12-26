mod git;
mod positions;
pub use git::GitScope;
pub(crate) use git::head;
mod selection;
use crate::{
    analyzers::process::{RunError, Runner},
    config::Policy,
    domain::Language,
};
use rustix::fs::{Mode, OFlags, openat};
pub use selection::git_root;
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
    #[error("changed scope cannot run with repository clean or process filters")]
    Filter,
    #[error("cannot resolve base or unique merge base; fetch the ref and full history")]
    History,
    #[error(transparent)]
    Process(#[from] RunError),
    #[error("scope I/O: {0}")]
    Io(#[from] io::Error),
}
use ScopeError as Error;

pub use crate::domain::Coverage;
pub struct Snapshot {
    dir: tempfile::TempDir,
    pub coverage: Coverage,
    files: BTreeMap<String, Entry>,
}
struct Entry {
    path: String,
    text: String,
    metadata: Option<Metadata>,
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
pub(crate) fn require_file(root: &File, path: &Path) -> Result<(), Error> {
    selection::validate(path)?;
    if !open_relative(root, path)?.metadata()?.is_file() {
        return Err(Error::Path);
    }
    Ok(())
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
    entry(path, data, Some(metadata))
}
fn entry(path: String, data: Vec<u8>, metadata: Option<Metadata>) -> Result<Entry, Error> {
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
    match language {
        Language::Rust => coverage.rust += 1,
        Language::Python => coverage.python += 1,
        Language::Typescript => coverage.typescript += 1,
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
    pub(crate) fn sources(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files
            .values()
            .map(|e| (e.path.as_str(), e.text.as_str()))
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
    capture_scoped(runner, root, paths, policy, None)
}
pub fn capture_scoped(
    runner: &dyn Runner,
    root: &Path,
    paths: &[PathBuf],
    policy: &Policy,
    scope: Option<GitScope<'_>>,
) -> Result<Snapshot, Error> {
    let root = root.canonicalize()?;
    let dir = File::open(&root)?;
    let selected = selection::resolve(runner, &root, &dir, paths, scope)?;
    let mut snap = Snapshot {
        dir: tempfile::tempdir()?,
        coverage: Coverage::default(),
        files: BTreeMap::new(),
    };
    stage_selected(&mut snap, selected, policy, |path, oid| match oid {
        Some(id) => entry(
            path,
            git::run(runner, &root, &["cat-file", "blob", &id])?,
            None,
        ),
        None => read(&dir, path),
    })?;
    verify_worktree(&snap, &dir)?;
    Ok(snap)
}
fn stage_selected(
    snap: &mut Snapshot,
    selected: git::Selection,
    policy: &Policy,
    load: impl Fn(String, Option<String>) -> Result<Entry, Error>,
) -> Result<(), Error> {
    let mut bytes = 0;
    for (path, oid) in selected {
        let Some(ext) = extension(&path, policy, &mut snap.coverage) else {
            continue;
        };
        let name = format!("f{:05}.{ext}", snap.files.len());
        let entry = load(path, oid)?;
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
        let Some(metadata) = &entry.metadata else {
            continue;
        };
        let file = open_relative(dir, Path::new(&entry.path))?;
        if !stable(metadata, &file.metadata()?) {
            return Err(Error::Changed);
        }
    }
    Ok(())
}
