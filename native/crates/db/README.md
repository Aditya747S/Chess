# `db` — chess database compatibility layer

Pure Rust contracts plus the real DuckDB v2 / aixchess database layer for the
native Chess rewrite, matching the Tauri v0.3.3 formats (HEAD `6ec75e5`).
Synchronous and GPUI-free. All database work must run on a worker thread with
the connection owned by that task; never block or share a connection on the UI
thread.

## Features

The crate has **no default features** so the pure contracts and legacy SQLite
reader compile without building DuckDB:

- default: formats/schema classification, query contracts, import/cancellation
  accounting, bounded read-only legacy SQLite reader (`legacy`), legacy move
  index decoder (`legacy_encoding`), `analysis-projects.sqlite` read/write store
  with additive schema migration + `.previous` backup (`analysis_projects`), and
  atomic backup/publish helpers.
- `codec`: adds `aix-chess-compression` LOW move encoding/decoding, zstd JSON
  annotation anchors, `CHESSVPGN1\n` variant PGN pass-through, PGN parse/PGN
  batch streaming, and bzip2/zstd decompression dependencies.
- `duckdb` (implies `codec`): adds pinned DuckDB 1.2 (`duckdb-rs`
  git rev `4acbea84794582c4cd962ee971a3d7a5dcb72e39`, bundled, r2d2, chrono,
  appender-arrow), schema creation/migration, game/query/collection/export
  APIs, streaming PGN/Lucas import, player info, aix position search/position
  cache, legacy SQLite conversion, puzzle database read-only + cache/delete
  commands, and r2d2 pooling.

Dependencies match `src-tauri/Cargo.toml` at v0.3.3:
`duckdb` (same git rev), `aix-chess-compression` (git), `zstd 0.14.3`,
`r2d2 0.8.10`, `chrono 0.4.23` (lock resolves 0.4.45), `shakmaty 0.30`
(workspace), `bzip2 0.4.3`.

## Quick use (`--features duckdb`)

```rust
use std::path::Path;
use db::{Database, GameQuery, GameSort, QueryOptions, SortDirection, Sides};

let mut db = Database::open_existing(Path::new("games.duckdb"))?;
let id = db.insert_game("[White \"A\"]\n[Black \"B\"]\n\n1. e4 e5 *")?;
let game = db.get_game(id)?.expect("inserted");
assert_eq!(game.white, "A");

let mut query = GameQuery::new();
query.player1 = Some("Carlsen".into());
query.sides = Some(Sides::Any);
query.options = Some(QueryOptions {
    page: Some(1),
    page_size: Some(50), // clamped to MAX_PAGE_SIZE (500)
    sort: GameSort::Date,
    direction: SortDirection::Desc,
    skip_count: false,
});
let page = db.query_games(&query)?;
```

- Create new v2 files with `Database::create(path, title, description)`.
- Open read-only with `Database::open_read_only(path)`.
- Load position-search functions with
  `Database::open_existing_with_extension(path, ext)` or
  `Database::load_extension(ext)`.
- Metadata: `db.db_info(path)`, `read_database_info(path)` (legacy-aware),
  `db.edit_info(title, description)`, `db.lookup_info(key)`.
- Games: `insert_game`/`insert_stored`, `get_game`, `update_game`,
  `delete_game`, `delete_games` (exact atomic collection delete),
  `merge_players`, `delete_duplicated_games`, `delete_empty_games`.
- Queries: `query_games`, `query_players` (cached temp player catalog),
  `query_tournaments`, `matching_ids`, bounded `matching_ids_page`.
- Position search: `position_search` (`next_move_at_fen`, SAN stats) and
  `is_position_in_db` (`matches_fen`); game filters also support
  `scoutfish_query`. Variant `CHESSVPGN1` blobs are excluded via
  `STANDARD_MOVEDATA_SQL`. Requires the `aixchess.duckdb_extension`.
- Export/collections: `export_to_pgn`, `export_pgn_file`,
  `export_collection_pgn` (method and file helper), `copy_collection_files`
  (streaming Arrow batches, create/append).
- Maintenance: `compact_database(path)` keeps `<name>.previous`;
  `backup_database(path)` writes `<name>.previous` without touching the source;
  `delete_database_file(path)` matches the delete command.
- Player/site stats: `Database::player_game_info` / `read_player_game_info`
  (`GameOutcome`, `SiteStatsData`, `StatsData`, `PlayerGameInfo`) and
  `Database::get_player` (v0.3.3 returns `None`).
- Position cache: bounded 4096-entry `PositionCache::{search,
  is_position_in_db, clear}` mirrors `search_position`/`is_position_in_db`
  caching; caller invalidates on writes alongside the database.
- Convenience: `import_pgn_to_file(...)` creates/opens a target DB and streams
  PGN files; `delete_database_file(...)` removes a DB file.

### Streaming PGN import

```rust
use std::path::PathBuf;
use db::{CancellationToken, Database, PgnImportOptions};

let mut db = Database::open_existing(Path::new("games.duckdb"))?;
let cancel = CancellationToken::new();
let report = db.import_pgn_files(
    &[PathBuf::from("my-games.pgn.zst")],
    &PgnImportOptions { batch_size: 2000, ..Default::default() },
    &cancel,
    |progress| { /* worker-only progress callback */ },
)?;
if report.is_cancelled() {
    // Batches flushed before cancellation remain committed; counts are reported.
}
```

- `import_pgn_to_file` ports the `convert_pgn` command (open-or-create v2
  database; title/description only when new; no file created for empty input).

`.pgn`, `.pgn.bz2` and `.pgn.zst` stream through `pgn_reader::Reader`; each
bounded batch creates a DuckDB appender, flushes/commits it, then checks the
cancellation token. Parse/data failures are returned in `report.error` with
counts and phase `Failed`; setup errors return `Err`. Invalid moves/positions
skip or retain the valid prefix when `continue_on_invalid_move` is true;
`timestamp_cutoff` matches v0.3.3 import filtering.

### Migrations and legacy conversion

```rust
use db::{convert_legacy_database, migrate_database_schema, CancellationToken};

// v1 -> v2 DuckDB: copies source + .wal into a private temp dir, adds
// games.other, bumps schema_version to 2, checkpoints, then persist_noclobber.
let result = migrate_database_schema(source_duckdb, new_duckdb)?;

// Legacy SQLite -> new DuckDB v2 (source opened read-only; dest must not exist).
let cancel = CancellationToken::new();
let report = convert_legacy_database(&old_db3, &new_duckdb, &cancel, |_| {})?;
```

- Destination must have `.duckdb` extension and must not exist; existing
  destinations/sources are never overwritten or modified.
- Newer schema versions are rejected; v1/missing `games.other` is migrated.
- Legacy conversion preserves ECO, custom FEN/SetUp, ratings/titles/tags,
  comments/NAGs/variations, and an optional legacy `Variant` column.
  Cancellation discards the temporary destination (no partial published DB)
  while reporting processed counts.
- Backup helper uses the platform convention `<file>.previous`.

### Lucas Chess collections

`import_lucas_databases(files, db_path, cancel, on_progress)` ports
`db/lucas.rs`: `.lcdb`/`.gm`/`.xgm`/SQLite `Games` collections, XPV square/
promotion decoding, `|fen|` prefixes, headers/tags, RoundRobin `Data` pickle
settings (`LI_JOURNEYS`, `N2..N10`, `NUM_PERMUTATION`, `ENDED`), bounded
streaming line input, append/flush/checkpoint, progress and cancellation.
Creates a new DB (`title = "Lucas databases"`, `description = "Imported from
Lucas Chess collections"`) or appends to an existing v2 DB.

### Puzzle database (read-only)

`PuzzleDatabase::open_read_only(path)` exposes `info(path)`, `themes()`,
`themes_for_puzzle(id)`, bounded `random_puzzles(min_rating, max_rating,
theme, limit)` and keyset `page_puzzles(..., after_id, limit)`. Command
wrappers match v0.3.3: `PuzzleCache`/`get_puzzle` (20-puzzle random cache per
file/filter), `get_puzzle_db_info`, `get_puzzle_themes`,
`get_themes_for_puzzle`, `delete_puzzle_database`. Legacy SQLite puzzle files
are rejected by `open_read_only` and reported as `None` by
`puzzle_database_info`/`get_puzzle_db_info`. The connection uses
`AccessMode::ReadOnly`; the file is never modified.

### `analysis-projects.sqlite`

`AnalysisProjectStore::open_read_only(path)` provides parameterized read-only
`list_projects()` and `query_position(project_id, position_key)` matching the
v0.3.3 schema.

`AnalysisProjectStore::open(path)` creates/opens the file read-write, enables
WAL + foreign keys, creates the current schema, snapshots an existing file via
`VACUUM INTO` to `<file>.previous` before any table/index/column migration,
and supports `create_project`, `delete_project`, `append_evaluations`
(transactional upsert by `project_id, position_key, engine, path`) and
project summaries. WAL/SHM sidecars are preserved; `analysis_projects_path`
resolves `<app data>/analysis-projects.sqlite`.

## Codecs (`codec` feature)

- Standard games: aix LOW-compressed move stream, decoded/encoded with
  `shakmaty 0.30`; variations/comments/NAGs restore through event anchors in
  zstd-compressed JSON (`Annotations { events: { anchor: [...] } }`),
  preserving unsupported PGN tags in `games.other`.
- Variant games: `CHESSVPGN1\n<variant>\n<PGN movetext>` pass-through;
  variation/comments/NAGs/result are preserved as text and `Variant` is
  restored in `other`.
- PGN parsing mirrors v0.3.3: rating normalization (`?`/invalid/negative ->
  `0` sentinel; `-` exported as `-`), UTC/date/time handling, `SetUp`/`FEN`,
  `PlyCount` derived from moves, `PgnParseOptions::continue_on_invalid_move`,
  and `timestamp_cutoff`.

## Replacement Rust API (no TS/Tauri command layer)

The old TS/Tauri DB command layer no longer exists. Native callers use this
crate directly (worker thread, one connection per task):

- Open/read: `Database::open_existing` / `open_read_only` / `create`,
  `read_database_info`, `DatabasePath`.
- Games: `insert_game`/`get_game`/`update_game`/`delete_game`, `query_games`
  with `GameQuery`/`QueryOptions`/`PageRequest` (`DEFAULT_PAGE_SIZE` 25,
  `MAX_PAGE_SIZE` 500, explicit `GameSort`/`SortDirection` defaults).
- Puzzles: `PuzzleDatabase` / `puzzle_database_info` / `get_puzzle` /
  `get_puzzle_themes` / `get_themes_for_puzzle` / `delete_puzzle_database`.
  Row mapping: `models::Puzzle::moves_uci()` and
  `trainer::puzzle::Puzzle::from_db_row(...)`.
- Analysis projects: `AnalysisProjectStore` (`list/create/delete/query_position/
  append_evaluations`) at `analysis_projects_path(...)`.
- Import/maintenance: `import_pgn_to_file`, `convert_legacy_database`,
  `migrate_database_schema`, `compact_database`, `backup_database`,
  `delete_database_file`, `copy_collection_files`.

## Safety / performance notes

- All filter/name/position values are bind parameters (`SqlFilter` /
  `SqlParam` in `query`); SQL identifiers come only from fixed match arms.
  `sql_literal` remains only for fixed `LOAD`/`ATTACH` file paths.
- Game pages are bounded (`DEFAULT_PAGE_SIZE = 25`, `MAX_PAGE_SIZE = 500`);
  page results/counts use the same materialized position CTE as v0.3.3 so
  empty position pages keep the total count. Player/tournament pages are
  bounded too. `get_games` callers that previously passed no page options now
  get page 1 of 25 instead of an unbounded result.
- Streaming appenders/iterators are used for PGN import, legacy conversion
  and collection copy; no whole-PGN/whole-database loads.
- Connection ownership: use `Database`/`DuckDbPool::get_database()` inside a
  worker task and drop before awaiting UI. `Database` is not meant for the UI
  thread; the app layer should wrap operations in its own worker/blocking
  channel. `PositionCache` and the player catalog are owned per worker/cache
  and invalidated on writes (`Database` write methods clear the catalog; call
  `PositionCache::clear` when the app handles a write).
- Atomic publication uses temp files in the destination directory, fsync,
  `persist_noclobber`, and `<name>.previous` backups (no dependency on the
  `platform` crate to avoid reverse coupling).

## Tests (written by inspection, **not executed**)

Per workspace instruction no cargo/rustc/test/binary was run. Tests in each module are pure/offline or tempdir fixtures; they cover v2
schema/game/annotation/variant/custom-FEN round-trips, filter/sort/paging/SQL
injection, mocked aix macros for position CTE/count/stat/cache semantics,
player/tournament/player-game-info queries, exact collection delete/export/copy,
tempdir file create/backup/export/copy/delete, PGN import cancellation/batches
and `import_pgn_to_file` create/append/empty/cancel behavior, Lucas text and
SQLite collection imports/pickle round-robin settings/cancellation, schema v1
migration/noclobber/newer rejection, compaction with backup, legacy SQLite
conversion (ECO/FEN/variations/variant/corruption/cancel/source bytes
unchanged), puzzle database reads/legacy rejection/cache/delete/NoPuzzles,
analysis-projects read-only + write flow + older-schema backup migration, and
migration failure cases. They were written by inspection and **not executed**
in this workspace per constraint (no cargo/rustc/build/run).

Fixture plan for a future execution pass (not claimed as passing):
1. Run `cargo test -p db` and `cargo test -p db --features duckdb` when builds
   are permitted; record actual results.
2. Real-file fixtures (copied into `tempfile::tempdir()`, hashes before/after):
   current v2 `.duckdb` with standard + variant games, comments/NAGs/variations,
   custom FEN, empty study; v1 `.duckdb` (missing `other`, pending `.wal`);
   newer schema version; released legacy `.db3` with ECO/FEN/annotations/
   corrupt blob; puzzle `.duckdb` and legacy SQLite puzzle; real
   `aixchess.duckdb_extension` on the build platform; optional real
   `analysis-projects.sqlite`.
3. Validate DuckDB header magic detection against those real fixtures (the
   current `DUCK` start/offset-8 check is conservative).
4. Verify platform hot paths: Windows open-handle semantics (reuse pool rather
   than reopening file for metadata), extension load path on packaged Linux
   layout, and SQLite read-only WAL sidecars for analysis projects.

## Known compile/API risks (unverified by inspection)

- `duckdb-rs` pinned git API was checked against a cached checkout: `Value`
  integer variants are `Int`/`BigInt` (used `BigInt` for parameters),
  `params_from_iter` vs `appender_params_from_iter`, transaction deref and
  `stream_arrow`/`append_record_batch` follow the current app usage.
- `pgn_reader 0.29` streaming `read_game` return types and `game_appender`
  lifetimes are ported verbatim from v0.3.3; a build pass may surface minor
  type-inference fixes.
- Tests use SQL macros to mock aix functions; real `matches_fen`/
  `next_move_at_fen` behavior and DuckDB parameter binding inside macros need
  validation on the real extension.
- SQLite read-only opening of a WAL-mode `analysis-projects.sqlite` may require
  the app to close/checkpoint first depending on SQLite/platform version.
- `AnalysisProjectStore::open` uses `VACUUM INTO` with a SQL-escaped path for
  the pre-migration snapshot (SQLite bundled in rusqlite 0.41 supports it);
  validate on Windows paths containing quotes/non-UTF-8 and with live WAL
  sidecars during the build pass.
- Lucas import now streams text lines with `BufReader` instead of reading the
  whole `.gm`/`.xgm` file; semantics match source line parsing but invalid
  UTF-8 is lossy-decoded per line.
