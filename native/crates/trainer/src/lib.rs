//! GPUI-independent training domain: variant-aware repertoires, FSRS-compatible
//! spaced repetition, puzzles, leak detection, native collection readers and
//! resumable progress models.
//!
//! This crate is synchronous and allocation-conscious; UI code passes
//! timestamps/keys in and receives compact values. See `README.md` for scope.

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

pub use campaigns::{
    Campaign, CampaignId, CampaignNode, CampaignProgress, CampaignSet, CampaignSource,
    CampaignTask, CampaignTaskKind, build_campaigns, build_everest_campaign, build_map_campaign,
    build_railway_campaign, build_washer_campaign, campaign_completion, find_campaign_node,
    is_node_unlocked, next_campaign_node, record_campaign_attempt,
};
pub use deck::{
    DeckColor, DeckStats, Position as PracticePosition, PracticeData, PracticeLog,
    build_from_tree, get_card_for_review, get_deck_stats, get_position_status,
    sync_deck, update_card_performance,
};
pub use elo::{
    EloFlavour, EloFlavour::{Fics, Fide, Lichess}, EloFlavoursState, EloGameRecord, EloProfile,
    EloRange, EloRanges, EloResult, default_ranges, empty_elo_flavours, empty_elo_profile,
    expected_score, flavour_pool, hundred_bands, k_factor, load_elo_flavours, opponent_bands,
    parse_elo_flavours, parse_elo_ranges, rating_delta, update_rating,
};
pub use formats::{
    FnsEntry, FormatError, GameRecord, HalfMateEntry, IniEndingEntry, Mate15Record, MateSeed,
    OpeningLine,
};
pub use game_derived::{
    GameDrillId, GameDrillRecord, GameDrillStats, HalfMateProgress, HalfMateRecord,
    HalfMateState, HalfMateStatus, LearnGameStep, build_learn_game, create_half_mate,
    format_learn_game, half_mate_hint, half_mate_key, is_expected_learn_move,
    play_half_mate_move, record_game_drill, record_half_mate_attempt, replay_game,
    score_tactical_answer, split_answer_list, tactical_features,
};
pub use gm::{
    GmDrillState, GmRecord, GmSide, after_user_move, create_drill, filter_games_by_side,
    games_matching_moves, gm_asset_url, gm_collection_file_name, load_gm_records, merge_gm_collections,
    most_common_move, move_frequency, parse_xgm, parse_xgm_line, record_gm_hint, record_gm_move,
    save_gm_records,
};
pub use leaks::{
    BookGap, GameLine, Leak, MistakeHook, RepertoireIndex, find_book_gaps, find_leaks,
    mistake_hooks, side_to_move_at,
};
pub use mate::{
    Mate15Phase, Mate15Record as Mate15Line, Mate15Session, Mate15Stats, create_mate15_session,
    expire_mate15, mate15_hint, mate15_hint_san, mate15_remaining, next_mate15_position,
    parse_mate15, parse_mate15_dict, pick_defense, play_mate15_move,
};
pub use mate_course::{
    MateCourseSession, MateLevel, build_mate_course, build_mate_levels, build_mate_line,
    empty_mate_course_progress, first_unpassed_block, format_mate_line, is_level_unlocked,
    load_mate_course_progress, mate_entries_from_fns, normalize_mate_course_progress,
    save_mate_course_progress,
};
pub use opening_training::{
    BookCandidate, OpeningBookEntry, OpeningTrainingEntry, OpeningTrainingOptions,
    OpeningTrainingSession, OpponentMode, ThemeBlitzConfig, ThemeBlitzOption, book_candidates,
    choose_book_move, compute_position, default_opening_training_entries, is_strict_move_acceptable,
    theme_blitz_options, top_book_move,
};
pub use path2000::{
    CellState, PathBoardState, PathCampaign, PathLevel, PathPlayer, PathProgress, PathSource,
    PathTask, PathTaskKind, TransportKind, TransportState, build_campaign,
    parse_opening_lines, parse_players,
};
pub use progress::{
    CHALLENGE_101_COUNT, DAILY_TEST_COUNT, DayResult, EngineScore, HISTORY_CAP, HistoryMap,
    MATE_BLOCK_SIZE, MATE_SECTION_IDS, MateBlockProgress, MateCourseProgress, SeededRng,
    StrengthAttempt, TUTOR_GRADES, TaskProgress, TaskProgressMap, TutorGrade, TutorGradeProgress,
    TutorProgress, TutorRival, TutorSummary, WASH_CYCLES_REQUIRED, WashItem, WashQueue,
    average_score, average_time, centipawn_loss, challenge_day_score, challenge_points,
    completion_percent, difficulty_from_label, estimate_elo, hash_string, history_entries,
    next_recommended_rival, path_campaign_completion, path_level_completion, path_level_unlocked,
    pick_challenge_indices, pick_daily_indices, pick_indices, position_score, record_history,
    record_strength_attempt, record_task_attempt, required_points_for_elo, score_to_centipawns,
    solve_rate, task_done, task_score, tutor_grade, TUTOR_PROGRESS_VERSION,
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
    ResistanceConfig, ResistanceRecord, ResistanceResult, ResistanceState, create_resistance_state,
    evaluate_resistance, format_resistance_score, format_resistance_summary,
    normalize_score_to_user, score_to_cp, DEFAULT_RESISTANCE_CONFIG, MATE_CP,
};
pub use review::{Attempt, PracticeMode, PracticeSession, PracticeStats, ReviewEvent};
pub use scheduler::{
    Card, CardStatus, FsrsParams, Grade, Rating, RecordLogItem, ReviewChoices, ReviewLog,
    RollbackError, Scheduler, State, Timestamp, parse_iso_ms, seedrandom,
};
pub use sts::{
    StsAnswer, StsBestScores, StsPosition, StsSession, StsTheme, create_sts_session,
    normalize_sts_best_scores, parse_sts_ini, record_sts_answer, score_for_move,
};
pub use tactical::{
    TACTICAL_JUMP_SCHEDULE, TACTICAL_REINFORCEMENT_THRESHOLD, TACTICAL_REPETITION_VERSION,
    TacticalReinforcement, TacticalRepetitionPhase, TacticalRepetitionState,
    load_tactical_repetition, normalize_tactical_repetition, save_tactical_repetition,
    shuffle_tactical_ids,
};
pub use tactics::{
    TacticsCollection, TacticsFamily, TacticsFormat, TacticPuzzle, collection_by_id,
    library_collections_from_manifest, plain_label, sample_fns_text, tactic0_puzzles_from_text,
    tactic_puzzles_from_text, tactics_collections,
};
pub use training_levels::{
    MATERIAL_HANDICAPS, StrengthEngineInfo, StrengthGo, StrengthLevel, TrainingLevelMode,
    TrainingLevelOptions, build_combined_handicap_fen, clamp_strength_elo, strength_level,
    strength_level_for, strength_setup_for,
};
pub use vision::{
    VisionBestScores, VisionDrillId, apply_move_input, build_glance_questions,
    build_move_recall_line, check_placement, fen_from_pieces, format_clock, list_move_targets,
    make_knight_round, make_move_sequence, pick_game_window, square_color, update_best_score,
    update_best_time,
};
