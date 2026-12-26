use super::{ScopeError as Error, open_relative};
use crate::analyzers::process::Runner;
use rustix::fs::{AtFlags, Dir, FileType, statat};
use std::{
    collections::BTreeSet,
    fs::File,
    io,
    path::{Component, Path, PathBuf},
};

pub(super) const MAX_ENTRIES: usize = 100_000;

pub fn git_root(root: &Path) -> Result<Option<PathBuf>, Error> {
    for dir in root.ancestors() {
        if dir.join(".git").try_exists()? {
            return Ok(Some(dir.into()));
        }
    }
    Ok(None)
}

fn git_paths(runner: &dyn Runner, root: &Path) -> Result<BTreeSet<String>, Error> {
    let deleted = git_list(runner, root, &["--deleted"])?;
    let mut all = git_list(
        runner,
        root,
        &["--cached", "--others", "--exclude-standard"],
    )?;
    all.retain(|p| !deleted.contains(p));
    Ok(all)
}

pub(super) fn git_list(
    runner: &dyn Runner,
    root: &Path,
    options: &[&str],
) -> Result<BTreeSet<String>, Error> {
    let mut args = vec!["ls-files", "-z"];
    args.extend_from_slice(options);
    args.extend(["--", "."]);
    parse_paths(&super::git::run(runner, root, &args)?)
}

fn parse_paths(data: &[u8]) -> Result<BTreeSet<String>, Error> {
    let paths = std::str::from_utf8(data).map_err(|_| Error::Path)?;
    if !paths.is_empty() && !paths.ends_with('\0') {
        return Err(Error::Git);
    }
    let mut result = BTreeSet::new();
    for path in paths.split_terminator('\0') {
        validate(Path::new(path))?;
        result.insert(path.into());
        if result.len() > MAX_ENTRIES {
            return Err(Error::Limit);
        }
    }
    Ok(result)
}

fn walk(root: &File) -> Result<BTreeSet<String>, Error> {
    let mut pending = vec![PathBuf::new()];
    let mut paths = BTreeSet::new();
    let mut count = 0;
    while let Some(path) = pending.pop() {
        let dir = open_relative(root, &path)?;
        for name in entries(&dir)? {
            let name = name?;
            count += 1;
            if count > MAX_ENTRIES {
                return Err(Error::Limit);
            }
            let child = path.join(&name);
            if is_dir(&dir, &name)? {
                pending.push(child);
            } else {
                paths.insert(child.to_str().ok_or(Error::Path)?.into());
            }
        }
    }
    Ok(paths)
}
fn is_dir(dir: &File, name: &str) -> io::Result<bool> {
    let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(FileType::from_raw_mode(stat.st_mode) == FileType::Directory)
}
pub(super) fn validate(path: &Path) -> Result<(), Error> {
    if path.as_os_str().is_empty() || path.to_str().is_none() {
        return Err(Error::Path);
    }
    for part in path.components() {
        match part {
            Component::CurDir => (),
            Component::Normal(name) if name != ".git" => (),
            _ => return Err(Error::Path),
        }
    }
    Ok(())
}

pub(super) fn resolve(
    runner: &dyn Runner,
    root: &Path,
    dir: &File,
    paths: &[PathBuf],
    scope: Option<super::GitScope<'_>>,
) -> Result<super::git::Selection, Error> {
    Ok(match scope {
        Some(_) if !paths.is_empty() => return Err(Error::Path),
        Some(mode) => super::git::select(runner, root, mode)?,
        None => select(runner, root, dir, paths)?
            .into_iter()
            .map(|name| (name, None))
            .collect(),
    })
}

fn select(
    runner: &dyn Runner,
    root: &Path,
    dir: &File,
    paths: &[PathBuf],
) -> Result<BTreeSet<String>, Error> {
    let mut requested = Vec::new();
    for path in paths {
        validate(path)?;
        let relative: PathBuf = path
            .components()
            .filter(|c| *c != Component::CurDir)
            .collect();
        open_relative(dir, &relative)?;
        requested.push(relative);
    }
    let mut all = if git_root(root)?.is_some() {
        git_paths(runner, root)?
    } else {
        walk(dir)?
    };
    if !requested.is_empty() {
        all.retain(|p| requested.iter().any(|r| Path::new(p).starts_with(r)));
    }
    Ok(all)
}

fn entries(dir: &File) -> Result<impl Iterator<Item = Result<String, Error>>, Error> {
    let entries = Dir::read_from(dir).map_err(io::Error::from)?;
    Ok(entries.filter_map(|entry| {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => return Some(Err(io::Error::from(e).into())),
        };
        match entry.file_name().to_str() {
            Ok("." | ".." | ".git") => None,
            Ok(name) => Some(Ok(name.to_owned())),
            Err(_) => Some(Err(Error::Path)),
        }
    }))
}
#[test]
fn git_output_is_nul_terminated_utf8() {
    for data in [b"x\xff.rs\0".as_slice(), b"partial.rs", b"../x.rs\0"] {
        assert!(parse_paths(data).is_err());
    }
}
