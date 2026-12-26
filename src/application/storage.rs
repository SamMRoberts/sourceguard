use rusqlite::{Connection, OpenFlags, config::DbConfig, limits::Limit};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_DATABASE: u64 = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(super) const MAX_ENTRY: usize = 8 * 1024 * 1024;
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

pub(super) fn private_path(dir: &Path, root: &Path, name: &str) -> io::Result<PathBuf> {
    let meta = dir.symlink_metadata()?;
    let dir = dir.canonicalize()?;
    if !meta.is_dir() || !owned(&meta) || dir.starts_with(root.canonicalize()?) {
        return Err(io::Error::other(
            "expected private storage directory outside scan root",
        ));
    }
    let file = dir.join(name);
    for suffix in ["", "-journal", "-wal", "-shm"] {
        if !safe_file(&dir.join(format!("{name}{suffix}")))? {
            return Err(io::Error::other("unsafe database file"));
        }
    }
    Ok(file)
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
        return Err("oversize database".into());
    }
    Ok(new)
}

pub(super) fn open(path: &Path, application_id: i32, schema: &str) -> Result<Connection> {
    let new = create_private(path)?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    configure(&db)?;
    if new {
        db.execute_batch(schema)?;
        db.pragma_update(None, "application_id", application_id)?;
    } else if db.query_row("PRAGMA application_id", [], |row| row.get::<_, i32>(0))?
        != application_id
    {
        return Err("unrecognized database".into());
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

pub(super) fn checksum(key: &[u8], data: &[u8]) -> Vec<u8> {
    Sha256::new()
        .chain_update(key)
        .chain_update(data)
        .finalize()
        .to_vec()
}
