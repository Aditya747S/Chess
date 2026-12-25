//! `analysis-projects.sqlite` access matching v0.3.3 (`src-tauri/src/analysis_projects.rs`).
//!
//! Writes use the current schema (`journal_mode=WAL`, `foreign_keys=ON`),
//! create missing tables/indexes, and apply additive evaluation-column
//! migrations. Before changing an existing file, a consistent snapshot is
//! copied to `<file>.previous` (`VACUUM INTO` + atomic replace). Read-only
//! access preserves the file and its `-wal`/`-shm` sidecars.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::atomic::{backup_path, parent_dir, write_backup_copy};
use crate::{DbError, Result};

pub const ANALYSIS_PROJECTS_FILE: &str = "analysis-projects.sqlite";

const PRAGMAS: &str = "
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects(
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS evaluations(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    position_key TEXT NOT NULL,
    fen TEXT NOT NULL,
    path TEXT NOT NULL,
    ply INTEGER NOT NULL,
    engine TEXT NOT NULL,
    san_moves TEXT NOT NULL,
    score INTEGER,
    depth INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    score_type TEXT,
    mate INTEGER,
    wdl TEXT,
    uci_moves TEXT,
    nodes REAL,
    nps REAL,
    seldepth INTEGER,
    multipv INTEGER,
    UNIQUE(project_id, position_key, engine, path)
);
CREATE INDEX IF NOT EXISTS idx_evaluations_project_position
    ON evaluations(project_id, position_key);
";

/// Columns added after the first release; older databases get them by ALTER.
const EXTRA_COLUMNS: &[(&str, &str)] = &[
    ("score_type", "TEXT"),
    ("mate", "INTEGER"),
    ("wdl", "TEXT"),
    ("uci_moves", "TEXT"),
    ("nodes", "REAL"),
    ("nps", "REAL"),
    ("seldepth", "INTEGER"),
    ("multipv", "INTEGER"),
];

const SUMMARY_SQL: &str = "SELECT p.id, p.name, p.updated_at,
        (SELECT COUNT(*) FROM evaluations e WHERE e.project_id = p.id)
     FROM projects p";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    /// Milliseconds since the Unix epoch.
    pub updated_at: f64,
    pub evaluations: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredEvaluation {
    pub position_key: String,
    pub fen: String,
    pub path: Vec<String>,
    pub ply: u32,
    pub engine: String,
    pub san_moves: Vec<String>,
    pub score: Option<i32>,
    pub depth: u32,
    pub created_at: f64,
    pub score_type: Option<String>,
    pub mate: Option<i32>,
    pub wdl: Option<Vec<u32>>,
    pub uci_moves: Vec<String>,
    pub nodes: Option<f64>,
    pub nps: Option<f64>,
    pub seldepth: Option<u32>,
    pub multipv: Option<u32>,
}

/// Path helper matching the app data directory layout.
pub fn analysis_projects_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(ANALYSIS_PROJECTS_FILE)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

fn new_project_id(now: i64) -> String {
    let sequence = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos() as u64)
        .unwrap_or(0);
    let mixed = nanos
        .wrapping_shl(32)
        ^ (u64::from(std::process::id()) << 16)
        ^ sequence.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    format!("{now:x}-{mixed:016x}")
}

fn schema_tables(conn: &Connection) -> std::result::Result<(bool, bool), rusqlite::Error> {
    let table_exists = |name: &str| -> std::result::Result<bool, rusqlite::Error> {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            params![name],
            |row| row.get(0),
        )
    };
    Ok((table_exists("projects")?, table_exists("evaluations")?))
}

fn evaluation_columns(conn: &Connection) -> std::result::Result<Vec<String>, rusqlite::Error> {
    let mut stmt = conn.prepare("PRAGMA table_info(evaluations)")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    rows.collect()
}

fn snapshot_backup(conn: &Connection, path: &Path) -> Result<()> {
    let directory = tempfile::tempdir_in(parent_dir(path))?;
    let snapshot = directory.path().join("analysis-projects.backup.sqlite");
    let escaped = snapshot.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))?;
    write_backup_copy(&snapshot, &backup_path(path))?;
    Ok(())
}

fn migrate(conn: &Connection) -> Result<()> {
    let existing = evaluation_columns(conn)?;
    for (name, kind) in EXTRA_COLUMNS {
        if !existing.iter().any(|column| column == name) {
            // Column names/kinds are fixed internal constants, not user input.
            conn.execute(&format!("ALTER TABLE evaluations ADD COLUMN {name} {kind}"), [])?;
        }
    }
    Ok(())
}

fn summary_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectSummary> {
    Ok(ProjectSummary {
        id: row.get(0)?,
        name: row.get(1)?,
        updated_at: row.get::<_, i64>(2)? as f64,
        evaluations: row.get::<_, i64>(3)? as u32,
    })
}

fn project_summary(conn: &Connection, id: &str) -> Result<Option<ProjectSummary>> {
    Ok(conn
        .query_row(
            &format!("{SUMMARY_SQL} WHERE p.id = ?1"),
            params![id],
            summary_from_row,
        )
        .optional()?)
}

pub struct AnalysisProjectStore {
    conn: Connection,
}

impl AnalysisProjectStore {
    /// Opens the SQLite project file read-only; never creates, migrates or
    /// writes the file.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { conn })
    }

    /// Opens/creates the project file read-write, creates the current schema
    /// and applies additive column migrations (backing up an existing file as
    /// `<file>.previous` before any schema change).
    pub fn open(path: &Path) -> Result<Self> {
        let existed = path.exists();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(PRAGMAS)?;

        if existed {
            let (has_projects, has_evaluations) = schema_tables(&conn)?;
            let has_index: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_evaluations_project_position')",
                [],
                |row| row.get(0),
            )?;
            let columns = if has_evaluations {
                evaluation_columns(&conn)?
            } else {
                Vec::new()
            };
            let missing_columns = EXTRA_COLUMNS
                .iter()
                .any(|(name, _)| !columns.iter().any(|column| column == name));
            if !has_projects || !has_evaluations || !has_index || missing_columns {
                snapshot_backup(&conn, path)?;
            }
        }

        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self { conn })
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectSummary>> {
        let mut statement = self
            .conn
            .prepare(&format!("{SUMMARY_SQL} ORDER BY p.updated_at DESC"))?;
        let rows = statement.query_map([], summary_from_row)?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row?);
        }
        Ok(projects)
    }

    pub fn create_project(&mut self, name: &str) -> Result<ProjectSummary> {
        let now = now_ms();
        let id = new_project_id(now);
        self.conn.execute(
            "INSERT INTO projects(id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![&id, name, now],
        )?;
        Ok(ProjectSummary {
            id,
            name: name.to_owned(),
            updated_at: now as f64,
            evaluations: 0,
        })
    }

    pub fn delete_project(&mut self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn query_position(
        &self,
        project_id: &str,
        position_key: &str,
    ) -> Result<Vec<StoredEvaluation>> {
        let mut statement = self.conn.prepare(
            "SELECT position_key, fen, path, ply, engine, san_moves, score, depth, created_at,
                    score_type, mate, wdl, uci_moves, nodes, nps, seldepth, multipv
             FROM evaluations
             WHERE project_id = ?1 AND position_key = ?2
             ORDER BY created_at DESC, id DESC",
        )?;
        let rows = statement.query_map(params![project_id, position_key], |row| {
            Ok(StoredEvaluation {
                position_key: row.get(0)?,
                fen: row.get(1)?,
                path: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
                ply: row.get::<_, i64>(3)? as u32,
                engine: row.get(4)?,
                san_moves: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
                score: row.get(6)?,
                depth: row.get::<_, i64>(7)? as u32,
                created_at: row.get::<_, i64>(8)? as f64,
                score_type: row.get(9)?,
                mate: row.get(10)?,
                wdl: row
                    .get::<_, Option<String>>(11)?
                    .and_then(|raw| serde_json::from_str(&raw).ok()),
                uci_moves: row
                    .get::<_, Option<String>>(12)?
                    .and_then(|raw| serde_json::from_str(&raw).ok())
                    .unwrap_or_default(),
                nodes: row.get(13)?,
                nps: row.get(14)?,
                seldepth: row.get::<_, Option<i64>>(15)?.map(|value| value as u32),
                multipv: row.get::<_, Option<i64>>(16)?.map(|value| value as u32),
            })
        })?;
        let mut evaluations = Vec::new();
        for row in rows {
            evaluations.push(row?);
        }
        Ok(evaluations)
    }

    pub fn append_evaluations(
        &mut self,
        project_id: &str,
        evaluations: &[StoredEvaluation],
    ) -> Result<Option<ProjectSummary>> {
        let tx = self.conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM projects WHERE id = ?1",
                params![project_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(None);
        }

        {
            let mut statement = tx.prepare(
                "INSERT OR REPLACE INTO evaluations(
                    project_id, position_key, fen, path, ply, engine, san_moves, score, depth,
                    created_at, score_type, mate, wdl, uci_moves, nodes, nps, seldepth, multipv
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )?;
            for evaluation in evaluations {
                let path = serde_json::to_string(&evaluation.path)
                    .map_err(|error| DbError::InvalidData(error.to_string()))?;
                let san_moves = serde_json::to_string(&evaluation.san_moves)
                    .map_err(|error| DbError::InvalidData(error.to_string()))?;
                let wdl = evaluation
                    .wdl
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|error| DbError::InvalidData(error.to_string()))?;
                let uci_moves = serde_json::to_string(&evaluation.uci_moves)
                    .map_err(|error| DbError::InvalidData(error.to_string()))?;
                statement.execute(params![
                    project_id,
                    evaluation.position_key,
                    evaluation.fen,
                    path,
                    evaluation.ply,
                    evaluation.engine,
                    san_moves,
                    evaluation.score,
                    evaluation.depth,
                    evaluation.created_at as i64,
                    evaluation.score_type,
                    evaluation.mate,
                    wdl,
                    uci_moves,
                    evaluation.nodes,
                    evaluation.nps,
                    evaluation.seldepth,
                    evaluation.multipv,
                ])?;
            }
        }

        let now = now_ms();
        tx.execute(
            "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
            params![now, project_id],
        )?;
        tx.commit()?;
        project_summary(&self.conn, project_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &Path) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE evaluations(
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 position_key TEXT NOT NULL,
                 fen TEXT NOT NULL,
                 path TEXT NOT NULL,
                 ply INTEGER NOT NULL,
                 engine TEXT NOT NULL,
                 san_moves TEXT NOT NULL,
                 score INTEGER,
                 depth INTEGER NOT NULL,
                 created_at INTEGER NOT NULL,
                 score_type TEXT,
                 mate INTEGER,
                 wdl TEXT,
                 uci_moves TEXT,
                 nodes REAL,
                 nps REAL,
                 seldepth INTEGER,
                 multipv INTEGER,
                 UNIQUE(project_id, position_key, engine, path)
             );
             INSERT INTO projects VALUES ('p1', 'Project One', 1000, 2000);
             INSERT INTO evaluations(
                 project_id, position_key, fen, path, ply, engine, san_moves, score, depth,
                 created_at, score_type, mate, wdl, uci_moves, nodes, nps, seldepth, multipv
             ) VALUES (
                 'p1', 'key', 'fen', '[\"e2e4\",\"e7e5\"]', 2, 'stockfish', '[\"e4\",\"e5\"]',
                 25, 20, 3000, 'cp', NULL, '[400,500,100]', '[\"e2e4\",\"e7e5\"]',
                 1000.0, 50000.0, 22, 1
             );",
        )
        .unwrap();
        let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    #[test]
    fn lists_projects_and_queries_position_evaluations_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("analysis-projects.sqlite");
        fixture(&path);
        let before = std::fs::read(&path).unwrap();

        let store = AnalysisProjectStore::open_read_only(&path).unwrap();
        let projects = store.list_projects().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].id, "p1");
        assert_eq!(projects[0].name, "Project One");
        assert_eq!(projects[0].updated_at, 2000.0);
        assert_eq!(projects[0].evaluations, 1);

        let evaluations = store.query_position("p1", "key").unwrap();
        assert_eq!(evaluations.len(), 1);
        let evaluation = &evaluations[0];
        assert_eq!(evaluation.path, vec!["e2e4", "e7e5"]);
        assert_eq!(evaluation.san_moves, vec!["e4", "e5"]);
        assert_eq!(evaluation.score, Some(25));
        assert_eq!(evaluation.depth, 20);
        assert_eq!(evaluation.wdl, Some(vec![400, 500, 100]));
        assert_eq!(evaluation.uci_moves, vec!["e2e4", "e7e5"]);
        assert_eq!(evaluation.seldepth, Some(22));
        assert_eq!(evaluation.multipv, Some(1));
        assert!(store.query_position("p1", "missing").unwrap().is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn write_flow_creates_queries_appends_upserts_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("analysis-projects.sqlite");
        let mut store = AnalysisProjectStore::open(&path).unwrap();
        let project = store.create_project("Deep Analysis").unwrap();
        assert_eq!(project.name, "Deep Analysis");
        assert_eq!(project.evaluations, 0);
        assert_eq!(store.list_projects().unwrap().len(), 1);

        let evaluation = StoredEvaluation {
            position_key: "key".into(),
            fen: "fen".into(),
            path: vec!["e2e4".into(), "e7e5".into()],
            ply: 2,
            engine: "stockfish".into(),
            san_moves: vec!["e4".into(), "e5".into()],
            score: Some(25),
            depth: 20,
            created_at: 3000.0,
            score_type: Some("cp".into()),
            mate: None,
            wdl: Some(vec![400, 500, 100]),
            uci_moves: vec!["e2e4".into(), "e7e5".into()],
            nodes: Some(1000.0),
            nps: Some(50000.0),
            seldepth: Some(22),
            multipv: Some(1),
        };
        let summary = store
            .append_evaluations(&project.id, std::slice::from_ref(&evaluation))
            .unwrap()
            .unwrap();
        assert_eq!(summary.evaluations, 1);
        let queried = store.query_position(&project.id, "key").unwrap();
        assert_eq!(queried.len(), 1);
        assert_eq!(queried[0].san_moves, vec!["e4", "e5"]);
        assert_eq!(queried[0].nodes, Some(1000.0));

        // Same unique key replaces rather than duplicating.
        let mut updated = evaluation.clone();
        updated.score = Some(40);
        store
            .append_evaluations(&project.id, std::slice::from_ref(&updated))
            .unwrap()
            .unwrap();
        let queried = store.query_position(&project.id, "key").unwrap();
        assert_eq!(queried.len(), 1);
        assert_eq!(queried[0].score, Some(40));

        assert!(store
            .append_evaluations("missing", std::slice::from_ref(&evaluation))
            .unwrap()
            .is_none());
        store.delete_project(&project.id).unwrap();
        assert!(store.list_projects().unwrap().is_empty());
        // ON DELETE CASCADE removed evaluations.
        assert!(store.query_position(&project.id, "key").unwrap().is_empty());
    }

    #[test]
    fn older_schema_is_backed_up_before_additive_columns_are_added() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("analysis-projects.sqlite");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE projects(
                     id TEXT PRIMARY KEY,
                     name TEXT NOT NULL,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE evaluations(
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     project_id TEXT NOT NULL,
                     position_key TEXT NOT NULL,
                     fen TEXT NOT NULL,
                     path TEXT NOT NULL,
                     ply INTEGER NOT NULL,
                     engine TEXT NOT NULL,
                     san_moves TEXT NOT NULL,
                     score INTEGER,
                     depth INTEGER NOT NULL,
                     created_at INTEGER NOT NULL,
                     UNIQUE(project_id, position_key, engine, path)
                 );
                 INSERT INTO projects VALUES ('old', 'Old', 1, 2);",
            )
            .unwrap();
            let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        let before_columns = {
            let store = AnalysisProjectStore::open_read_only(&path).unwrap();
            evaluation_columns(&store.conn).unwrap()
        };
        assert!(!before_columns.iter().any(|c| c == "score_type"));

        let store = AnalysisProjectStore::open(&path).unwrap();
        let after_columns = evaluation_columns(&store.conn).unwrap();
        for (name, _) in EXTRA_COLUMNS {
            assert!(after_columns.iter().any(|c| c == name), "missing {name}");
        }
        let backup = backup_path(&path);
        assert!(backup.is_file());
        let backup_db = Connection::open(&backup).unwrap();
        let backup_cols = evaluation_columns(&backup_db).unwrap();
        assert!(!backup_cols.iter().any(|c| c == "score_type"));
        let name: String = backup_db
            .query_row("SELECT name FROM projects WHERE id = 'old'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "Old");
        assert_eq!(store.list_projects().unwrap().len(), 1);
    }

    #[test]
    fn missing_file_is_an_error_for_read_only_and_never_created() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.sqlite");
        assert!(AnalysisProjectStore::open_read_only(&path).is_err());
        assert!(!path.exists());
    }
}
