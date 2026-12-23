//! Persistent Deep Analysis projects, stored in SQLite under the app data dir.
use std::collections::HashSet;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::Manager;

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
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

const SUMMARY: &str = "SELECT p.id, p.name, p.updated_at,
        (SELECT COUNT(*) FROM evaluations e WHERE e.project_id = p.id)
     FROM projects p";

#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    /// Milliseconds since the Unix epoch; f64 keeps it a plain number in TypeScript.
    pub updated_at: f64,
    pub evaluations: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Type)]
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
    /// Engine win/draw/loss, when it reports one.
    pub wdl: Option<Vec<u32>>,
    /// The full principal variation in UCI.
    pub uci_moves: Vec<String>,
    /// Kept as f64 so they stay plain numbers in TypeScript.
    pub nodes: Option<f64>,
    pub nps: Option<f64>,
    pub seldepth: Option<u32>,
    pub multipv: Option<u32>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn connect(app: &tauri::AppHandle) -> Result<Connection, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let conn = Connection::open(dir.join("analysis-projects.sqlite")).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    migrate(&conn)?;
    Ok(conn)
}

/// Adds the columns introduced after the first schema without touching rows.
fn migrate(conn: &Connection) -> Result<(), String> {
    let mut existing = HashSet::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(evaluations)")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| e.to_string())?;
        for row in rows {
            existing.insert(row.map_err(|e| e.to_string())?);
        }
    }
    for (name, kind) in EXTRA_COLUMNS {
        if !existing.contains(*name) {
            conn.execute(&format!("ALTER TABLE evaluations ADD COLUMN {name} {kind}"), [])
                .map_err(|e| e.to_string())?;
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

fn project_summary(conn: &Connection, id: &str) -> Result<Option<ProjectSummary>, String> {
    conn.query_row(
        &format!("{SUMMARY} WHERE p.id = ?1"),
        params![id],
        summary_from_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn list_projects(app: tauri::AppHandle) -> Result<Vec<ProjectSummary>, String> {
    let conn = connect(&app)?;
    let mut stmt = conn
        .prepare(&format!("{SUMMARY} ORDER BY p.updated_at DESC"))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], summary_from_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn create_project(app: tauri::AppHandle, name: String) -> Result<ProjectSummary, String> {
    let conn = connect(&app)?;
    let now = now_ms();
    let id = format!("{now:x}-{:016x}", rand::random::<u64>());
    conn.execute(
        "INSERT INTO projects(id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![&id, &name, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(ProjectSummary {
        id,
        name,
        updated_at: now as f64,
        evaluations: 0,
    })
}

#[tauri::command]
#[specta::specta]
pub fn delete_project(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let conn = connect(&app)?;
    conn.execute("DELETE FROM projects WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn query_position(
    app: tauri::AppHandle,
    project_id: String,
    position_key: String,
) -> Result<Vec<StoredEvaluation>, String> {
    let conn = connect(&app)?;
    let mut stmt = conn
        .prepare(
            "SELECT position_key, fen, path, ply, engine, san_moves, score, depth, created_at,
                    score_type, mate, wdl, uci_moves, nodes, nps, seldepth, multipv
             FROM evaluations
             WHERE project_id = ?1 AND position_key = ?2
             ORDER BY created_at DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![project_id, position_key], |row| {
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
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn append_evaluations(
    app: tauri::AppHandle,
    project_id: String,
    evaluations: Vec<StoredEvaluation>,
) -> Result<Option<ProjectSummary>, String> {
    let mut conn = connect(&app)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Ok(None);
    }

    {
        let mut stmt = tx
            .prepare(
                "INSERT OR REPLACE INTO evaluations(
                    project_id, position_key, fen, path, ply, engine, san_moves, score, depth,
                    created_at, score_type, mate, wdl, uci_moves, nodes, nps, seldepth, multipv
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )
            .map_err(|e| e.to_string())?;
        for evaluation in &evaluations {
            let path = serde_json::to_string(&evaluation.path).map_err(|e| e.to_string())?;
            let san_moves =
                serde_json::to_string(&evaluation.san_moves).map_err(|e| e.to_string())?;
            let wdl = evaluation
                .wdl
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|e| e.to_string())?;
            let uci_moves =
                serde_json::to_string(&evaluation.uci_moves).map_err(|e| e.to_string())?;
            stmt.execute(params![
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
            ])
            .map_err(|e| e.to_string())?;
        }
    }

    let now = now_ms();
    tx.execute(
        "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
        params![now, project_id],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    project_summary(&conn, &project_id)
}
