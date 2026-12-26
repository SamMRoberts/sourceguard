use super::{Evidence, Kind, Record, ScanResult, Status};
use crate::application::storage;
use rusqlite::{Connection, params};

use std::{io, path::Path, time::SystemTime};
const ID: i32 = i32::from_be_bytes(*b"SGH1");
const SCHEMA: &str = "CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT,
    repo TEXT NOT NULL, data BLOB NOT NULL, checksum BLOB NOT NULL);";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) struct Store {
    db: Connection,
    repository: String,
}
impl Store {
    pub fn open(dir: &Path, root: &Path) -> Result<Self> {
        let file = storage::private_path(dir, root, "history.sqlite3")?;
        let db = storage::open(&file, ID, SCHEMA)?;
        let repository = super::digest(root.as_os_str().as_encoded_bytes());
        Ok(Self { db, repository })
    }
    pub fn save(
        &mut self,
        report: ScanResult,
        evidence: Evidence,
        commit: Option<String>,
        keep: u32,
    ) -> Result<Record> {
        if report.status == Status::Incomplete {
            return Err("cannot record incomplete scan".into());
        }
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO history(repo,data,checksum) VALUES (?1,X'',X'')",
            [&self.repository],
        )?;
        let id = tx.last_insert_rowid();
        let record = Record {
            id,
            repository: self.repository.clone(),
            commit,
            recorded_at: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_secs(),
            full: report
                .scope
                .as_ref()
                .is_some_and(|s| matches!(s.kind, Kind::Repository)),
            report,
            evidence,
        };
        let mut buf = io::Cursor::new(vec![0; storage::MAX_ENTRY]);
        serde_json::to_writer(&mut buf, &record)?;
        let data = &buf.get_ref()[..buf.position() as usize];
        tx.execute(
            "UPDATE history SET data=?1,checksum=?2 WHERE id=?3",
            params![data, storage::checksum(&id.to_be_bytes(), data), id],
        )?;
        tx.execute(
            "DELETE FROM history WHERE repo=?1 AND id NOT IN
            (SELECT id FROM history WHERE repo=?1 ORDER BY id DESC LIMIT ?2)",
            params![self.repository, keep],
        )?;
        tx.commit()?;
        Ok(record)
    }
    pub fn get(&self, id: i64) -> Result<Record> {
        let (data, checksum) = self.db.query_row(
            "SELECT data,checksum FROM history WHERE repo=?1 AND id=?2",
            params![self.repository, id],
            |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)),
        )?;
        if checksum != storage::checksum(&id.to_be_bytes(), &data) {
            return Err("corrupt history row".into());
        }
        let record: Record = serde_json::from_slice(&data)?;
        if record.repository != self.repository || record.id != id {
            return Err("wrong history identity".into());
        }
        Ok(record)
    }
    pub fn list(&self) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self
            .db
            .prepare("SELECT id FROM history WHERE repo=?1 ORDER BY id DESC")?;
        let rows = stmt.query_map([&self.repository], |r| r.get::<_, i64>(0))?;
        rows.map(|id| Ok(self.get(id?)?.summary())).collect()
    }
    pub fn delete(&self) -> Result<usize> {
        Ok(self
            .db
            .execute("DELETE FROM history WHERE repo=?1", [&self.repository])?)
    }
}
