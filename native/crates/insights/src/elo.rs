//! Rated-game Elo flavours/ranges/recorded games and calibrated engine
//! strength levels. These v0.3.3 formulas (`src/utils/eloFlavours.ts`,
//! `src/utils/eloGames.ts`, `src/utils/strengthLevels.ts`,
//! `src/utils/tutorProgress.ts`) are already fully ported by the `trainer`
//! crate; the insights crate re-exports them without duplicating the maths.

pub use trainer::elo::*;

pub use trainer::training_levels::{
    EngineSetting, HANDICAP_GROUP_MAJOR, HANDICAP_GROUP_MINOR, HANDICAP_GROUP_PAWN,
    HANDICAP_GROUP_STANDARD, MATERIAL_HANDICAPS, MAX_STRENGTH_ELO, MIN_ELO_DEPTH,
    MIN_STRENGTH_ELO, MaterialHandicapOption, StrengthEngineInfo, StrengthGo, StrengthLevel,
    TrainingLevelMode, TrainingLevelOptions, TrainingOpponentType, TrainingSide,
    build_combined_handicap_fen, clamp_strength_elo, strength_level, strength_level_for,
    strength_setup_for,
};

pub use trainer::progress::{
    DEFAULT_RIVAL_ELO, TUTOR_GRADES, TUTOR_PROGRESS_KEY, TUTOR_PROGRESS_VERSION, TutorGrade,
    TutorGradeProgress, TutorProgress, TutorRival, TutorRivalSource, TutorSummary,
    empty_grade_progress as empty_tutor_grade_progress, empty_tutor_progress,
    is_rival_unlocked, load_tutor_progress, next_recommended_rival, parse_tutor_progress,
    record_tutor_game, required_points_for_elo, reset_tutor_progress, save_tutor_progress,
    summarize_tutor_progress, total_tutor_points, tutor_rivals_from_sources,
};
