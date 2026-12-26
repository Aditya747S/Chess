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
    DEFAULT_RIVAL_ELO, TUTOR_GRADES, TUTOR_PROGRESS_VERSION, TutorGrade, TutorGradeProgress,
    TutorProgress, TutorRival, TutorRivalSource, TutorSummary, is_rival_unlocked,
    next_recommended_rival, required_points_for_elo, tutor_grade, tutor_rivals_from_sources,
};

pub const TUTOR_PROGRESS_KEY: &str = "tutor-progress";

pub fn grade_by_id(id: &str) -> TutorGrade {
    tutor_grade(id)
}

pub fn grade_level_points(id: &str) -> u32 {
    let grade = tutor_grade(id);
    grade.level * grade.points
}

pub fn remaining_hints(id: &str, hints_used: u32) -> u32 {
    TutorProgress::remaining_hints(id, hints_used)
}

pub fn empty_grade_progress() -> TutorGradeProgress {
    TutorGradeProgress::default()
}

pub fn empty_tutor_progress() -> TutorProgress {
    TutorProgress::default()
}

pub fn get_grade_progress(
    progress: &TutorProgress,
    rival_id: &str,
    grade_id: &str,
) -> TutorGradeProgress {
    progress.get_grade(rival_id, grade_id)
}

pub fn level_passed(record: &TutorGradeProgress) -> bool {
    record.level_passed()
}

pub fn total_tutor_points(progress: &TutorProgress) -> u32 {
    progress.total_points()
}

pub fn summarize_tutor_progress(progress: &TutorProgress) -> TutorSummary {
    progress.summary()
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorGameInput {
    pub rival_id: String,
    pub grade_id: String,
    pub color: String,
    pub won: bool,
    #[serde(default)]
    pub hints_used: Option<u32>,
}

pub fn record_tutor_game(progress: &TutorProgress, input: &TutorGameInput) -> TutorProgress {
    let mut next = progress.clone();
    next.record_game(
        &input.rival_id,
        &input.grade_id,
        input.color == "white",
        input.won,
        input.hints_used.unwrap_or(0),
    );
    next
}

pub fn reset_tutor_progress() -> TutorProgress {
    TutorProgress::default()
}

pub fn parse_tutor_progress(raw: &serde_json::Value) -> TutorProgress {
    trainer::progress::parse_tutor_progress(raw)
}

pub fn load_tutor_progress(json: &str) -> TutorProgress {
    trainer::progress::load_tutor_progress(json)
}

pub fn save_tutor_progress(progress: &TutorProgress) -> String {
    trainer::progress::save_tutor_progress(progress)
}
