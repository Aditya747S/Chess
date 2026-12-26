# `insights` — datasets, insights, simulations and tournaments

GPUI-independent, synchronous domain crate porting the complete v0.3.3
(`6ec75e5`) insights / dataset-analysis / simulation / tournament surface to
the native Rust workspace. All code and tests here were written **by
inspection only**; no `cargo`, `rustc`, test run or binary was executed.
See `STATUS.md` at the workspace root for the build plan.

The crate reuses existing native sources of truth instead of duplicating them:

- `coach::lucas` (already the full port of `src/utils/lucasAnalysis.ts`) is
  re-exported as [`lucas_analysis`].
- `coach::deep_analysis`, `coach::auto_analysis`, `coach::game_report` and
  `coach::settings::place_report_beside_board` are re-exported as
  [`deep_analysis`], [`auto_analysis`], [`report`] and [`report_layout`].
- `db::analysis_projects` (`AnalysisProjectStore`, schema/migrations/backup) is
  re-exported as [`analysis_projects`]; this crate only adds the
  `DeepAnalysisModal.tsx` -> `StoredEvaluation` row mapping and cache key.
- `trainer::elo`, `trainer::training_levels` and `trainer::progress` tutor
  models (already full ports of `eloFlavours.ts`, `eloGames.ts`,
  `strengthLevels.ts`, `tutorProgress.ts`) are re-exported through [`elo`],
  plus small TS-named wrapper functions.

## Modules / APIs

| Module | Source reference | Contents |
| --- | --- | --- |
| [`insights`] | `src-tauri/src/insights.rs`, `src/utils/databaseInsights.ts` parsing/math | `InsightGameInput`, `InsightPly`, `InsightScore`, `InsightIndices`, mainline/annotation/clock/`%wb` tag parser, piece attribution, mate-zero resolution, side-to-move CP normalization, win chance, accuracy, CP loss, quality classification/miss relabel, mate-aware rating curve fit (`build_rating_curve`, rolling 10-game window, prior shrink, standard error, 100-iteration bisection). `parse_insight_game_parts` accepts borrowed strings so large folds do not clone games. |
| [`insights_dataset`] | `src-tauri/src/insights_dataset.rs` | Full per-player aggregation returning the exact v0.3.3 JSON shape: record, accuracy/ACPL by color/phase, move quality counts, streaks, terminations, time management, speed records, move patterns, first moves, openings (best/worst), rating curve, piece/square errors, time pressure/timeline, transpositions, trends, per-game `samples`, deep breakdowns (piece/phase, color/phase, rating bands, result, eval states, clustering/tilt, endgames, head-to-head, opening-rating, phase times, conversion, radar, archetypes, activity), engine analysis/profile, opponent/rating/clock analytics, time/event metadata, opening colors, phase outcomes, strengths/weaknesses with deterministic bootstrap CI. `compute_player_insights_iter` is the bounded-memory streaming fold (`compute_player_insights_value`, `compute_insights` JSON string). |
| [`database_insights`] | `src/utils/databaseInsights.ts` TS-only logic | UTC date parse/format, `parse_mainline_annotations`, `compute_game_accuracy`, opening labels, player listing, Lichess/Chess.com account-owner detection, termination buckets, performance rating, `time_control_seconds`, `build_insight_chart` (+ localized weekday callback), all metric/dimension/aggregation metadata and translation-key tables (`CLOCK_BUCKET_KEYS`, `TREND_LABEL_KEYS`, `TERMINATION_KEYS`, `INSIGHT_*_KEYS`, `SKILL_KEYS`, `ARCHETYPE_KEYS`, etc.), typed `ParsedPly`/`GameAccuracySummary`/`InsightSample`. |
| [`dataset_analysis`] | `src/utils/datasetAnalysis.ts`, `src/utils/variants.ts` | `GameSpeed`, `speed_from_text/seconds`, `game_speed`, variant keys/FEN mapping, `DatasetFilters`, `matches_dataset_filters`, buckets/summaries, `stream_dataset_games` page protocol (500-page size, `last_n` newest-first, date bounds, `skip_count`), `SystemResources`, exact `validate_analysis_resources` errors/warnings and utilization rounding, `format_ram`, `format_duration`, exact time estimate formulas for time/depth/nodes modes, `is_game_analyzed`, `build_engine_uci_options`, `build_game_headers`, `MoveAnalysisMeta`/`format_analysis_meta`/`strip_analysis_meta`/`merge_analysis_meta`, `inject_analysis_into_tree` (evaluations, NAGs, `%wb` metadata, best-move variations), `inject_analysis_into_game_pgn`, `extract_mainline_ucis_from_root`, `game_mainline_ucis`. |
| [`dataset_pipeline`] | `src/components/workbench/DatasetAnalysisModal.tsx` | Bounded `DatasetScanner` bucket/analyte/plies scan with monotonic percent, post-batch bucket min update, `DatasetAnalysisProgress` (`processed`, rounded `progress_pct`), active-work summing, `dataset_job_id`, `can_start_dataset_analysis`, `engine_for_game`, typed `DatasetAnalyzeRequest`/`Result`, cancellation-aware `run_dataset_analysis` callback pipeline with skip-already-analyzed, skip-empty-mainline, parse/analyze/inject/write failure accounting, serialized write point, persisted completed games on cancel, notification title/message keys, and typed `DatasetPipelineError`. |
| [`lucas_formulas`] | `src-tauri/src/lucas_formulas.rs`, `src/utils/lucasFormulas.ts` | Full Lucas Chess formula tokenizer/parser (Python precedence, `**`, unary, calls `abs/round/min/max/pow/sqrt/log/exp`, Python half-to-even round, complex-negative-power sign rule), `xcompl` recursion guard, all 9 formulas + extra formulas ordering, game-stage phase labels, Lucas levels, `compute_gmo`, `lucas_eval_cp`, per-color averaged `compute_metrics`, `compute_lucas_metrics`, `LUCAS_FORMULAS`, `LUCAS_FORMULA_DIR`, loader helpers (`load_lucas_formulas_with`, filesystem adapter). |
| [`lucas_analysis`] | `src/utils/lucasAnalysis.ts` via `coach::lucas` | Full Lucas move-quality/Elo/WDL/index formulas re-exported; `EMPTY_INDICES`. |
| [`simulation`] | `src-tauri/src/simulation.rs` | Pure Monte Carlo self-play domain: config/result/event models (`SimulationConfig` includes optional deterministic `seed`; default fixed seed), `SimulationEngine` trait, UCI `PvCollector` (MultiPV, bound filtering, drop moves, mate fold), `prepare_simulation_options`, `score_value_to_cp_white`, softmax `move_weight`/weighted `sample_weighted`/`choose_move`, deterministic SplitMix64 `SimulationRng`, variant-aware `natural_end` (all 9 variants, 50-move, repetition), repetition key keeping pockets/Three-check counters, adjudication at ±700, `simulate_game`, `run_simulation`/`run_simulation_with_observer` with per-game update events, final progress 100, first-move stats and bounded top-40 piece paths, cancellation between plies/games and quit on every exit path. |
| [`tournament`] | `src/utils/tournament.ts` | Round-robin circle schedule (single/double), knockout bracket with byes/armageddon/tiebreak, Swiss pairing (score groups, backtracking no-repeat with 5000 budget + greedy fallback, color preference, lowest-rank fewest-bye), standings with Buchholz/Sonneborn-Berger/direct encounter/wins/progressive/gamesBlack and custom points/bye points, run creation/advance/completion, opening FEN completion (4-field EPD) and material handicap FENs, typed errors matching source messages. |
| [`progress`] | `src-tauri/src/progress.rs`, simulation/dataset cancellation flags | `ProgressItem`/`ProgressEvent`, thread-safe bounded `ProgressStore` (`MAX_PROGRESS_ENTRIES = 256`), `CancelToken` cloneable atomic flag. |
| [`analysis_projects`] | `src-tauri/src/analysis_projects.rs`, `src/utils/analysisProjects.ts`, `DeepAnalysisModal.tsx` row mapping | Re-exports `db::analysis_projects` store/types; `cache_key`, `score_to_cp` (±100000 mate), `stored_evaluations_for_nodes/result`, `normalize_stored_evaluation`, JSON `AnalysisProjectExport` round-trip. |
| [`elo`] | `src/utils/{eloFlavours,eloGames,strengthLevels,tutorProgress}.ts` | Re-exports full `trainer` implementations; TS-named wrappers for tutor progress (`record_tutor_game`, `parse_tutor_progress`, etc.). |

## Safety / performance

- Streaming folds (`compute_player_insights_iter`, `stream_dataset_games`,
  `DatasetScanner`, `run_dataset_analysis`) hold only bounded page/result data;
  no whole-dataset clones.
- Progress store is bounded (v0.3.3 `DashMap` was unbounded; cap 256 with FIFO
  eviction). Engine channels/processes remain owned by `engine::EngineSupervisor`.
- Simulation is reproducible from `SimulationConfig.seed`; RNG, softmax clamps,
  piece-path cap, ply cap and cancellation bounds are tested.
- All result models derive `serde::{Serialize, Deserialize}` and JSON string
  helpers exist where source returned JSON (`compute_insights`,
  `SimulationResult::to_json`, `AnalysisProjectExport`).
- No UI strings are hardcoded for translated controls: validation returns typed
  errors or exact source error keys (`DatasetAnalysis.*` constants,
  `Insight*Keys`, etc.). Data labels that source embeds as data (engine profile
  labels, contrast observation text, termination buckets, Lucas labels) are
  preserved verbatim to match exact v0.3.3 output.

## Parity notes / genuine external or platform adapters

Only the following are not implemented as literal browser/Tauri code, because
v0.3.3 itself delegates them to the host platform (exact citations):

1. **Engine process spawning for simulations** — `src-tauri/src/simulation.rs`
   lines 164-267 (`run_simulation`, `BaseEngine::spawn`, `tokio::sync::watch`,
   `AppState.simulations`) owns child processes. Native `ARCHITECTURE.md`
   requires `engine::EngineSupervisor` as the single owner. The pure game,
   sampling, UCI-info collection (`PvCollector`), option preparation and result
   aggregation are all ported; the app wires a `SimulationEngine` adapter to the
   supervisor.
2. **Tauri event emission** — `src-tauri/src/progress.rs` lines 15-47 emit
   `ProgressEvent`/`SimulationUpdateEvent` through Tauri. Native code returns the
   typed event from `ProgressStore::update_progress` and invokes callbacks; the
   UI bridge broadcasts them.
3. **Analysis projects host path/commands** — `src-tauri/src/analysis_projects.rs`
   resolves `app.path().app_data_dir()`. The native `db` crate already owns
   `analysis_projects_path` / `AnalysisProjectStore` SQLite access and backups;
   re-exported and extended with row mapping, not duplicated. Browser dev
   fallback in `src/utils/analysisProjects.ts` lines 4, 18-52 (no Tauri) is a
   browser-only shim; native always has SQLite.
4. **Lucas formula loading** —
   `src/utils/lucasFormulas.ts` lines 26-46 fetch `/training/library/...` via the
   browser `fetch` API. `load_lucas_formulas_with` ports the loading/filtering
   contract; `load_lucas_formulas_from_dir` is the native filesystem adapter.
5. **Elo game JSON loading** —
   `src/utils/eloGames.ts` lines 115-145 fetch `index.json`/`<level>.json` with
   browser `fetch`. All parsing/selection/validation (`parse_elo_game_records`,
   `parse_elo_game_index`, `opponent_moves_for`, `pick_elo_game`, etc.) lives in
   `trainer::elo` and is re-exported. Asset fetching is a platform adapter.
6. **Weekday chart labels** —
   `src/utils/databaseInsights.ts` lines 3131-3137 call browser
   `Intl.DateTimeFormat(undefined, { weekday: "short" })`. The crate defaults to
   the `en-US` short names (`Mon`…`Sun`) and exposes
   `build_insight_chart_with_weekdays` so the UI can pass localized labels; the
   2,669 shipped locale files have no weekday keys, so new keys were not
   invented here.
7. **System resource detection** —
   `src/utils/datasetAnalysis.ts` lines 233-266 query `navigator.hardwareConcurrency`,
   `commands.memorySize()` or `navigator.deviceMemory`. `SystemResources::detect`
   uses `available_parallelism` and Linux `/proc/meminfo` with the same 8 GB /
   80% usable formula fallback; the UI can pass exact host values.
8. **CSV export** — a search of the v0.3.3 insights/dataset/simulation sources
   (`src-tauri/src/{insights,insights_dataset,lucas_formulas,simulation}.rs`,
   `src/utils/{databaseInsights,datasetAnalysis,lucasAnalysis,tournament}.ts`,
   `DatabaseInsightsPanel.tsx`, `DatasetAnalysisModal.tsx`, `MonteCarloPanel.tsx`)
   shows no CSV export helper in this domain. The only related CSV writer is
   `EngineLogsView.tsx` (outside insights) and PGN/JSON exports are in
   `coach::annotated_pgn` / `coach::game_report::report_to_json`; those remain
   available through the re-exports. No invented CSV format was added.
9. **Localization keys** — translation-key constant tables from
   `databaseInsights.ts`, `DatabaseInsightsDeep.tsx`, `DatabaseInsightsPanel.tsx`
   and `datasetAnalysis.ts` are exposed (`key_for`, `GAME_SPEED_KEYS`,
   `DatasetAnalysis.*` notification keys). Hardcoded source data labels are
   kept for output parity, not used as UI button/menu strings.

## Tests (written by inspection, not executed)

`cargo test -p insights` (once builds are allowed) covers:

- `insights`: PGN eval/clock/NAG/`%wb` parsing, mate-zero, CP normalization,
  accuracy/loss math, rolling rating curve, engine-score damping, piece/square
  attribution.
- `insights_dataset`: full player insight JSON shape and engine metadata fold
  (source tests included).
- `database_insights`: UTC date validation/formatting, mainline annotations,
  accuracy/miss/win-chance threshold behavior, performance rating, termination
  buckets, account/player detection, opening labels, clock parsing, chart
  grouping/ordering/median/counts.
- `dataset_analysis`: speed/filters/buckets, streaming page requests/filter/
  `last_n`, resource validation errors and estimates, metadata formatting and
  merge/strip idempotence, tree/PGN injection, mainline UCI extraction, headers
  and UCI option merging.
- `dataset_pipeline`: scan buckets/progress, start conditions, batch
  skip/complete/fail accounting and bucket updates, cancellation retaining only
  completed writes, job IDs and progress percent.
- `simulation`: weight clamps/sampling, CP conversion/mates, PV collector,
  multi-variant natural ends, variant name mapping, drops/repetition keys,
  deterministic repeated runs, cancellation, zero-game runs, option prep and
  fallback move selection.
- `tournament`: round-robin/double schedule, Swiss pairing/byes/colors/repeats,
  standings/tie-breaks/custom points, deterministic 3-round Swiss completion,
  opening/EPD/handicap FENs, knockout armageddon/tiebreak/advance, validation
  errors, custom/round-robin completion.
- `progress`: update/get/clear, bounded eviction, shared cancellation token.
- `analysis_projects`: Deep Analysis row mapping and JSON export/import plus a
  tempdir `db::AnalysisProjectStore` round-trip.
- `lucas_formulas` / `lucas_analysis`: original formula parser/evaluator/aggregation
  tests plus re-exported Lucas analysis formula test.

## Compile risks (unverified by inspection)

- This crate was written with no compiler pass; minor type/trait-inference or
  borrow-checker fixes may be needed, especially around the large callback
  pipeline in `dataset_pipeline::run_dataset_analysis`, the `GameTree` mutation
  loop in `dataset_analysis::inject_analysis_into_tree`, and `tournament`
  standings/tie-break helpers.
- `coach`, `db`, `engine` and `trainer` public APIs are consumed as read in this
  workspace; any future signature drift in those crates needs corresponding
  re-export/call updates.
- `insights` now depends on `coach`, `db`, `engine` and `trainer`; `db` default
  features include bundled SQLite (tests use `tempfile`). No new third-party
  crates were added.
- The `native` workspace has a concurrent/uncommitted state warning in
  `STATUS.md`; a full workspace build is the next verification step.
