//! Schema/version metadata for current DuckDB databases and released legacy
//! SQLite databases, mirroring v0.3.3 (`init-database.sql`, `schema.rs`,
//! `legacy.rs`, `puzzle.rs`).

use crate::format::DatabaseFormat;

/// `db_info.schema_version` written by `init-database.sql`.
pub const CURRENT_SCHEMA_VERSION: i32 = 2;
pub const SCHEMA_VERSION_KEY: &str = "schema_version";
pub const DB_INFO_TABLE: &str = "db_info";
pub const GAMES_TABLE: &str = "games";

/// Column order used by `game_appender` in `src-tauri/src/db/mod.rs`.
pub const GAME_COLUMNS: &[&str] = &[
    "event",
    "site",
    "round",
    "fen",
    "white",
    "black",
    "white_rating",
    "black_rating",
    "white_title",
    "black_title",
    "result",
    "time_control",
    "ply_count",
    "utc_timestamp",
    "movedata",
    "annotations",
    "other",
];

pub const CURRENT_DB_INFO_KEYS: &[&str] = &["schema_version", "title", "description"];

/// Released SQLite tables used by `legacy.rs`.
pub const LEGACY_SQLITE_TABLES: &[&str] = &["Info", "Players", "Events", "Sites", "Games"];
pub const LEGACY_GAME_COLUMNS: &[&str] = &[
    "ID",
    "EventID",
    "SiteID",
    "Date",
    "UTCTime",
    "Round",
    "WhiteID",
    "BlackID",
    "WhiteElo",
    "BlackElo",
    "Result",
    "TimeControl",
    "ECO",
    "FEN",
    "Moves",
];

/// Current puzzle database tables read by `puzzle.rs` (DuckDB read-only).
pub const PUZZLE_TABLES: &[&str] = &["puzzles", "themes", "puzzle_themes"];
pub const PUZZLE_COLUMNS: &[&str] = &[
    "id",
    "fen",
    "moves",
    "rating",
    "rating_deviation",
    "popularity",
    "nb_plays",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseCompatibility {
    /// Released SQLite format; must be converted to a new DuckDB file.
    LegacySqlite,
    /// DuckDB below current schema version or missing `games.other`.
    OutdatedDuckDb {
        from_version: i32,
        missing_other_column: bool,
    },
    /// DuckDB schema version 2 with `games.other`.
    CurrentDuckDb,
    /// Created by a newer app; do not modify, report to the user.
    NewerDuckDb { version: i32 },
    Unknown,
}

impl DatabaseCompatibility {
    /// True for SQLite sources: current app marks these `needs_conversion`.
    pub fn needs_conversion(self) -> bool {
        matches!(self, Self::LegacySqlite)
    }

    /// True for DuckDB files needing an atomic schema migration.
    pub fn needs_schema_conversion(self) -> bool {
        matches!(self, Self::OutdatedDuckDb { .. })
    }

    pub fn is_current(self) -> bool {
        matches!(self, Self::CurrentDuckDb)
    }
}

/// `schema_version` falls back to 1 when the row is missing/unparseable,
/// matching `src-tauri/src/db/schema.rs`.
pub fn parse_schema_version(raw: Option<&str>) -> i32 {
    raw.and_then(|value| value.trim().parse::<i32>().ok())
        .unwrap_or(1)
}

/// Mirrors `needs_schema_migration`: wrong version or missing `other` column.
pub fn needs_schema_migration(version: i32, has_other_column: bool) -> bool {
    version != CURRENT_SCHEMA_VERSION || !has_other_column
}

/// Classifies a database from header format and optional schema metadata.
/// Pass `None` for schema/column info when the file could not be opened.
pub fn classify_database(
    format: DatabaseFormat,
    schema_version: Option<&str>,
    has_other_column: Option<bool>,
) -> DatabaseCompatibility {
    match format {
        DatabaseFormat::LegacySqlite => DatabaseCompatibility::LegacySqlite,
        DatabaseFormat::Unknown => DatabaseCompatibility::Unknown,
        DatabaseFormat::DuckDb => {
            let from_version = parse_schema_version(schema_version);
            if from_version > CURRENT_SCHEMA_VERSION {
                return DatabaseCompatibility::NewerDuckDb {
                    version: from_version,
                };
            }
            let missing_other_column = !has_other_column.unwrap_or(false);
            if needs_schema_migration(from_version, !missing_other_column) {
                DatabaseCompatibility::OutdatedDuckDb {
                    from_version,
                    missing_other_column,
                }
            } else {
                DatabaseCompatibility::CurrentDuckDb
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_version_defaults_to_one_like_current_backend() {
        assert_eq!(parse_schema_version(None), 1);
        assert_eq!(parse_schema_version(Some("not-a-number")), 1);
        assert_eq!(parse_schema_version(Some(" 2 ")), 2);
    }

    #[test]
    fn current_requires_version_two_and_other_column() {
        assert!(!needs_schema_migration(2, true));
        assert!(needs_schema_migration(1, true));
        assert!(needs_schema_migration(2, false));
        assert_eq!(
            classify_database(DatabaseFormat::DuckDb, Some("2"), Some(true)),
            DatabaseCompatibility::CurrentDuckDb
        );
        assert_eq!(
            classify_database(DatabaseFormat::DuckDb, Some("1"), Some(false)),
            DatabaseCompatibility::OutdatedDuckDb {
                from_version: 1,
                missing_other_column: true
            }
        );
        assert_eq!(
            classify_database(DatabaseFormat::DuckDb, Some("3"), Some(true)),
            DatabaseCompatibility::NewerDuckDb { version: 3 }
        );
    }

    #[test]
    fn legacy_sqlite_always_needs_conversion_not_schema_migration() {
        let state = classify_database(DatabaseFormat::LegacySqlite, None, None);
        assert_eq!(state, DatabaseCompatibility::LegacySqlite);
        assert!(state.needs_conversion());
        assert!(!state.needs_schema_conversion());
    }
}
