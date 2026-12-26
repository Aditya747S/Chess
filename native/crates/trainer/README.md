# `trainer` crate

GPUI-independent training domain for the native Chess rewrite. All code is
synchronous and path-free; callers pass epoch milliseconds (`i64`), seeds, keys
or already-read text in. No global state, no unbounded caches, and no dependency
on GPUI/Tauri/engine processes.

This crate now covers the v0.3.3 (`6ec75e5`) training, repertoire, puzzle,
progress, drill, campaign, catalog-reader and persistence-model logic. The code
is split by concern:

## Implemented scope

- **Repertoire** (`repertoire.rs`)
  - Variant-aware arena (`Repertoire`, `RepNode`, `RepNodeId`) built from
    `chess_core::GamePosition`/`GameTree`; PGN import/merge via `chess_core`.
  - `Side::{White, Black}`, SAN/UCI insertion, shared `Arc<str>` strings,
    compact `u32` ids, transposition-aware `PositionKey` (variant + FEN fields
    minus clocks, retaining pockets and Three-check counters).
  - Cards keyed by `(position, cleaned answer SAN)` for shared scheduling,
    coverage, gaps and drills without tree cloning; mutable tree rows
    (`CuratedRow`, `TreeRow`) and `line_status`/`tree_rows`.
  - `coverage`, `card_status`, `gaps`, `all_drills`, `drills`, resumable
    `PracticeSession`, `grade`, exactly-once `submit_review` with bounded
    history, custom `Serialize`/`Deserialize` rebuilds derived indexes.
- **Spaced repetition** (`scheduler.rs`, `review.rs`)
  - FSRS-4.5 weights/maths matching `ts-fsrs 3.5.7` as used by v0.3.3
    (`request_retention = 0.9`, `maximum_interval = 36500`, fuzz enabled).
  - Persisted `Card`/`ReviewLog` field names mirror the JS JSON (`due`,
    `stability`, `difficulty`, `elapsed_days`, `scheduled_days`, `reps`,
    `lapses`, `state`, `last_review`); epoch milliseconds and legacy ISO dates
    deserialize.
  - `Scheduler::{repeat, review, next_interval, next_review_times,
    get_retrievability, forget, reschedule, rollback}`; exact `seedrandom`
    (David Bau RC4/drop-256) fuzz seeded from review timestamp and reps;
    `Rating`/`Grade`/`State`, `Attempt` evidence mapping, `PracticeSession`.
- **Puzzles** (`puzzle.rs`)
  - Lichess puzzle model with `Lichess`/`MyGame` source, themes, rating
    filters, streaming bounded-line CSV reader (`LichessCsvReader`,
    `read_lichess_csv`, `LichessCsvIter`), variant-aware `Solver`, `PuzzleSession`,
    Glicko-2 `PuzzleRating`, mistake-hook construction and DB-row mapping.
  - `normalize_puzzle_database_title` / `is_puzzle_database_installed`.
- **Leaks** (`leaks.rs`)
  - Transposition-aware `RepertoireIndex`, `find_leaks`, `find_book_gaps`,
    `deviation`, `mistake_hooks`; O(1) per-ply lookup.
- **Progress/persistence** (`progress.rs`, `daily.rs`, `tactical.rs`,
  `resistance.rs`, `sts.rs`)
  - Campaign/Path task progress (sticky done, best score), level/campaign
    completion, unlock thresholds, `WashQueue` (2 clean cycles), daily/challenge
    history caps, strength attempts, Elo/centipawn helpers, seeded RNG.
  - Mate course progress/blocks; tutor grades/rivals/progress with camelCase
    persistence, `TutorRival`, `record_tutor_game`, recommendation helpers.
  - Tactical jump-drill repetition (`TacticalRepetitionState`,
    `TacticalDrillMode`, 3/5/9/17 schedule, deterministic shuffles, error
    rewind, reinforcement cycles, normalization/load/save).
  - Daily/challenge/strength modal scoring helpers (`daily_day_result`,
    `strength_attempt_for`, `Challenge101State`, loss fallbacks, text loaders).
  - Resistance state/scoring/formatting and versioned record helpers.
  - STS `.ini` streaming parser, scoring, session/block progress, best scores.
- **Collections and formats** (`formats.rs`, `collections.rs`, `lines.rs`)
  - Bounded streaming readers + text parsers for shipped formats: `.fns`,
    endings `.ini`, mate `.lst` (turn inference), half-mate `.lst`, `.mfn`,
    `.dkv` (streaming byte parser), `.vis`, `tactic0.bm`, `mate.15` (ordered
    Python-literal reply map), Everest `.str`/XPV, opening-line lists, GM list
    and manifest, `.xgm`/XPV, resource extensions/labels/URLs/install checks.
  - UCI/SAN replay, variation stripping, solution conversion, legal-line cut,
    SAN line labels, alternative resolution, mate line replay/format, bounded
    mate search (`find_mate_line`), no-engine defender heuristic.
  - `collections.rs` re-exports `formats::*` and keeps compatibility
    `parse_mate_lst`/`parse_halfmate_lst`/`play_uci_fen`.
- **Training resources/GM** (`formats.rs`, `gm.rs`)
  - GM list/manifest parsing, archive URL/file name/size checks, collection
    merging, installed-collection resolution from file lists, `.xgm` parsing,
    filtering by side/move prefix, move frequencies/random moves, persisted
    GM training records, guess-the-GM-move drill state.
- **Board vision/drills** (`vision.rs`, `game_derived.rs`)
  - Coordinates/knight BFS, round generator/minimum, FEN piece placement checks,
    find-all-move targets/remainder, glance question generation/answer checks,
    move-sequence input parsing, game window/recall line building, exact
    shakmaty attack/defense/threat maps, personal-best helpers/normalization.
  - Pure drill state machines: coordinate, find-moves, knight, glance, between,
    memory, recall.
  - Game replay, capture/threat tactical features and answer scoring, legal
    move counting, learn-a-game line/state, staged half-mate state/session/
    progress, capture/count/learn modal round builders and drill records.
- **Opening training** (`opening_training.rs`, embedded
  `data/openingTraining.json` from v0.3.3)
  - 150-entry catalog parser/filter, opening book parsing, candidate counting/
    policy (`line`/`uniform`/`proportional`/`top`), strict-top-move checks,
    PGN tokenization, position computation, theme-blitz options/config,
    controller-equivalent `OpeningTrainingSession` state (mandatory plies, book
    validation, take-back prefix, show-move plan, restart/Ctrl+N, ignore).
- **Campaigns** (`campaigns.rs`)
  - Pure builders for Map, Railway, Everest, Washing Machine from native text;
    mate/ending/puzzle seed readers; Everest `.str` decoder; campaign/progress/
    unlock/next/complete helpers, wash wrappers, campaign runner state machine
    (normal + engine-follow).
- **Path to 2000** (`path_to_2000.rs`, `path2000.rs` alias)
  - Player JSON/CSV readers, opening-line parser, transport helpers, full
    six-level campaign/task builders (openings, play, replay, unscramble,
    puzzles, endings via bounded mate search, miniature, coordinates, writing,
    lights), 64-cell board layout/exits/initial open cells, progress/completion/
    unlock/task resolution, and blindfold runner state (prefix replay, strict
    line/puzzle checks, defense/solution reply hooks, hints/retry/messages).
- **Tactics library** (`tactics.rs`)
  - Mate 1–9 and Uwe Auerswald theme collections, library manifest/tactic0
    collections, `.fns`/tactic0 parsing/sampling/label cleanup, sync text
    loader/URL/options, resumable solver state.
- **Catalog/endgames** (`endgames.rs`)
  - 12-entry curated `ENDGAME_CATALOG` with translation keys/categories,
    `endings*.ini` grouping/search, playable-FEN validation, entry titles.
- **Opening/endgame/Path metadata** (`training_levels.rs`)
  - 18 material handicaps, mirrored combined handicap FEN builder with castling
    updates, mode/side/opponent options + labels/keys, calibrated strength
    levels (`800..2600`), exact-Elo clamping to engine bounds, UCI strength/depth
    setup.
- **Calculator-ready training screens** (`calculation.rs`,
  `assisted_calculation.rs`, `test_suite.rs`)
  - Blindfold calculation line evaluation (captures/castling/en passant/
    promotion, cursor/peek/remove/check state) and notation export.
  - Assisted-calculation tree: engine-line candidates, traffic-light rating,
    commit/reuse/back/forward, hints, leaf lines and SAN/PGN-style copy line.
  - EPD test-suite parser (`bm`/`am`/`id`), `is_epd_hit`, expected labels and
    result rows.
- **Elo/rated games** (`elo.rs`)
  - Lichess/FIDE/FICS pools, bands/ranges, Elo maths, profile/range
    normalization/load/save, local engine filter, recorded-game index/records,
    opponent move/elo extraction, game picking, rated setup/clock/replay
    helpers (`sanitize_rated_time`, `format_rated_clock`,
    `RatedReplay`, `rated_score`, timeout/resistance helpers).
- **Mate 15/course/mate lines** (`mate.rs`, `mate_course.rs`)
  - Mate 15 parser/session/expiry/seeded defense/stats/info formatting.
  - Mate levels from `endingsM.ini` + Mate 8/9 `.fns`, line replay/format,
    progress normalization, immutable progress helpers, block session state
    (errors/help/position/block transitions/messages), duration formatting.
- **Persistence compatibility**
  - Persisted structs use camelCase JSON keys matching v0.3.3 where the TS
    models use camelCase (`bestTimeMs`, `hintsUsed`, `whiteWon`, `nodeId`,
    `opponentElo`, version fields preserved where present), accept
    missing defaults, skip malformed entries, and keep bounded histories/logs.
  - Storage keys are exported for host adapters (`daily-test-history-v1`,
    `challenge-101-history-v1`, `strength-attempts-v1`,
    `mate-course-progress-v1`, `tactical-repetition-v1`,
    `sts-best-scores-v1`, `tutor-progress`, `resistance-record`,
    `elo-flavours`, `elo-flavour-ranges`, `elo-flavour-selected`,
    `campaign-progress-v1`, `campaign-wash-queue-v1`,
    `path-to-2000-progress`, `wb-game-drill-stats`, `wb-half-mate-progress`,
    `wb-vision-best-scores`, `deck-*`, `gm-training-record-v1`).

## True external I/O / UI-only omissions

Only work that requires a live browser/Tauri/engine/OS environment is not in
this synchronous crate; pure parsing/building/state around it is here:

- `src/utils/trainingResources.ts`: `getTrainingResourcesDir` uses Tauri
  app-data/fs calls. URLs, labels/extensions, GM list/manifest parsing, size
  checks and file names are in `formats`/`gm`.
- `src/utils/gmGames.ts`: `loadGmGames` async reader; `gm::load_gm_games` takes
  the same injected sync reader. `TrainingSetupModal.listInstalledGms` fs read
  is represented by `gm::installed_gm_entries` with supplied file names.
- `src/utils/campaigns.ts`, `src/utils/pathTo2000.ts`,
  `src/utils/dailyTest.ts`, `src/utils/eloGames.ts`,
  `src/utils/endgameLibrary.ts`, `src/utils/tacticsLibrary.ts`,
  `src/utils/visionTraining.ts`, `src/utils/gameDerivedTraining.ts`,
  `src/utils/mate15.ts`, `src/utils/sts.ts`: `fetch`/cached async loaders and
  `localStorage` adapters stay in the app/platform layer. The crate exposes
  the pure parsers/builders plus injected-text/JSON and save/load-string
  helpers (`load_tactics_collection_from_texts`,
  `load_tactics_pool_with`, `load_games_with`, `build_campaign` from
  `PathSource`, `build_campaigns` from `CampaignSource`,
  `endgame_library_from_texts`, `parse_sts_ini`, `parse_mate15`, etc.).
- `src/utils/tutorProgress.ts`, `resistance.ts`, `tacticalTraining.ts`,
  `eloFlavours.ts`, `sts.ts`: browser `StorageLike` objects are external;
  normalized JSON parse/save functions and storage-key constants are provided.
- **Engine/UI-only code in workbench windows/modals**:
  `getBestMoves`/Tauri game events/engine lifecycle (`EloPlayWindow`,
  `CampaignWindow`, `PathTo2000Window`, `CalculationTrainingWindow`,
  `AssistedCalculationWindow`, `GameDerivedTrainingModal`,
  `TacticalTrainingModal`, daily/challenge/strength modals), chessground
  board/React timers, translation (`t(...)` keys are returned/stored as keys or
  plain values), clipboard, ResizeObserver, modal layout and
  `analyze_all_moves` engine invocation in `TestSuiteModal` are host concerns.
  All pure scoring/session/tree/parser/result-row logic they delegate to is
  ported here.
- **Puzzle database queries** (`src/utils/puzzles.ts` `getPuzzleDatabases`):
  DuckDB/SQLite/Tauri bindings stay in `db`/app; CSV streaming and
  `is_puzzle_database_installed`/title normalization are here.
- **Browser storage deck migration** (`deck-*` Indian/ISO keys): host/db
  migration, not trainer state; `PracticeData` normalization accepts legacy
  logs/cards.
- **PGN import of user databases**: delegated to `chess_core::parse_pgn`;
  streaming huge PGN databases is a host/db concern.
- **Coach analysis utilities** from `src/utils/coach.ts`
  (`describeMove`, `computeAssistedCalculation`, threat/plan helpers) belong to
  the separate coach domain; `computeAssistedCalculation` is referenced only by
  `src/utils/coach.ts` and `src/utils/tests/coach.test.ts` in v0.3.3 (no
  training window calls it). The assisted-calculation window's own tree/rating
  logic is ported in `assisted_calculation.rs`.

## Notes / bounded behaviour

- `find_mate_line` is a bounded minimax (5 plies, 20k node budget) mirroring the
  v0.3.3 helper; it returns `None` if no mate is found in range or budget runs
  out.
- Board attack/defense/threat counts use shakmaty attack bitboards directly.
- All large collections use `BoundedLines` (`MAX_FORMAT_LINE_BYTES = 64 KiB`)
  or streaming `.dkv` byte parsing; histories/logs are capped (30 days,
  100 Elo entries, 10k repertoire reviews).
- `collections.rs`, `mate.rs`, `path2000.rs` keep historical re-export aliases.

## Tests

Every new parser, progress normalizer, session/drill state machine, builder
and persistence round-trip includes `#[cfg(test)]` unit tests written by
inspection. **No `cargo`/`rustc`/test/binary command was run** while writing
this change, so these tests and the crate have not been compiled/executed in
this environment.

## External API overview

Callers use the crate directly: `Repertoire`/`Drill`/`PracticeSession`,
`scheduler::Scheduler`, `puzzle::Solver`/`PuzzleSession`, `campaigns::*`,
`path_to_2000::*`, `progress::*`, `tactical::*`, `mate::*`/
`mate_course::*`, `sts::*`, `vision::*`, `game_derived::*`,
`opening_training::*`, `tactics::*`, `endgames::*`, `gm::*`, `elo::*`,
`formats::*`, `calculation::*`, `assisted_calculation::*`,
`test_suite::*`; `lib.rs` re-exports the main types/helpers for convenience.
