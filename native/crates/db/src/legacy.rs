//! Bounded, read-only reader for the released SQLite game database format.
//!
//! The source file is opened with `SQLITE_OPEN_READ_ONLY`; tests only operate
//! on temporary fixtures. Pages use keyset pagination (`Games.ID > ?`) so a
//! page never depends on `OFFSET` scanning and allocates at most
//! `MAX_PAGE_SIZE + 1` rows. Move blobs stay raw here; `legacy_encoding`
//! decodes them and `migration::convert_legacy_database` writes the new
//! DuckDB v2 database without mutating the source.

use std::path::Path;

use rusqlite::{Connection as Sqlite, OpenFlags, OptionalExtension};

use crate::format::DatabaseFormat;
use crate::{DbError, Result};

pub const DEFAULT_PAGE_SIZE: usize = 100;
pub const MAX_PAGE_SIZE: usize = 1000;

/// Raw row from the legacy SQLite `Games` join. Field values preserve the
/// source columns; `moves` is the legacy encoded BLOB (NULL preserved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyGame {
    pub id: i64,
    pub event: Option<String>,
    pub site: Option<String>,
    pub date: Option<String>,
    pub time: Option<String>,
    pub round: Option<String>,
    pub white: Option<String>,
    pub black: Option<String>,
    pub white_elo: Option<String>,
    pub black_elo: Option<String>,
    pub result: Option<String>,
    pub time_control: Option<String>,
    /// Present in the released schema; current `legacy.rs` conversion does not
    /// select it, so exposing it prevents silent loss in the new path.
    pub eco: Option<String>,
    pub fen: Option<String>,
    pub moves: Option<Vec<u8>>,
    /// Optional `Variant` column in extended legacy databases (NULL when the
    /// released schema has no such column).
    pub variant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyPage {
    pub games: Vec<LegacyGame>,
    /// Pass to the next `page_after` call; `None` when the page is empty.
    pub next_after_id: Option<i64>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacySqliteInfo {
    pub title: Option<String>,
    pub description: Option<String>,
    pub game_count: u64,
    pub player_count: u64,
    pub event_count: u64,
}

pub struct LegacySqliteReader {
    conn: Sqlite,
    has_variant_column: bool,
}

fn table_has_column(conn: &Sqlite, table: &str, column: &str) -> Result<bool> {
    // Table/column names are fixed internal constants, never user input.
    let mut statement = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.eq_ignore_ascii_case(column) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl LegacySqliteReader {
    /// Opens a legacy SQLite database read-only after checking its magic
    /// header. Never creates or modifies the file.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let format = DatabaseFormat::detect_file(path)?;
        if format != DatabaseFormat::LegacySqlite {
            return Err(DbError::UnsupportedFormat(format!(
                "{} is not a legacy SQLite database",
                path.display()
            )));
        }
        let conn = Sqlite::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let has_variant_column = table_has_column(&conn, "Games", "Variant").unwrap_or(false);
        Ok(Self {
            conn,
            has_variant_column,
        })
    }

    fn info_value(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .conn
            .query_row(
                "SELECT Value FROM Info WHERE Name = ?1 LIMIT 1",
                rusqlite::params![key],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?;
        Ok(value.flatten())
    }

    fn count(&self, table: &str) -> Result<u64> {
        // Table names are fixed internal constants, not user input.
        let count: i64 = self
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })?;
        u64::try_from(count).map_err(|_| DbError::InvalidData("negative row count".into()))
    }

    /// Reads title/description and counts without loading game rows.
    pub fn info(&self) -> Result<LegacySqliteInfo> {
        Ok(LegacySqliteInfo {
            title: self.info_value("Title")?,
            description: self.info_value("Description")?,
            game_count: self.count("Games")?,
            player_count: self.count("Players")?,
            event_count: self.count("Events")?,
        })
    }

    /// Returns one bounded keyset page ordered by `Games.ID`.
    pub fn page_after(&self, after_id: Option<i64>, limit: usize) -> Result<LegacyPage> {
        let limit = limit.clamp(1, MAX_PAGE_SIZE);
        let fetch = limit + 1;
        let variant_column = if self.has_variant_column {
            "g.Variant AS variant"
        } else {
            "NULL AS variant"
        };
        let sql = format!(
            "SELECT g.ID AS id, e.Name AS event, s.Name AS site,
                g.Date AS date, g.UTCTime AS time, CAST(g.Round AS TEXT) AS round,
                w.Name AS white, b.Name AS black,
                CAST(g.WhiteElo AS TEXT) AS white_elo,
                CAST(g.BlackElo AS TEXT) AS black_elo,
                CAST(g.Result AS TEXT) AS result,
                g.TimeControl AS time_control, g.ECO AS eco, g.FEN AS fen,
                g.Moves AS moves, {variant_column}
             FROM Games g
             LEFT JOIN Events e ON e.ID = g.EventID
             LEFT JOIN Sites s ON s.ID = g.SiteID
             LEFT JOIN Players w ON w.ID = g.WhiteID
             LEFT JOIN Players b ON b.ID = g.BlackID
             WHERE g.ID > ?1
             ORDER BY g.ID
             LIMIT ?2"
        );
        let mut statement = self.conn.prepare(&sql)?;

        let mut games = Vec::with_capacity(fetch);
        let mut rows = statement.query(rusqlite::params![
            after_id.unwrap_or(i64::MIN),
            fetch as i64
        ])?;
        while let Some(row) = rows.next()? {
            games.push(LegacyGame {
                id: row.get("id")?,
                event: row.get("event")?,
                site: row.get("site")?,
                date: row.get("date")?,
                time: row.get("time")?,
                round: row.get("round")?,
                white: row.get("white")?,
                black: row.get("black")?,
                white_elo: row.get("white_elo")?,
                black_elo: row.get("black_elo")?,
                result: row.get("result")?,
                time_control: row.get("time_control")?,
                eco: row.get("eco")?,
                fen: row.get("fen")?,
                moves: row.get("moves")?,
                variant: row.get("variant")?,
            });
        }
        let has_more = games.len() > limit;
        if has_more {
            games.truncate(limit);
        }
        let next_after_id = games.last().map(|game| game.id);
        Ok(LegacyPage {
            games,
            next_after_id,
            has_more,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &Path, games: usize) -> Sqlite {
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
                BlackElo INTEGER, Result TEXT, TimeControl TEXT, ECO TEXT, FEN TEXT, Moves BLOB);",
        )
        .unwrap();
        for index in 0..games {
            db.execute(
                "INSERT INTO Games VALUES (?, 1, 1, '2020.??.??', '12:34:56', ?, 1, 2,
                    2400, 2300, '1-0', '300+3', 'C20', NULL, ?)",
                rusqlite::params![(index as i64) * 10 + 42, index as i64 + 1, vec![12u8, 12, 255, 254]],
            )
            .unwrap();
        }
        db
    }

    #[test]
    fn pages_are_bounded_keyset_ordered_and_preserve_raw_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db3");
        let db = fixture(&path, 5);
        drop(db);
        let before = std::fs::read(&path).unwrap();

        let reader = LegacySqliteReader::open_read_only(&path).unwrap();
        let info = reader.info().unwrap();
        assert_eq!(info.title.as_deref(), Some("A \"quoted\" title"));
        assert_eq!(info.description.as_deref(), Some("Old games"));
        assert_eq!(info.game_count, 5);
        assert_eq!(info.player_count, 2);
        assert_eq!(info.event_count, 1);

        // limit 0 is clamped to 1; oversized limits are capped internally.
        let first = reader.page_after(None, 2).unwrap();
        assert!(first.has_more);
        assert_eq!(first.games.len(), 2);
        assert_eq!(first.games[0].id, 42);
        assert_eq!(first.games[1].id, 52);
        assert_eq!(first.next_after_id, Some(52));
        assert_eq!(first.games[0].eco.as_deref(), Some("C20"));
        assert_eq!(first.games[0].round.as_deref(), Some("1"));
        assert_eq!(first.games[0].moves.as_deref(), Some(&[12u8, 12, 255, 254][..]));
        assert_eq!(first.games[0].white_elo.as_deref(), Some("2400"));

        let second = reader.page_after(first.next_after_id, 2).unwrap();
        assert_eq!(second.games.iter().map(|g| g.id).collect::<Vec<_>>(), [62, 72]);
        assert!(second.has_more);
        let last = reader.page_after(second.next_after_id, 2).unwrap();
        assert_eq!(last.games.iter().map(|g| g.id).collect::<Vec<_>>(), [82]);
        assert!(!last.has_more);
        let empty = reader.page_after(last.next_after_id, 2).unwrap();
        assert!(empty.games.is_empty());
        assert_eq!(empty.next_after_id, None);

        assert_eq!(reader.page_after(None, 0).unwrap().games.len(), 1);
        // Reading never modifies the source.
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn rejects_non_sqlite_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("not.db3");
        std::fs::write(&path, b"not sqlite").unwrap();
        let error = LegacySqliteReader::open_read_only(&path).err().unwrap();
        assert!(matches!(error, DbError::UnsupportedFormat(_)));
    }
}
