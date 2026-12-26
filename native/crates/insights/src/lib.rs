#![recursion_limit = "256"]

//! Dataset insights and analysis domain foundation for the native rewrite.
//!
//! Ports the complete v0.3.3 domain:
//! - `src-tauri/src/insights.rs` + `insights_dataset.rs` (per-game plies,
//!   rating curve, player insights and deep breakdowns)
//! - `src/utils/databaseInsights.ts` helpers (dates, annotations, charts,
//!   account detection, localization keys)
//! - `src/utils/datasetAnalysis.ts` (speeds, filters, streaming pages,
//!   resource feasibility, time estimates, `[%wb...]` metadata and tree/PGN
//!   injection)
//! - `src/components/workbench/DatasetAnalysisModal.tsx` (scanning and batch
//!   pipeline state, cancellation, progress and bucket updates)
//! - `src-tauri/src/lucas_formulas.rs` + `src/utils/lucasAnalysis.ts` /
//!   `lucasFormulas.ts` (Lucas formulas, metrics and analysis indices)
//! - `src-tauri/src/simulation.rs` + `src/utils/tournament.ts` (Monte Carlo
//!   self-play with deterministic seeding, round-robin/knockout/Swiss
//!   tournaments, tie-breaks and standings)
//! - `src-tauri/src/progress.rs` + `src/utils/analysisProjects.ts` (bounded
//!   progress/cancellation models and Deep Analysis persistence row mapping
//!   over `db::AnalysisProjectStore`)
//! - Elo/strength/tutor-progress formulas already ported by `trainer`.
//!
//! GPUI-independent and GPUI-free. See `README.md` for API notes and parity
//! details. Everything in this crate was written by inspection only.

pub mod analysis_projects;
pub mod database_insights;
pub mod dataset_analysis;
pub mod dataset_pipeline;
pub mod elo;
pub mod insights;
pub mod insights_dataset;
pub mod lucas_analysis;
pub mod lucas_formulas;
pub mod progress;
pub mod simulation;
pub mod tournament;

/// Deep Analysis modal/queue pure helpers (ported in `coach`).
pub mod deep_analysis {
    pub use coach::deep_analysis::*;
}

/// Auto-analysis controller pure helpers (ported in `coach`).
pub mod auto_analysis {
    pub use coach::auto_analysis::*;
}

/// Game analysis report aggregation (ported in `coach`).
pub mod report {
    pub use coach::game_report::*;
}

/// Report dock layout helpers (ported in `coach::settings`).
pub mod report_layout {
    pub use coach::settings::{MosaicNode, ReportSide, SplitDirection, place_report_beside_board};
}

pub use analysis_projects::{
    ANALYSIS_PROJECTS_FILE, AnalysisProjectError, AnalysisProjectExport, AnalysisProjectResult,
    AnalysisProjectStore, ProjectSummary, StoredEvaluation, analysis_projects_path, cache_key,
    normalize_stored_evaluation, score_to_cp as project_score_to_cp,
    stored_evaluations_for_nodes, stored_evaluations_for_result,
};
pub use database_insights::{
    ACCURACY_DIFF_KEYS, ARCHETYPE_KEYS, CLOCK_BUCKET_KEYS, DetectedAccount, GameAccuracySummary,
    GamePhaseAccuracy, INITIAL_CP, INSIGHT_AGGREGATIONS, INSIGHT_AGGREGATION_KEYS,
    INSIGHT_CHART_LABEL_KEYS, INSIGHT_DIMENSIONS, INSIGHT_DIMENSION_KEYS, INSIGHT_METRICS,
    INSIGHT_METRIC_KEYS, InsightAggregation, InsightChartPoint, InsightDimensionKey,
    InsightMetricKey, InsightSample, MoveQualityCounts, MoveQualityKey, OpeningLabel,
    PIECE_ROLE_KEYS, ParsedPly, PhaseAccuracy, PhaseValues, PlayerCount, SKILL_KEYS,
    SideRecord, TERMINATION_KEYS, TREND_LABEL_KEYS, TrendStat, build_insight_chart,
    build_insight_chart_with_weekdays, chart_label_key, chart_points_from_json,
    classify_termination, compute_game_accuracy, compute_performance_rating,
    detect_account_player, format_insights_date, format_metric_value, get_opening_label, key_for,
    list_players_from_games, parse_insights_date, parse_mainline_annotations,
    time_control_seconds, weekday_label,
};
pub use dataset_analysis::{
    AnalysisSummary, DATASET_PAGE_SIZE, DEFAULT_DATASET_FILTERS, DatasetAnalysisConfig,
    DatasetBucket, DatasetError, DatasetFilters, DatasetGoMode, DatasetPageRequest,
    DatasetSort, DatasetSortDirection, DatasetStreamOptions, DatasetStreamStats,
    DatasetSummary, DatasetTimeEstimate, FeasibilityResult, GAME_SPEEDS, GAME_SPEED_KEYS,
    GameHeaders, GameSpeed, InjectOptions, MoveAnalysis, MoveAnalysisMeta, ResourceSource,
    SystemResources, VariantFilter, build_engine_uci_options, build_game_headers,
    check_feasibility, dataset_bucket_key, dataset_buckets_include_variants,
    dataset_page_request, estimate_dataset_analysis_time, extract_mainline_ucis_from_root,
    format_analysis_meta, format_duration, format_ram, game_mainline_ucis, game_speed,
    game_speed_key, game_variant_name, inject_analysis_into_game_pgn,
    inject_analysis_into_tree, is_game_analyzed, matches_bucket_key, matches_dataset_filters,
    merge_analysis_meta, parse_game_tree_for_analysis, speed_from_seconds, speed_from_text,
    stream_dataset_games, strip_analysis_meta, summarize_dataset_buckets,
    validate_analysis_resources, variant_from_label, variant_key,
};
pub use dataset_pipeline::{
    CANCELLED_TITLE_KEY, COMPLETE_TITLE_KEY, DatasetAnalysisProgress, DatasetAnalyzeRequest,
    DatasetAnalyzeResult, DatasetBatchNotification, DatasetBatchReport, DatasetPipelineError,
    DatasetScanner, SAVED_GAMES_FAILED_KEY, SAVED_GAMES_KEY, STARTING_WORKERS_KEY,
    can_start_dataset_analysis, dataset_job_id, engine_for_game, run_dataset_analysis,
    scan_dataset_buckets, scan_dataset_buckets_with_total, sum_active_progress,
};
pub use elo::*;
pub use insights::{
    InsightGameInput, InsightGamePlies, InsightIndices, InsightPly, InsightRatingGame,
    InsightRatingPoint, InsightRatingResult, InsightScore, accuracy, build_rating_curve,
    classify_by_win_chance_drop, cp_loss, normalized_cp, parse_insight_game,
    parse_insight_game_parts, parse_insight_games, resolve_mate_zero, resolve_variant,
    win_chance,
};
pub use insights_dataset::{
    compute_insights, compute_insights_value, compute_player_insights,
    compute_player_insights_iter, compute_player_insights_value,
};
pub use lucas_formulas::{
    LUCAS_FORMULAS, LUCAS_FORMULA_DIR, LucasGameInput, LucasMetric, compute_gmo,
    compute_lucas_metrics, compute_metrics, evaluate_formula, gamestage_phase,
    load_lucas_formulas_from_dir, load_lucas_formulas_with, lucas_eval_cp, lucas_level,
};
pub use progress::{
    CancelToken, MAX_PROGRESS_ENTRIES, ProgressEvent, ProgressItem, ProgressStore,
};
pub use simulation::{
    ADJUDICATION_CP, DEFAULT_SIMULATION_SEED, FIFTY_MOVE_PLIES, MATE_CP, MAX_PIECE_PATHS,
    MAX_SIMULATION_HANDLES, PiecePath, PvCollector, PvLine, REPETITION_LIMIT, SimulatedGame,
    SimulationConfig, SimulationEngine, SimulationError, SimulationFirstMove, SimulationHandle,
    SimulationOutcome, SimulationRegistry, SimulationResult, SimulationRng, SimulationUpdateEvent,
    WEIGHT_CP_CLAMP, WEIGHT_EXP_CLAMP, adjudicate, castling_mode_for_fen, choose_move,
    move_weight, natural_end, parse_game_position_and_apply_moves, prepare_simulation_options,
    repetition_key, run_simulation, run_simulation_with_observer, sample_weighted,
    score_value_to_cp_white, simulate_game, variant_from_name,
};
pub use tournament::{
    DEFAULT_BYE_POINTS, DEFAULT_TIE_BREAKS, GameResult, PairingResult, SWISS_BYE,
    StandingsOptions, SwissRound, TournamentDrawPath, TournamentError, TournamentFormat,
    TournamentGameRule, TournamentPairing, TournamentPlan, TournamentPoints, TournamentRemove,
    TournamentRun, TournamentScheduledGame, TournamentStanding, TournamentTieBreak,
    advance_tournament_run, compute_standings, create_tournament_initial_fen,
    create_tournament_run, default_swiss_rounds, generate_knockout_round,
    generate_round_robin_schedule, generate_swiss_round, get_current_tournament_game,
    swiss_round_count,
};
