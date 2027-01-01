//! What this program must still know after a crash. A run is noted before it is started, so it is never started twice.
use std::{fs, path::Path};

use fan_protocol::{Part, Report};
use redb::{Database, Durability, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Serialize, de::DeserializeOwned};

use crate::setup::{Res, random_hex, text};

/// How a run is, without its parts.
const RUNS: TableDefinition<&str, &str> = TableDefinition::new("runs");
/// The parts the gateway has not confirmed yet.
const PARTS: TableDefinition<(&str, i64), &str> = TableDefinition::new("parts");
const NOTES: TableDefinition<&str, &str> = TableDefinition::new("notes");

pub struct Journal {
    db: Database,
    /// A new one means that the old notes are lost.
    pub id: String,
}

impl Journal {
    /// Only one program can have it open. Notes that cannot be read are put aside: the gateway learns it by the new id.
    pub fn open(data: &Path) -> Res<Self> {
        let file = data.join("journal.redb");
        let db = match Database::create(&file) {
            Ok(db) => db,
            Err(redb::DatabaseError::DatabaseAlreadyOpen) => return Err("电脑端已经在运行了".into()),
            Err(error) => {
                tracing::error!("the notes cannot be read and are put aside: {error}");
                fs::rename(&file, data.join(format!("journal-broken-{}.redb", random_hex(4)?))).map_err(text)?;
                Database::create(&file).map_err(text)?
            }
        };
        let tx = db.begin_write().map_err(text)?;
        tx.open_table(RUNS).map_err(text)?;
        tx.open_table(PARTS).map_err(text)?;
        tx.open_table(NOTES).map_err(text)?;
        tx.commit().map_err(text)?;
        let mut journal = Self { db, id: String::new() };
        journal.id = match journal.note("id")? {
            Some(id) => id,
            None => {
                let id = random_hex(16)?;
                journal.set_note("id", &id)?;
                id
            }
        };
        Ok(journal)
    }

    pub fn note<T: DeserializeOwned>(&self, key: &str) -> Res<Option<T>> {
        let tx = self.db.begin_read().map_err(text)?;
        let table = tx.open_table(NOTES).map_err(text)?;
        // What an older version wrote differently counts as not there.
        Ok(table.get(key).map_err(text)?.and_then(|v| serde_json::from_str(v.value()).ok()))
    }
    pub fn set_note<T: Serialize>(&self, key: &str, value: &T) -> Res<()> {
        let tx = self.db.begin_write().map_err(text)?;
        tx.open_table(NOTES).map_err(text)?.insert(key, serde_json::to_string(value).map_err(text)?.as_str()).map_err(text)?;
        tx.commit().map_err(text)
    }

    /// `at_once`: on the disk before this returns. Growing text may be lost in a power cut, and the run with it.
    pub fn keep(&self, head: &Report, changed: &[Part], at_once: bool) -> Res<()> {
        let mut tx = self.db.begin_write().map_err(text)?;
        tx.set_durability(if at_once { Durability::Immediate } else { Durability::None }).map_err(text)?;
        {
            let id = head.run_id.as_str();
            tx.open_table(RUNS).map_err(text)?.insert(id, serde_json::to_string(head).map_err(text)?.as_str()).map_err(text)?;
            let mut parts = tx.open_table(PARTS).map_err(text)?;
            for part in changed {
                parts.insert((id, part.pos), serde_json::to_string(part).map_err(text)?.as_str()).map_err(text)?;
            }
        }
        tx.commit().map_err(text)
    }
    /// The gateway has these.
    pub fn confirmed(&self, run_id: &str, parts: &[i64]) -> Res<()> {
        let mut tx = self.db.begin_write().map_err(text)?;
        tx.set_durability(Durability::None).map_err(text)?;
        {
            let mut table = tx.open_table(PARTS).map_err(text)?;
            for pos in parts {
                table.remove((run_id, *pos)).map_err(text)?;
            }
        }
        tx.commit().map_err(text)
    }
    pub fn forget(&self, run_id: &str) -> Res<()> {
        let tx = self.db.begin_write().map_err(text)?;
        {
            tx.open_table(RUNS).map_err(text)?.remove(run_id).map_err(text)?;
            let mut parts = tx.open_table(PARTS).map_err(text)?;
            parts.retain_in((run_id, i64::MIN)..=(run_id, i64::MAX), |_, _| false).map_err(text)?;
        }
        tx.commit().map_err(text)
    }
    /// Every run with the parts that are not confirmed.
    pub fn runs(&self) -> Res<Vec<Report>> {
        let tx = self.db.begin_read().map_err(text)?;
        let (runs, parts) = (tx.open_table(RUNS).map_err(text)?, tx.open_table(PARTS).map_err(text)?);
        let mut out = Vec::new();
        for row in runs.iter().map_err(text)? {
            let (id, value) = row.map_err(text)?;
            let mut report: Report = match serde_json::from_str(value.value()) {
                Ok(report) => report,
                Err(error) => {
                    tracing::error!("the notes of run {} cannot be read: {error}", id.value());
                    continue;
                }
            };
            for row in parts.range((id.value(), i64::MIN)..=(id.value(), i64::MAX)).map_err(text)? {
                report.parts.extend(serde_json::from_str::<Part>(row.map_err(text)?.1.value()).ok());
            }
            out.push(report);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use fan_protocol::{Body, RunState};

    use super::*;

    #[test]
    fn notes_survive() {
        let data = std::env::temp_dir().join(format!("fan-journal-{}", random_hex(4).unwrap()));
        fs::create_dir_all(&data).unwrap();
        let journal = Journal::open(&data).unwrap();
        assert!(Journal::open(&data).is_err(), "only one at a time");
        let report = |id: &str| Report {
            run_id: id.into(),
            ver: 1,
            state: RunState::Running,
            reason: None,
            detail: None,
            native_id: None,
            accepted: vec![],
            parts: vec![],
            usage: None,
            branch: None,
            shared: None,
            inventory: None,
            title: None,
            model: None,
            made: None,
        };
        let part = |pos, text: &str| Part { pos, ver: 1, body: Body::Text { text: text.into() } };
        journal.keep(&report("r1"), &[part(0, "a"), part(1, "b")], true).unwrap();
        journal.keep(&report("r2"), &[part(0, "c")], true).unwrap();
        journal.confirmed("r1", &[0]).unwrap();
        journal.forget("r2").unwrap();
        let id = journal.id.clone();
        drop(journal);
        let journal = Journal::open(&data).unwrap();
        let runs = journal.runs().unwrap();
        assert!(journal.id == id && runs.len() == 1 && runs[0].parts == [part(1, "b")]);
        drop(journal);
        // Broken notes begin anew under another id.
        fs::write(data.join("journal.redb"), "nonsense").unwrap();
        assert_ne!(Journal::open(&data).unwrap().id, id);
        fs::remove_dir_all(data).unwrap();
    }
}
