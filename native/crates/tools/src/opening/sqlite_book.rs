//! SQLite opening book support:
//! - the pure panel logic of `SqliteOpeningBook.tsx` (book moves, next moves
//!   in the bundled training lines and filtered matching lines);
//! - read/write helpers for the bundled `src-tauri/data/opening_book.sqlite`
//!   schema (`metadata`, `openings`, `fritz12_training`).

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};

use crate::error::{Result as ToolsResult, ToolsError};

use super::training::{OpeningTrainingEntry, locale_compare, tokenize_pgn};

/// One row of the bundled `openings` table (`chess-openings` ECO data).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoOpeningRow {
    pub id: i64,
    pub eco: String,
    pub family: String,
    pub name: String,
    pub pgn: String,
    pub ply_count: i64,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextMove {
    pub san: String,
    pub count: u32,
    pub eco: String,
    pub sample_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBookPanel {
    pub next_moves: Vec<NextMove>,
    pub matching_lines: Vec<OpeningTrainingEntry>,
}

/// `nextMoves`/`matchingLines` useMemo from `SqliteOpeningBook.tsx`.
pub fn sqlite_opening_book_panel(
    entries: &[OpeningTrainingEntry],
    played_sans: &[String],
    query: &str,
) -> OpeningBookPanel {
    let mut move_counts: BTreeMap<String, NextMove> = BTreeMap::new();
    let q = query.trim().to_lowercase();
    let mut lines: Vec<OpeningTrainingEntry> = Vec::new();

    for entry in entries {
        let tokens = tokenize_pgn(&entry.pgn);
        let mut prefix_match = played_sans.len() <= tokens.len();
        if prefix_match {
            for (index, san) in played_sans.iter().enumerate() {
                if tokens.get(index) != Some(san) {
                    prefix_match = false;
                    break;
                }
            }
        }

        if prefix_match && played_sans.len() < tokens.len() {
            let next_san = tokens[played_sans.len()].clone();
            if let Some(current) = move_counts.get_mut(&next_san) {
                current.count = current.count.saturating_add(1);
            } else {
                move_counts.insert(
                    next_san.clone(),
                    NextMove {
                        san: next_san,
                        count: 1,
                        eco: entry.eco.clone(),
                        sample_name: entry.display_name.clone(),
                    },
                );
            }
        }

        let matches = if q.is_empty() {
            prefix_match
        } else {
            entry.display_name.to_lowercase().contains(&q)
                || entry.eco.to_lowercase().contains(&q)
                || entry.pgn.to_lowercase().contains(&q)
        };
        if matches {
            lines.push(entry.clone());
        }
    }

    let mut next_moves: Vec<NextMove> = move_counts.into_values().collect();
    next_moves.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| locale_compare(&a.san, &b.san))
    });
    lines.truncate(40);
    OpeningBookPanel {
        next_moves,
        matching_lines: lines,
    }
}

/// `playLine(pgn)` from `SqliteOpeningBook.tsx`: returns the next move in a
/// line after the already played SAN prefix, provided the line is legal from
/// the start and the prefix matches.
pub fn play_line_next_move(pgn: &str, played_sans: &[String]) -> Option<String> {
    let tokens = tokenize_pgn(pgn);
    if tokens.len() <= played_sans.len() {
        return None;
    }
    if tokens
        .iter()
        .take(played_sans.len())
        .zip(played_sans.iter())
        .any(|(token, played)| token != played)
    {
        return None;
    }
    let mut pos = chess_core::GamePosition::start(chess_core::Variant::Standard);
    for token in tokens.iter().take(played_sans.len() + 1) {
        let mv = pos.parse_san(token).ok()?;
        if !pos.is_legal(mv) {
            return None;
        }
        pos.play_unchecked(mv);
    }
    tokens.get(played_sans.len()).cloned()
}

fn open_read_only(path: &Path) -> ToolsResult<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(ToolsError::from)
}

pub fn read_opening_book_metadata(path: &Path) -> ToolsResult<BTreeMap<String, String>> {
    let conn = open_read_only(path)?;
    let mut stmt = conn.prepare("SELECT key, value FROM metadata")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (key, value) = row?;
        map.insert(key, value);
    }
    Ok(map)
}

/// Reads every ECO opening row sorted by id (3641 rows in the bundled file).
pub fn read_eco_openings(path: &Path) -> ToolsResult<Vec<EcoOpeningRow>> {
    let conn = open_read_only(path)?;
    let mut stmt = conn.prepare(
        "SELECT id, eco, family, name, pgn, ply_count, source FROM openings ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(EcoOpeningRow {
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

/// Reads the bundled `fritz12_training` table as opening-training entries.
pub fn read_fritz12_training(path: &Path) -> ToolsResult<Vec<OpeningTrainingEntry>> {
    let conn = open_read_only(path)?;
    let mut stmt = conn.prepare(
        "SELECT id, family, variation, display_name, eco, pgn, is_detailed \
         FROM fritz12_training ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(OpeningTrainingEntry {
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

/// Bounded search over the ECO `openings` table (case-insensitive substring
/// match on ECO, family, name or PGN).
pub fn search_eco_openings(
    path: &Path,
    query: &str,
    limit: usize,
) -> ToolsResult<Vec<EcoOpeningRow>> {
    let limit = limit.clamp(1, 500) as i64;
    let needle = format!("%{}%", query.trim().to_lowercase());
    let conn = open_read_only(path)?;
    let mut stmt = conn.prepare(
        "SELECT id, eco, family, name, pgn, ply_count, source FROM openings \
         WHERE lower(eco) LIKE ?1 OR lower(family) LIKE ?1 OR lower(name) LIKE ?1 \
         OR lower(pgn) LIKE ?1 ORDER BY eco, id LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![needle, limit], |row| {
        Ok(EcoOpeningRow {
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

/// Writes the observed `opening_book.sqlite` schema and rows (used by data
/// builders/tests; never rewrites an existing production file implicitly).
pub fn write_sqlite_opening_book(
    path: &Path,
    metadata: &BTreeMap<String, String>,
    eco_openings: &[EcoOpeningRow],
    training: &[OpeningTrainingEntry],
) -> ToolsResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    let tx = conn.transaction()?;
    tx.execute_batch(
        "CREATE TABLE metadata (\n\
             key TEXT PRIMARY KEY,\n\
             value TEXT NOT NULL\n\
         );\n\
         CREATE TABLE openings (\n\
             id INTEGER PRIMARY KEY AUTOINCREMENT,\n\
             eco TEXT NOT NULL,\n\
             family TEXT NOT NULL,\n\
             name TEXT NOT NULL,\n\
             pgn TEXT NOT NULL,\n\
             ply_count INTEGER NOT NULL,\n\
             source TEXT NOT NULL\n\
         );\n\
         CREATE TABLE fritz12_training (\n\
             id INTEGER PRIMARY KEY AUTOINCREMENT,\n\
             family TEXT NOT NULL,\n\
             variation TEXT NOT NULL,\n\
             display_name TEXT NOT NULL,\n\
             eco TEXT NOT NULL,\n\
             pgn TEXT NOT NULL,\n\
             ply_count INTEGER NOT NULL,\n\
             is_detailed INTEGER NOT NULL\n\
         );\n\
         CREATE INDEX idx_openings_eco ON openings(eco);\n\
         CREATE INDEX idx_openings_family ON openings(family);\n\
         CREATE INDEX idx_training_family ON fritz12_training(family);\n\
         CREATE INDEX idx_training_detailed ON fritz12_training(is_detailed);",
    )?;
    {
        let mut stmt = tx.prepare("INSERT INTO metadata (key, value) VALUES (?1, ?2)")?;
        for (key, value) in metadata {
            stmt.execute(params![key, value])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO openings (id, eco, family, name, pgn, ply_count, source) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for row in eco_openings {
            stmt.execute(params![
                row.id,
                &row.eco,
                &row.family,
                &row.name,
                &row.pgn,
                row.ply_count,
                &row.source
            ])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO fritz12_training \
             (id, family, variation, display_name, eco, pgn, ply_count, is_detailed) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for entry in training {
            let ply_count = crate::opening::training::compute_position(&entry.pgn).1.len() as i64;
            stmt.execute(params![
                entry.id,
                &entry.family,
                &entry.variation,
                &entry.display_name,
                &entry.eco,
                &entry.pgn,
                ply_count,
                if entry.is_detailed { 1i64 } else { 0i64 }
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opening::training::default_opening_training_entries;

    #[test]
    fn panel_counts_next_moves_filters_and_limits_lines() {
        let entries = vec![
            OpeningTrainingEntry {
                id: 1,
                family: "Open".to_owned(),
                variation: String::new(),
                display_name: "Open Game".to_owned(),
                eco: "C20".to_owned(),
                pgn: "1. e4 e5 2. Nf3".to_owned(),
                is_detailed: false,
            },
            OpeningTrainingEntry {
                id: 2,
                family: "Sicilian".to_owned(),
                variation: String::new(),
                display_name: "Sicilian".to_owned(),
                eco: "B20".to_owned(),
                pgn: "1. e4 c5 2. Nf3".to_owned(),
                is_detailed: false,
            },
            OpeningTrainingEntry {
                id: 3,
                family: "Closed".to_owned(),
                variation: String::new(),
                display_name: "Closed Game".to_owned(),
                eco: "D00".to_owned(),
                pgn: "1. d4 d5 2. c4".to_owned(),
                is_detailed: false,
            },
        ];
        let played = vec!["e4".to_owned()];
        let panel = sqlite_opening_book_panel(&entries, &played, "");
        assert_eq!(panel.next_moves.len(), 2);
        assert_eq!(panel.next_moves[0].san, "c5");
        assert_eq!(panel.next_moves[0].count, 1);
        assert_eq!(panel.next_moves[0].eco, "B20");
        assert_eq!(panel.next_moves[1].san, "e5");
        assert_eq!(panel.matching_lines.len(), 2);

        let filtered = sqlite_opening_book_panel(&entries, &[], "sicilian");
        assert_eq!(filtered.matching_lines.len(), 1);
        assert_eq!(filtered.matching_lines[0].id, 2);

        let none = sqlite_opening_book_panel(&entries, &["a3".to_owned()], "");
        assert!(none.next_moves.is_empty());
        assert!(none.matching_lines.is_empty());

        assert_eq!(
            play_line_next_move("1. e4 e5 2. Nf3", &["e4".to_owned()]).as_deref(),
            Some("e5")
        );
        assert_eq!(play_line_next_move("1. e4 e5", &[]).as_deref(), Some("e4"));
        assert_eq!(play_line_next_move("1. e4 e5", &["e5".to_owned()]), None);
        assert_eq!(play_line_next_move("1. e4 e5 2. Nf3", &["e4".to_owned(), "e5".to_owned()]).as_deref(), Some("Nf3"));
        assert_eq!(play_line_next_move("1. e4 e5", &["e4".to_owned(), "e5".to_owned()]), None);

        let bundled = default_opening_training_entries();
        let panel = sqlite_opening_book_panel(&bundled, &[], "");
        assert_eq!(panel.matching_lines.len(), 40);
        assert_eq!(panel.next_moves[0].san, "e4");
    }

    #[test]
    fn bundled_sqlite_schema_round_trips_and_reads_shipped_database() {
        let entries = default_opening_training_entries();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let shipped = root.join("src-tauri/data/opening_book.sqlite");
        if shipped.is_file() {
            let metadata = read_opening_book_metadata(&shipped).unwrap();
            assert_eq!(metadata.get("fritz12_entries").map(String::as_str), Some("150"));
            assert_eq!(metadata.get("eco_entries").map(String::as_str), Some("3641"));
            let training = read_fritz12_training(&shipped).unwrap();
            assert_eq!(training.len(), 150);
            assert_eq!(training[0].display_name, "Alekhine's Defence");
            assert!(!training[0].is_detailed);
            assert!(training[1].is_detailed);
            let eco = read_eco_openings(&shipped).unwrap();
            assert_eq!(eco.len(), 3641);
            assert_eq!(eco[0].eco, "A00");
            let search = search_eco_openings(&shipped, "sicilian", 10).unwrap();
            assert!(!search.is_empty());
            assert!(search.len() <= 10);
        }

        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("book.sqlite");
        let mut metadata = BTreeMap::new();
        metadata.insert("fritz12_entries".to_owned(), entries.len().to_string());
        let eco = vec![EcoOpeningRow {
            id: 1,
            eco: "A00".to_owned(),
            family: "Amar Opening".to_owned(),
            name: "Amar Opening".to_owned(),
            pgn: "1. Nh3".to_owned(),
            ply_count: 1,
            source: "eco_tsv".to_owned(),
        }];
        write_sqlite_opening_book(&db, &metadata, &eco, &entries[..3]).unwrap();
        assert_eq!(
            read_opening_book_metadata(&db)
                .unwrap()
                .get("fritz12_entries")
                .map(String::as_str),
            Some("3")
        );
        assert_eq!(read_eco_openings(&db).unwrap(), eco);
        assert_eq!(read_fritz12_training(&db).unwrap(), entries[..3].to_vec());
        assert_eq!(search_eco_openings(&db, "amar", 10).unwrap().len(), 1);
        assert_eq!(
            search_eco_openings(&db, "nope", 10).unwrap().len(),
            0
        );
    }
}
