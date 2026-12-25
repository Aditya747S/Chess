//! GPUI-independent coach, game-report and Explain Moves domain.
//!
//! Ports v0.3.3 `gameAnalysisReport.ts`, `lucasAnalysis.ts`, `annotatedPgn.ts`,
//! `autoAnalysis.ts`, `score.ts`, `coach.ts`, Explain Moves engine/search/
//! ownership logic, assisted calculation, calculation training, report/Deep
//! Analysis pure helpers and the CoachController action/overlay/watch rules.
//! It is synchronous, bounded-memory and never spawns engine processes or
//! reads browser storage. See `README.md` for scope/parity notes.

pub mod annotation_compat;
pub mod annotated_pgn;
pub mod auto_analysis;
pub mod calculation;
pub mod coach;
pub mod coach_actions;
pub mod deep_analysis;
pub mod engines;
pub mod eval;
pub mod explain;
pub mod game_report;
pub mod i18n;
pub mod lucas;
pub mod model;
pub mod score;
pub mod settings;

#[cfg(test)]
mod tests;

pub use annotation_compat::QualityAnnotations;
pub use annotated_pgn::{
    AnnotatedGame, AnnotatedGameInput, AnnotatedMove, AnnotatedPly, AnnotatedThresholds,
    AnnotationThresholds, ClassificationCounts, CommentPart, MoveAnnotationKind,
    MoveClassification, MovesAnnotation, NotationAnnotationInput, ThresholdOverrides,
    annotate_game, annotated_input_from_tree, compute_move_annotations, estimate_move_elo,
    format_annotation_score, to_annotated_pgn,
};
pub use auto_analysis::{
    AUTO_ANALYSIS_ENABLED_KEY, AUTO_MULTIPV, AutoAnalysisFlags, NotationMoveEntry,
    annotate_notation, auto_analysis_flags, auto_analysis_needed, collect_notation_moves,
    restore_auto_multipv_settings, should_raise_auto_multipv, with_auto_multipv,
};
pub use calculation::{
    ASSISTED_GO_MODE, ASSISTED_HANDOFF_GO_MODE, ASSISTED_MULTIPV, AssistedCalculationSession,
    AssistedEngineRelease, CalcLineEvaluation, CalcMoveEntry, CalcNode, CalcReason,
    CalculationCandidate, CalculationTrainingSession, CheckNotification, HintLevel,
    PendingPromotion, RawMove, TrainingStatus, assisted_engine_options, assisted_release_action,
    evaluate_calculated_line,
};
pub use coach::{
    AssistedMove, AssistedRating, AttackTarget, COACH_SETTINGS_KEY, CoachBlunderThreshold,
    CoachHintResult, CoachHintSource, CoachLevel, CoachSession, CoachSettings,
    CoachWatchResult, CoachWatchSeverity, DEFAULT_COACH_SETTINGS, HintMode, HintReason,
    MoveDescriptor, MoveQuality, MoveRating, MoveReason, PIECE_VALUES, PlansOverlay, ReasonPart,
    SpyMessage, SpyOverlay, SpyTarget, ThreatStatus, ThreatenedSquareInfo, build_coach_hint,
    build_plans_overlay, build_spy_overlay, build_threatened_square_shapes, classify_move_quality,
    compute_assisted_calculation, describe_move, evaluate_coach_watch, get_attack_count,
    get_coach_thresholds, get_threatened_squares, list_all_legal_moves, list_move_descriptors,
    material_balance, piece_value, role_name, thresholds_for_cp, try_describe_move, uci_to_shape,
};
pub use coach_actions::{
    ActionMessage, CoachAction, CoachActionOutcome, CoachAlert, CoachAlertMessage, CoachOverlay,
    OverlayMessage, action_uses_heuristic_source, can_insert_null_move,
    no_kibitzer_notice_messages, run_coach_action, sync_coach_overlay, tactical_watch_alert,
    watch_alert_key, watch_alert_or_tactical,
};
pub use deep_analysis::{
    DeepAnalysisNode, DeepAnalysisOptions, DeepAnalysisResult, DeepInsertLine, DeepMirrorLine,
    DeepTreeRow, MAX_DEEP_NODES, MAX_DEEP_VARIATION_LENGTH, MAX_EVAL_WINDOW_CP,
    deep_best_score_cp, deep_cache_key, deep_child_allowed, deep_insert_lines, deep_line_text,
    deep_mirror_lines, deep_rules_option_value, deep_score_to_cp, deep_tree_rows,
    format_deep_cp, merge_deep_nodes, prepare_deep_uci_options,
};
pub use engines::{
    EngineDescriptor, KIBITZER_SUFFIX, KibitzerChoice, config_supports_variant, dry_run_options,
    engine_supports_variant, find_compatible_kibitzers, find_default_kibitzer,
    find_kibitzer_engine, is_antichess_variant, is_chess960_variant, is_kibitzer_instance,
    kibitzer_instance_id, kibitzer_instance_name, parse_position, requires_variant_engine,
    rules_from_variant, uci_variant_option_value, variant_from_options,
};
pub use eval::{
    REPORT_PIECE_VALUES, is_report_sacrifice, naive_eval, parse_standard_position,
    report_count_material,
};
pub use explain::{
    CoachMoveAnalysis, DEFAULT_ANALYZE_LIMIT, DEFAULT_ANALYZE_MOVETIME_MS, DEFAULT_EXPLAIN_LIMIT,
    DEFAULT_PROBE_MOVETIME_MS, DescribeMoveFacts, EXPLAIN_GO_MODE, EXPLAIN_GROUP_ORDER,
    EXPLAIN_SEARCH_TIMEOUT_MS, ExplainAllMovesFold, ExplainAllMovesPlan, ExplainAllMovesRequest,
    ExplainAllMovesResult, ExplainEngine, ExplainEngineHost, ExplainGroup, ExplainOwner,
    ExplainOwnership, ExplainReason, ExplainRestoreEntry, ExplainRow, ExplainSearchBuffer,
    ExplainSearchPlan, ExplainStatus, MAX_ANALYZE_LIMIT, MAX_ANALYZE_MOVETIME_MS,
    MAX_EXPLAIN_LIMIT, MAX_PV_SAN, MAX_PROBE_MOVETIME_MS, MIN_ANALYZE_MOVETIME_MS,
    MIN_PROBE_MOVETIME_MS, PinnedExplainResult, ProbeVariantPlan, RestoreAction,
    active_explain_engines, build_explain_rows, describe_move_facts, engine_line_from_info,
    explain_max_pv, explain_options_for, explain_row_shape, explain_status, extract_score_pair,
    group_explain_rows, live_best_score, parse_explain_info, parse_explain_limit, payload_matches,
    pinned_pending_result, pinned_pv_text, pinned_result_from_reply, plan_analyze_all_moves,
    plan_live_explain_search, plan_pinned_explain_search, plan_probe_engine_variant,
    positional_fallback_rows, probe_options_for, restore_action, restore_actions_for,
    restore_options_for, rules_name, select_explain_engine, update_explain_limit,
    validate_probe_request,
};
pub use game_report::{
    AnnotationCounts, EloRow, GameAnalysisReport, GameReportBuilder, GameReportMove, GameStats,
    GraphPoint, IndexRow, IndexUnit, MoveAnalysisResult, ReportPlyInput, SummaryCategory,
    SummaryGroup, SUMMARY_LABELS, build_game_analysis_report,
    build_game_analysis_report_from_pgn, chart_evaluation, get_game_stats, mainline_uci,
    report_lines_from_analysis, report_to_json, summarize_moves, turning_points,
};
pub use i18n::{Message, render_joined, render_nested};
pub use lucas::{
    AnalysisIndices, EVAL_BLUNDER, EVAL_CURVE_DEGREE, EVAL_DIFMATE_BLUNDER, EVAL_DIFMATE_INACCURACY,
    EVAL_DIFMATE_MISTAKE, EVAL_INACCURACY, EVAL_LIMIT_SCORE, EVAL_MATE_HUMAN, EVAL_MAX_ELO,
    EVAL_MIN_ELO, EVAL_MISTAKE, EvalInfo, GamePhase, IndexLevel, MoveClass, analysis_indices,
    classify_gap, cp_to_wdl, elo_factor, eval_info, evaluate_dif, index_level, lucas_accuracy, lv,
    move_elo, position_phase,
};
pub use model::{BoardShape, EngineLine, EngineOption, GoMode, PlayersTime, ShapePiece};
pub use score::{
    CP_CEILING, MATE_CP, MATE_STEP, ScoreValue, format_score, format_score_precision,
    get_accuracy, get_annotation, get_cp_loss, get_win_chance, move_accuracy, normalize_score,
    resolve_mate_score, score_to_cp,
};
pub use settings::{
    ASSISTED_CALCULATION_SPLIT_KEY, EXPLAIN_MOVES_ENGINE_KEY, EXPLAIN_MOVES_LIMIT_KEY,
    GAME_REPORT_GEOMETRY_KEY, MosaicNode, REPORT_DOCK_SIDE_KEY, REPORT_ID_PREFIX,
    REPORT_SETTINGS_KEY, ReportGeometry, ReportSettings, ReportSide, SplitDirection,
    place_report_beside_board, report_engine_options, report_id,
};
