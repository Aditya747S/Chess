# `coach` crate

GPUI-independent, speed/low-RAM domain foundation for the native Rust rewrite of
the v0.3.3 coach, game report and Explain Moves features. No code in this crate
spawns or signals engine processes, reads browser storage, performs network I/O
or renders UI. All user-facing text is returned as structured `Message` keys
(`i18n::Message`) or typed message enums with `render(&translate)` helpers.

## API summary

### Scores, Lucas model and reports
- `score` — `ScoreValue` (`Cp`/`Mate`/`Dtz`, serde `{type,value}`),
  `format_score`, `score_to_cp` (mate ±10000, mate 0 loss, distance step 10),
  `normalize_score` (mover POV, mate ±1000 clamp), `get_accuracy`,
  `get_cp_loss`, `move_accuracy`, `get_win_chance`, `resolve_mate_score`,
  `get_annotation` (NAG glyphs `??/?/?!` + `!!/!` sacrifice/great rules).
- `lucas` — constant thresholds, `eval_info`, `lv`, `evaluate_dif`,
  `classify_gap`, `lucas_accuracy`, `index_level`, `position_phase`,
  `move_elo`, `elo_factor`, `cp_to_wdl`, `analysis_indices` (all nine Lucas
  indices with the exact v0.3.3 formulas).
- `game_report` — `GameReportBuilder` streaming fold (compact per-ply records +
  running summary/Elo/index/graph aggregates, no retained PVs),
  `ReportPlyInput`, `build_game_analysis_report` from `GameTree`,
  `report_lines_from_analysis`, `summarize_moves`, `turning_points`,
  `get_game_stats` (ReportPanel/GameReport stats with mate-zero resolution),
  `chart_evaluation`, `report_to_json`.
- `annotated_pgn` — `annotate_game`, `to_annotated_pgn` (thresholds
  50/100/200/critical 150, brilliant/good/best/ok/inaccuracy/mistake/blunder/
  unrated, NAGs, critical flags, comment parts, escaped PGN export),
  `annotated_input_from_tree`, `compute_move_annotations`,
  `format_annotation_score`, `estimate_move_elo`.
- `eval` — backend `analyze_game` pure helpers `naive_eval`/`report_count_material`
  (capture qsearch used for sacrifice flags) and `is_report_sacrifice`.

### Explain Moves
- `explain` — `ExplainOwner` (`explainEngineOwner`), active/selected engine
  selection, `parse_explain_limit`/`update_explain_limit`, `explain_max_pv`,
  `explain_options_for`, `restore_options_for`, `plan_live_explain_search`,
  `plan_pinned_explain_search`, `ExplainSearchPlan` + engine `SearchRequest`
  conversion, `ExplainOwnership` override/teardown state machine,
  `RestoreAction`/`restore_action`/`restore_actions_for`, `ExplainEngineHost`
  trait (engine I/O boundary), live rows (`build_explain_rows`), positional
  fallback rows, fixed-order grouping, status text keys, pinned result builders,
  `ExplainSearchBuffer` (payload matching/progress 100/timeout fallback),
  `engine_line_from_info` (White POV BestMoves parsing), `CoachMoveAnalysis`,
  `parse_explain_info`/`ExplainAllMovesFold`/`plan_analyze_all_moves`,
  `plan_probe_engine_variant`/`probe_options_for`, and `describe_move_facts`.
- `engines` — `rules_from_variant`, `is_chess960_variant`,
  `requires_variant_engine`, `uci_variant_option_value`,
  `engine_supports_variant` (`engineSupportsVariant` semantics),
  `config_supports_variant` (advertised UCI_Variant combo aliases),
  `dry_run_options`, `variant_from_options`, kibitzer instance ids/name and
  default/compatible/fallback kibitzer selection.
- `Explain Moves` in v0.3.3 is engine-line driven; **there is no LLM prompt or
  model-result parser in the baseline**. The typed request/response models and
  deterministic parsers above cover the actual feature.

### Coach
- `coach` — `CoachSettings`/`DEFAULT_COACH_SETTINGS`/`COACH_SETTINGS_KEY`
  (`coach-settings-v1`), `get_coach_thresholds`, `thresholds_for_cp`,
  `material_balance`, `describe_move` (captures, checks, mates, forks,
  development, hanging piece, structured `MoveReason`), `classify_move_quality`,
  `list_all_legal_moves` (queen-only normal promotions, all Giveaway
  promotions, drops last, Chess960 king-takes-rook UCI),
  `get_threatened_squares`/`build_threatened_square_shapes`, hint selection
  (`build_coach_hint` engine/heuristic), `build_spy_overlay`
  (engine reply or hanging targets), `build_plans_overlay`, `evaluate_coach_watch`
  (CP and win-chance thresholds), `compute_assisted_calculation`
  (engine-loss/static/giveaway traffic lights), `CoachSession` state machine.
- `coach_actions` — `sync_coach_overlay` precedence (Spy > Plans > Dynamic
  Hints > Opening Hints, suppressed while Explain Moves is open),
  `run_coach_action` (Hint/Suggestion/Spy/Plans/Clear + no-kibitzer notice),
  `CoachAlert`/`CoachAlertMessage`, `tactical_watch_alert` (immediate mate-in-1
  and major hanging-piece fallback for standard chess), `watch_alert_key`,
  `CoachWatchResult::render_message`.
- `calculation` — `AssistedCalculationSession` (tree nodes, candidates from top
  3 engine lines, dedup, strong/unexplored hints, square/move hint shapes,
  promotion picker, Crazyhouse drops, rating, line copy, peek/reset/cursor) and
  `CalculationTrainingSession` (blind input line evaluation, error propagation,
  legality check notifications, retract/reset/cursor, promotion/drop handling,
  copy line, auto shapes, legal destinations, engine handoff decision).
- `settings` — `ReportSettings` (`report-settings` default Time 500, validation,
  engine fixup, serde), `report_engine_options`, `report_id`, persisted keys,
  `ReportGeometry` clamp/parse/JSON, mosaic `place_report_beside_board`.
- `auto_analysis` — `collect_notation_moves`, `annotate_notation` (tree walk and
  `${rootFen}:${moves}` lookup), controller flags, `AUTO_MULTIPV` and MultiPV
  raise/restore helpers.
- `deep_analysis` — `DeepAnalysisOptions` defaults/validation/dry-run/budget/go
  modes/branch factor/steering, UCI option preparation, node merge, cache key,
  score/CP formatting, minimax tree rows, notation mirror/insert lines, child
  eval-window cut.

## Translation keys

Existing v0.3.3 keys are used wherever they exist (`Coach.AllowsMate`,
`Coach.LeavesPieceHanging`, `Coach.*LastAction`, `ExplainMoves.*`,
`Calculation.*`, `Annotate.*`, `Kibitzers.*`, `Board.Analysis.*`). The baseline
has some hardcoded prose (descriptor reasons, hint/spy/plan/watch sentences,
report labels, PGN annotation comments); this crate returns documented
translation keys for them: `Coach.Reason.*`, `Coach.AttackTarget`,
`Coach.Hint.*`, `Coach.Spy.*`, `Coach.Plans.*`, `Coach.Watch.Message`,
`Coach.Watch.BetterWas`, `Coach.Watch.Ok`, `Coach.Comment.*`,
`Coach.Assisted.GiveawayHint`, `Report.Summary.*`, `Report.Index.*`,
`Report.Elo.*`, `Report.Phase.*`, `Report.Level.*`. The UI/i18n pass must add
these keys to all 19 locale files; no key was removed or altered in existing
resources.

## Exact source exclusions (external I/O or UI-only)

- Engine process lifecycle/I/O (`EngineProcess`, `src-tauri/src/engine/*`,
  `EngineSupervisor`) stays in the `engine` crate/app; this crate only builds
  plans/requests, parses UCI info, and defines the `ExplainEngineHost` trait.
- `analyzeGame`/`deepAnalyze`/`probe_engine_variant` spawning, timeouts,
  cancellation and progress events are engine I/O; pure options, budgets,
  limits, validation, queue helpers and result models are here.
- `getOpening` calls the backend opening command (`commands.getOpeningFromFens`)
  — external I/O; `sync_coach_overlay` accepts the resolved opening name.
- Browser `localStorage`/Tauri filesystem dialogs, clipboard, notifications,
  sounds, clipboard/render components (`BestMoves`, `ScoreBubble`, `GameReport`,
  `GameReportHost`, `ReportModal`, `ReportPanel`, modals/windows) are UI/app
  concerns; pure keys/settings/geometry/state helpers are provided.
- `getChartEvaluation` and `getGameStats` are included as pure domain helpers.
- `state/report.ts`/`state/tutor.ts` are Jotai/Zustand UI atoms; report ids and
  settings keys are represented, tutor progress already lives in
  `trainer::progress`.
- `ExplainMovesModal` `searchForLines` timers/event wiring are async transport;
  `ExplainSearchBuffer` implements the matching/fallback state transitions.
- `DeepAnalysisModal` project storage (`analysisProjects.ts`),
  auto-insert UI requests and React effects are app persistence/UI; pure
  options/rows/mirror/insert payloads and cache key are here.

## Unverified risks (written by inspection, never compiled/executed)

- No `cargo`/`rustc`/test execution was allowed. API mismatches with
  `shakmaty`/`chess_core`/`engine` are possible (notably `Move::Castle`,
  `Square::from_coords`, `Board::attacks_to`, serde adjacently tagged `GoMode`).
- v0.3.3 `gameAnalysisReport.ts` expects `reportLines` White-POV while
  `annotatedPgn.ts` expects side-to-move scores; both contracts are preserved
  separately and documented.
- `describe_move` derives descriptor `from`/`to` from the normalized UCI move;
  v0.3.3 `chessgroundDests` also exposes a second standard castling
  king-destination alias in `listAllLegalMoves`. Engine UCI matching uses
  `e1g1` (standard) / `e1h1` (Chess960), matching the modal tests.
- `Message` keys for baseline-hardcoded prose need translations added before UI
  wiring; blind rendering with a key-echo translator would show keys.
- Deep Analysis pure helpers do not simulate the backend's full transposition
  queue loop; orchestration remains engine/app I/O.
