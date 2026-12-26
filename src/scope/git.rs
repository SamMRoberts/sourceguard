//! Bind changed paths to worktree reads or immutable object IDs.
use super::{ScopeError as Error, selection};
use crate::analyzers::process::Runner;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy)]
pub enum GitScope<'a> {
    Changed,
    Staged,
    Base(&'a str),
}
pub(super) type Selection = BTreeMap<String, Option<String>>;

pub(super) fn run(runner: &dyn Runner, root: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .ok_or(Error::Git)?;
    let mut command = vec![
        "--no-optional-locks",
        "--no-replace-objects",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "protocol.allow=never",
    ];
    command.extend_from_slice(args);
    let out = runner.run(&git, &command, root)?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err(Error::Git);
    }
    Ok(out.stdout)
}

struct Git<'a> {
    runner: &'a dyn Runner,
    root: &'a Path,
}
impl Git<'_> {
    fn oid(&self, args: &[&str]) -> Result<String, Error> {
        let data = run(self.runner, self.root, args).map_err(|e| match e {
            Error::Git => Error::History,
            _ => e,
        })?;
        valid_oid(std::str::from_utf8(&data).map_err(|_| Error::Git)?.trim())
    }
    fn base(&self, reference: &str) -> Result<Selection, Error> {
        if run(
            self.runner,
            self.root,
            &["rev-parse", "--is-shallow-repository"],
        )?
        .trim_ascii()
            != b"false"
        {
            return Err(Error::History);
        }
        let commit = |name: &str| {
            self.oid(&[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{name}^{{commit}}"),
            ])
        };
        let head = commit("HEAD")?;
        let base = commit(reference)?;
        let common = self.oid(&["merge-base", "--all", &base, &head])?;
        self.diff(&["diff", &common, &head])
    }
    fn diff(&self, command: &[&str]) -> Result<Selection, Error> {
        let mut args = command.to_vec();
        args.extend([
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--ignore-submodules=all",
            "--relative",
            "--raw",
            "--no-abbrev",
            "-z",
            "--",
            ".",
        ]);
        let bytes = run(self.runner, self.root, &args)?;
        parse_diff(&bytes)
    }
    fn reject_filters(&self) -> Result<(), Error> {
        let keys = run(
            self.runner,
            self.root,
            &["config", "--null", "--name-only", "--list", "--includes"],
        )?;
        let keys = std::str::from_utf8(&keys).map_err(|_| Error::Git)?;
        if keys.split_terminator('\0').any(|key| {
            key.starts_with("filter.") && (key.ends_with(".clean") || key.ends_with(".process"))
        }) {
            return Err(Error::Filter);
        }
        Ok(())
    }
    fn changed(&self) -> Result<Selection, Error> {
        self.reject_filters()?;
        let mut files = self.diff(&["diff", "--cached"])?;
        files.extend(self.diff(&["diff"])?);
        let others =
            selection::git_list(self.runner, self.root, &["--others", "--exclude-standard"])?;
        files.extend(others.into_iter().map(|name| (name, None)));
        let deleted = selection::git_list(self.runner, self.root, &["--deleted"])?;
        files.retain(|name, oid| {
            *oid = None;
            !deleted.contains(name)
        });
        Ok(files)
    }
}

pub(super) fn select(
    runner: &dyn Runner,
    root: &Path,
    scope: GitScope<'_>,
) -> Result<Selection, Error> {
    if selection::git_root(root)?.is_none() {
        return Err(Error::Git);
    }
    let git = Git { runner, root };
    let files = match scope {
        GitScope::Changed => git.changed()?,
        GitScope::Staged => git.diff(&["diff", "--cached"])?,
        GitScope::Base(reference) => git.base(reference)?,
    };
    if files.len() > selection::MAX_ENTRIES {
        return Err(Error::Limit);
    }
    Ok(files)
}

pub(crate) fn head(runner: &dyn Runner, root: &Path) -> Result<Option<String>, Error> {
    if selection::git_root(root)?.is_none() {
        return Ok(None);
    }
    Git { runner, root }
        .oid(&["rev-parse", "--verify", "HEAD^{commit}"])
        .map(Some)
}
fn valid_oid(value: &str) -> Result<String, Error> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Git);
    }
    Ok(value.into())
}
fn parse_diff(data: &[u8]) -> Result<Selection, Error> {
    let text = std::str::from_utf8(data).map_err(|_| Error::Path)?;
    if !text.is_empty() && !text.ends_with('\0') {
        return Err(Error::Git);
    }
    let mut fields = text.split_terminator('\0');
    let mut files = Selection::new();
    while let Some(header) = fields.next() {
        let name = fields.next().ok_or(Error::Git)?;
        selection::validate(Path::new(name))?;
        if let Some(oid) = destination(header)? {
            files.insert(name.into(), Some(oid));
        }
        if files.len() > selection::MAX_ENTRIES {
            return Err(Error::Limit);
        }
    }
    Ok(files)
}
fn destination(header: &str) -> Result<Option<String>, Error> {
    let fields: Vec<_> = header
        .strip_prefix(':')
        .ok_or(Error::Git)?
        .split(' ')
        .collect();
    match fields.as_slice() {
        [_, _, _, _, "D"] | [_, "160000", _, _, _] => Ok(None),
        [_, "100644" | "100755", _, oid, "A" | "M" | "T"] => Ok(Some(valid_oid(oid)?)),
        [_, "120000", _, _, _] => Err(Error::Path),
        _ => Err(Error::Git),
    }
}
