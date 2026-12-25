//! Read-only DuckDB puzzle database access matching `src-tauri/src/puzzle.rs`.
//!
//! Puzzle databases are opened with `AccessMode::ReadOnly`; legacy SQLite
//! puzzle files are rejected by the current app and reported as `None` by the
//! info query.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use duckdb::types::Value;
use duckdb::{params, params_from_iter, AccessMode, Config, Connection};

use crate::format::DatabaseFormat;
use crate::models::{Puzzle, PuzzleDatabaseInfo};
use crate::{DbError, Result};

const MAX_PUZZLE_PAGE: usize = 500;
const PUZZLE_BATCH_SIZE: usize = 20;

pub struct PuzzleDatabase {
    conn: Connection,
}

impl PuzzleDatabase {
    pub fn open_read_only(path: &Path) -> Result<Self> {
        match DatabaseFormat::detect_file(path)? {
            DatabaseFormat::LegacySqlite => {
                return Err(DbError::InvalidData(
                    "This puzzle database uses the old SQLite format. Download the latest DuckDB puzzle database."
                        .into(),
                ));
            }
            DatabaseFormat::DuckDb => {}
            DatabaseFormat::Unknown => {
                return Err(DbError::UnsupportedFormat(format!(
                    "{} is not a DuckDB puzzle database",
                    path.display()
                )));
            }
        }
        let config = Config::default().access_mode(AccessMode::ReadOnly)?;
        let conn = Connection::open_with_flags(path, config)?;
        Ok(Self { conn })
    }

    pub fn info(&self, path: &Path) -> Result<PuzzleDatabaseInfo> {
        let puzzle_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM puzzles", [], |row| row.get(0))?;
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(PuzzleDatabaseInfo {
            title: filename,
            description: String::new(),
            puzzle_count: i32::try_from(puzzle_count).unwrap_or(i32::MAX),
            storage_size: path.metadata()?.len(),
            path: path.to_string_lossy().into_owned(),
        })
    }

    pub fn themes(&self) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare("SELECT name FROM themes ORDER BY name")?;
        let mut rows = statement.query([])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(row.get::<_, String>(0)?);
        }
        Ok(result)
    }

    pub fn themes_for_puzzle(&self, puzzle_id: i32) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT t.name FROM themes t JOIN puzzle_themes pt ON t.id = pt.theme_id
             WHERE pt.puzzle_id = ? ORDER BY t.name",
        )?;
        let mut rows = statement.query(params![puzzle_id])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(row.get::<_, String>(0)?);
        }
        Ok(result)
    }

    /// Random puzzles matching the current rating/theme filter (bounded
    /// `limit`, default app batch is 20).
    pub fn random_puzzles(
        &self,
        min_rating: u16,
        max_rating: u16,
        theme: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Puzzle>> {
        let limit = limit.clamp(1, MAX_PUZZLE_PAGE);
        self.query_puzzles(
            min_rating,
            max_rating,
            theme,
            None,
            &format!("ORDER BY random() LIMIT {limit}"),
        )
    }

    /// Bounded keyset page ordered by puzzle id for deterministic streaming.
    pub fn page_puzzles(
        &self,
        min_rating: u16,
        max_rating: u16,
        theme: Option<&str>,
        after_id: Option<i32>,
        limit: usize,
    ) -> Result<Vec<Puzzle>> {
        let limit = limit.clamp(1, MAX_PUZZLE_PAGE);
        self.query_puzzles(
            min_rating,
            max_rating,
            theme,
            after_id,
            &format!("ORDER BY p.id LIMIT {limit}"),
        )
    }

    fn query_puzzles(
        &self,
        min_rating: u16,
        max_rating: u16,
        theme: Option<&str>,
        after_id: Option<i32>,
        tail_sql: &str,
    ) -> Result<Vec<Puzzle>> {
        let mut clauses = vec!["p.rating BETWEEN ? AND ?".to_owned()];
        let mut values = vec![
            Value::BigInt(i64::from(min_rating)),
            Value::BigInt(i64::from(max_rating)),
        ];
        if let Some(theme) = theme {
            clauses.push(
                "EXISTS (SELECT 1 FROM puzzle_themes pt
                  JOIN themes t ON t.id = pt.theme_id
                  WHERE pt.puzzle_id = p.id AND t.name = ?)"
                    .to_owned(),
            );
            values.push(Value::Text(theme.to_owned()));
        }
        if let Some(after_id) = after_id {
            clauses.push("p.id > ?".to_owned());
            values.push(Value::BigInt(after_id.into()));
        }
        let sql = format!(
            "SELECT p.id, p.fen, p.moves, p.rating, p.rating_deviation, p.popularity, p.nb_plays
             FROM puzzles p WHERE {} {tail_sql}",
            clauses.join(" AND ")
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(values))?;
        let mut puzzles = Vec::new();
        while let Some(row) = rows.next()? {
            puzzles.push(Puzzle {
                id: row.get(0)?,
                fen: row.get(1)?,
                moves: row.get(2)?,
                rating: row.get(3)?,
                rating_deviation: row.get(4)?,
                popularity: row.get(5)?,
                nb_plays: row.get(6)?,
            });
        }
        Ok(puzzles)
    }
}

/// Info query matching `get_puzzle_db_info`: `None` when the file is missing
/// or is a legacy SQLite puzzle database; errors propagate for corrupt files.
pub fn puzzle_database_info(path: &Path) -> Result<Option<PuzzleDatabaseInfo>> {
    match DatabaseFormat::detect_file(path) {
        Ok(DatabaseFormat::LegacySqlite) => return Ok(None),
        Ok(DatabaseFormat::DuckDb) => {}
        Ok(DatabaseFormat::Unknown) => {
            return Err(DbError::UnsupportedFormat(format!(
                "{} is not a DuckDB puzzle database",
                path.display()
            )));
        }
        Err(DbError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    }
    let db = PuzzleDatabase::open_read_only(path)?;
    Ok(Some(db.info(path)?))
}

/// Cache + command wrappers matching `src-tauri/src/puzzle.rs` (`get_puzzle`,
/// `get_puzzle_themes`, `get_themes_for_puzzle`, `delete_puzzle_database`).
#[derive(Debug, Default)]
pub struct PuzzleCache {
    cache: VecDeque<Puzzle>,
    file: String,
    min_rating: u16,
    max_rating: u16,
    theme: Option<String>,
}

impl PuzzleCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.file.clear();
        self.theme = None;
    }

    fn load(
        &mut self,
        file: &Path,
        min_rating: u16,
        max_rating: u16,
        theme: Option<&str>,
    ) -> Result<()> {
        let file = file.to_string_lossy().into_owned();
        if self.cache.is_empty()
            || self.min_rating != min_rating
            || self.max_rating != max_rating
            || self.theme.as_deref() != theme
            || self.file != file
        {
            self.cache.clear();
            let db = PuzzleDatabase::open_read_only(Path::new(&file))?;
            self.cache = db
                .random_puzzles(min_rating, max_rating, theme, PUZZLE_BATCH_SIZE)?
                .into();
            self.file = file;
            self.min_rating = min_rating;
            self.max_rating = max_rating;
            self.theme = theme.map(str::to_owned);
        }
        Ok(())
    }

    pub fn next_puzzle(
        &mut self,
        file: &Path,
        min_rating: u16,
        max_rating: u16,
        theme: Option<&str>,
    ) -> Result<Puzzle> {
        self.load(file, min_rating, max_rating, theme)?;
        self.cache.pop_front().ok_or(DbError::NoPuzzles)
    }
}

static PUZZLE_CACHE: LazyLock<Mutex<PuzzleCache>> =
    LazyLock::new(|| Mutex::new(PuzzleCache::new()));

/// `get_puzzle`: caches a random 20-puzzle batch per filters/file and serves
/// the next one; reloads when filters change or the batch is exhausted.
pub fn get_puzzle(
    file: &Path,
    min_rating: u16,
    max_rating: u16,
    theme: Option<&str>,
) -> Result<Puzzle> {
    let mut cache = PUZZLE_CACHE
        .lock()
        .map_err(|_| DbError::InvalidData("puzzle cache mutex poisoned".into()))?;
    cache.next_puzzle(file, min_rating, max_rating, theme)
}

pub fn get_puzzle_db_info(file: &Path) -> Result<Option<PuzzleDatabaseInfo>> {
    puzzle_database_info(file)
}

pub fn get_puzzle_themes(file: &Path) -> Result<Vec<String>> {
    PuzzleDatabase::open_read_only(file)?.themes()
}

pub fn get_themes_for_puzzle(file: &Path, puzzle_id: i32) -> Result<Vec<String>> {
    PuzzleDatabase::open_read_only(file)?.themes_for_puzzle(puzzle_id)
}

pub fn delete_puzzle_database(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(DbError::Io(error)),
    }
    if let Ok(mut cache) = PUZZLE_CACHE.lock() {
        if cache.file == file.to_string_lossy().into_owned() {
            cache.clear();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &Path) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            "CREATE TABLE puzzles (
                id INTEGER PRIMARY KEY,
                fen VARCHAR,
                moves VARCHAR,
                rating INTEGER,
                rating_deviation INTEGER,
                popularity INTEGER,
                nb_plays INTEGER
            );
            CREATE TABLE themes (id INTEGER PRIMARY KEY, name VARCHAR);
            CREATE TABLE puzzle_themes (puzzle_id INTEGER, theme_id INTEGER);
            INSERT INTO puzzles VALUES
                (1, 'fen1', 'e2e4 e7e5', 1500, 80, 90, 100),
                (2, 'fen2', 'd2d4 d7d5', 1800, 75, 85, 200),
                (3, 'fen3', 'c2c4 c7c5', 2100, 70, 80, 300);
            INSERT INTO themes VALUES (1, 'fork'), (2, 'mate');
            INSERT INTO puzzle_themes VALUES (1, 1), (2, 1), (2, 2);",
        )
        .unwrap();
        db.execute_batch("CHECKPOINT;").unwrap();
    }

    #[test]
    fn reads_puzzle_info_themes_and_bounded_pages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("puzzles.duckdb");
        fixture(&path);
        let before = std::fs::read(&path).unwrap();

        let info = puzzle_database_info(&path).unwrap().unwrap();
        assert_eq!(info.title, "puzzles.duckdb");
        assert_eq!(info.description, "");
        assert_eq!(info.puzzle_count, 3);
        assert_eq!(info.path, path.to_string_lossy().to_string());

        let db = PuzzleDatabase::open_read_only(&path).unwrap();
        assert_eq!(db.themes().unwrap(), vec!["fork", "mate"]);
        assert_eq!(db.themes_for_puzzle(2).unwrap(), vec!["fork", "mate"]);

        let page = db.page_puzzles(1400, 2000, None, None, 1).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, 1);
        let next = db.page_puzzles(1400, 2000, None, Some(page[0].id), 10).unwrap();
        assert_eq!(next.iter().map(|p| p.id).collect::<Vec<_>>(), [2]);

        let themed = db.page_puzzles(1400, 2200, Some("mate"), None, 10).unwrap();
        assert_eq!(themed.iter().map(|p| p.id).collect::<Vec<_>>(), [2]);

        let random = db.random_puzzles(1400, 2200, Some("fork"), 2).unwrap();
        assert_eq!(random.len(), 2);
        assert!(random.iter().all(|p| p.id == 1 || p.id == 2));
        // Read-only operations never modify the file.
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn missing_and_legacy_puzzle_databases_are_handled() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.duckdb");
        assert!(puzzle_database_info(&missing).unwrap().is_none());
        assert!(PuzzleDatabase::open_read_only(&missing).is_err());

        let legacy = dir.path().join("legacy.duckdb");
        std::fs::write(&legacy, b"SQLite format 3\0legacy").unwrap();
        assert!(puzzle_database_info(&legacy).unwrap().is_none());
        let error = PuzzleDatabase::open_read_only(&legacy).err().unwrap();
        assert!(matches!(error, DbError::InvalidData(message) if message.contains("old SQLite")));
    }

    #[test]
    fn cache_command_wrappers_and_delete_match_v03_behaviour() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache-puzzles.duckdb");
        fixture(&path);

        let info = get_puzzle_db_info(&path).unwrap().unwrap();
        assert_eq!(info.puzzle_count, 3);
        assert_eq!(get_puzzle_themes(&path).unwrap(), vec!["fork", "mate"]);
        assert_eq!(
            get_themes_for_puzzle(&path, 1).unwrap(),
            vec!["fork"]
        );
        assert!(get_puzzle_db_info(&dir.path().join("missing.duckdb"))
            .unwrap()
            .is_none());

        let mut cache = PuzzleCache::new();
        let first = cache.next_puzzle(&path, 1400, 2200, None).unwrap();
        assert!(matches!(first.id, 1 | 2 | 3));
        let second = cache.next_puzzle(&path, 1400, 2200, None).unwrap();
        assert!(matches!(second.id, 1 | 2 | 3));
        let one = get_puzzle(&path, 1400, 2200, Some("mate")).unwrap();
        assert_eq!(one.id, 2);

        delete_puzzle_database(&path).unwrap();
        assert!(!path.exists());
        // Deleting a missing puzzle DB is a no-op like v0.3.3.
        delete_puzzle_database(&path).unwrap();
        assert!(get_puzzle_themes(&path).is_err());
    }

    #[test]
    fn empty_puzzle_database_reports_no_puzzles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty-puzzles.duckdb");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE puzzles (
                    id INTEGER PRIMARY KEY, fen VARCHAR, moves VARCHAR, rating INTEGER,
                    rating_deviation INTEGER, popularity INTEGER, nb_plays INTEGER
                 );
                 CREATE TABLE themes (id INTEGER PRIMARY KEY, name VARCHAR);
                 CREATE TABLE puzzle_themes (puzzle_id INTEGER, theme_id INTEGER);",
            )
            .unwrap();
            db.execute_batch("CHECKPOINT;").unwrap();
        }
        let mut cache = PuzzleCache::new();
        let error = cache.next_puzzle(&path, 1000, 2000, None).err().unwrap();
        assert!(matches!(error, DbError::NoPuzzles));
    }
}
