//! GPUI-independent training domain: variant-aware repertoires, FSRS-compatible
//! spaced repetition, puzzles, leak detection, native collection readers and
//! resumable progress models.
//!
//! This crate is synchronous and allocation-conscious; UI code passes
//! timestamps/keys in and receives compact values. See `README.md` for scope.

pub mod assisted_calculation;
pub mod calculation;
pub mod campaigns;
pub mod collections;
pub mod daily;
pub mod deck;
pub mod elo;
pub mod endgames;
pub mod formats;
pub mod game_derived;
pub mod gm;
pub mod leaks;
pub mod lines;
pub mod mate;
pub mod mate_course;
pub mod opening_training;
pub mod path2000;
pub mod path_to_2000;
pub mod progress;
pub mod puzzle;
pub mod repertoire;
pub mod resistance;
pub mod review;
pub mod scheduler;
pub mod sts;
pub mod tactical;
pub mod tactics;
pub mod test_suite;
pub mod training_levels;
pub mod vision;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TrainerError {
    #[error(transparent)]
    Pgn(#[from] chess_core::PgnError),
    #[error(transparent)]
    Core(#[from] chess_core::CoreError),
    #[error("PGN contains no games")]
    NoGames,
    #[error("game tree has a different root position or variant")]
    IncompatiblePosition,
}

impl TrainerError {
    /// Locale key for trainer errors with fixed wording.
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            Self::NoGames => Some("Trainer.Error.NoGames"),
            Self::IncompatiblePosition => Some("Trainer.Error.IncompatiblePosition"),
            Self::Pgn(_) | Self::Core(_) => None,
        }
    }
}

pub use assisted_calculation::{
    AssistedCalcNode, AssistedCalculationTree, AssistedCandidate, AssistedEngineLine,
    AssistedHintLevel, AssistedMoveRating, assisted_candidates, rate_assisted_move,
};
pub use calculation::{
    CalcCheckStatus, CalcLineError, CalcLineEvaluation, CalcMoveEntry, CalculationTrainingState,
    RawMove, evaluate_calculated_line, evaluate_calculated_line_variant,
    format_calculated_line, parse_calculation_role,
};
pub use campaigns::{
    Campaign, CampaignId, CampaignMoveOutcome, CampaignNode, CampaignProgress, CampaignRunState,
    CampaignSet, CampaignSource, CampaignTask, CampaignTaskKind, advance_campaign_reply,
    build_campaigns, build_everest_campaign, build_map_campaign, build_railway_campaign,
    build_washer_campaign, campaign_can_user_move, campaign_completion, campaign_contains_node,
    campaign_done_count, campaign_engine_follow_move, campaign_list, campaign_play_move,
    campaign_retry, campaign_show_hint, create_campaign_run, enqueue_wash, find_campaign_node,
    is_campaign_complete, is_node_complete, is_node_unlocked, next_campaign_node,
    CAMPAIGN_PROGRESS_STORAGE_KEY, CAMPAIGN_WASH_QUEUE_STORAGE_KEY, load_campaign_progress, load_campaigns_with,
    load_wash_queue, next_campaign_after_node, parse_ending_tasks, parse_mate_list,
    parse_puzzle_tasks, record_campaign_attempt, record_wash_cycle, resolve_campaign_start_node,
    save_campaign_progress, save_wash_queue, wash_remaining,
};
pub use daily::{
    CHALLENGE_101_STORAGE_KEY, Challenge101State, DAILY_TEST_STORAGE_KEY, PoolPosition,
    STRENGTH_STORAGE_KEY, StrengthPosition, daily_day_result, daily_move_loss, date_key,
    load_games_with, load_tactics_pool_from_texts, load_tactics_pool_with, move_uci_auto_queen, seeded_rng,
    seeded_shuffle, strength_attempt_for, strength_move_loss,
};
pub use deck::{
    CoverageResult, DeckColor, DeckStats, DECK_STORAGE_PREFIX, Position as PracticePosition,
    PositionMoveStat, PositionMoves, PositionStatus, PRACTICE_AUTO_DIFFICULTY_KEY,
    PracticeData, PracticeLog, SyncDeckResult, TreeStats, build_from_tree, build_from_tree_at,
    compute_tree_coverage, deck_storage_key, find_biggest_gap, find_next_gap,
    format_review_interval, get_card_for_review, get_deck_stats, get_next_review_times,
    get_node_at_path, get_position_status, get_tree_stats, grade_from_u8, is_answer_correct,
    load_practice_data, normalize_practice_data, path_key, save_practice_data, sync_deck,
    sync_deck_at, update_card_performance, user_parity,
};
pub use elo::{
    DEFAULT_START_RATING, ELO_FLAVOURS_KEY, ELO_FLAVOUR_SELECTED_KEY, ELO_FLAVOURS_VERSION,
    ELO_GAMES_ROOT, ELO_RANGES_KEY, HISTORY_LIMIT, MAX_RATING, MIN_RATING, TIME_PRESETS,
    EloEngine, EloFlavour, EloFlavoursState, EloGameFlavour, EloGameIndexEntry, EloGameRecord,
    EloGameSide, EloHistoryEntry, EloProfile, EloRange, EloRanges, EloResult, FlavourPool,
    RatedReplay, RatedTimePreset, RatingBand, available_opponent_bands, build_max_strength_options,
    clamp_range, clamp_to_pool, default_range, default_ranges, elo_band_level,
    elo_game_fen, elo_game_flavour, elo_opponent_engines, empty_elo_flavours,
    empty_elo_profile, expected_score, flavour_band, flavour_label, flavour_pool,
    format_delta, format_expected_score, format_range_label, format_rated_clock, format_rating,
    hundred_bands, is_elo_flavour, is_valid_range, k_factor, load_elo_flavours,
    load_elo_game_index_from_json, load_elo_game_index_with, load_elo_game_records_from_json, load_elo_games_with, opponent_bands,
    opponent_elo_for, opponent_moves_for, parse_elo_flavours, parse_elo_game_index,
    parse_elo_game_records, parse_elo_ranges, pick_elo_game, pick_target, rated_score,
    rated_time_preset, recommended_opponent, recommended_opponent_in_range,
    resistance_bar_percent, reset_elo_flavours, result_from_score, sanitize_rated_time,
    save_elo_flavours, set_range_bound, timeout_winner, update_rating,
};
pub use formats::{
    FnsEntry, FormatError, GameRecord, GmEntry, GmGame, HalfMateEntry, IniEndingEntry,
    Mate15Record, MateSeed, OpeningLine, decode_xgm_xpv, get_resource_extension,
    get_resource_format_key, get_resource_format_label, is_fen_like, is_gm_installed,
    is_supported_training_resource, normalize_fen, parse_board_at_a_glance_vis,
    parse_endings_ini, parse_find_all_moves_dkv, parse_fns, parse_games_mfn, parse_gm_list,
    parse_gm_manifest, parse_mate_lines, parse_opening_lines, TRAINING_RESOURCE_EXTENSIONS,
    TRAINING_RESOURCE_FORMAT_KEYS,
};
pub use game_derived::{
    CaptureRound, CountRound, GameDrillId, GameDrillRecord, GameDrillStats, HalfMateProgress,
    HalfMateRecord, HalfMateSession, HalfMateState, HalfMateStatus, LearnGamePhase,
    LearnGameState, LearnGameStep, build_learn_game, count_game_plies, count_legal_moves,
    create_half_mate, create_learn_game_state, expected_half_mate_move, first_unsolved_half_mate,
    format_learn_game, half_mate_hint, half_mate_key, is_expected_learn_move,
    is_half_mate_user_turn, new_capture_round, new_count_round, play_half_mate_move, random_game,
    GAME_DRILL_STATS_STORAGE_KEY, HALF_MATE_PROGRESS_STORAGE_KEY, load_game_drill_stats_json,
    load_half_mate_progress_json, record_game_drill, record_half_mate_attempt, replay_game,
    save_game_drill_stats_json, save_half_mate_progress_json, score_count_answer,
    score_tactical_answer, split_answer_list, tactical_features,
};
pub use gm::{
    GmCollection, GmDrillState, GmRecord, GmRecords, GmSide, after_user_move, alternative_moves,
    create_drill, decode_xpv, filter_games_by_side, games_matching_moves, gm_asset_url,
    gm_collection_file_name, gm_hint_rate, installed_gm_entries, load_gm_games,
    load_gm_records, merge_gm_collections, merge_gm_entries, most_common_move, move_frequency,
    normalize_gm_records, parse_xgm, parse_xgm_line, random_move, record_gm_hint, record_gm_move,
    save_gm_records,
};
pub use leaks::{
    BookGap, GameLine, Leak, MistakeHook, RepertoireIndex, find_book_gaps, find_leaks,
    mistake_hooks, side_to_move_at,
};
pub use mate::{
    MATE15_TIME_BUDGET_MS, Mate15Phase, Mate15Record as Mate15Line, Mate15Session, Mate15Stats,
    create_mate15_session, expire_mate15, format_mate15_seconds, mate15_average_ms,
    mate15_elapsed, mate15_hint, mate15_hint_san, mate15_info_parts, mate15_remaining,
    mate15_show_hint, next_mate15_position, parse_mate15, parse_mate15_dict, pick_defense,
    play_mate15_move, response_for,
};
pub use mate_course::{
    MATE_COURSE_STORAGE_KEY, MateCourseSession, MateLevel, begin_mate_block, build_mate_course,
    build_mate_levels, build_mate_line, complete_mate_block, empty_mate_course_progress,
    first_unpassed_block, format_duration, format_mate_line, is_level_unlocked,
    load_mate_course_progress, mate_entries_from_fns, next_mate_session_block,
    next_mate_session_position, normalize_mate_course_progress, play_mate_session_move,
    record_mate_error, save_mate_course_progress, show_mate_session_help, start_mate_block,
};
pub use opening_training::{
    BookCandidate, DEFAULT_OPENING_TRAINING_OPTIONS, OPENING_TRAINING_JSON, OpeningBookEntry,
    OpeningTrainingEntry, OpeningTrainingOptions, OpeningTrainingSession, OpponentMode,
    ThemeBlitzConfig, ThemeBlitzOption, book_candidates, choose_book_move, compute_position,
    default_opening_book_entries, default_opening_training_entries, filter_opening_entries,
    is_strict_move_acceptable, main_line_sans, opening_training_book,
    parse_opening_training_book, parse_opening_training_entries, position_after_sans,
    sanitize_theme_blitz_config, theme_blitz_options, tokenize_pgn, tokenize_pgn_tokens,
    top_book_move,
};
pub use progress::{
    CHALLENGE_101_COUNT, DAILY_TEST_COUNT, DayResult, EngineScore, HISTORY_CAP, HistoryMap,
    MATE_BLOCK_SIZE, MATE_SECTION_IDS, MateBlockProgress, MateCourseProgress, SeededRng,
    StrengthAttempt, TUTOR_GRADES, TUTOR_PROGRESS_KEY, TUTOR_PROGRESS_VERSION, TaskProgress,
    TaskProgressMap, TutorGameColor, TutorGameInput, TutorGrade, TutorGradeProgress,
    TutorProgress, TutorRival, TutorRivalSource, TutorSummary, WASH_CYCLES_REQUIRED, WashItem,
    WashQueue, average_score, average_time, centipawn_loss, challenge_day_score,
    challenge_points, clear_tutor_progress, completion_percent, difficulty_from_label,
    empty_grade_progress, empty_tutor_progress, estimate_elo, get_grade_progress, grade_by_id,
    grade_level_points, hash_string, history_entries, level_passed, next_recommended_rival,
    parse_tutor_progress, path_campaign_completion, path_level_completion, path_level_unlocked,
    pick_challenge_indices, pick_daily_indices, pick_indices, position_score, record_history,
    record_strength_attempt, record_task_attempt, record_tutor_game, remaining_hints,
    required_points_for_elo, reset_tutor_progress, save_tutor_progress, score_to_centipawns,
    solve_rate, summarize_tutor_progress, task_done, task_score, total_tutor_points,
    tutor_grade, tutor_rivals_from_sources, load_tutor_progress,
};
pub use puzzle::{
    Completion, LichessCsvIter, LichessCsvReader, Puzzle, PuzzleCsvError, PuzzleFilter, PuzzlePlay,
    PuzzleRating, PuzzleResult, PuzzleSession, PuzzleSource, PuzzleStats, Solver, Step, THEMES,
    read_lichess_csv,
};
pub use repertoire::{
    Coverage, CuratedRow, Drill, PositionKey, RepNode, RepNodeId, RepStatus, Repertoire, Side,
    TreeRow, card_key,
};
pub use resistance::{
    DEFAULT_RESISTANCE_CONFIG, MATE_CP, RESISTANCE_RECORD_KEY, ResistanceConfig, ResistanceRecord,
    ResistanceResult, ResistanceState, create_resistance_state, evaluate_resistance,
    format_resistance_score, format_resistance_summary, load_resistance_record,
    normalize_resistance_record, normalize_score_to_user, record_resistance_result,
    save_resistance_record, score_to_cp,
};
pub use review::{Attempt, PracticeMode, PracticeSession, PracticeStats, ReviewEvent};
pub use scheduler::{
    Card, CardStatus, FsrsParams, Grade, Rating, RecordLogItem, ReviewChoices, ReviewLog,
    RollbackError, Scheduler, State, Timestamp, parse_iso_ms, seedrandom,
};
pub use sts::{
    STS_BEST_SCORES_STORAGE_KEY, STS_BLOCK_SIZE, STS_MAX_POINTS, StsAnswer, StsAnswerResult,
    StsBestScores, StsBlockProgress, StsPosition, StsSession, StsTheme, create_sts_session,
    current_sts_answer, current_sts_position, first_playable_sts_theme_id, is_sts_session_complete,
    load_sts_best_scores, next_sts_position, normalize_sts_best_scores, parse_sts_ini,
    record_sts_answer, record_sts_best_score, resolve_sts_theme_id, save_sts_best_scores,
    score_for_move, sts_block_progress,
};
pub use test_suite::{
    TestSuiteEntry, TestSuiteResultRow, is_epd_hit, parse_test_suite, test_suite_expected,
    test_suite_result_row,
};
pub use tactical::{
    TACTICAL_JUMP_SCHEDULE, TACTICAL_REINFORCEMENT_THRESHOLD, TACTICAL_REPETITION_STORAGE_KEY,
    TACTICAL_REPETITION_VERSION, TacticalDrillMode, TacticalReinforcement,
    TacticalRepetitionPhase, TacticalRepetitionState, advance_tactical, create_tactical_repetition,
    current_tactical_id, error_total, load_tactical_repetition, normalize_tactical_repetition,
    rewind_for_error, save_tactical_repetition, shuffle_tactical_ids,
};
pub use tactics::{
    CollectionOption, TacticPlayState, TacticPuzzle, TacticsCollection, TacticsFamily,
    TacticsFormat, collection_by_id, collection_file_url, collection_options,
    create_tactic_play_state, expected_tactic_move, library_collections,
    library_collections_from_manifest, load_library_collections_with,
    load_tactics_collection_from_texts, load_tactics_collection_with, plain_label,
    play_tactic_move, restart_tactic, sample_fns_text, show_tactic_hint, show_tactic_solution,
    tactic0_puzzles_from_text, tactic_puzzles_from_text, tactics_collections,
};
pub use training_levels::{
    EngineSetting, HANDICAP_GROUP_MAJOR, HANDICAP_GROUP_MINOR, HANDICAP_GROUP_PAWN,
    HANDICAP_GROUP_STANDARD, MATERIAL_HANDICAPS, MaterialHandicapOption, StrengthEngineInfo,
    StrengthGo, StrengthLevel, TrainingLevelMode, TrainingLevelOptions, TrainingOpponentType,
    TrainingSide, build_combined_handicap_fen, clamp_strength_elo, strength_level,
    strength_level_for, strength_setup_for,
};
pub use vision::{
    ALL_SQUARES, BETWEEN_START_FEN, COORDINATE_ROUND_SECONDS, EMPTY_BOARD_FEN,
    FIND_MOVES_POSITIONS, FILES, GLANCE_POSITIONS, MEMORY_FALLBACK_FEN, RECALL_PLIES,
    TRAINING_INVALID_MOVE, VISION_BEST_SCORES_STORAGE_KEY, BetweenDrillState,
    CoordinateDrillState, FindMovesDrillState,
    GameWindow, GlanceAnswer, GlanceDrillState, GlancePhase, GlanceQuestion, KnightDrillState,
    KnightRound, MemoryDrillState, MemoryPhase, MoveSequencePuzzle, MoveTarget, PlacementCheck,
    RecallDrillState, RecallStep, ThreatenedSquareInfo, ThreatStatus, VisionBestScores,
    VisionDrillId, apply_move_input, build_glance_questions, build_move_recall_line,
    check_placement, count_attackers, count_pieces, create_between_drill, create_coordinate_drill,
    create_find_moves_drill, create_glance_drill, create_glance_drill_begin,
    create_knight_drill, create_memory_drill, create_recall_drill, fen_from_pieces, format_clock,
    get_attack_count, get_threatened_squares, glance_answer_is_correct, glance_display_seconds,
    knight_distance, knight_hint, knight_moves, knight_path, knight_round_minimum,
    list_move_targets, make_knight_round, make_move_sequence, memory_display_seconds,
    load_vision_best_scores, normalize_vision_best_scores, pick_find_moves_position,
    pick_game_window, save_vision_best_scores,
    pick_glance_position, pick_memory_fen, pick_recall_line, pieces_from_fen, random_square,
    remaining_targets, same_position, side_to_move, square_color, square_coords,
    threatened_squares, update_best_score, update_best_time,
};
pub use endgames::{
    ENDGAME_CATALOG, ENDGAME_DESCRIPTION_KEYS, ENDGAME_GOAL_KEYS, ENDGAME_SOURCE_FILES,
    ENDGAME_TITLE_KEYS, EndgameCategory, EndgameEntry, EndgameSection, EndgameSource,
    EndgameSourceFile, EndgameSourceId, EndgameTexts, endgame_description_key, endgame_entry,
    endgame_entry_title, endgame_goal_key, endgame_library_from_texts, endgame_title_key,
    group_endgame_sections, is_playable_fen, load_endgame_library_with, search_endgame_entries, search_source,
};
pub use path_to_2000::{
    CellState, CellStatus, DATA_ROOT, INITIAL_CREDITS, LEVEL_COUNT, LEVEL_ICONS, LEVEL_NAMES,
    PATH_PROGRESS_STORAGE_KEY, PLANNED_TASKS_PER_LEVEL, PathCampaign, PathExits, PathLevel,
    PathMoveOutcome, PathPlayer, PathRunState, PathSource, PathTask, PathTaskKind, TransportKind,
    TransportState, UNLOCK_THRESHOLD, add_credits, a1h8_to_cell, build_campaign as build_path_campaign,
    build_campaign_from_sources, build_campaign_from_tasks, build_level_board, build_path_task,
    load_path_to_2000_with,
    can_afford_move, can_use_transport, campaign_completion as path_campaign_total_completion,
    cell_to_a1h8, completion_from_progress, consume_move, create_path_run, icon_for_kind,
    is_legal_transport_move, is_level_unlocked as path_is_level_unlocked, is_path_coord_task,
    is_path_line_task, is_path_puzzle_task, level_completion, level_icon, level_name,
    level_task_count, level_unlocked, next_unfinished_task, path_apply_defense_move,
    path_apply_solution_reply, path_auto_defense, path_can_user_move, path_expected_move,
    path_handle_move, path_retry, path_show_hint, parse_players, parse_players_csv,
    record_attempt as path_record_attempt, resolve_path_start_task, sample_evenly,
    save_progress_map, load_progress_map, load_progress_json, save_progress_json, task_icon,
    transport_cost, transport_destinations,
};

