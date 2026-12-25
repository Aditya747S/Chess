//! Database compatibility layer for the native Chess rewrite.
//!
//! Without features this crate provides the pure contracts, format/schema
//! classification, bounded import/cancellation accounting, a bounded read-only
//! legacy SQLite reader, legacy move decoding and read-only
//! `analysis-projects.sqlite` queries. The real database stack is feature-gated:
//!
//! - `codec`: aix LOW move codec, zstd JSON annotations, variant PGN blobs,
//!   PGN parsing/streaming.
//! - `duckdb`: `codec` plus DuckDB v2 access, schema migrations, PGN/Lucas
//!   imports, aix position search, legacy SQLite conversion, collections,
//!   player info and puzzle database commands. `analysis_projects` is always
//!   available (full read-only/write store with backup migrations).
//!
//! Enable `--features duckdb` in the native app once compilation is allowed.
//! See `native/crates/db/README.md` and `native/docs/data-migration.md`.

pub mod analysis_projects;
pub mod atomic;
#[cfg(feature = "codec")]
pub mod codec;
#[cfg(feature = "duckdb")]
pub mod database;
pub mod format;
pub mod import;
pub mod legacy;
pub mod legacy_encoding;
#[cfg(feature = "duckdb")]
pub mod lucas;
#[cfg(feature = "duckdb")]
pub mod migration;
pub mod models;
#[cfg(feature = "duckdb")]
pub mod pgn_import;
#[cfg(feature = "duckdb")]
pub mod puzzle_db;
pub mod query;
pub mod schema;

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("unsupported database format: {0}")]
    UnsupportedFormat(String),
    #[error("invalid database data: {0}")]
    InvalidData(String),
    #[error("no puzzles found")]
    NoPuzzles,
    #[cfg(feature = "duckdb")]
    #[error(transparent)]
    DuckDb(#[from] duckdb::Error),
}

pub type Result<T> = std::result::Result<T, DbError>;

pub use format::DatabaseFormat;
pub use import::{
    Cancellation, CancellationToken, ImportCounts, ImportPhase, ImportProgress,
};
pub use models::{
    DatabaseInfo, Event, GameOutcome, NormalizedGame, Outcome, Player, PlayerGameInfo,
    PositionStats, Puzzle, PuzzleDatabaseInfo, SiteStatsData, StatsData,
};
pub use query::{
    build_game_filters, build_game_where_clauses, game_sort_expression, name_search_clauses,
    name_search_filters, normalize_pagination, position_filters, sql_literal, GameQuery, GameSort,
    PageRequest, PlayerQuery, PlayerSort, PositionQueryJs, QueryOptions, QueryResponse, Sides,
    SortDirection, SqlFilter, SqlParam, TournamentQuery, TournamentSort, DEFAULT_PAGE_SIZE,
    MAX_PAGE_SIZE, STANDARD_MOVEDATA_SQL,
};
pub use schema::{
    classify_database, needs_schema_migration, parse_schema_version, DatabaseCompatibility,
    CURRENT_SCHEMA_VERSION, GAME_COLUMNS, SCHEMA_VERSION_KEY,
};
pub use legacy_encoding::decode_legacy_movetext;

#[cfg(feature = "duckdb")]
pub use database::{
    copy_collection_files, delete_database_file, export_collection_pgn, export_pgn_file,
    load_aixchess_extension, read_database_info, read_player_game_info, Database, DuckDbPool,
    PositionCache,
};
#[cfg(feature = "duckdb")]
pub use migration::{
    backup_database, compact_database, convert_legacy_database, migrate_database_schema,
    DatabaseBackup, SchemaMigrationResult,
};
#[cfg(feature = "duckdb")]
pub use pgn_import::{import_pgn_to_file, ImportReport, PgnImportOptions};
#[cfg(feature = "duckdb")]
pub use puzzle_db::{
    delete_puzzle_database, get_puzzle, get_puzzle_db_info, get_puzzle_themes,
    get_themes_for_puzzle, puzzle_database_info, PuzzleCache, PuzzleDatabase,
};
pub use analysis_projects::{
    analysis_projects_path, AnalysisProjectStore, ProjectSummary, StoredEvaluation,
    ANALYSIS_PROJECTS_FILE,
};
pub use atomic::backup_path;

/// A path to a database file; kept as a distinct type so callers do not mix
/// user-selected database paths with arbitrary filesystem paths.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DatabasePath(pub PathBuf);
