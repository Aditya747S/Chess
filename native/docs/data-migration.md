# Data and persistence migration (baseline v0.3.3, HEAD `6ec75e5`)

Reference app: repository root `src/`, `src-tauri/` at tag `v0.3.3`.
Runtime identity: `src-tauri/tauri.conf.json` — `identifier = "app.chess.desktop"`,
`productName = "Chess"`, `mainBinaryName = "chess"`.

Non-negotiables: existing files are opened unchanged or converted with a
tested lossless migration; sources are never mutated; writes are atomic with a
previous-copy backup; rollback is possible; variant fields (`Variant` in `other`,
`Variant` PGN magic, engine `UCI_Variant` settings and variant-keyed matrices)
are preserved verbatim.

## 1. Directory map (Tauri v2 semantics)

`platform::paths` implements this from `dirs`/Tauri v2 rules
(`src-tauri/src/main.rs`, `src/utils/directories.ts`):

| Purpose | Linux | macOS | Windows |
| --- | --- | --- | --- |
| app data (`BaseDirectory.AppData`) | `$XDG_DATA_HOME/app.chess.desktop` (`~/.local/share/...`) | `~/Library/Application Support/app.chess.desktop` | `%APPDATA%\app.chess.desktop` |
| app config (`window-state`) | `$XDG_CONFIG_HOME/app.chess.desktop` | same as app data | `%APPDATA%\app.chess.desktop` |
| app local data / webview data | same as app data | same as app data | `%LOCALAPPDATA%\app.chess.desktop` |
| app cache | `$XDG_CACHE_HOME/app.chess.desktop` | `~/Library/Caches/app.chess.desktop` | same as app local data |
| app log | app local data `/logs` | `~/Library/Logs/app.chess.desktop` | app local data `\logs` |
| documents fallback | `$XDG_DOCUMENTS_DIR` (or `~/Documents`) `/Chess` | `~/Documents/Chess` | `%USERPROFILE%\Documents\Chess` |
| databases | `<app data>/db` | same | same |
| engines | `<app data>/engines` | same | same |
| puzzles | `<app data>/puzzles` | same | same |
| openings | `<app data>/openings` | same | same |

Custom directory overrides (localStorage keys read in
`src/utils/directories.ts`): `document-dir` (falls back to
`home/Chess` if document dir fails), `databases-dir`, `engines-dir`,
`puzzles-dir`. Empty string/missing means default. `openings` has no override.
`platform::paths::AppPaths` resolves these; it does not create directories
until a write/lock operation asks.

## 2. Persisted inventory

### 2.1 Files owned by the Rust backend

| Path | Format / schema | Owner / source | Decision |
| --- | --- | --- | --- |
| `<app data>/db/*.duckdb` | Current DuckDB schema v2: `game_id_sequence`, `db_info(name,value)` (`schema_version='2'`, `title`, `description`), `games(event,site,round,fen,white,black,white_rating,black_rating,white_title,black_title,result,time_control,ply_count,utc_timestamp,movedata,annotations,other)`. `movedata` = aix LOW-compressed move tree or variant PGN blob with magic `CHESSVPGN1\n`; `annotations` = zstd JSON `{events:{anchor:[Comment/Nag]}}`; `other` = JSON map of extra PGN tags | `src-tauri/src/db/init-database.sql`, `db/mod.rs`, `db/annotations.rs`, `db/pgn.rs`, `db/schema.rs` | Implemented in `native/crates/db` (`--features duckdb`): `Database` open/read/write/queries/position search/export, `codec` movedata/annotations, `migrate_database_schema`; app wiring/real-extension tests remain |
| `<app data>/db/*.db3` or any SQLite-magic game DB | Released legacy SQLite: `Info(Name,Value)`, `Players(ID,Name)`, `Events(ID,Name)`, `Sites(ID,Name)`, `Games(ID,EventID,SiteID,Date,UTCTime,Round,WhiteID,BlackID,WhiteElo,BlackElo,Result,TimeControl,ECO,FEN,Moves BLOB)`. `Moves` uses move-index bytes: `255` variation start, `254` end, `253` comment + u16 LE length, `252` NAG + u16 LE length, else legal-move index | `src-tauri/src/db/legacy.rs`, `legacy_encoding.rs` | Migrate to a new `.duckdb` with backup; never overwrite source or existing destination |
| `<app data>/db/*.duckdb` older schema (v1 / missing `games.other`) | Current DuckDB v1 schema; migration copies file + pending `.wal` to private temp dir, adds `games.other`, sets `schema_version=2`, checkpoints, publishes new file only (`persist_noclobber`, `.duckdb` extension required) | `src-tauri/src/db/schema.rs` | Migrate with new destination + backup; older/newer handling: newer version rejected read-only |
| `<app data>/puzzles/*.duckdb` | Current DuckDB puzzle DB, read-only: `puzzles(id,fen,moves,rating,rating_deviation,popularity,nb_plays)`, `themes(id,name)`, `puzzle_themes(puzzle_id,theme_id)`. Legacy SQLite puzzle DBs are rejected by current app | `src-tauri/src/puzzle.rs`, `src/utils/puzzles.ts` | Read directly; no schema conversion defined |
| `<app data>/analysis-projects.sqlite` | SQLite WAL (`journal_mode=WAL`, `foreign_keys=ON`): `projects(id,name,created_at,updated_at)`, `evaluations(id,project_id,position_key,fen,path,ply,engine,san_moves,score,depth,created_at,score_type,mate,wdl,uci_moves,nodes,nps,seldepth,multipv)` with `UNIQUE(project_id,position_key,engine,path)` and additive column migration | `src-tauri/src/analysis_projects.rs` | Read directly; preserve file + WAL/SHM; backup before any schema change |
| `<app config>/.window-state.json` | Tauri window-state v2.5 default filename, JSON map window label -> `{width,height,x,y,prev_x,prev_y,maximized,visible,decorated,fullscreen}`. Plugin created with all flags except `VISIBLE`, `DECORATIONS`, `FULLSCREEN` | `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json` (plugin `@tauri-apps/plugin-window-state` 2.5.0) | Read directly if window geometry parity is desired; never required for data correctness |
| `<app log>/chess.log` | Tauri log plugin LogDir target, rotation default | `src-tauri/src/main.rs` | Ephemeral; optional migrate, no user data loss if absent |
| `<app data>/engines/engines.json` (also under custom `engines-dir`) | JSON array seeded by `install_bundled_engines`; written by `src/state/atoms.ts` `enginesAtom` with `JSON.stringify(value, null, 4)`. Entries validated by `src/utils/engines.ts`: local `{type:"local",id,name,version,path,image?,elo?,downloadSize?,downloadLink?,loaded?,go?,enabled?,settings?}`; remote `{type:"chessdb"|"lichess",id,name,url,image?,loaded?,enabled?,go?,settings?}`. `settings` is `[{name, value: string|number|boolean|null}]` including `MultiPV`, `Threads`, `Hash`, `UCI_Variant`; default seed fields include `bundled-<id>`, `go:{t:"Infinite"}`, `settings` with `Threads=1`, `Hash=16` (omitted for `lc0-cpu`/`lc0-gpu`/`maia`), `MultiPV=1`, `UCI_Variant=chess` for fairy-stockfish, `WeightsFile` for maia | `src-tauri/src/main.rs` (`install_bundled_engines`), `src/state/atoms.ts` (`enginesAtom`, `enginesFileStorage`), `src/utils/engines.ts`, `src/utils/defaultEngines.ts` | Read directly; preserve all JSON fields/unknown fields and variant settings. Existing non-empty list is never re-seeded; only seed when missing/`[]` (shortcut in `main.rs`). Bundled engine dirs merge changed files (`copy_engine_dir`) |
| `<app data>/engines/` | Bundled engine binaries/weights copied from resources, merged by size/mtime (`copy_file_if_changed`); exec bit set on Unix | `src-tauri/src/main.rs` | Read directly; don't delete unknown/user engines |
| `<app data>/openings/opening-training-book.pgn` | Bundled PGN copied only when missing; existing copy preserved across upgrades | `src-tauri/src/main.rs` | Read directly; never overwrite |
| `<app data>/<arbitrary filename>` via `useLocalFile` helper | Generic JSON file helper reading/writing `BaseDirectory.AppData`; no current callers found in `src/` (grep) | `src/utils/misc.ts` | No concrete data to migrate; preserve if found in app data |

Other local files written from the UI (user-chosen paths, not app-owned):
- `*.pgn` plus sibling `*.info` JSON `{type: "repertoire"|"game"|"tournament"|"puzzle"|"other", tags: string[]}` (`src/utils/files.ts`, `src/components/files/file.ts`, `Modals.tsx`);
  metadata created on read if absent, renamed/deleted with PGN. These are
  user-chosen files (document dir `Chess`, custom `document-dir`, or arbitrary
  dialogs). Read/retain untouched.
- Temp tab PGN files under OS temp dir (`src/utils/tabs.ts` `isInTempDir`); ephemeral.
- Downloaded engine archives/extracted dirs, downloaded database files,
  opening-book/polyglot exports and report/engine-log exports are user-chosen
  paths (`src-tauri/src/fs.rs`, `BoardControls.tsx`, `PolyglotFactoryModal.tsx`,
  `GameReport.tsx`, `EngineLogsView.tsx`). Not app-owned state.

### 2.2 WebView localStorage (durable settings/training)

`src/state/atoms.ts` uses Jotai `atomWithStorage` (JSON in localStorage).
Unknown keys must be retained verbatim; defaults are in `platform::settings`.

Core settings / directories / UI:
- Directories: `document-dir`, `databases-dir`, `engines-dir`, `puzzles-dir` (default `""`; `directories.ts`, `atoms.ts:109-120`).
- Font: current app persists `font-size-v2` default `100` (`snapToFive(value, 1)` on commit; `atoms.ts:205`, `ARCHITECTURE.md`) plus historical `font-size`. Native rewrite persists a new key `font-size-v3` (range 70–150, whole integer percent, default `100`, no snap-to-5) with a new 100% baseline. Migration (`platform::settings`) derives v3 when absent from `font-size-v2` else `font-size` else `100`, mapping old percent `O -> clamp(70..=150, round(O / 1.25))` (`O * 0.8`): old 125 -> 100, 100 -> 80, 150 -> 120, 70 -> 56 -> clamped 70. `font-size-v2` and `font-size` are never rewritten or deleted and remain for rollback; if `font-size-v3` already exists it is only validated/clamped/rounded to an integer.
- Board/notation: `table-view`, `letters` (`"symbols"`), `move-method`, `piece-animation`, `spell-check`, `move-input`, `show-dests`, `move-highlight`, `snap-dests`, `show-arrows`, `show-consecutive-arrows`, `show-variation-arrows`, `erase-drawables-on-click`, `auto-promote`, `auto-save`, `preview-board-on-hover`, `flip-board-after-move`, `board-scroll`, `material-display`, `show-material`, `default-panel-tab-v2`, `forced-ep`, `show-coordinates-v2`, `sound-collection`, `sound-volume` (0.8), `piece-set-v3` (`merida`), `custom-piece-sets`, `board-image-v3` (`aero-blue.svg`), `custom-board-colors`, `custom-board-textures`, `custom-board-bg`, `custom-accent-color`, `custom-surface-color`, `theme-presets-v1`, `is-3d`, `mantine-primary-color`, `coach-settings-v1` (DEFAULT_COACH_SETTINGS in `src/utils/coach.ts`), `native-bar`, `show-tabbar-v2` (`atoms.ts:203-405`).
- Locale / theme: `i18nextLng` (`src/index.tsx:36,49-50`; `LanguageDetector` localStorage order/caches; default `en-US`; settings page language `SettingsPage.tsx:424`), `chess-color-scheme` (`src/App.tsx:62` `localStorageColorSchemeManager`).
- Accounts / recent / DB: `sessions` (`Session[]` from `src/utils/session.ts`: `lichess.accessToken` **sensitive**, `lichess.username`, `lichess.account`, `chessCom.username`, `chessCom.stats`, optional `player`, `updatedAt`; stored in localStorage by `atoms.ts:387`), `recent-files` max 10 (`atoms.ts:408-417`), `reference-database`, `puzzle-db`, `database-view` (sessionStorage variant also defined), `database-conversion-state` (sessionStorage).
- Game / engines matrices: `game-input-color`, `game-player1-settings`, `game-player2-settings`, `game-same-time-control`, `default-engine-matrix-v1`, `default-kibitzer-matrix-v1` (both variant -> speed -> engine id maps; `defaultEngines.ts`), `kibitzer-same-as-engines-v1`, `game-opening-book-path`, `game-opening-book-enabled`, `game-opening-book-max-ply`, `detached-engine`, `pinned-engine-ids`, `engine-defaults-seeded`, `fun-engines-seeded`, `standard-fun-engines-seeded` (`atoms.ts:481-543,669-722`). Keep variant keys and engine ids exactly.
- Puzzles: `hide-puzzle-rating`, `progressive-puzzles`, `puzzle-jump-immediately`, `track-puzzle-time`, `puzzle-ratings` `[1000,1500]`, `puzzle-theme`, `coverage-min-games` (50), `show-eval-bar` (`atoms.ts:566-606`).
- Lichess/master explorer: `lichess-all-options` (validated by `createZodStorage(lichessGamesOptionsSchema)` in `atoms.ts:630-641`; schema in `src/utils/lichess/explorer.ts`; dates may be serialized by zod), `lichess-master-options` (`atoms.ts:643-650`). Preserve verbatim, including variant key `variant`.
- Practice: dynamic per-game `deck-${file}-${game}` keys (`atoms.ts:839-851`, `PracticeData = {positions, logs}` from the FEN/FSRS practice feature) and `practice-auto-difficulty`. These are dynamic keys; treat all `deck-*` keys as preserved entries (do not enumerate only known defaults).
- Keybinds: `chess-keybinds-v1` (`src/state/keybinds.ts`; default key map merged per key on read, stored as JSON; existing key `meta` normalized to platform `cmd`/`ctrl` on write only).

Workbench / windows (`src/state/workbench.ts`, `autoAnalysis.ts`, `BoardsPage.tsx`, modals):
- `wb-ribbon-collapsed`, `wb-show-statusbar`, `wb-show-clocks`, `wb-clock-style`, `wb-show-game-setup-dock`, `wb-show-move-controls-dock`, `wb-show-eval-panel`, `wb-report-dock-side`, `wb-explain-moves-engine`, `wb-analysis-board-open`, `wb-auto-analysis`.
- `wb-windows-state-v5`, `wb-compact-windows-state-v4`, `wb-fullscreen-windows-state-v1` (mosaic layout state; `BoardsPage.tsx:673-695`).
- `wb-game-report-window` (JSON `{x,y,width,height}`; `GameReportHost.tsx:27,61,82`), `explain-moves-limit`, `report-settings` (`ReportModal.tsx:18`).
- `ag-split:<storageKey>` numeric split percentages (`ResizableSplit.tsx:9,40,56`); dynamic suffix keys preserved.

Training progress:
- `tutor-progress` (`src/utils/tutorProgress.ts:24`, version 1 `{version, rivals}`), `elo-flavours` and `elo-flavour-ranges` (`src/utils/eloFlavours.ts:12-13`), `elo-flavour-selected` (`eloFlavours.ts:103`), `campaign-progress-v1`, `campaign-wash-queue-v1` (`src/state/campaigns.ts`), `path-to-2000-progress` (`src/state/pathTo2000.ts`), `path2000-board-v1-${level.number}` dynamic board save (`PathTo2000Window.tsx:585-593`), `daily-test-history-v1`, `challenge-101-history-v1`, `strength-attempts-v1` (`src/utils/dailyTest.ts:21-23`, `dailyTest.ts`), `wb-game-drill-stats`, `wb-half-mate-progress` (`src/state/gameDerivedTraining.ts`), `resistance-record` (`src/state/resistance.ts`), `wb-vision-best-scores` (`src/state/visionTraining.ts`), `sts-best-scores-v1` (`src/utils/sts.ts:15`), `mate-course-progress-v1` (`src/utils/mateCourse.ts:19`), `tactical-repetition-v1` (`src/utils/tacticalTraining.ts:5`), `gm-training-record-v1` (`GmTrainingWindow.tsx:46`), `bundled-repertoires-seeded-v3` (`FilesPage.tsx:100`), `training-rail-width` (`TrainingTabLayout.tsx:17`).

### 2.3 WebView sessionStorage (ephemeral, not durable data)

`src/state/atoms.ts:70-85,460-477`, `src/state/store/database.ts`, `src/state/store/tree.ts:572-575`, `src/components/tabs/ImportModal.tsx`, `src/components/Workbench.tsx`, `src/components/tabs/BoardsPage.tsx`, `src/components/home/Accounts.tsx`, `src/utils/tabs.ts`:
`tabs`, `activeTab`, `expanded-directories`, `database-conversion-state`, `database-view`, per-tab UUID tree stores (`{version,state}` debounced to sessionStorage), `training-tab-config:<tabId>`, and transient `lichess_player_alias`. Session storage normally dies with the WebView session; do not treat it as required durable migration, but if a dump contains it, preserve unknown entries rather than crashing.

## 3. Compatibility decisions and rollback

| Item | Decision | Rollback |
| --- | --- | --- |
| `engines.json` | Read directly, never re-seed non-empty list, preserve all keys/settings/variant fields. Writes require backup + atomic replace. | Restore `<file>.previous` |
| Current `.duckdb` databases | Schema v2 + `games.other` read via `db::Database` (feature `duckdb`); older/newer require explicit `migrate_database_schema` to a **new** `.duckdb` or are rejected (never overwrite source/dest). | Keep original untouched; delete failed destination/temp |
| Older DuckDB v1 | `migrate_database_schema` implements private copy + WAL, add `games.other`, set `schema_version=2`, checkpoint, `persist_noclobber` to new `.duckdb`. | Original remains; old destination rejects overwrite |
| Legacy SQLite `.db3` | `convert_legacy_database` streams read-only source pages, decodes `Moves`, preserves headers/ECO/FEN/annotations/variations/optional Variant, writes new DuckDB v2 temp then `persist_noclobber`. No silent switch to Fast's SQLite schema. | Keep `.db3` untouched; cancelled/failed conversion discards temp and publishes nothing |
| Puzzle `.duckdb` | `PuzzleDatabase::open_read_only` / `puzzle_database_info` read-only using tables/columns above; legacy SQLite puzzles rejected by open and reported `None` by info. | Not modified |
| `analysis-projects.sqlite` | `AnalysisProjectStore::open_read_only` preserves file + WAL/SHM; write API, schema creation and additive column migration with backup remain app-layer work. | N/A for read-only; writes require backup before any schema change |
| PGNs + `.info` | Never modify on import; preserve unknown tags/games. | N/A |
| Settings localStorage | Lossless flat JSON map + idempotent defaults/font migration; unknown/dynamic keys verbatim (`platform::settings`). `font-size-v3` derived from old v2/legacy scale (old 125% -> new 100%) without edit to `font-size-v2`/`font-size`. | Keep original localStorage dump and old font keys; new settings file retains `.previous`; delete/ignore `font-size-v3` to fall back to original v2 appearance |
| Window state/logs/openings | Optional direct read; openings never overwritten; logs ephemeral. | N/A |

Backup convention in `platform::atomic`: write temp in destination directory,
`sync_all`, retain previous regular file as `<name>.previous`, rename temp into
place, sync parent (Unix). Unchanged bytes return `WriteOutcome::Unchanged` and
do not rewrite/rotate backup. `read_with_backup` validates the primary and
falls back to `.previous` within a byte limit. Failed writes clean temporaries
and leave the destination untouched.

## 4. Legacy WebView localStorage extraction

Implemented/tested: `platform::storage::JsonDumpStorageAdapter` accepts a flat
JSON object from an exported storage dump (`key -> raw localStorage string` or
already-typed JSON), converts to `StorageExport` and `LegacySettings` without
mutating unknown keys. Recommended export while the Tauri app is still the
only webview: run
`JSON.stringify(Object.fromEntries(Object.entries(localStorage)))` in WebView
devtools (or a one-off native eval) and save the resulting JSON. Treat as
sensitive: `sessions` can contain live Lichess access tokens.

Trait boundary: `LegacyStorageAdapter { provider(); export() }`. Platform
profile adapters are deliberately **not** implemented until verified on real
profiles (`ProfileStorageAdapter::export` returns
`PlatformError::UnsupportedStorage` and only reports candidate paths):

- Linux WebKitGTK: Tauri sets the webview data directory to `app_local_data_dir`
  (`$XDG_DATA_HOME/app.chess.desktop`); wry sets WebKitGTK
  `base_data_directory`/`base_cache_directory` there (`wry` 0.57.1,
  `tauri` 2.12.4). Expected storage under a `localstorage` subdirectory, but
  exact SQLite/LevelDB file names differ by WebKitGTK version — not verified.
- Windows WebView2: Tauri sets data directory to
  `%LOCALAPPDATA%\app.chess.desktop`; candidate
  `EBWebView\Default\Local Storage\leveldb` (and parent `Local Storage`) —
  must be confirmed against installed WebView2 runtime/profile.
- macOS WKWebView: Tauri does not set a custom data directory; wry uses the
  default `WKWebsiteDataStore`. Candidate locations include
  `~/Library/WebKit/app.chess.desktop/WebsiteData/LocalStorage`; exact path
  depends on macOS/WebKit version and sandboxing — not verified.

Open extraction questions: (a) whether current Tauri profile stores raw
localStorage values as UTF-16/LevelDB records needing a parser; (b) WAL/journal
handling while the Tauri app is closed; (c) sessionStorage is not exported by
default and may not survive restart; (d) Safari/WebKit migration path for MAS
sandbox containers. Do not claim automated extraction until each platform is
tested against real profiles.

## 5. DuckDB/aix compatibility layer status

The `native/crates/db` crate now contains the real DuckDB/aix layer behind
optional features (default features remain pure):

- default features: existing contracts (`models`, `query` DuckDB-dialect
  predicates), format/schema classification, bounded import/cancellation
  accounting, read-only keyset paged legacy SQLite reader, legacy move-index
  decoder (`legacy_encoding`), read-only `analysis-projects.sqlite` queries
  (`AnalysisProjectStore`), atomic `<name>.previous` backup/publish helpers.
- `codec` feature: aix LOW move encoding/decoding, zstd JSON annotation anchors
  (`Annotations { events: { anchor: [...] } }`), `CHESSVPGN1\n` variant PGN
  pass-through, PGN single-game parsing and bounded streaming batches,
  variations/comments/NAGs/other tags/variant preservation, rating/date/time
  normalization matching v0.3.3.
- `duckdb` feature (implies `codec`): real DuckDB v2 access via pinned git
  rev `4acbea84794582c4cd962ee971a3d7a5dcb72e39` (bundled, r2d2, chrono,
  appender-arrow) and `aix-chess-compression` + zstd + bzip2 + r2d2 matching
  `src-tauri/Cargo.toml`.

### Implemented (written by inspection; not compiled/executed per instruction)

| Area | API / module | Notes |
| --- | --- | --- |
| Open/init | `database::Database::{create, open_existing, open_read_only, open_existing_with_extension, create_in_memory}`, `DuckDbPool` | Current schema v2 init from `init-database.sql`; legacy SQLite/outdated/newer rejected on open; optional r2d2 pool loads the aix extension via customizer. |
| Format/metadata | `read_database_info`, `Database::db_info`, `lookup_info`, `edit_info` | Format-aware (legacy reports `needs_conversion`, DuckDB v1 reports `needs_schema_conversion`; newer rejected); title falls back to filename; counts/player catalog computed without loading rows. |
| Games | `insert_game`/`insert_stored`, `get_game`, `update_game`/`update_stored`, `delete_game`, `delete_games`, `merge_players`, duplicate/empty cleanup, `delete_database_file` | Single-statement atomic update; exact temp-table collection delete with rollback on stale selection; caches invalidated on writes; file delete matches v0.3.3. |
| Queries | `query_games`, `query_players`, `query_tournaments`, `matching_ids`, bounded `matching_ids_page`, `get_player`, `player_game_info`/`read_player_game_info` | Parameterized equivalents (`query::{build_game_filters, position_filters, name_search_filters}`); same filters/sorts/name search/player catalog/tournament grouping/player site-date-result grouping and Lichess site normalization as v0.3.3; pages bounded (`MAX_PAGE_SIZE = 500`); position page uses materialized CTE preserving total on empty pages. |
| Position search | `position_search`, `is_position_in_db`, `PositionCache::{search, is_position_in_db}`, `SqlFilter` | Uses `matches_fen(movedata, ?, fen)`, `next_move_at_fen(movedata, ?, fen)`, `scoutfish_query(movedata, ?, fen)` with bind parameters and `STANDARD_MOVEDATA_SQL` exclusion of `CHESSVPGN1` variant blobs; SAN conversion for stats; bounded 4096-entry cache keyed by reference EPD + filter parameters. |
| Codec | `codec::{decode_movetext, restore_movetext, Annotations, decode_variant_pgn, encode_variant_pgn, parse_single_game, read_pgn_batch, write_tags}` | Standard aix LOW + zstd JSON anchors; variant PGN magic pass-through; preserves variations/comments/NAGs/other tags/variant; tests written for codecs/parsers. |
| PGN import | `Database::import_pgn_files`, `import_pgn_to_file` (convert_pgn command), `PgnImportOptions`, `ImportReport` | Streaming `.pgn`/`.bz2`/`.zst`; bounded batches create/flush appender (committed batches retained on cancel/failure); progress counts/skipped/failed/bytes; cooperative cancellation between batches; open-or-create preserves existing metadata and never creates a file for empty input. |
| Lucas collections | `lucas::import_lucas_databases`, `LucasImportResult`, `LucasImportSource` | Ports XPV decoding/promotions, `|fen|`, canonical tags, `.gm`/`.xgm` line formats, SQLite `Games` columns and RoundRobin `Data` pickles (`LI_JOURNEYS`, `N2..N10`, `NUM_PERMUTATION`, `ENDED`), source messages/settings, bounded streaming text read, appender flush/checkpoint, cancellation and progress. |
| Schema migration | `migrate_database_schema` | Copies source + `.wal` into private temp dir, adds `games.other`, updates `schema_version=2`, checkpoints, refuses existing destination/non-`.duckdb`/legacy/newer/already-current, fsyncs + `persist_noclobber`; source read-only. |
| Legacy conversion | `convert_legacy_database` | Streams keyset pages from read-only SQLite, decodes move indexes/annotations/variations + custom FEN/ECO/ratings/titles/tags/optional `Variant`, writes new DuckDB v2 in temp dir, checkpoints and publishes noclobber; corrupt game errors name source id and leave no destination; cancellation discards temp without publishing. |
| Export/collections | `export_to_pgn`, `export_pgn_file`, `export_collection_pgn`, `copy_collection_files`/`Database::copy_collection_to` | Streams rows/Arrow batches; selected-id temp table; create target uses private temp DB + `persist_noclobber`; append target transaction; PGN export writes temp then persists; preserves annotations/variations/variant/tags and rating sentinel formatting. |
| Backup/compaction | `backup_database`, `atomic::backup_path`, `compact_database` | `<name>.previous` sidecar convention; compaction copies DB via `COPY FROM DATABASE`, syncs, preserves permissions, retains backup. |
| Puzzle DB | `puzzle_db::{PuzzleDatabase, puzzle_database_info, PuzzleCache, get_puzzle, get_puzzle_db_info, get_puzzle_themes, get_themes_for_puzzle, delete_puzzle_database}` | Read-only (`AccessMode::ReadOnly`) queries matching `puzzles`/`themes`/`puzzle_themes`; random 20-cache filter semantics, rating/theme/random and bounded keyset paging; legacy SQLite rejected by open and returned `None` by info; delete clears matching cache and ignores missing file; read-only verified by unchanged fixture bytes test. |
| Analysis projects | `analysis_projects::{AnalysisProjectStore, ProjectSummary, StoredEvaluation, analysis_projects_path}` | Full v0.3.3 WAL/foreign-key schema, additive column migration with pre-change `VACUUM INTO` `.previous` snapshot, transactional `create_project`/`delete_project`/`append_evaluations` upsert, parameterized read-only/read-write `list_projects`/`query_position`; preserves WAL/SHM sidecars. |
| SQL safety | `query::{SqlFilter, SqlParam}`, parameterized database calls | User filters/names/FEN/date/outcome/theme values are bind parameters; identifiers fixed match arms; `sql_literal` only for fixed `LOAD`/`ATTACH` file paths. |

### True blockers / not representable without execution

1. **Compilation and execution**: project instruction forbids cargo/rustc/test/
   build/run. All APIs and tests are written by inspection and unverified until
   a build pass is permitted. This is a process constraint, not an unimplemented
   feature.
2. **Real fixture validation**: `DatabaseFormat::detect_bytes` DuckDB magic is
   the conservative `DUCK` start/offset-8 check; validating it against real
   `.duckdb` v2/v1-with-WAL/newer files, and running position search against the
   real `aixchess.duckdb_extension`, requires creating fixtures/executing the
   invalid DuckDB extension. Unit tests use programmatic fixtures and SQL
   macros (no faked pass claims).
3. **App crate wiring is outside the allowed write scope for this task**:
   `native/crates/app/**` and platform profile extraction were not modified
   (only `native/crates/db/**` and this doc were allowed). The db crate exposes
   every v0.3.3 DB/puzzle/analysis-project/Lucas/import/export/migration
   behavior as synchronous worker-owned APIs, progress callbacks and
   `CancellationToken`; the app layer only needs to call them on its worker
   thread and forward events. `src-tauri/src/db/lucas.rs`'s ignored `_DATA_`
   saved game bodies remain ignored per the source `shortcut` comment; archive
   (zip) import does not exist in v0.3.3 DB commands (only `.bz2`/`.zst` PGNs
   and Lucas `.lcdb`/`.gm`/`.xgm`/`.sqlite` were ported).
4. **External/non-DB features**: `src-tauri/src/gaviota.rs` is an EGTB probe
   and has no DB commands/tables; `insights.rs`/`insights_dataset.rs` only
   consume `NormalizedGame`/`Outcome` models (preserved in `db::models`) and
   perform no SQLite/DuckDB access; network/auth/engine features are unrelated
   to the database layer.

### Test plan against real fixture databases (never mutate user data)

Tests are written by inspection in `native/crates/db/src/**` (including
programmatic tempdir/in-memory DuckDB and SQLite fixtures); they were **not
executed** in this workspace. Actual run and real fixtures still needed:

- Copy fixtures into `tempfile::tempdir()` for every test; record fixture
  hashes before/after and assert byte-identical sources.
- Fixtures needed: current v2 `.duckdb` with standard + variant (`CHESSVPGN1`)
  games, comments/NAGs/variations, custom FEN, empty study; v1 DuckDB missing
  `other` (plus `.wal`); newer-schema DuckDB (reject); legacy SQLite `.db3`
  fixture matching `legacy.rs` including ECO, nonstandard FEN, annotations,
  variations, optional Variant, corrupt move blob (expect error with source
  game id, no destination published); puzzle `.duckdb`; legacy SQLite puzzle
  (expect rejection/None); optional real `analysis-projects.sqlite`.
- Cases: page boundaries/empty pages/limit clamp (`MAX_PAGE_SIZE`); cancellation
  mid-import retains committed counts; conversion cancel leaves no published
  DB; migration failure rollback (corrupt game, existing destination, wrong
  extension, interrupted temp); source/destination `noclobber`; backup
  fallback/byte preservation; schema version current/outdated/newer
  classification; unknown keys/fields/variants round-trip exactly; real aix
  `matches_fen`/`next_move_at_fen`/`scoutfish_query` parameter binding.
- Run commands once permitted: `cargo test -p db` (featureless) and
  `cargo test -p db --features duckdb` (native DuckDB/aix codec tests).

## 6. Foundation files

- `native/crates/platform/src/{paths,atomic,settings,storage,lock,error}.rs`
  — directory resolution, crash-safe writes/backup recovery, lossless legacy
  settings + idempotent migrations, storage adapters, data lock/temp cleanup.
- `native/crates/db/src/{models,query,format,schema,import,legacy,legacy_encoding}.rs`
  — game/query/filter/pagination contracts, format+schema metadata,
  import progress/cancellation, bounded read-only legacy SQLite reader, legacy
  move-index decoder.
- `native/crates/db/src/{codec,database,pgn_import,lucas,migration,puzzle_db,analysis_projects,atomic}.rs`
  — feature-gated aix/zstd codec and DuckDB v2 access, streaming import, Lucas
  collections, schema/legacy conversions, puzzle read-only/cache commands,
  analysis-project read/write/migration, atomic publish/backup helpers.
- `native/crates/db/src/init-database.sql` — v2 schema included by the crate.
- `native/crates/db/README.md` — feature flags, API usage, threading/safety
  notes, compile risks and fixture plan.
- Tests in each module are pure/offline or tempdir fixtures; they were written
  by inspection and **not executed** in this workspace per constraint (no
  cargo/rustc/build/run).
