//! Local match storage: SQLite index plus the raw match JSON (gzip) for every saved match.
//!
//! Layout (default `%APPDATA%\ValorantTracker`, override with `VT_DATA_DIR`):
//!   tracker.db            one row per (account, match) with your stats
//!   matches/<id>.json.gz  Riot's full match details, kept for later analysis

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

/// One of your matches, as listed in the History tab.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SavedMatch {
    pub match_id: String,
    /// Unix milliseconds.
    pub started_at: i64,
    pub map_id: Option<String>,
    pub queue_id: Option<String>,
    pub agent_id: Option<String>,
    /// "win", "loss" or "draw"
    pub result: String,
    pub rounds_won: i64,
    pub rounds_lost: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub score: i64,
    pub rounds: i64,
    pub headshots: i64,
    pub bodyshots: i64,
    pub legshots: i64,
    pub party_size: i64,
    pub rr_change: Option<i64>,
    pub tier_after: Option<i64>,
}

pub struct Store {
    conn: Mutex<Connection>,
    dir: Mutex<PathBuf>,
}

const SCHEMA: &str = "PRAGMA journal_mode = WAL;
     CREATE TABLE IF NOT EXISTS matches (
         owner        TEXT NOT NULL,
         match_id     TEXT NOT NULL,
         started_at   INTEGER NOT NULL,
         map_id       TEXT,
         queue_id     TEXT,
         agent_id     TEXT,
         result       TEXT NOT NULL,
         rounds_won   INTEGER NOT NULL,
         rounds_lost  INTEGER NOT NULL,
         kills        INTEGER NOT NULL,
         deaths       INTEGER NOT NULL,
         assists      INTEGER NOT NULL,
         score        INTEGER NOT NULL,
         rounds       INTEGER NOT NULL,
         headshots    INTEGER NOT NULL,
         bodyshots    INTEGER NOT NULL,
         legshots     INTEGER NOT NULL,
         party_size   INTEGER NOT NULL,
         rr_change    INTEGER,
         tier_after   INTEGER,
         saved_at     INTEGER NOT NULL,
         PRIMARY KEY (owner, match_id)
     );
     CREATE INDEX IF NOT EXISTS matches_by_time ON matches(owner, started_at DESC);";

fn open_db(dir: &Path) -> Result<Connection> {
    std::fs::create_dir_all(dir.join("matches")).with_context(|| format!("creating {}", dir.display()))?;
    let conn = Connection::open(dir.join("tracker.db"))?;
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

impl Store {
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("VT_DATA_DIR") {
            return PathBuf::from(dir);
        }
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ValorantTracker")
    }

    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self { conn: Mutex::new(open_db(dir)?), dir: Mutex::new(dir.to_path_buf()) })
    }

    pub fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap().clone()
    }

    /// Switches to `new_dir`. With `move_existing`, saved matches are merged into the new
    /// folder (anything already there is kept) and removed from the old one.
    pub fn relocate(&self, new_dir: &Path, move_existing: bool) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let mut dir = self.dir.lock().unwrap();
        let old_dir = dir.clone();
        if old_dir == new_dir {
            return Ok(());
        }
        let new_conn = open_db(new_dir)?;
        if move_existing {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            let old_db = old_dir.join("tracker.db").display().to_string();
            new_conn.execute("ATTACH DATABASE ?1 AS old", params![old_db])?;
            new_conn.execute_batch("INSERT OR IGNORE INTO matches SELECT * FROM old.matches; DETACH DATABASE old;")?;
            for entry in std::fs::read_dir(old_dir.join("matches"))? {
                let entry = entry?;
                let target = new_dir.join("matches").join(entry.file_name());
                if !target.exists() {
                    std::fs::copy(entry.path(), &target)?;
                }
            }
        }
        // Swap first, so the old database is closed before its files are removed.
        *conn = new_conn;
        *dir = new_dir.to_path_buf();
        if move_existing {
            let _ = std::fs::remove_dir_all(old_dir.join("matches"));
            for f in ["tracker.db", "tracker.db-wal", "tracker.db-shm"] {
                let _ = std::fs::remove_file(old_dir.join(f));
            }
        }
        Ok(())
    }

    fn raw_path(&self, match_id: &str) -> PathBuf {
        // Match IDs are UUIDs; keep only safe characters anyway.
        let safe: String = match_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        self.dir().join("matches").join(format!("{safe}.json.gz"))
    }

    pub fn has(&self, owner: &str, match_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row("SELECT 1 FROM matches WHERE owner = ?1 AND match_id = ?2", params![owner, match_id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Writes the raw match file, then the index row (so a row never points at a missing file).
    pub fn save(&self, owner: &str, raw: &Value, m: &SavedMatch) -> Result<()> {
        let path = self.raw_path(&m.match_id);
        if !path.exists() {
            let tmp = path.with_extension("tmp");
            let mut gz = GzEncoder::new(std::fs::File::create(&tmp)?, Compression::default());
            gz.write_all(&serde_json::to_vec(raw)?)?;
            gz.finish()?;
            std::fs::rename(&tmp, &path)?;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis() as i64;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO matches VALUES
             (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            params![
                owner, m.match_id, m.started_at, m.map_id, m.queue_id, m.agent_id, m.result, m.rounds_won,
                m.rounds_lost, m.kills, m.deaths, m.assists, m.score, m.rounds, m.headshots, m.bodyshots,
                m.legshots, m.party_size, m.rr_change, m.tier_after, now
            ],
        )?;
        Ok(())
    }

    /// All saved matches for an account, newest first.
    pub fn list(&self, owner: &str) -> Result<Vec<SavedMatch>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT match_id, started_at, map_id, queue_id, agent_id, result, rounds_won, rounds_lost, kills,
                    deaths, assists, score, rounds, headshots, bodyshots, legshots, party_size, rr_change, tier_after
             FROM matches WHERE owner = ?1 ORDER BY started_at DESC",
        )?;
        let rows = stmt.query_map(params![owner], |r| {
            Ok(SavedMatch {
                match_id: r.get(0)?,
                started_at: r.get(1)?,
                map_id: r.get(2)?,
                queue_id: r.get(3)?,
                agent_id: r.get(4)?,
                result: r.get(5)?,
                rounds_won: r.get(6)?,
                rounds_lost: r.get(7)?,
                kills: r.get(8)?,
                deaths: r.get(9)?,
                assists: r.get(10)?,
                score: r.get(11)?,
                rounds: r.get(12)?,
                headshots: r.get(13)?,
                bodyshots: r.get(14)?,
                legshots: r.get(15)?,
                party_size: r.get(16)?,
                rr_change: r.get(17)?,
                tier_after: r.get(18)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The account with the most recently played saved match (used when the game is closed).
    pub fn last_owner(&self) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row("SELECT owner FROM matches ORDER BY started_at DESC LIMIT 1", [], |r| r.get(0))
            .optional()?)
    }

    /// Riot's full match details for a saved match.
    pub fn load_raw(&self, match_id: &str) -> Result<Value> {
        let mut s = String::new();
        GzDecoder::new(std::fs::File::open(self.raw_path(match_id))?).read_to_string(&mut s)?;
        Ok(serde_json::from_str(&s)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(id: &str, at: i64) -> SavedMatch {
        SavedMatch {
            match_id: id.into(),
            started_at: at,
            map_id: Some("/Game/Maps/Ascent/Ascent".into()),
            queue_id: Some("competitive".into()),
            agent_id: None,
            result: "win".into(),
            rounds_won: 13,
            rounds_lost: 7,
            kills: 20,
            deaths: 10,
            assists: 5,
            score: 5000,
            rounds: 20,
            headshots: 10,
            bodyshots: 20,
            legshots: 2,
            party_size: 1,
            rr_change: Some(18),
            tier_after: Some(18),
        }
    }

    #[test]
    fn saves_lists_and_reloads() {
        let dir = std::env::temp_dir().join(format!("vt-store-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        store.save("me", &json!({"matchInfo": {"matchId": "a"}}), &sample("a", 1)).unwrap();
        store.save("me", &json!({"matchInfo": {"matchId": "b"}}), &sample("b", 2)).unwrap();
        assert!(store.has("me", "a").unwrap());
        assert!(!store.has("other", "a").unwrap());
        let list = store.list("me").unwrap();
        assert_eq!(list.iter().map(|m| m.match_id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(store.load_raw("a").unwrap()["matchInfo"]["matchId"], "a");
        assert_eq!(store.last_owner().unwrap().as_deref(), Some("me"));
        // Move to a new folder that already holds another match: both survive.
        let dir2 = dir.with_extension("moved");
        let _ = std::fs::remove_dir_all(&dir2);
        let other = Store::open(&dir2).unwrap();
        other.save("me", &json!({}), &sample("c", 3)).unwrap();
        drop(other);
        store.relocate(&dir2, true).unwrap();
        assert_eq!(store.list("me").unwrap().len(), 3);
        assert_eq!(store.load_raw("a").unwrap()["matchInfo"]["matchId"], "a");
        assert!(!dir.join("matches").exists());
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::remove_dir_all(&dir2).unwrap();
    }
}
