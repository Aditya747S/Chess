# Native rewrite status (v0.4.0)

Baseline: Tauri app at HEAD `6ec75e5` (tag `v0.3.3`, preserved in git history).
Legacy frontend TS/TSX/CSS (`src/`, `index.html`, `vite.config.ts`, `tsconfig.*`,
`i18next.config.ts`) has been removed from the working tree; `package.json`,
`scripts/` and `src-tauri/` assets remain temporarily because
`.github/workflows/build.yml` reads version, staging scripts, icons and bundled
resources from them. All native code in this workspace was written by inspection:
**no local compilation, test execution or binary launch has been performed**
(CI-only via GitHub Actions).

## What is implemented (code present, unverified)

| Area | Crate/path | Implemented in code | Not verified / still missing |
| --- | --- | --- | --- |
| Engine lifecycle | `native/crates/engine` | `EngineSupervisor`/`SupervisorHandle`, id+generation+search_id events, bounded 512-line/1024-byte log ring, bounded queues/coalescing receiver, handshake/search/stop timeouts, UCI option stop/resume, immediate force-kill after quit, Unix process groups, Windows Job Object kill-on-close, pure v0.3.3 kibitzer selection (`kibitzer.rs`), `fake_uci` binary + supervisor integration tests. | No build/test run; real engine binaries and timing behavior unverified. |
| Variant core | `native/crates/chess_core` | 9 variants via shakmaty `variant`: standard, chess960, antichess, atomic, crazyhouse, horde, kingOfTheHill, racingKings, threeCheck; arena game tree, PGN/FEN/EPD/SAN/UCI/drops, outcomes, annotations, ECO, material/pattern/sacrifice; module tests present. | No build/test run. |
| Design/i18n/typography | `native/crates/ui` (pure modules) | Aero tokens/theme presets, 19 embedded locale JSONs (2,669 en-US keys), interpolation/plural/fallback runtime, typography with new 100% = old 125% baseline, `font-size-v3` migration helpers, adaptive layout metrics/label/table policies; tests present. | No runtime/font shaping/screenshot verification. |
| Board | `native/crates/ui/src/board` | Pure variant-aware board model/geometry/shapes/style; GPUI renderer in `gpui_board.rs` behind `gpui-ui`; tests present. | GPUI board API not compiled; no input/render parity verification. |
| Widget library | `native/crates/ui/src/widgets` | Pure sizing/validation/table/virtual-list/duration policies; GPUI controls under `widgets/gpui` behind `gpui-ui`; modular widget roots deduped. | GPUI widget API not compiled; no accessibility/screenshot verification. |
| GPUI shell | `native/crates/app/src/{gpui_app,shell_model,main.rs}` | Optional `gpui-app` feature/binary (`chess`) depends on `chess_core`, `coach`, `trainer`, and `db` (plus optional `duckdb` feature). Owns a live `BoardWorkspaceModel` (`chess_core::{GameTree, Cursor}`) and `Entity<ui::board::BoardView>` subscribed to `BoardEvent::{Moved, ScrollStep}`; `SwapOrientation`, `NextMove`, `PreviousMove`, `GoToStart`/`GoToBranchStart`, `GoToEnd`/`GoToBranchEnd`, and `ClearShapes` drive the real board & tree; engine `AnalysisInfo` events feed live MultiPV/eval bar/eval chart panes. Zero placeholder mosaic leaves remain (`Left`, `AnalysisBoard`, `TopRight`, `BottomRight`, `Clocks`, `Material`, `EvalBar*`, `ExplainMoves`, `EvalChart`, `PositionSetup` all render real modules). Modular `gpui_app/screens/*` (`board`, `engines` with `to_engine_config`, `databases`, `files`, `accounts`, `training`, `aux_windows`), all 10 `AuxWindowKind` views, settings body, menus/modals/notifications, adaptive metrics, and `ShellRuntime` global (`gpui_app/bridge.rs`). | No local build/test run (CI-only). Run GitHub Actions to verify compilation and fix any compiler diagnostics. |
| UI button fix | `native/crates/ui/src/gpui_ui.rs` | Fixed `button`/`adaptive_button` return type to `Stateful<Div>` (matches `.id(...)`). Verified all i18n keys used in `gpui_app/screens/*` against `en-US.json` and fixed `material_row_for` arg order + `MaterialRow.lead`. | Not compiled locally (CI-only). |
| Persistence | `native/crates/platform` | Tauri-matching app paths, atomic writes + `.previous` backup/read fallback, lossless flat settings map, unknown/localStorage keys preserved, `font-size-v3` migration (old 125 -> 100), data lock/temp cleanup, JSON dump + WebView profile extraction helpers (best-effort per platform), dialog/opener abstractions; tests present. | No real WebView profile extraction run on real user profiles; no end-to-end migration run. |
| Database | `native/crates/db` | Format/schema classification, query/filter contracts, bounded legacy SQLite reader + move decoder, import/cancellation accounting, analysis-project store (read/write/migration/backup), atomic backup/publish helpers. Feature `codec`: aix LOW codec, zstd JSON annotations, variant PGN pass-through, PGN parse/streaming. Feature `duckdb`: DuckDB v2 open/create/migrate/query/import/export/position search/puzzle DB/legacy conversion/backup+compact helpers. Puzzle row mapping to trainer model documented. | Not compiled/executed; no real DuckDB/aix extension fixture validation; app-layer worker wiring/progress UI/backup orchestration still not fully connected. |
| Trainer | `native/crates/trainer` | Repertoire/transpositions/coverage/gaps/drills, FSRS-4.5 scheduler, puzzles/CSV/Glicko-2, leaks, progress/campaigns, STS, mate course/find-mate-line, vision, resistance, game-derived/half-mate drills, collections/formats/lines/path-to-2000/opening/gm/training-level helpers; module exports wired in `lib.rs`. | No build/test run; behavior parity vs v0.3.3 TS/reference still needs fixture/compile verification and some edge-case parity checks. |
| Coach | `native/crates/coach` | Exported modules for coach state/watch/spy/plans/assisted calc, explain-moves planning/parsing, game report, annotated PGN/compat, engines/settings/score/lucas/i18n/model. | No runtime engine/UI integration verified; no build/tests. |
| Insights | `native/crates/insights` | Real `dataset_analysis` (system resources, `check_feasibility`, `estimate_dataset_time`, `GameSpeed`, `DatasetFilters`, `DatasetStreamOptions`), `database_insights` (`compute_player_insights`, `list_players_from_games`, `SideRecord`, `OpeningPerformance`, `SpeedPerformance`, `RatingPoint`, date/time-control helpers), and streaming `batch` (`DatabaseInsightsAccumulator`, `DatabaseInsightsSummary`, `RatingBandStat`, `compute_database_insights`) ported from v0.3.3. Wired into `app` (`DatasetAnalysis` window). | No local build/test run (CI-only). Full deep-chart/radar UI and DuckDB streaming adapter still pending. |
| Online | `native/crates/online` | Real Lichess Explorer query URL builder, `ExplorerResponse`/`ExplorerMoveStat`, ChessDB `queryall` parser, non-sensitive `AccountSessionSummary`, `oauth` constants/callback parser. Wired into `app`. | No local build/test run (CI-only). Async HTTP/OAuth loopback server still pending. |
| Tools | `native/crates/tools` | Real round-robin tournament pairing generator (circle method, single/double), 16-byte Polyglot entry & UCI move decoder, HTML entity decoder, `format_time_control`, `UpdateInfo`, plus v0.3.3 `gaviota` (`GaviotaProbe` + dir scan), `vision` (weights/path contract), `simulation` (`SimulationConfig`, `SimulationAggregator`, `SimulationResult`), and cancellable `simulation_runner::run_simulation_with_policy`. Wired into `app`. | No local build/test run (CI-only). Opt-in native `libgtb` FFI, ML vision weights inference, knockout/custom UI, and audio/updater runtime wiring still pending. |
| App state | `native/crates/app` (pure modules) | Routes, workspace tabs/close/reopen/session, layouts/mosaic/splits, multi-window states, engine ownership/generation model, keybinds, recent files, settings store, resource path discovery (fonts/icons/sound/openings/engines/aix/vision/gaviota, including Flatpak lib paths). | Not build-verified; many UI actions are wired to in-app state flows but full backend parity (real file dialogs/engine process control/DB commands) still needs compile/runtime validation. |
| CI / packaging | `.github/workflows/build.yml`, `scripts/` | GitHub workflow builds native `chess` (`gpui-app`) and packages portable Linux tar.gz, Flatpak, Windows zip, macOS `.app` zip; stages engines/aix/sound/vision/openings/gaviota; best-effort Linux deb/rpm via fpm. | No CI run verified here; artifact format parity with old Tauri bundles/updater is partial. |

## Gaps / not started (audited against `git tag v0.3.3`)

- **Build/test verification**: no local `cargo`/`rustc`/test run has been performed (CI-only via GitHub Actions).
- **Large `v0.3.3` backend modules with partial/contract ports** (still recoverable via `git show v0.3.3:src-tauri/src/<file>`):
  - `insights_dataset.rs` (4,010 lines) & `insights.rs` (928 lines) — DuckDB/batch dataset insights engine (`crates/insights` has the TS-ported subset).
  - `simulation.rs` (892 lines) — Monte Carlo models & aggregator ported in `tools::simulation`; async engine loop runner still to wire to `EngineSupervisor`.
  - `vision.rs` (497 lines) — request/weights contract ported in `tools::vision`; ML inference backend opt-in.
  - `gaviota.rs` (405 lines) — `GaviotaProbe` & file scanner ported in `tools::gaviota`; `libgtb` C-FFI opt-in.
  - Runtime I/O backends: async HTTP/OAuth loopback server (`online::oauth` has constants/callback parser), native audio playback (`platform::sound` has pack discovery/lookup), and auto-updater installer download (`platform::updater` has channel detection ported verbatim).
- **Runtime wiring depth**: shell actions/tabs/modals, live `BoardView` entity, and engine bridge are wired, but real DB worker execution, OS dialogs/clipboard, and interactive edit forms need CI compile + runtime validation.
- **Real data & parity evidence**: no real v2/v1/newer DuckDB, legacy `.db3`, puzzle DB, or `analysis-projects.sqlite` fixture validation, and no screenshot/locale/font-scale parity run against v0.3.3.

## Next priorities

1. Let GitHub CI build the native app and fix compile errors from the workflow logs (no local build).
2. Validate engine/DB/trainer runtime flows on real fixtures (DuckDB v1/v2/legacy `.db3`, puzzle DB, analysis projects, real engines) and keep source data byte-identical.
3. Close remaining UI/runtime parity gaps against v0.3.3 (board/analysis interactions, real data-backed screens, settings/engine dialogs, accounts/files/DB actions).
4. Run screenshot/locale/font-scale parity checks (70/100/150%) and tighten packaging/updater parity as needed.

## Guardrail reminders

- All edits to UI must use `ui::typography`, `ui::metrics`, `ui::theme` tokens
  and i18n keys; no raw font sizes, heights, gaps or hardcoded user strings.
- Never spawn/kill engines outside `EngineSupervisor`; ignore stale generations;
  kill must be immediate after quit and must reap/cleanup processes.
- Long translated labels must grow/adapt; no shrinking fonts or clipping.
- Keep old persisted keys/formats intact; add `font-size-v3` etc. with
  migrations and backups.
