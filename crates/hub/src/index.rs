//! SQLite index in `hub-data` (rebuildable cache, spec/architecture/data-model.md).
//! v1 tables: repos + meta. Sessions/tokens come in phase 4.

use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

pub struct Index {
    conn: Mutex<Connection>,
}

pub struct RepoRow {
    pub alias: String,
    pub rid: String,
    pub visibility: String,
    pub ci_enabled: bool,
    pub head: Option<String>,
}

impl Index {
    pub fn open(path: &Path) -> Result<Index> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
            CREATE TABLE IF NOT EXISTS repos (
                alias TEXT PRIMARY KEY,
                rid TEXT NOT NULL,
                visibility TEXT NOT NULL,
                ci_enabled INTEGER NOT NULL DEFAULT 0,
                head TEXT
            );
            CREATE TABLE IF NOT EXISTS challenges (
                nonce TEXT PRIMARY KEY, did TEXT NOT NULL, expires INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY, did TEXT NOT NULL, created INTEGER NOT NULL
            );
            "#,
        )?;
        Ok(Index { conn: Mutex::new(conn) })
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Replace the repos table from the reconciled config (transactional).
    pub fn replace_repos(&self, repos: &[RepoRow]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM repos", [])?;
        for r in repos {
            tx.execute(
                "INSERT INTO repos(alias, rid, visibility, ci_enabled, head) VALUES (?1,?2,?3,?4,?5)",
                params![r.alias, r.rid, r.visibility, r.ci_enabled as i32, r.head],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn repos(&self) -> Result<Vec<RepoRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT alias, rid, visibility, ci_enabled, head FROM repos ORDER BY alias",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(RepoRow {
                    alias: r.get(0)?,
                    rid: r.get(1)?,
                    visibility: r.get(2)?,
                    ci_enabled: r.get::<_, i32>(3)? != 0,
                    head: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

use rusqlite::OptionalExtension;

impl Index {
    pub fn store_challenge(&self, nonce: &str, did: &str, expires: u64) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO challenges(nonce, did, expires) VALUES (?1,?2,?3)",
            params![nonce, did, expires as i64],
        )?;
        Ok(())
    }

    /// Take (and delete) a challenge — single use.
    pub fn take_challenge(&self, nonce: &str) -> Result<Option<(String, u64)>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT did, expires FROM challenges WHERE nonce=?1",
                params![nonce],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)),
            )
            .optional()?;
        if row.is_some() {
            conn.execute("DELETE FROM challenges WHERE nonce=?1", params![nonce])?;
        }
        Ok(row)
    }

    pub fn store_session(&self, id: &str, did: &str) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        self.conn.lock().unwrap().execute(
            "INSERT INTO sessions(id, did, created) VALUES (?1,?2,?3)",
            params![id, did, now],
        )?;
        Ok(())
    }

    pub fn session_did(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT did FROM sessions WHERE id=?1", params![id], |r| r.get(0))
            .optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repos_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let idx = Index::open(&tmp.path().join("index.db")).unwrap();
        idx.replace_repos(&[RepoRow {
            alias: "tools/demo".into(),
            rid: "rad:z4Demo".into(),
            visibility: "public".into(),
            ci_enabled: true,
            head: Some("abc".into()),
        }])
        .unwrap();
        let repos = idx.repos().unwrap();
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].alias, "tools/demo");
        assert!(repos[0].ci_enabled);
        idx.set_meta("config_head", "abc").unwrap();
        assert_eq!(idx.get_meta("config_head").unwrap().as_deref(), Some("abc"));
    }
}
