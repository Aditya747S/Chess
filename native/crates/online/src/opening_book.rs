//! Opening training dataset parsing (JSON), SQLite opening-book reader and
//! PGN book generation ported from v0.3.3 `SqliteOpeningBook.tsx`,
//! `src/data/openingTraining.json`, `scripts/generate-opening-book.mjs` and
//! the SQLite schema of `src-tauri/data/opening_book.sqlite`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::error::OnlineError;
use crate::opening_training::{tokenize_pgn, OpeningBookEntry, OPENING_TRAINING_BOOK_JSON};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningTrainingRecord {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub variation: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub eco: String,
    #[serde(default)]
    pub pgn: String,
    #[serde(default)]
    pub is_detailed: bool,
}

impl From<&OpeningTrainingRecord> for OpeningBookEntry {
    fn from(record: &OpeningTrainingRecord) -> Self {
        Self {
            pgn: record.pgn.clone(),
            family: Some(record.family.clone()),
        }
    }
}

pub fn parse_opening_training_value(raw: &serde_json::Value) -> Vec<OpeningTrainingRecord> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let mut records = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(id) = object.get("id").and_then(serde_json::Value::as_i64) else {
            continue;
        };
        let field = |name: &str| {
            object
                .get(name)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        records.push(OpeningTrainingRecord {
            id,
            family: field("family"),
            variation: field("variation"),
            display_name: field("displayName"),
            eco: field("eco"),
            pgn: field("pgn"),
            is_detailed: object
                .get("isDetailed")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        });
    }
    records
}

pub fn parse_opening_training_json(json: &str) -> Vec<OpeningTrainingRecord> {
    serde_json::from_str::<serde_json::Value>(json)
        .map(|raw| parse_opening_training_value(&raw))
        .unwrap_or_default()
}

pub fn default_opening_training_records() -> Vec<OpeningTrainingRecord> {
    static RECORDS: LazyLock<Vec<OpeningTrainingRecord>> =
        LazyLock::new(|| parse_opening_training_json(OPENING_TRAINING_BOOK_JSON));
    RECORDS.clone()
}

pub fn default_opening_book_entries() -> Vec<OpeningBookEntry> {
    default_opening_training_records()
        .iter()
        .map(OpeningBookEntry::from)
        .collect()
}

pub fn opening_book_entries_from_records(records: &[OpeningTrainingRecord]) -> Vec<OpeningBookEntry> {
    records.iter().map(OpeningBookEntry::from).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqliteNextMove {
    pub san: String,
    pub count: u32,
    pub eco: String,
    pub sample_name: String,
}

/// Computes next move counts across the bundled opening lines.
pub fn next_moves_in_lines(
    records: &[OpeningTrainingRecord],
    played_sans: &[String],
) -> Vec<SqliteNextMove> {
    let mut counts: BTreeMap<String, SqliteNextMove> = BTreeMap::new();
    for record in records {
        let tokens = tokenize_pgn(&record.pgn);
        if tokens.len() <= played_sans.len() {
            continue;
        }
        if !tokens
            .iter()
            .zip(played_sans.iter())
            .all(|(token, played)| token == played)
        {
            continue;
        }
        let next_san = &tokens[played_sans.len()];
        if let Some(current) = counts.get_mut(next_san) {
            current.count += 1;
        } else {
            counts.insert(
                next_san.clone(),
                SqliteNextMove {
                    san: next_san.clone(),
                    count: 1,
                    eco: record.eco.clone(),
                    sample_name: record.display_name.clone(),
                },
            );
        }
    }
    let mut out: Vec<SqliteNextMove> = counts.into_values().collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.san.cmp(&b.san)));
    out
}

/// Matching opening lines from `SqliteOpeningBook.tsx`: when `query` is
/// non-empty it searches displayName/ECO/PGN; otherwise it matches the played
/// prefix. Results are capped at 40.
pub fn matching_opening_lines<'a>(
    records: &'a [OpeningTrainingRecord],
    played_sans: &[String],
    query: &str,
) -> Vec<&'a OpeningTrainingRecord> {
    let needle = query.trim().to_lowercase();
    let mut lines = Vec::new();
    for record in records {
        let tokens = tokenize_pgn(&record.pgn);
        let mut prefix_match = played_sans.len() <= tokens.len();
        if prefix_match {
            for (index, played) in played_sans.iter().enumerate() {
                if &tokens[index] != played {
                    prefix_match = false;
                    break;
                }
            }
        }
        let matches = if !needle.is_empty() {
            record.display_name.to_lowercase().contains(&needle)
                || record.eco.to_lowercase().contains(&needle)
                || record.pgn.to_lowercase().contains(&needle)
        } else {
            prefix_match
        };
        if matches {
            lines.push(record);
            if lines.len() >= 40 {
                break;
            }
        }
    }
    lines
}

fn tag(name: &str, value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("[{name} \"{escaped}\"]")
}

/// Builds the PGN opening book written by `scripts/generate-opening-book.mjs`.
pub fn generate_opening_book_pgn(records: &[OpeningTrainingRecord]) -> String {
    let games: Vec<String> = records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let opening = if record.display_name.is_empty() {
                record.family.as_str()
            } else {
                record.display_name.as_str()
            };
            [
                tag("Event", "Opening Training Book"),
                tag("Site", "Chess"),
                tag("Game", &(index + 1).to_string()),
                tag("ECO", &record.eco),
                tag("Opening", opening),
                tag("Result", "*"),
                String::new(),
                format!("{} *", record.pgn),
                String::new(),
            ]
            .join("\n")
        })
        .collect();
    games.join("\n")
}

// ------------------------------------------------------------- SQLite book

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningBookRow {
    pub id: i64,
    pub eco: String,
    pub family: String,
    pub name: String,
    pub pgn: String,
    pub ply_count: i64,
    pub source: String,
}

pub struct SqliteOpeningBook {
    conn: Connection,
}

pub const SQLITE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS metadata (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS openings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    eco TEXT NOT NULL,
    family TEXT NOT NULL,
    name TEXT NOT NULL,
    pgn TEXT NOT NULL,
    ply_count INTEGER NOT NULL,
    source TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS fritz12_training (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    family TEXT NOT NULL,
    variation TEXT NOT NULL,
    display_name TEXT NOT NULL,
    eco TEXT NOT NULL,
    pgn TEXT NOT NULL,
    ply_count INTEGER NOT NULL,
    is_detailed INTEGER NOT NULL
);
"#;

impl SqliteOpeningBook {
    pub fn open(path: &Path) -> Result<Self, OnlineError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SQLITE_SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn open_read_only(path: &Path) -> Result<Self, OnlineError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { conn })
    }

    pub fn from_connection(conn: Connection) -> Self {
        Self { conn }
    }

    pub fn in_memory() -> Result<Self, OnlineError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SQLITE_SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn metadata(&self) -> Result<BTreeMap<String, String>, OnlineError> {
        let mut statement = self.conn.prepare("SELECT key, value FROM metadata ORDER BY key")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut metadata = BTreeMap::new();
        for row in rows {
            let (key, value) = row?;
            metadata.insert(key, value);
        }
        Ok(metadata)
    }

    pub fn openings(&self) -> Result<Vec<OpeningBookRow>, OnlineError> {
        let mut statement = self.conn.prepare(
            "SELECT id, eco, family, name, pgn, ply_count, source FROM openings ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(OpeningBookRow {
                id: row.get(0)?,
                eco: row.get(1)?,
                family: row.get(2)?,
                name: row.get(3)?,
                pgn: row.get(4)?,
                ply_count: row.get(5)?,
                source: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn training_entries(&self) -> Result<Vec<OpeningTrainingRecord>, OnlineError> {
        let mut statement = self.conn.prepare(
            "SELECT id, family, variation, display_name, eco, pgn, is_detailed FROM fritz12_training ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(OpeningTrainingRecord {
                id: row.get(0)?,
                family: row.get(1)?,
                variation: row.get(2)?,
                display_name: row.get(3)?,
                eco: row.get(4)?,
                pgn: row.get(5)?,
                is_detailed: row.get::<_, i64>(6)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn set_metadata(&self, key: &str, value: &str) -> Result<(), OnlineError> {
        self.conn.execute(
            "INSERT INTO metadata(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )?;
        Ok(())
    }

    pub fn insert_opening(&self, row: &OpeningBookRow) -> Result<(), OnlineError> {
        self.conn.execute(
            "INSERT INTO openings(eco, family, name, pgn, ply_count, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (
                &row.eco,
                &row.family,
                &row.name,
                &row.pgn,
                row.ply_count,
                &row.source,
            ),
        )?;
        Ok(())
    }

    pub fn insert_training_record(&self, record: &OpeningTrainingRecord) -> Result<(), OnlineError> {
        self.conn.execute(
            "INSERT INTO fritz12_training(family, variation, display_name, eco, pgn, ply_count, is_detailed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                &record.family,
                &record.variation,
                &record.display_name,
                &record.eco,
                &record.pgn,
                tokenize_pgn(&record.pgn).len() as i64,
                i64::from(record.is_detailed),
            ),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_records_and_generates_pgn_book() {
        let records = parse_opening_training_json(
            r#"[
                {"id":1,"family":"Alekhine","variation":"","displayName":"Alekhine's Defence","eco":"B02","pgn":"1. e4 Nf6","isDetailed":false},
                {"id":2,"family":"Bad","variation":"","displayName":"","eco":"","pgn":"1. d4","isDetailed":true}
            ]"#,
        );
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].display_name, "Alekhine's Defence");
        assert!(records[1].is_detailed);
        let pgn = generate_opening_book_pgn(&records);
        assert!(pgn.contains("[Event \"Opening Training Book\"]"));
        assert!(pgn.contains("[Game \"1\"]"));
        assert!(pgn.contains("[Opening \"Alekhine's Defence\"]"));
        assert!(pgn.contains("1. e4 Nf6 *"));
        assert!(pgn.contains("[Game \"2\"]"));
        assert!(pgn.contains("[Opening \"Bad\"]"));
    }

    #[test]
    fn default_dataset_is_parsed() {
        let records = default_opening_training_records();
        assert!(records.len() > 100);
        assert!(records.iter().any(|record| record.display_name.contains("Alekhine")));
        let entries = default_opening_book_entries();
        assert_eq!(entries.len(), records.len());
    }

    #[test]
    fn computes_next_moves_and_matching_lines() {
        let records = parse_opening_training_json(
            r#"[
                {"id":1,"family":"Sicilian","variation":"","displayName":"Sicilian","eco":"B20","pgn":"1. e4 c5 2. Nf3","isDetailed":false},
                {"id":2,"family":"Sicilian","variation":"","displayName":"Sicilian Closed","eco":"B23","pgn":"1. e4 c5 2. Nc3","isDetailed":true},
                {"id":3,"family":"Open","variation":"","displayName":"Open Game","eco":"C20","pgn":"1. e4 e5 2. Nf3","isDetailed":false},
                {"id":4,"family":"Closed","variation":"","displayName":"Closed Game","eco":"D06","pgn":"1. d4 d5 2. c4","isDetailed":false}
            ]"#,
        );
        let played = vec!["e4".to_owned()];
        let next = next_moves_in_lines(&records, &played);
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].san, "c5");
        assert_eq!(next[0].count, 2);
        assert_eq!(next[0].eco, "B20");
        assert_eq!(next[1].san, "e5");
        let lines = matching_opening_lines(&records, &played, "");
        assert_eq!(lines.len(), 3);
        let searched = matching_opening_lines(&records, &played, "closed");
        assert_eq!(searched.len(), 2);
        assert!(matching_opening_lines(&records, &played, "zzz").is_empty());
    }

    #[test]
    fn sqlite_round_trip_matches_opening_book_schema() {
        let book = SqliteOpeningBook::in_memory().unwrap();
        book.set_metadata("source", "chess-openings").unwrap();
        let row = OpeningBookRow {
            id: 0,
            eco: "C20".into(),
            family: "King's Pawn".into(),
            name: "King's Pawn Game".into(),
            pgn: "1. e4 e5".into(),
            ply_count: 2,
            source: "lichess".into(),
        };
        book.insert_opening(&row).unwrap();
        let record = OpeningTrainingRecord {
            id: 0,
            family: "Sicilian".into(),
            variation: "Open".into(),
            display_name: "Sicilian: Open".into(),
            eco: "B20".into(),
            pgn: "1. e4 c5".into(),
            is_detailed: true,
        };
        book.insert_training_record(&record).unwrap();
        let metadata = book.metadata().unwrap();
        assert_eq!(metadata.get("source").map(String::as_str), Some("chess-openings"));
        let openings = book.openings().unwrap();
        assert_eq!(openings.len(), 1);
        assert_eq!(openings[0].name, "King's Pawn Game");
        let records = book.training_entries().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].display_name, "Sicilian: Open");
        assert!(records[0].is_detailed);
    }
}
