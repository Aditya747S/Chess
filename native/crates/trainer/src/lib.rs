//! GPUI-independent training domain: variant-aware repertoires, FSRS-compatible
//! spaced repetition, puzzles, leak detection and resumable progress models.
//!
//! This crate is synchronous and allocation-conscious; UI code passes
//! timestamps/keys in and receives compact values. See `README.md` for scope
//! and remaining parity gaps.

pub mod campaigns;
pub mod collections;
pub mod formats;
pub mod game_derived;
pub mod gm;
pub mod leaks;
pub mod lines;
pub mod mate;
pub mod mate_course;
pub mod opening_training;
pub mod path_to_2000;
pub mod progress;
pub mod puzzle;
pub mod repertoire;
pub mod resistance;
pub mod review;
pub mod scheduler;
pub mod sts;
pub mod tactical;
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

pub use leaks::{
    BookGap, GameLine, Leak, MistakeHook, RepertoireIndex, find_book_gaps, find_leaks,
    mistake_hooks, side_to_move_at,
};
pub use progress::{
    CHALLENGE_101_COUNT, DAILY_TEST_COUNT, DayResult, EngineScore, HISTORY_CAP, HistoryMap,
    MATE_BLOCK_SIZE, MATE_SECTION_IDS, MateBlockProgress, MateCourseProgress, SeededRng,
    StrengthAttempt, TUTOR_GRADES, TaskProgress, TaskProgressMap, TutorGrade, TutorGradeProgress,
    TutorProgress, TutorSummary, WASH_CYCLES_REQUIRED, WashItem, WashQueue, average_score,
    average_time, centipawn_loss, challenge_day_score, challenge_points, completion_percent,
    difficulty_from_label, estimate_elo, hash_string, history_entries, path_campaign_completion,
    path_level_completion, path_level_unlocked, pick_challenge_indices, pick_daily_indices,
    pick_indices, position_score, record_history, record_strength_attempt, record_task_attempt,
    required_points_for_elo, score_to_centipawns, solve_rate, task_done, task_score, tutor_grade,
    TUTOR_PROGRESS_VERSION,
};
pub use puzzle::{
    Completion, LichessCsvIter, LichessCsvReader, Puzzle, PuzzleCsvError, PuzzleFilter, PuzzlePlay,
    PuzzleRating, PuzzleResult, PuzzleSession, PuzzleSource, PuzzleStats, Solver, Step, THEMES,
    read_lichess_csv,
};
pub use repertoire::{
    Coverage, Drill, PositionKey, RepNode, RepNodeId, RepStatus, Repertoire, Side, card_key,
};
pub use review::{Attempt, PracticeMode, PracticeSession, PracticeStats, ReviewEvent};
pub use scheduler::{
    Card, CardStatus, FsrsParams, Grade, Rating, RecordLogItem, ReviewChoices, ReviewLog,
    RollbackError, Scheduler, State, Timestamp, parse_iso_ms,
};
pub use tactical::{
    TACTICAL_JUMP_SCHEDULE, TACTICAL_REINFORCEMENT_THRESHOLD, TACTICAL_REPETITION_VERSION,
    TacticalReinforcement, TacticalRepetitionPhase, TacticalRepetitionState, shuffle_tactical_ids,
};


