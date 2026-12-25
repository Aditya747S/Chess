//! Schema migration, legacy SQLite -> DuckDB conversion, compaction and backup.
//!
//! All conversions write to a private temporary file in the destination
//! directory and publish with `persist_noclobber`. Sources are only opened
//! read-only; an existing destination is never overwritten.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use duckdb::{params, Connection};

use crate::atomic::{
    backup_path, parent_dir, publish_new_file, replace_with_backup, sync_file, write_backup_copy,
};
use crate::codec::{chess_from_fen, parse_single_game, write_tags};
use crate::database::{
    game_appender, has_other_column_conn, init_connection, schema_version_of, stored_game_values,
};
use crate::format::DatabaseFormat;
use crate::import::{Cancellation, ImportPhase, ImportProgress};
use crate::legacy::{LegacyGame, LegacySqliteReader, MAX_PAGE_SIZE};
use crate::legacy_encoding::decode_legacy_movetext;
use crate::query::sql_literal;
use crate::schema::{CURRENT_SCHEMA_VERSION, SCHEMA_VERSION_KEY};
use crate::{DbError, Result};

const MIGRATION_PAGE_SIZE: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaMigrationResult {
    pub from_version: i32,
    pub to_version: i32,
    pub games: u32,
    pub annotations: u32,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseBackup {
    pub source: PathBuf,
    pub backup: PathBuf,
}

/// Copies an existing database file to its `<name>.previous` sidecar without
/// modifying the source. Callers should checkpoint/close writers first.
pub fn backup_database(path: &Path) -> Result<DatabaseBackup> {
    if !path.is_file() {
        return Err(DbError::InvalidData(
            "The database file no longer exists.".into(),
        ));
    }
    let backup = backup_path(path);
    write_backup_copy(path, &backup)?;
    Ok(DatabaseBackup {
        source: path.to_path_buf(),
        backup,
    })
}

fn wal_path(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".wal");
    PathBuf::from(name)
}

fn migrate_connection(db: &Connection) -> Result<SchemaMigrationResult> {
    let from_version = schema_version_of(db);
    if from_version > CURRENT_SCHEMA_VERSION {
        return Err(DbError::InvalidData(
            "This database was created by a newer version".into(),
        ));
    }
    let has_other = has_other_column_conn(db)?;
    if from_version == CURRENT_SCHEMA_VERSION && has_other {
        return Err(DbError::InvalidData(
            "This database is already up to date".into(),
        ));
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
    let games: i64 = db.query_row("SELECT COUNT(*) FROM games;", [], |row| row.get(0))?;
    let annotations: i64 = db.query_row(
        "SELECT COUNT(*) FROM games WHERE annotations IS NOT NULL;",
        [],
        |row| row.get(0),
    )?;
    db.execute_batch("CHECKPOINT;")?;

    Ok(SchemaMigrationResult {
        from_version,
        to_version: CURRENT_SCHEMA_VERSION,
        games: u32::try_from(games).unwrap_or(u32::MAX),
        annotations: u32::try_from(annotations).unwrap_or(u32::MAX),
        changes,
    })
}

/// Migrates an older DuckDB file to a **new** `.duckdb` destination. The
/// source and any `.wal` are copied into a private temporary directory; only
/// a fully checkpointed copy is published, and an existing destination is
/// never overwritten.
pub fn migrate_database_schema(source: &Path, dest_file: &Path) -> Result<SchemaMigrationResult> {
    if !source.is_file() {
        return Err(DbError::InvalidData(
            "The source database no longer exists".into(),
        ));
    }
    match DatabaseFormat::detect_file(source)? {
        DatabaseFormat::DuckDb => {}
        DatabaseFormat::LegacySqlite => {
            return Err(DbError::InvalidData("This is not a DuckDB database".into()))
        }
        DatabaseFormat::Unknown => {
            return Err(DbError::UnsupportedFormat(format!(
                "{} is not a DuckDB database",
                source.display()
            )))
        }
    }
    if dest_file.exists() {
        return Err(DbError::InvalidData(
            "The destination already exists. Choose a new file.".into(),
        ));
    }
    if dest_file.extension().and_then(|ext| ext.to_str()) != Some("duckdb") {
        return Err(DbError::InvalidData(
            "The destination must have a .duckdb extension".into(),
        ));
    }

    let directory = tempfile::tempdir_in(parent_dir(dest_file))?;
    let working = directory.path().join("migrated.duckdb");
    fs::copy(source, &working)?;
    let source_wal = wal_path(source);
    let working_wal = wal_path(&working);
    if source_wal.is_file() {
        fs::copy(&source_wal, &working_wal)?;
    }

    let result = {
        let db = Connection::open(&working)?;
        migrate_connection(&db)?
    };
    if working_wal.is_file() {
        let length = fs::metadata(&working_wal)?.len();
        if length > 0 {
            return Err(DbError::InvalidData(
                "Failed to checkpoint the migrated database".into(),
            ));
        }
        fs::remove_file(&working_wal)?;
    }
    publish_new_file(&working, dest_file)?;
    Ok(result)
}

fn legacy_game_to_pgn(game: &LegacyGame) -> Result<String> {
    let mut tags = BTreeMap::new();
    for (column, tag) in [
        (&game.event, "Event"),
        (&game.site, "Site"),
        (&game.date, "Date"),
        (&game.time, "UTCTime"),
        (&game.round, "Round"),
        (&game.white, "White"),
        (&game.black, "Black"),
        (&game.white_elo, "WhiteElo"),
        (&game.black_elo, "BlackElo"),
        (&game.result, "Result"),
        (&game.time_control, "TimeControl"),
        (&game.eco, "ECO"),
    ] {
        if let Some(value) = column {
            tags.insert(tag.to_owned(), value.clone());
        }
    }
    if let Some(variant) = game.variant.as_deref().filter(|value| !value.trim().is_empty()) {
        tags.insert("Variant".to_owned(), variant.to_owned());
    }
    let fen = game.fen.as_deref().filter(|fen| !fen.is_empty());
    if let Some(fen) = fen {
        chess_from_fen(fen).map_err(DbError::InvalidData)?;
        tags.insert("SetUp".to_owned(), "1".to_owned());
        tags.insert("FEN".to_owned(), fen.to_owned());
    }
    let bytes = game.moves.as_deref().unwrap_or(&[]);
    let moves = decode_legacy_movetext(bytes, fen)?;
    let result = tags
        .get("Result")
        .cloned()
        .unwrap_or_else(|| "*".to_owned());
    Ok(format!("{}\n{moves} {result}\n", write_tags(&tags)))
}

/// Streams a released legacy SQLite game database into a new DuckDB v2 file.
///
/// The source is opened read-only, the destination must not exist and have a
/// `.duckdb` extension, and publication happens only after a successful
/// checkpoint. Cancellation discards the temporary destination (no partial
/// database is published) while reporting processed counts.
pub fn convert_legacy_database(
    source: &Path,
    dest_file: &Path,
    cancel: &dyn Cancellation,
    mut on_progress: impl FnMut(&ImportProgress),
) -> Result<crate::pgn_import::ImportReport> {
    let mut progress = ImportProgress::new(None);
    progress.phase = ImportPhase::Converting;

    if DatabaseFormat::detect_file(source)? != DatabaseFormat::LegacySqlite {
        return Err(DbError::InvalidData(
            "This is not a legacy SQLite database".into(),
        ));
    }
    if source == dest_file {
        return Err(DbError::InvalidData(
            "Choose a different destination file.".into(),
        ));
    }
    if dest_file.exists() {
        return Err(DbError::InvalidData(
            "The destination already exists. Choose a new file.".into(),
        ));
    }
    if dest_file.extension().and_then(|ext| ext.to_str()) != Some("duckdb") {
        return Err(DbError::InvalidData(
            "The destination must have a .duckdb extension".into(),
        ));
    }
    if progress.check_cancelled(cancel) {
        on_progress(&progress);
        return Ok(crate::pgn_import::ImportReport {
            progress,
            error: None,
        });
    }

    let reader = LegacySqliteReader::open_read_only(source)?;
    let info = reader.info()?;
    let directory = tempfile::tempdir_in(parent_dir(dest_file))?;
    let temporary = directory.path().join("converted.duckdb");
    let destination = Connection::open(&temporary)?;
    init_connection(
        &destination,
        info.title.as_deref().unwrap_or_default(),
        info.description.as_deref().unwrap_or_default(),
    )?;

    let mut after_id = None;
    loop {
        if progress.check_cancelled(cancel) {
            drop(destination);
            on_progress(&progress);
            return Ok(crate::pgn_import::ImportReport {
                progress,
                error: None,
            });
        }
        let page = reader.page_after(after_id, MIGRATION_PAGE_SIZE.min(MAX_PAGE_SIZE))?;
        if page.games.is_empty() {
            break;
        }
        let last_id = page.games.last().map(|game| game.id);
        let has_more = page.has_more;
        {
            let mut appender = game_appender(&destination)?;
            for legacy in &page.games {
                let pgn = legacy_game_to_pgn(legacy)
                    .map_err(|error| DbError::InvalidData(format!("Cannot convert game {}: {error}", legacy.id)))?;
                let game = parse_single_game(&pgn)
                    .map_err(|error| DbError::InvalidData(format!("Cannot convert game {}: {error}", legacy.id)))?;
                appender.append_row(duckdb::appender_params_from_iter(stored_game_values(game)))?;
            }
            appender.flush()?;
        }
        progress.record_batch(page.games.len() as u64, 0, 0, 0);
        on_progress(&progress);
        after_id = last_id;
        if !has_more {
            break;
        }
        if progress.check_cancelled(cancel) {
            drop(destination);
            on_progress(&progress);
            return Ok(crate::pgn_import::ImportReport {
                progress,
                error: None,
            });
        }
    }

    progress.phase = ImportPhase::Finalizing;
    destination.execute_batch("CHECKPOINT;")?;
    drop(destination);
    let temporary_wal = wal_path(&temporary);
    if temporary_wal.is_file() {
        let length = fs::metadata(&temporary_wal)?.len();
        if length > 0 {
            return Err(DbError::InvalidData(
                "Failed to checkpoint the converted database".into(),
            ));
        }
        fs::remove_file(&temporary_wal)?;
    }
    sync_file(&temporary)?;
    publish_new_file(&temporary, dest_file)?;
    progress.finish();
    on_progress(&progress);
    Ok(crate::pgn_import::ImportReport {
        progress,
        error: None,
    })
}

/// Rewrites a DuckDB file through `COPY FROM DATABASE`, keeping a
/// `.previous` backup with the platform's backup convention.
pub fn compact_database(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(DbError::InvalidData(
            "The database file no longer exists.".into(),
        ));
    }
    let temporary = tempfile::tempdir_in(parent_dir(path))?;
    let compacted = temporary.path().join("compacted.duckdb");
    {
        let db = Connection::open_in_memory()?;
        db.execute_batch(&format!(
            "ATTACH {} AS original;
             ATTACH {} AS compacted;
             COPY FROM DATABASE original TO compacted;
             CHECKPOINT compacted;
             DETACH compacted;
             DETACH original;",
            sql_literal(&path.to_string_lossy()),
            sql_literal(&compacted.to_string_lossy()),
        ))?;
    }
    sync_file(&compacted)?;
    let permissions = path.metadata()?.permissions();
    fs::set_permissions(&compacted, permissions)?;
    replace_with_backup(&compacted, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::import::CancellationToken;
    use rusqlite::Connection as Sqlite;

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
            assert!(crate::database::Database::from_connection(db)
                .needs_schema_migration()
                .unwrap());
        }

        let result = migrate_database_schema(&source, &dest).unwrap();
        assert_eq!(result.from_version, 1);
        assert_eq!(result.to_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(result.games, 1);
        assert_eq!(result.annotations, 1);
        assert_eq!(result.changes.len(), 2);
        assert_eq!(std::fs::read(&source).unwrap(), before);

        let db = Connection::open(&dest).unwrap();
        assert_eq!(schema_version_of(&db), CURRENT_SCHEMA_VERSION);
        assert!(has_other_column_conn(&db).unwrap());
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
    fn migration_rejects_existing_destinations_current_newer_and_sqlite_sources() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("old.duckdb");
        let dest = directory.path().join("new.duckdb");
        old_database(&source);
        migrate_database_schema(&source, &dest).unwrap();
        assert!(migrate_database_schema(&source, &dest).is_err());
        let other_dest = directory.path().join("other.duckdb");
        assert!(migrate_database_schema(&dest, &other_dest).is_err());
        assert!(!other_dest.exists());
        let wrong_ext = directory.path().join("new.db");
        assert!(migrate_database_schema(&source, &wrong_ext).is_err());
        assert!(!wrong_ext.exists());

        let sqlite = directory.path().join("legacy.db3");
        let db = Sqlite::open(&sqlite).unwrap();
        db.execute_batch("CREATE TABLE t(x);").unwrap();
        drop(db);
        let sqlite_dest = directory.path().join("legacy.duckdb");
        assert!(migrate_database_schema(&sqlite, &sqlite_dest).is_err());
        assert!(!sqlite_dest.exists());

        let newer = directory.path().join("newer.duckdb");
        let db = Database::create(&newer, "Newer", "").unwrap();
        db.connection()
            .execute("UPDATE db_info SET value = '99' WHERE name = 'schema_version'", [])
            .unwrap();
        db.checkpoint().unwrap();
        drop(db);
        let newer_dest = directory.path().join("newer-out.duckdb");
        let error = migrate_database_schema(&newer, &newer_dest)
            .unwrap_err()
            .to_string();
        assert!(error.contains("newer"));
        assert!(!newer_dest.exists());
    }

    fn legacy_fixture(path: &Path, moves: &[u8], variant: Option<&str>, fen: Option<&str>) {
        let db = Sqlite::open(path).unwrap();
        db.execute_batch(
            "CREATE TABLE Info (Name TEXT, Value TEXT);
             INSERT INTO Info VALUES ('Title', 'A \"quoted\" title'), ('Description', 'Old games');
             CREATE TABLE Players (ID INTEGER, Name TEXT);
             INSERT INTO Players VALUES (1, 'White'), (2, 'Black');
             CREATE TABLE Events (ID INTEGER, Name TEXT);
             INSERT INTO Events VALUES (1, 'Test');
             CREATE TABLE Sites (ID INTEGER, Name TEXT);
             INSERT INTO Sites VALUES (1, 'Lisboa');
             CREATE TABLE Games (ID INTEGER, EventID INTEGER, SiteID INTEGER, Date TEXT,
                UTCTime TEXT, Round INTEGER, WhiteID INTEGER, BlackID INTEGER, WhiteElo INTEGER,
                BlackElo INTEGER, Result TEXT, TimeControl TEXT, ECO TEXT, FEN TEXT, Moves BLOB,
                Variant TEXT);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO Games VALUES (42, 1, 1, '2020.??.??', '12:34:56', 3, 1, 2,
                2400, 2300, '1-0', '300+3', 'C20', ?, ?, ?)",
            rusqlite::params![fen, moves, variant],
        )
        .unwrap();
    }

    #[test]
    fn legacy_conversion_preserves_all_fields_and_never_mutates_source() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("old.db3");
        let dest = directory.path().join("new.duckdb");
        let mut moves = vec![12];
        crate::legacy_encoding::encode_nag("$1", &mut moves);
        crate::legacy_encoding::encode_comment("hello", &mut moves);
        moves.extend([255, 11, 254, 12]);
        legacy_fixture(&source, &moves, Some("Crazyhouse"), None);
        let before = std::fs::read(&source).unwrap();

        let token = CancellationToken::new();
        let report = convert_legacy_database(&source, &dest, &token, |_| {}).unwrap();
        assert!(report.error.is_none());
        assert_eq!(report.progress.counts.imported, 1);
        assert_eq!(report.progress.phase, ImportPhase::Done);
        assert_eq!(std::fs::read(&source).unwrap(), before);

        let db = Database::open_existing(&dest).unwrap();
        let info = db.db_info(&dest).unwrap();
        assert_eq!(info.title, "A \"quoted\" title");
        assert_eq!(info.description, "Old games");
        assert_eq!(info.game_count, 1);
        let game = db.get_game(0).unwrap().unwrap();
        assert_eq!(game.white, "White");
        assert_eq!(game.black, "Black");
        assert_eq!(game.date.as_deref(), Some("2020.01.01"));
        assert_eq!(game.time.as_deref(), Some("12:34:56"));
        assert_eq!(game.round.as_deref(), Some("3"));
        assert_eq!(game.white_elo, Some(2400));
        assert_eq!(game.black_elo, Some(2300));
        assert_eq!(game.time_control.as_deref(), Some("300+3"));
        assert_eq!(game.result, crate::models::Outcome::WhiteWin);
        let other = game.other.as_ref().unwrap();
        assert_eq!(other.get("ECO").map(String::as_str), Some("C20"));
        assert_eq!(other.get("Variant").map(String::as_str), Some("Crazyhouse"));
        assert!(game.moves.contains("hello"));
        assert!(game.moves.contains("$1"));
        assert!(game.moves.contains("d4"));
        assert!(game.moves.contains("e5"));
        drop(db);

        // Re-running must not overwrite the existing destination.
        assert!(convert_legacy_database(&source, &dest, &token, |_| {}).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }

    #[test]
    fn legacy_conversion_preserves_custom_fen_and_rejects_corruption_and_cancel() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("fen.db3");
        let dest = directory.path().join("fen.duckdb");
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1";
        legacy_fixture(&source, &[12], None, Some(fen));
        let token = CancellationToken::new();
        convert_legacy_database(&source, &dest, &token, |_| {}).unwrap();
        let db = Database::open_existing(&dest).unwrap();
        let game = db.get_game(0).unwrap().unwrap();
        assert_eq!(game.fen, fen);
        assert!(game.moves.contains("e5"));
        drop(db);

        let broken = directory.path().join("broken.db3");
        let broken_dest = directory.path().join("broken.duckdb");
        legacy_fixture(&broken, &[253, 20, 0], None, None);
        let error = convert_legacy_database(&broken, &broken_dest, &token, |_| {})
            .unwrap_err()
            .to_string();
        assert!(error.contains("game 42"), "{error}");
        assert!(error.contains("Truncated"), "{error}");
        assert!(!broken_dest.exists());

        let cancelled_source = directory.path().join("cancel.db3");
        let cancelled_dest = directory.path().join("cancel.duckdb");
        legacy_fixture(&cancelled_source, &[12], None, None);
        token.cancel();
        let report =
            convert_legacy_database(&cancelled_source, &cancelled_dest, &token, |_| {}).unwrap();
        assert_eq!(report.progress.phase, ImportPhase::Cancelled);
        assert!(!cancelled_dest.exists());
    }

    #[test]
    fn backup_creates_previous_sidecar_without_changing_source() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("games.duckdb");
        let db = Database::create(&source, "T", "").unwrap();
        db.checkpoint().unwrap();
        drop(db);
        let before = std::fs::read(&source).unwrap();
        let backup = backup_database(&source).unwrap();
        assert_eq!(backup.source, source);
        assert!(backup.backup.ends_with("games.duckdb.previous"));
        assert_eq!(std::fs::read(&backup.backup).unwrap(), before);
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }

    #[test]
    fn compaction_preserves_rows_and_keeps_previous_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("compact.duckdb");
        {
            let mut db = Database::create(&path, "Compact", "").unwrap();
            db.insert_game("[White \"A\"]\n[Black \"B\"]\n\n1. e4 *").unwrap();
            db.insert_game("[White \"C\"]\n[Black \"D\"]\n\n1. d4 *").unwrap();
            db.delete_game(0).unwrap();
            db.checkpoint().unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        compact_database(&path).unwrap();
        let backup = backup_path(&path);
        assert!(backup.is_file());
        assert_eq!(std::fs::read(&backup).unwrap(), before);
        let db = Database::open_existing(&path).unwrap();
        assert_eq!(db.db_info(&path).unwrap().game_count, 1);
        assert_eq!(db.get_game(1).unwrap().unwrap().white, "C");
    }
}
