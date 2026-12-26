//! Optional, private cache of complete analyzer observations only.
use super::{Detailed, DispatchError, Policy, Request, Snapshot, Versions};
use rusqlite::{Connection, OpenFlags, OptionalExtension, config::DbConfig, limits::Limit, params};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

const DATABASE: &str = "sourceguard.sqlite3";
const MAX_ENTRY: usize = 8 * 1024 * 1024;
const MAX_DATABASE: u64 = 64 * 1024 * 1024;
pub(super) const SCHEMA: u32 = 1;
const APPLICATION_ID: i32 = i32::from_be_bytes(*b"SGC1");
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) struct Cache {
    file: PathBuf,
    pub status: &'static str,
}

fn owned(meta: &fs::Metadata) -> bool {
    meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o077 == 0
}

fn safe_file(file: &Path) -> io::Result<bool> {
    match file.symlink_metadata() {
        Ok(m) => Ok(m.is_file() && m.nlink() == 1 && owned(&m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

impl Cache {
    pub fn new(dir: &Path, root: &Path) -> io::Result<Self> {
        let meta = dir.symlink_metadata()?;
        let dir = dir.canonicalize()?;
        if !meta.is_dir() || !owned(&meta) || dir.starts_with(root.canonicalize()?) {
            return Err(io::Error::other(
                "expected private cache directory outside scan root",
            ));
        }
        let file = dir.join(DATABASE);
        for suffix in ["", "-journal", "-wal", "-shm"] {
            if !safe_file(&dir.join(format!("{DATABASE}{suffix}")))? {
                return Err(io::Error::other("unsafe cache file"));
            }
        }
        Ok(Self {
            file,
            status: "unused",
        })
    }

    pub(super) fn run(
        &mut self,
        snap: &Snapshot,
        key: Result<Vec<u8>>,
        fresh: impl FnOnce() -> std::result::Result<Detailed, DispatchError>,
    ) -> std::result::Result<Detailed, DispatchError> {
        let Ok((mut db, key, hit)) = key.and_then(|key| {
            let db = open(&self.file)?;
            let hit = lookup(&db, &key)?;
            Ok((db, key, hit))
        }) else {
            self.status = "unavailable or corrupt, scanning fresh";
            return fresh();
        };
        if let Some(value) = hit {
            snap.verify()?;
            self.status = "hit";
            return Ok(value);
        }
        self.status = "miss";
        let result = fresh()?;
        if store(&mut db, &key, &result).is_err() {
            self.status = "miss, unable to store";
        }
        Ok(result)
    }
}

fn create_private(path: &Path) -> Result<bool> {
    let new = match File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e.into()),
    };
    if path.metadata()?.len() > MAX_DATABASE {
        return Err("oversize cache".into());
    }
    Ok(new)
}

fn open(path: &Path) -> Result<Connection> {
    let new = create_private(path)?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    configure(&db)?;
    if new {
        db.execute_batch("CREATE TABLE observations (key BLOB UNIQUE NOT NULL, data BLOB NOT NULL, checksum BLOB NOT NULL);")?;
        db.pragma_update(None, "application_id", APPLICATION_ID)?;
    } else if db.query_row("PRAGMA application_id", [], |row| row.get::<_, i32>(0))?
        != APPLICATION_ID
    {
        return Err("unrecognized cache".into());
    }
    Ok(db)
}

fn configure(db: &Connection) -> Result<()> {
    db.busy_timeout(Duration::from_millis(75))?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_ENTRY as i32 + 1024)?;
    db.execute_batch("PRAGMA max_page_count=16384;")?;
    Ok(())
}

fn checksum(key: &[u8], data: &[u8]) -> Vec<u8> {
    Sha256::new()
        .chain_update(key)
        .chain_update(data)
        .finalize()
        .to_vec()
}

fn lookup(db: &Connection, key: &[u8]) -> Result<Option<Detailed>> {
    let row = db
        .query_row(
            "SELECT data,checksum FROM observations WHERE key=?1",
            [key],
            |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
        )
        .optional()?;
    let Some((data, expected)) = row else {
        return Ok(None);
    };
    if checksum(key, &data) != expected {
        return Err("cache checksum mismatch".into());
    }
    Ok(Some(serde_json::from_slice(&data)?))
}

fn store(db: &mut Connection, key: &[u8], result: &Detailed) -> Result<()> {
    let mut buf = vec![0; MAX_ENTRY];
    let mut writer = io::Cursor::new(buf.as_mut_slice());
    serde_json::to_writer(&mut writer, result)?;
    let size = writer.position() as usize;
    let data = &buf[..size];
    let tx = db.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO observations VALUES (?1,?2,?3)",
        params![key, data, checksum(key, data)],
    )?;
    tx.execute(
        "DELETE FROM observations WHERE rowid NOT IN
         (SELECT rowid FROM observations ORDER BY rowid DESC LIMIT 4)",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

pub(super) fn key(
    snap: &Snapshot,
    request: &Request<'_>,
    policy: &Policy,
    versions: &Versions,
    yaml: &str,
    schema: u32,
) -> Result<Vec<u8>> {
    let mut hash = Sha256::new();
    let owners = policy
        .rules
        .keys()
        .map(|id| crate::packs::owner(*id))
        .collect::<Vec<_>>();
    let header = serde_json::to_vec(&(
        schema,
        env!("CARGO_PKG_VERSION"),
        include_str!("../../docs/report-v1.schema.json"),
        include_str!("../analyzers/complexipy.py"),
        request.category,
        request.profile,
        policy,
        versions,
        owners,
        yaml,
    ))?;
    hash.update(Sha256::digest(header));
    for (path, text) in snap.sources() {
        hash.update(Sha256::digest(path));
        hash.update(Sha256::digest(text));
    }
    Ok(hash.finalize().to_vec())
}

#[test]
fn key_binds_tool_versions_rule_releases_and_schema() {
    use crate::{
        analyzers::{Tools, process::Process},
        config,
        domain::Category,
        scope,
    };
    let root = tempfile::tempdir().unwrap();
    let request = Request {
        root: root.path(),
        config: Path::new("sourceguard.yml"),
        paths: &[],
        profile: "local",
        category: Category::All,
    };
    let mut policy = config::parse(config::DEFAULT).unwrap();
    let runner = Process::default();
    let snap = scope::capture(&runner, request.root, &[], &policy).unwrap();
    let mut versions = Tools::discover(&runner).unwrap().versions;
    let original = key(&snap, &request, &policy, &versions, "yaml", SCHEMA).unwrap();
    assert_ne!(
        original,
        key(&snap, &request, &policy, &versions, "yaml", SCHEMA + 1).unwrap()
    );
    assert_ne!(
        original,
        key(&snap, &request, &policy, &versions, "changed", SCHEMA).unwrap()
    );
    versions.lizard.push('x');
    assert_ne!(
        original,
        key(&snap, &request, &policy, &versions, "yaml", SCHEMA).unwrap()
    );
    versions.lizard.pop();
    policy.rule_packs[0] = "common@2.0.0".into();
    assert_ne!(
        original,
        key(&snap, &request, &policy, &versions, "yaml", SCHEMA).unwrap()
    );
}
