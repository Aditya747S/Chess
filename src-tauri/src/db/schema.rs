//! Schema-version checks and atomic upgrades for DuckDB databases.
use super::{legacy, DatabaseCacheInvalidation};
use crate::error::Error;
use duckdb::{params, Connection};
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};

pub const CURRENT_SCHEMA_VERSION: i32 = 2;
const SCHEMA_VERSION_KEY: &str = "schema_version";

fn invalid(message: impl Into<String>) -> Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.into()).into()
}

pub fn schema_version(db: &Connection) -> i32 {
    db.query_row(
        "SELECT value FROM db_info WHERE name = ? LIMIT 1;",
        params![SCHEMA_VERSION_KEY],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .and_then(|value| value.trim().parse::<i32>().ok())
    .unwrap_or(1)
}

fn game_columns(db: &Connection) -> duckdb::Result<Vec<String>> {
    let mut statement = db.prepare("PRAGMA table_info(games)")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
    rows.collect()
}

fn has_other_column(db: &Connection) -> duckdb::Result<bool> {
    Ok(game_columns(db)?
        .iter()
        .any(|column| column.eq_ignore_ascii_case("other")))
}

pub fn needs_schema_migration(db: &Connection) -> Result<bool, Error> {
    let version = schema_version(db);
    if version != CURRENT_SCHEMA_VERSION {
        return Ok(true);
    }
    Ok(!has_other_column(db)?)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SchemaMigrationResult {
    pub from_version: i32,
    pub to_version: i32,
    pub games: u32,
    pub annotations: u32,
    pub changes: Vec<String>,
}

fn migrate_connection(db: &Connection) -> Result<SchemaMigrationResult, Error> {
    let from_version = schema_version(db);
    if from_version > CURRENT_SCHEMA_VERSION {
        return Err(invalid("This database was created by a newer version"));
    }
    let has_other = has_other_column(db)?;
    if from_version == CURRENT_SCHEMA_VERSION && has_other {
        return Err(invalid("This database is already up to date"));
    }

    let mut changes = Vec::new();
    db.execute_batch("CREATE TABLE IF NOT EXISTS db_info (name VARCHAR PRIMARY KEY, value VARCHAR);")?;
    if !has_other {
        db.execute_batch("ALTER TABLE games ADD COLUMN other VARCHAR;")?;
        changes.push("Added games.other metadata column".to_owned());
    }
    if from_version != CURRENT_SCHEMA_VERSION {
        db.execute(
            "DELETE FROM db_info WHERE name = ?;",
            params![SCHEMA_VERSION_KEY],
        )?;
        db.execute(
            "INSERT INTO db_info (name, value) VALUES (?, ?);",
            params![SCHEMA_VERSION_KEY, CURRENT_SCHEMA_VERSION.to_string()],
        )?;
        changes.push(format!(
            "Updated schema version from {from_version} to {CURRENT_SCHEMA_VERSION}"
        ));
    }
    let games = db.query_row("SELECT COUNT(*) FROM games;", [], |row| row.get::<_, i64>(0))? as u32;
    let annotations = db.query_row(
        "SELECT COUNT(*) FROM games WHERE annotations IS NOT NULL;",
        [],
        |row| row.get::<_, i64>(0),
    )? as u32;
    db.execute_batch("CHECKPOINT;")?;

    Ok(SchemaMigrationResult {
        from_version,
        to_version: CURRENT_SCHEMA_VERSION,
        games,
        annotations,
        changes,
    })
}

fn wal_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".wal");
    PathBuf::from(name)
}

fn migrate_file(source: &Path, dest_file: &Path) -> Result<SchemaMigrationResult, Error> {
    if !source.is_file() {
        return Err(invalid("The source database no longer exists"));
    }
    if legacy::is_sqlite(source)? {
        return Err(invalid("This is not a DuckDB database"));
    }
    if dest_file.exists() {
        return Err(invalid(
            "The destination already exists. Choose a new file.",
        ));
    }
    if dest_file.extension().and_then(|ext| ext.to_str()) != Some("duckdb") {
        return Err(invalid("The destination must have a .duckdb extension"));
    }

    // Copy the database and a pending WAL into a private directory so the
    // original file is only ever read, never modified.
    let directory = tempfile::tempdir_in(dest_file.parent().unwrap_or(Path::new(".")))?;
    let working = directory.path().join("migrated.duckdb");
    std::fs::copy(source, &working)?;
    let source_wal = wal_path(source);
    let working_wal = wal_path(&working);
    if source_wal.is_file() {
        std::fs::copy(&source_wal, &working_wal)?;
    }

    let result = {
        let db = Connection::open(&working)?;
        migrate_connection(&db)?
    };
    if working_wal.is_file() {
        let length = std::fs::metadata(&working_wal)?.len();
        if length > 0 {
            return Err(invalid("Failed to checkpoint the migrated database"));
        }
        std::fs::remove_file(&working_wal)?;
    }
    // Publish only a complete database, and never overwrite an existing file.
    tempfile::TempPath::from_path(working)
        .persist_noclobber(dest_file)
        .map_err(|error| Error::from(error.error))?;
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub async fn migrate_database_schema(
    file: PathBuf,
    dest_file: PathBuf,
    state: tauri::State<'_, crate::AppState>,
) -> Result<SchemaMigrationResult, Error> {
    // Release any cached metadata handle before copying the source file.
    let _invalidate = DatabaseCacheInvalidation::new(&state, &file);
    super::remove_duckdb_pool(&state, &file);
    migrate_file(&file, &dest_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD_SCHEMA: &str = "
        CREATE SEQUENCE game_id_sequence MINVALUE 0 START 0 MAXVALUE 2147483647;
        CREATE TABLE games (
            event VARCHAR, site VARCHAR, round VARCHAR, fen VARCHAR,
            white VARCHAR, black VARCHAR, white_rating SMALLINT, black_rating SMALLINT,
            white_title VARCHAR, black_title VARCHAR, result VARCHAR, time_control VARCHAR,
            ply_count USMALLINT, utc_timestamp TIMESTAMP, movedata BLOB, annotations BLOB,
            id INTEGER PRIMARY KEY DEFAULT nextval('game_id_sequence')
        );
        CREATE TABLE db_info (name VARCHAR PRIMARY KEY, value VARCHAR);
        INSERT INTO db_info VALUES ('title', 'Old DB'), ('description', 'Before metadata');
        INSERT INTO games (white, black, result, ply_count, movedata, annotations)
            VALUES ('White', 'Black', '1-0', 1, from_hex('0C'), from_hex('010203'));
    ";

    fn old_database(path: &Path) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(OLD_SCHEMA).unwrap();
        db.execute_batch("CHECKPOINT;").unwrap();
    }

    #[test]
    fn old_databases_are_detected_and_migrated_atomically() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("old.duckdb");
        let dest = directory.path().join("new.duckdb");
        old_database(&source);
        let before = std::fs::read(&source).unwrap();
        {
            let db = Connection::open(&source).unwrap();
            assert!(needs_schema_migration(&db).unwrap());
        }

        let result = migrate_file(&source, &dest).unwrap();
        assert_eq!(result.from_version, 1);
        assert_eq!(result.to_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(result.games, 1);
        assert_eq!(result.annotations, 1);
        assert_eq!(result.changes.len(), 2);
        assert_eq!(std::fs::read(&source).unwrap(), before);

        let db = Connection::open(&dest).unwrap();
        assert!(!needs_schema_migration(&db).unwrap());
        assert_eq!(schema_version(&db), CURRENT_SCHEMA_VERSION);
        assert!(has_other_column(&db).unwrap());
        let title: String = db
            .query_row("SELECT value FROM db_info WHERE name = 'title';", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Old DB");
        let (movedata, annotations): (Vec<u8>, Vec<u8>) = db
            .query_row(
                "SELECT movedata, annotations FROM games WHERE white = 'White';",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(movedata, vec![0x0c]);
        assert_eq!(annotations, vec![1, 2, 3]);
    }

    #[test]
    fn migration_rejects_existing_destinations_current_sources_and_sqlite() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("old.duckdb");
        let dest = directory.path().join("new.duckdb");
        old_database(&source);
        migrate_file(&source, &dest).unwrap();
        assert!(migrate_file(&source, &dest).is_err());
        let other_dest = directory.path().join("other.duckdb");
        assert!(migrate_file(&dest, &other_dest).is_err());
        assert!(!other_dest.exists());

        let sqlite = directory.path().join("legacy.db3");
        let db = rusqlite::Connection::open(&sqlite).unwrap();
        db.execute_batch("CREATE TABLE t(x);").unwrap();
        drop(db);
        let sqlite_dest = directory.path().join("legacy.duckdb");
        assert!(migrate_file(&sqlite, &sqlite_dest).is_err());
        assert!(!sqlite_dest.exists());
    }

    #[test]
    fn current_schema_is_created_with_a_version_marker() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("init-database.sql")).unwrap();
        assert_eq!(schema_version(&db), CURRENT_SCHEMA_VERSION);
        assert!(has_other_column(&db).unwrap());
        assert!(!needs_schema_migration(&db).unwrap());
    }
}
