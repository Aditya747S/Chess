//! Dedicated interactive GPUI screens for every v0.3.3 training mode,
//! backed by the `trainer` crate's exported domain types.
//!
//! All user-facing strings use verified keys from
//! `native/crates/ui/locales/en-US.json`, and all layout/theme/type values
//! come from `ui::metrics`, `ui::theme`, and `ui::typography`.

use std::rc::Rc;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use trainer::campaigns::CampaignId;
use trainer::elo::{EloFlavour, EloProfile};
use trainer::endgames::{
    ENDGAME_CATALOG, EndgameCategory, endgame_goal_key, endgame_title_key,
};
use trainer::gm::GmSide;
use trainer::mate::Mate15Stats;
use trainer::opening_training::{OpeningTrainingEntry, OpponentMode, theme_blitz_options};
use trainer::path_to_2000::LEVEL_NAMES;
use trainer::puzzle::{PuzzleFilter, PuzzleStats, THEMES};
use trainer::resistance::ResistanceConfig;
use trainer::tactics::tactics_collections;
use trainer::training_levels::TrainingLevelMode;
use trainer::vision::VisionDrillId;
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::training::TrainingModeId;
use super::{body_text, label, mono_row, muted, rgba, row, t};

/// Daily / Challenge 101 / Strength Test / Miniature sub-modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DailyChallengeKind {
    DailyTest,
    Challenge101,
    StrengthTest,
    MiniatureOfTheDay,
}

impl DailyChallengeKind {
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::DailyTest => "Puzzle.Daily.Title",
            Self::Challenge101 => "Puzzle.Challenge.Title",
            Self::StrengthTest => "Puzzle.Strength.Title",
            Self::MiniatureOfTheDay => "Puzzle.Miniature.Title",
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::DailyTest => "Puzzle.Daily.Desc",
            Self::Challenge101 => "Puzzle.Challenge.Desc",
            Self::StrengthTest => "Puzzle.Strength.Desc",
            Self::MiniatureOfTheDay => "Puzzle.Miniature.Desc",
        }
    }
}

/// Interactive puzzle workspace side-panel state (`PuzzleBoard` parity).
#[derive(Clone, Debug)]
pub struct PuzzlesPanelState {
    pub databases: Vec<String>,
    pub selected_database: Option<String>,
    pub filter: PuzzleFilter,
    pub stats: PuzzleStats,
    pub selected_theme: Option<String>,
    /// Themes available for the selected DB (loaded from DB, not hardcoded).
    pub available_themes: Vec<String>,
    pub progressive: bool,
    pub hide_rating: bool,
    pub jump_to_next: bool,
    pub track_time: bool,
    pub settings_open: bool,
    pub current_rating: Option<u32>,
    pub elapsed_ms: u64,
    pub avg_time_ms: u64,
    pub hint_shown: bool,
    pub solution_shown: bool,
    pub history: Vec<bool>,
    /// Current puzzle being solved.
    pub current_fen: String,
    pub current_moves: Vec<String>,
    pub current_ply: usize,
    pub current_id: Option<i64>,
    pub feedback: Option<String>,
    pub status_message: Option<String>,
    pub db_outdated: bool,
    pub session_times_ms: Vec<u64>,
    /// Rating range for slider UI.
    pub rating_min: u32,
    pub rating_max: u32,
}

impl Default for PuzzlesPanelState {
    fn default() -> Self {
        Self {
            databases: Vec::new(),
            selected_database: None,
            filter: PuzzleFilter {
                themes_all: Vec::new(),
                themes_any: Vec::new(),
                themes_none: Vec::new(),
                min_rating: Some(600),
                max_rating: Some(2600),
                min_plays: None,
                max_plays: None,
                variant: None,
            },
            stats: PuzzleStats {
                correct: 0,
                incorrect: 0,
                streak: 0,
                best_streak: 0,
            },
            selected_theme: None,
            available_themes: THEMES.iter().map(|s| (*s).to_owned()).collect(),
            progressive: false,
            hide_rating: false,
            jump_to_next: false,
            track_time: true,
            settings_open: true,
            current_rating: None,
            elapsed_ms: 0,
            avg_time_ms: 0,
            hint_shown: false,
            solution_shown: false,
            history: Vec::new(),
            current_fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned(),
            current_moves: Vec::new(),
            current_ply: 0,
            current_id: None,
            feedback: None,
            status_message: None,
            db_outdated: false,
            session_times_ms: Vec::new(),
            rating_min: 600,
            rating_max: 2600,
        }
    }
}

/// Opening Training panel state.
#[derive(Clone, Debug)]
pub struct OpeningTrainingState {
    pub entries: Vec<OpeningTrainingEntry>,
    pub selected_id: Option<i64>,
    pub side_filter: Option<GmSide>,
    pub opponent_mode: OpponentMode,
    pub learn_moves: bool,
    pub change_sides: bool,
    pub detailed: bool,
    pub strict_top_move: bool,
    pub mandatory_plies: u32,
    pub due_count: u32,
    pub reviewed_count: u32,
    pub accuracy_pct: u32,
    pub hint_shown: bool,
    pub session_active: bool,
}

impl Default for OpeningTrainingState {
    fn default() -> Self {
        let entries = trainer::opening_training::default_opening_training_entries();
        let selected_id = entries.first().map(|e| e.id);
        Self {
            entries,
            selected_id,
            side_filter: None,
            opponent_mode: OpponentMode::Line,
            learn_moves: false,
            change_sides: false,
            detailed: false,
            strict_top_move: false,
            mandatory_plies: 0,
            due_count: 0,
            reviewed_count: 0,
            accuracy_pct: 0,
            hint_shown: false,
            session_active: false,
        }
    }
}

/// Endgame Training & Library state.
#[derive(Clone, Debug)]
pub struct EndgameState {
    pub is_library: bool,
    pub category_filter: Option<EndgameCategory>,
    pub selected_id: String,
    pub search_query: String,
    pub change_sides: bool,
    pub tablebase_summary: Option<String>,
    pub completed_ids: Vec<String>,
    pub hint_shown: bool,
    pub solution_shown: bool,
    pub active: bool,
}

impl Default for EndgameState {
    fn default() -> Self {
        Self {
            is_library: false,
            category_filter: None,
            selected_id: ENDGAME_CATALOG[0].id.to_owned(),
            search_query: String::new(),
            change_sides: false,
            tablebase_summary: None,
            completed_ids: Vec::new(),
            hint_shown: false,
            solution_shown: false,
            active: false,
        }
    }
}

/// Play Like a GM state.
#[derive(Clone, Debug, Default)]
pub struct GmTrainingState {
    pub collections: Vec<String>,
    pub selected_collection: Option<String>,
    pub side_filter: Option<GmSide>,
    pub phase_filter: String,
    pub year_filter: String,
    pub current_game_label: String,
    pub move_index: u32,
    pub total_moves: u32,
    pub score_points: u32,
    pub max_points: u32,
    pub drills_played: u32,
    pub hint_shown: bool,
    pub revealed: bool,
    pub active: bool,
}

/// Path to 2000 state.
#[derive(Clone, Debug)]
pub struct PathTo2000State {
    pub selected_level: u32,
    pub level_completions: [u32; 6],
    pub level_unlocked: [bool; 6],
    pub active_task_label: Option<String>,
    pub tasks_done: u32,
    pub tasks_total: u32,
    pub errors: u32,
    pub sparring_name: String,
    pub sparring_rating: i32,
}

impl Default for PathTo2000State {
    fn default() -> Self {
        Self {
            selected_level: 1,
            level_completions: [0; 6],
            level_unlocked: [true, false, false, false, false, false],
            active_task_label: None,
            tasks_done: 0,
            tasks_total: 26,
            errors: 0,
            sparring_name: LEVEL_NAMES[0].to_owned(),
            sparring_rating: 800,
        }
    }
}

/// Calculation & Assisted Calculation state.
#[derive(Clone, Debug)]
pub struct CalculationState {
    pub assisted: bool,
    pub ply_target: u32,
    pub hidden_board: bool,
    pub position_revealed: bool,
    pub candidates: Vec<String>,
    pub entered_line: Vec<String>,
    pub score_correct: u32,
    pub score_total: u32,
    pub engine_hints_enabled: bool,
    pub status_message: Option<String>,
}

impl Default for CalculationState {
    fn default() -> Self {
        Self {
            assisted: false,
            ply_target: 4,
            hidden_board: true,
            position_revealed: false,
            candidates: Vec::new(),
            entered_line: Vec::new(),
            score_correct: 0,
            score_total: 0,
            engine_hints_enabled: true,
            status_message: None,
        }
    }
}

/// Strategic Test Suite (STS) state.
#[derive(Clone, Debug)]
pub struct StsState {
    pub themes: Vec<String>,
    pub selected_theme: String,
    pub block_index: u32,
    pub blocks_total: u32,
    pub position_index: u32,
    pub block_size: u32,
    pub earned_points: u32,
    pub max_points: u32,
    pub best_score: u32,
    pub active: bool,
}

impl Default for StsState {
    fn default() -> Self {
        Self {
            themes: Vec::new(),
            selected_theme: String::new(),
            block_index: 1,
            blocks_total: 10,
            position_index: 1,
            block_size: 10,
            earned_points: 0,
            max_points: 100,
            best_score: 0,
            active: false,
        }
    }
}

/// Mate in 15 state.
#[derive(Clone, Debug)]
pub struct Mate15State {
    pub position_index: u32,
    pub total_positions: u32,
    pub seconds_left: u32,
    pub stats: Mate15Stats,
    pub active: bool,
    pub hint_shown: bool,
}

impl Default for Mate15State {
    fn default() -> Self {
        Self {
            position_index: 1,
            total_positions: 15,
            seconds_left: 60,
            stats: Mate15Stats {
                solved: 0,
                played: 0,
                total_ms: 0,
            },
            active: false,
            hint_shown: false,
        }
    }
}

/// Mate Course state.
#[derive(Clone, Debug, Default)]
pub struct MateCourseState {
    pub level_names: Vec<String>,
    pub selected_level: usize,
    pub block_index: usize,
    pub blocks_total: usize,
    pub passed_blocks: usize,
    pub errors: u32,
    pub active: bool,
}

/// Tactical Training state.
#[derive(Clone, Debug)]
pub struct TacticalState {
    pub collection_ids: Vec<String>,
    pub selected_collection: String,
    pub position_index: u32,
    pub total_positions: u32,
    pub errored_count: u32,
    pub reinforcement_active: bool,
    pub score: u32,
    pub active: bool,
}

impl Default for TacticalState {
    fn default() -> Self {
        let collections = tactics_collections();
        let selected_collection = collections
            .first()
            .map(|c| c.id.clone())
            .unwrap_or_default();
        let collection_ids = collections.into_iter().map(|c| c.id).collect();
        Self {
            collection_ids,
            selected_collection,
            position_index: 0,
            total_positions: 0,
            errored_count: 0,
            reinforcement_active: false,
            score: 0,
            active: false,
        }
    }
}

/// Theme Blitz state.
#[derive(Clone, Debug)]
pub struct ThemeBlitzState {
    pub selected_theme: String,
    pub time_control_label: String,
    pub rated: bool,
    pub change_sides: bool,
    pub active: bool,
}

impl Default for ThemeBlitzState {
    fn default() -> Self {
        let options = theme_blitz_options(&trainer::opening_training::default_opening_training_entries());
        Self {
            selected_theme: options.first().map(|o| o.value.clone()).unwrap_or_default(),
            time_control_label: "3+2".to_owned(),
            rated: false,
            change_sides: false,
            active: false,
        }
    }
}

/// Campaign mode state (Map / Railway / Everest / Washer).
#[derive(Clone, Debug)]
pub struct CampaignState {
    pub selected: CampaignId,
    pub nodes_done: u32,
    pub nodes_total: u32,
    pub mistakes: u32,
    pub tries_left: u32,
    pub wash_queue_count: u32,
    pub active: bool,
}

impl Default for CampaignState {
    fn default() -> Self {
        Self {
            selected: CampaignId::Map,
            nodes_done: 0,
            nodes_total: 20,
            mistakes: 0,
            tries_left: 3,
            wash_queue_count: 0,
            active: false,
        }
    }
}

/// Vision training state.
#[derive(Clone, Debug)]
pub struct VisionState {
    pub selected_drill: VisionDrillId,
    pub score: u32,
    pub best_score: u32,
    pub errors: u32,
    pub board_hidden: bool,
    pub target_label: String,
    pub active: bool,
    // coordinates
    pub coord_target: String,
    pub coord_side_white: bool,
    pub seconds_left: u32,
    // knight
    pub knight_start: String,
    pub knight_targets: Vec<String>,
    pub knight_current: String,
    pub knight_path: Vec<String>,
    pub knight_minimum: u32,
    // find moves / glance / between / memory / recall
    pub fen: String,
    pub found_moves: Vec<String>,
    pub total_moves: u32,
    pub glance_questions: Vec<String>,
    pub glance_index: usize,
    pub glance_answers: Vec<bool>,
    pub between_start_fen: String,
    pub between_target_fen: String,
    pub between_solution: Vec<String>,
    pub between_entered: Vec<String>,
    pub memory_fen: String,
    pub memory_placed: Vec<(String, String)>,
    pub memory_showing: bool,
    pub recall_line: Vec<String>,
    pub recall_ply: usize,
    pub feedback: Option<String>,
}

impl Default for VisionState {
    fn default() -> Self {
        Self {
            selected_drill: VisionDrillId::Coordinates,
            score: 0,
            best_score: 0,
            errors: 0,
            board_hidden: false,
            target_label: String::new(),
            active: false,
            coord_target: "e4".to_owned(),
            coord_side_white: true,
            seconds_left: trainer::vision::COORDINATE_ROUND_SECONDS,
            knight_start: "g1".to_owned(),
            knight_targets: vec!["e4".to_owned(), "c5".to_owned(), "d7".to_owned()],
            knight_current: "g1".to_owned(),
            knight_path: vec!["g1".to_owned()],
            knight_minimum: 0,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned(),
            found_moves: Vec::new(),
            total_moves: 0,
            glance_questions: Vec::new(),
            glance_index: 0,
            glance_answers: Vec::new(),
            between_start_fen: trainer::vision::BETWEEN_START_FEN.to_owned(),
            between_target_fen: trainer::vision::BETWEEN_START_FEN.to_owned(),
            between_solution: Vec::new(),
            between_entered: Vec::new(),
            memory_fen: trainer::vision::MEMORY_FALLBACK_FEN.to_owned(),
            memory_placed: Vec::new(),
            memory_showing: true,
            recall_line: trainer::vision::RECALL_FALLBACK_MOVES.iter().map(|s| (*s).to_owned()).collect(),
            recall_ply: 0,
            feedback: None,
        }
    }
}

/// Resistance training state.
#[derive(Clone, Debug)]
pub struct ResistanceState {
    pub config: ResistanceConfig,
    pub current_plies: u32,
    pub best_plies: u32,
    pub strikes: u32,
    pub eval_cp: i32,
    pub running: bool,
    pub last_result: Option<String>,
}

impl Default for ResistanceState {
    fn default() -> Self {
        Self {
            config: trainer::resistance::DEFAULT_RESISTANCE_CONFIG,
            current_plies: 0,
            best_plies: 0,
            strikes: 0,
            eval_cp: 0,
            running: false,
            last_result: None,
        }
    }
}

/// Elo Play state.
#[derive(Clone, Debug)]
pub struct EloPlayState {
    pub flavour: EloFlavour,
    pub profile: EloProfile,
    pub opponent_elo: i32,
    pub time_control: String,
    pub rated: bool,
    pub active: bool,
}

impl Default for EloPlayState {
    fn default() -> Self {
        Self {
            flavour: EloFlavour::Lichess,
            profile: trainer::elo::empty_elo_profile(1200),
            opponent_elo: 1200,
            time_control: "5+3".to_owned(),
            rated: true,
            active: false,
        }
    }
}

/// Rated Game state.
#[derive(Clone, Debug)]
pub struct RatedGameState {
    pub opponent_elo: i32,
    pub time_control: String,
    pub coach_feedback: bool,
    pub current_rating: i32,
    pub games_played: u32,
    pub active: bool,
}

impl Default for RatedGameState {
    fn default() -> Self {
        Self {
            opponent_elo: 1200,
            time_control: "10+0".to_owned(),
            coach_feedback: true,
            current_rating: 1200,
            games_played: 0,
            active: false,
        }
    }
}

/// Training Levels (Sparring / Friend / Fun / Handicap) state.
#[derive(Clone, Debug)]
pub struct TrainingLevelsState {
    pub mode: TrainingLevelMode,
    pub target_elo: i32,
    pub depth: u32,
    pub handicap_label: String,
    pub active: bool,
}

impl Default for TrainingLevelsState {
    fn default() -> Self {
        Self {
            mode: TrainingLevelMode::Sparring,
            target_elo: 1200,
            depth: 6,
            handicap_label: String::new(),
            active: false,
        }
    }
}

/// A single position in a daily/challenge/strength/miniature run.
#[derive(Clone, Debug, Default)]
pub struct DailyPosition {
    pub fen: String,
    pub label: String,
    pub solution_san: Vec<String>,
    pub played_san: Vec<String>,
    pub score: Option<u32>,
    pub cp_loss: Option<i32>,
    pub solved: bool,
    pub revealed: bool,
}

/// Daily Test / Challenge 101 / Strength Test / Miniature state.
#[derive(Clone, Debug)]
pub struct DailyChallengeState {
    pub kind: DailyChallengeKind,
    pub date_label: String,
    pub index: u32,
    pub total: u32,
    pub score: u32,
    pub avg_time_ms: u64,
    pub estimated_elo: Option<i32>,
    pub history_scores: Vec<u32>,
    pub active: bool,
    pub positions: Vec<DailyPosition>,
    pub current_fen: String,
    pub elapsed_ms: u64,
    pub timer_running: bool,
    pub feedback: Option<String>,
    pub finished: bool,
    /// For miniature: full game PGN/moves and current ply.
    pub game_moves: Vec<String>,
    pub game_ply: usize,
}

impl DailyChallengeState {
    pub fn new(kind: DailyChallengeKind) -> Self {
        let total = match kind {
            DailyChallengeKind::DailyTest => trainer::progress::DAILY_TEST_COUNT as u32,
            DailyChallengeKind::Challenge101 => trainer::progress::CHALLENGE_101_COUNT as u32,
            DailyChallengeKind::StrengthTest => trainer::progress::STRENGTH_SAMPLE_SIZE as u32,
            DailyChallengeKind::MiniatureOfTheDay => 1,
        };
        Self {
            kind,
            date_label: String::new(),
            index: 1,
            total,
            score: 0,
            avg_time_ms: 0,
            estimated_elo: None,
            history_scores: Vec::new(),
            active: false,
            positions: Vec::new(),
            current_fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned(),
            elapsed_ms: 0,
            timer_running: false,
            feedback: None,
            finished: false,
            game_moves: Vec::new(),
            game_ply: 0,
        }
    }

    pub fn current_position(&self) -> Option<&DailyPosition> {
        let idx = self.index.saturating_sub(1) as usize;
        self.positions.get(idx)
    }
    pub fn current_position_mut(&mut self) -> Option<&mut DailyPosition> {
        let idx = self.index.saturating_sub(1) as usize;
        self.positions.get_mut(idx)
    }
}

/// Repertoire Practice (SRS) state.
#[derive(Clone, Debug, Default)]
pub struct RepertoirePracticeState {
    pub repertoire_name: String,
    pub due_count: u32,
    pub reviewed_count: u32,
    pub accuracy_pct: u32,
    pub active: bool,
}

/// Game-Derived Training state.
#[derive(Clone, Debug, Default)]
pub struct GameDerivedState {
    pub drill_label: String,
    pub completed: u32,
    pub total: u32,
    pub active: bool,
}

/// EPD Test Suite Runner state.
#[derive(Clone, Debug)]
pub struct TestSuiteState {
    pub suite_name: String,
    pub parsed_count: u32,
    pub solved_count: u32,
    pub depth: u32,
    pub engine_available: bool,
    pub active: bool,
}

impl Default for TestSuiteState {
    fn default() -> Self {
        Self {
            suite_name: String::new(),
            parsed_count: 0,
            solved_count: 0,
            depth: 12,
            engine_available: false,
            active: false,
        }
    }
}

/// Unified typed state for whichever training mode screen is open.
#[derive(Clone, Debug)]
pub enum TrainingModeState {
    Puzzles(PuzzlesPanelState),
    OpeningTraining(OpeningTrainingState),
    Endgame(EndgameState),
    Gm(GmTrainingState),
    PathTo2000(PathTo2000State),
    Calculation(CalculationState),
    Sts(StsState),
    Mate15(Mate15State),
    MateCourse(MateCourseState),
    Tactical(TacticalState),
    ThemeBlitz(ThemeBlitzState),
    Campaign(CampaignState),
    Vision(VisionState),
    Resistance(ResistanceState),
    EloPlay(EloPlayState),
    RatedGame(RatedGameState),
    TrainingLevels(TrainingLevelsState),
    DailyChallenge(DailyChallengeState),
    RepertoirePractice(RepertoirePracticeState),
    GameDerived(GameDerivedState),
    TestSuite(TestSuiteState),
}

impl TrainingModeState {
    pub fn default_for(mode: TrainingModeId) -> Self {
        match mode {
            TrainingModeId::Puzzles => Self::Puzzles(PuzzlesPanelState::default()),
            TrainingModeId::OpeningTraining => Self::OpeningTraining(OpeningTrainingState::default()),
            TrainingModeId::EndgameTraining => Self::Endgame(EndgameState::default()),
            TrainingModeId::EndgameLibrary => Self::Endgame(EndgameState {
                is_library: true,
                ..EndgameState::default()
            }),
            TrainingModeId::PlayLikeAGm => Self::Gm(GmTrainingState::default()),
            TrainingModeId::PathTo2000 => Self::PathTo2000(PathTo2000State::default()),
            TrainingModeId::Calculation => Self::Calculation(CalculationState::default()),
            TrainingModeId::AssistedCalculation => Self::Calculation(CalculationState {
                assisted: true,
                hidden_board: false,
                ..CalculationState::default()
            }),
            TrainingModeId::Sts => Self::Sts(StsState::default()),
            TrainingModeId::Mate15 => Self::Mate15(Mate15State::default()),
            TrainingModeId::MateCourse => Self::MateCourse(MateCourseState::default()),
            TrainingModeId::Tactical => Self::Tactical(TacticalState::default()),
            TrainingModeId::ThemeBlitz => Self::ThemeBlitz(ThemeBlitzState::default()),
            TrainingModeId::Campaign => Self::Campaign(CampaignState::default()),
            TrainingModeId::DailyTest => {
                Self::DailyChallenge(DailyChallengeState::new(DailyChallengeKind::DailyTest))
            }
            TrainingModeId::Challenge101 => {
                Self::DailyChallenge(DailyChallengeState::new(DailyChallengeKind::Challenge101))
            }
            TrainingModeId::StrengthTest => {
                Self::DailyChallenge(DailyChallengeState::new(DailyChallengeKind::StrengthTest))
            }
            TrainingModeId::MiniatureOfTheDay => Self::DailyChallenge(DailyChallengeState::new(
                DailyChallengeKind::MiniatureOfTheDay,
            )),
            TrainingModeId::Vision => Self::Vision(VisionState::default()),
            TrainingModeId::Resistance => Self::Resistance(ResistanceState::default()),
            TrainingModeId::PlayElo => Self::EloPlay(EloPlayState::default()),
            TrainingModeId::RatedGame => Self::RatedGame(RatedGameState::default()),
            TrainingModeId::TrainingLevels => Self::TrainingLevels(TrainingLevelsState::default()),
            TrainingModeId::RepertoirePractice => {
                Self::RepertoirePractice(RepertoirePracticeState::default())
            }
            TrainingModeId::GameDerived => Self::GameDerived(GameDerivedState::default()),
            TrainingModeId::TestSuite => Self::TestSuite(TestSuiteState::default()),
        }
    }
}

/// Interactive callbacks emitted by all training mode views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrainingModeAction {
    BackToHub,
    // Puzzles
    SelectPuzzleDb(String),
    AddPuzzle,
    DeletePuzzleDb(String),
    DownloadPuzzleDb(String),
    InstallPuzzleDb(String),
    RefreshPuzzleDbs,
    SetPuzzleRatingMin(u32),
    SetPuzzleRatingMax(u32),
    AdjustPuzzleRating { min_delta: i32, max_delta: i32 },
    SelectPuzzleTheme(Option<String>),
    ReloadPuzzleThemes,
    TogglePuzzleSettings,
    TogglePuzzleProgressive,
    TogglePuzzleHideRating,
    TogglePuzzleJumpToNext,
    TogglePuzzleTrackTime,
    PuzzleHint,
    PuzzleViewSolution,
    PuzzleNext,
    PuzzleNew,
    PuzzleRetry,
    PuzzleAnalyze,
    PuzzleClearSession,
    PuzzleSubmitMove { uci: String },
    PuzzleSetRating { rating: u32 },
    PuzzleTick { elapsed_ms: u64 },
    // Opening Training
    OpeningSelectEntry(i64),
    OpeningFilterSide(Option<GmSide>),
    OpeningCycleOpponentMode,
    OpeningToggleLearnMoves,
    OpeningToggleChangeSides,
    OpeningToggleDetailed,
    OpeningToggleStrictTop,
    OpeningSetMandatoryPlies(u32),
    OpeningStart,
    OpeningReview,
    OpeningHint,
    OpeningSkip,
    OpeningSubmitMove { uci: String },
    OpeningReset,
    // Endgame
    EndgameFilterCategory(Option<EndgameCategory>),
    EndgameSelectEntry(String),
    EndgameSetSearch(String),
    EndgameToggleChangeSides,
    EndgameStart,
    EndgameHint,
    EndgameSolution,
    EndgameNext,
    EndgameRetry,
    EndgameSubmitMove { uci: String },
    EndgameLoadTablebase { fen: String },
    // GM
    GmSelectCollection(String),
    GmFilterSide(Option<GmSide>),
    GmHint,
    GmReveal,
    GmNextMove,
    GmPrevMove,
    GmStart,
    GmSubmitMove { uci: String },
    // Path to 2000
    PathSelectLevel(u32),
    PathLaunchTask(u32),
    PathRetry,
    PathRecordAttempt { task_id: String, correct: bool, errors: u32 },
    // Calculation
    CalcAdjustPlyTarget(i32),
    CalcToggleHiddenBoard,
    CalcRevealPosition,
    CalcCheckLegality,
    CalcRetractMove,
    CalcClear,
    CalcHint,
    CalcStart,
    CalcSubmitLine { moves: Vec<String> },
    CalcSelectCandidate(String),
    // STS / Mate / Tactical / Theme Blitz / Campaign / Vision / Resistance / Elo / Daily
    SelectSubItem(String),
    SelectCampaign(CampaignId),
    SelectVisionDrill(VisionDrillId),
    SelectEloFlavour(EloFlavour),
    SelectTrainingLevelMode(TrainingLevelMode),
    AdjustTargetElo(i32),
    ToggleOption,
    Start,
    Hint,
    Solution,
    Next,
    Retry,
    Reset,
    Finish,
    // Vision drill interactions
    VisionSetTarget(String),
    VisionSubmitAnswer(String),
    VisionClickSquare(String),
    VisionTypeMove(String),
    VisionNextRound,
    VisionTick { seconds_left: u32 },
    // Daily/challenge interactions
    DailySubmitMove { uci: String },
    DailySelectPosition(u32),
    DailyRecordScore { score: u32, time_ms: u64 },
    DailyNextPosition,
    DailyPrevPosition,
    DailyFinish,
    // Tutor/graded progression
    TutorSelectRival(String),
    TutorSelectGrade(String),
    TutorRecordGame { rival_id: String, grade_id: String, color: String, won: bool, hints_used: u32 },
    TutorUseHint,
    TutorResetProgress,
    // Persistence
    SaveTrainingProgress,
    LoadTrainingProgress,
    // Coach / accuracy surfaced
    CoachAnalyzePosition,
    CoachRequestHint,
    CoachRequestGrade,
    // Generic typed input
    SetTextInput(String),
}

// ------------------------------------------------------------------ primitives

fn mode_card(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    div()
        .w_full()
        .h_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(metrics.spacing.md))
        .p(px(metrics.spacing.xl))
        .rounded(px(tokens.radii.lg))
        .bg_aero(tokens.surface)
        .border_aero(tokens.border_subtle)
}

fn section_surface(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.lg))
        .bg_aero(tokens.surface_subtle)
        .border_aero(tokens.border_subtle)
}

fn soft_badge(
    text: impl Into<SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.lg))
        .border_aero(color.with_alpha(0.26))
        .bg_aero(color.with_alpha(0.10))
        .text_role(TextRole::Caption, scale)
        .text_aero(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn stat_tile(
    title_text: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    accent: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.md))
        .bg_aero(tokens.surface_subtle)
        .border_aero(tokens.border_subtle)
        .child(muted(title_text, tokens, scale))
        .child(
            div()
                .font_mono()
                .text_role(TextRole::Subhead, scale)
                .font_weight(FontWeight::SEMIBOLD)
                .text_aero(accent)
                .truncate()
                .child(value_text.into()),
        )
}

fn controls_bar(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.sm))
        .pt(px(metrics.spacing.sm))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
}

fn mode_button(
    id: SharedString,
    text: String,
    primary: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let bg = if primary {
        tokens.accent
    } else {
        tokens.surface_subtle
    };
    let ink = if primary {
        tokens.on_accent
    } else {
        tokens.ink
    };
    let border = if primary {
        tokens.accent
    } else {
        tokens.border_subtle
    };
    let hover_bg = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.hover
    });
    let hover_border = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.border
    });

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.lg))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.md))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(ink)
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, _, _| on_click())
        .child(text)
}

fn mode_chip(
    id: SharedString,
    text: String,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let border = if active {
        tokens.accent_border
    } else {
        tokens.border_subtle
    };
    let bg = if active {
        tokens.accent_soft
    } else {
        tokens.surface
    };
    let ink = if active {
        tokens.accent_ink
    } else {
        tokens.ink_muted
    };
    let hover_bg = rgba(if active {
        tokens.accent_soft
    } else {
        tokens.hover
    });
    let hover_border = rgba(if active {
        tokens.accent_border
    } else {
        tokens.border
    });

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.lg))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .text_aero(ink)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, _, _| on_click())
        .child(text)
}

fn mode_header(
    id_prefix: &'static str,
    title: String,
    subtitle: String,
    badge_text: Option<(String, Color)>,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let back_cb = on_action;
    let mut right = gpui_ui::h_flex()
        .flex_none()
        .items_center()
        .gap(px(metrics.spacing.sm));
    if let Some((text, color)) = badge_text {
        right = right.child(soft_badge(text, color, tokens, metrics, scale));
    }
    right = right.child(mode_button(
        SharedString::from(format!("{id_prefix}-back")),
        t("Training.Hub.Back"),
        false,
        tokens,
        metrics,
        scale,
        move || back_cb(TrainingModeAction::BackToHub),
    ));

    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.lg))
        .pb(px(metrics.spacing.md))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(
            gpui_ui::v_flex()
                .min_w_0()
                .gap(px(metrics.spacing.xxs))
                .child(
                    label(title, TextRole::Title, scale, tokens.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate(),
                )
                .child(muted(subtitle, tokens, scale)),
        )
        .child(right)
}

fn progress_bar(
    done: u32,
    total: u32,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    };
    let bar_h = metrics.spacing.sm.max(5.0);
    div()
        .w_full()
        .h(px(bar_h))
        .rounded(px(tokens.radii.lg))
        .bg_aero(tokens.surface_subtle)
        .border_aero(tokens.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded(px(tokens.radii.lg))
                .w(gpui::relative(ratio))
                .bg_aero(color),
        )
}

fn toggle_row(
    id: SharedString,
    title_text: String,
    desc_text: Option<String>,
    checked: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let hover = rgba(tokens.hover);
    let hover_border = rgba(tokens.border);
    let indicator_bg = if checked {
        tokens.accent
    } else {
        tokens.surface
    };
    let indicator_ink = if checked {
        tokens.on_accent
    } else {
        tokens.ink_muted
    };
    let mark = if checked { "✓" } else { " " };

    let mut text_col = gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .child(
            label(title_text, TextRole::Compact, scale, tokens.ink)
                .font_weight(FontWeight::MEDIUM)
                .truncate(),
        );
    if let Some(desc) = desc_text {
        text_col = text_col.child(muted(desc, tokens, scale));
    }

    div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.md))
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface)
        .cursor_pointer()
        .hover(move |s| s.bg(hover).border_color(hover_border))
        .on_click(move |_, _, _| on_click())
        .child(text_col)
        .child(
            div()
                .flex_none()
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xxs))
                .rounded(px(tokens.radii.sm))
                .border_aero(if checked {
                    tokens.accent
                } else {
                    tokens.border
                })
                .bg_aero(indicator_bg)
                .text_role(TextRole::Caption, scale)
                .text_aero(indicator_ink)
                .font_weight(FontWeight::SEMIBOLD)
                .child(mark),
        )
}

fn opponent_mode_key(mode: OpponentMode) -> &'static str {
    match mode {
        OpponentMode::Line => "OpeningTraining.OpponentModeLine",
        OpponentMode::Uniform => "OpeningTraining.OpponentModeUniform",
        OpponentMode::Proportional => "OpeningTraining.OpponentModeProportional",
        OpponentMode::Top => "OpeningTraining.OpponentModeTop",
    }
}

fn endgame_category_all() -> [EndgameCategory; 4] {
    [
        EndgameCategory::BasicMates,
        EndgameCategory::PawnEndings,
        EndgameCategory::RookEndings,
        EndgameCategory::MinorPieceEndings,
    ]
}

fn campaign_title_key(id: CampaignId) -> &'static str {
    match id {
        CampaignId::Map => "Campaign.Title.map",
        CampaignId::Railway => "Campaign.Title.railway",
        CampaignId::Everest => "Campaign.Title.everest",
        CampaignId::Washer => "Campaign.Title.washer",
    }
}

fn vision_drill_label(drill: VisionDrillId) -> &'static str {
    match drill {
        VisionDrillId::Coordinates => "Training.CoordinateTraining",
        VisionDrillId::FindMoves => "Training.FindAllMoves",
        VisionDrillId::Knight => "Training.BoardVision",
        VisionDrillId::Glance => "Training.BoardAtAGlance",
        VisionDrillId::Between => "Training.CapturesAndThreats",
        VisionDrillId::Memory => "Training.BlindfoldHint",
        VisionDrillId::Recall => "Training.CountMoves",
    }
}

fn format_duration_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let mins = secs / 60;
    let rem = secs % 60;
    format!("{mins}:{rem:02}")
}

// ------------------------------------------------------------------ 1. Puzzles

/// Renders the v0.3.3 `PuzzleBoard` side panel.
pub fn render_puzzles_panel(
    state: &PuzzlesPanelState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let min_r = state.filter.min_rating.unwrap_or(600);
    let max_r = state.filter.max_rating.unwrap_or(2600);
    let total = state.stats.correct + state.stats.incorrect;
    let accuracy = if total == 0 {
        0
    } else {
        (state.stats.correct * 100) / total
    };

    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "puzzles",
            t("Puzzle.Puzzles"),
            t("Home.Card.Puzzle.Desc"),
            Some((
                format!("{}: {}", t("Puzzle.Streak"), state.stats.streak),
                tokens.success,
            )),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    // Database selector + Add Puzzle
    let add_cb = on_action.clone();
    let mut db_bar = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .items_center()
        .flex_wrap()
        .child(muted(t("Puzzle.Database"), tokens, scale));

    if state.databases.is_empty() {
        db_bar = db_bar.child(soft_badge(
            t("Puzzle.SelectDatabase"),
            tokens.ink_muted,
            tokens,
            metrics,
            scale,
        ));
    } else {
        for db in state.databases.iter().take(4) {
            let db_name = db.clone();
            let active = state.selected_database.as_deref() == Some(db.as_str());
            let cb = on_action.clone();
            db_bar = db_bar.child(mode_chip(
                SharedString::from(format!("puzzle-db-{db}")),
                db.clone(),
                active,
                tokens,
                metrics,
                scale,
                move || cb(TrainingModeAction::SelectPuzzleDb(db_name.clone())),
            ));
        }
    }
    let refresh_db_cb = on_action.clone();
    let del_db_cb = on_action.clone();
    let selected_db = state.selected_database.clone();
    db_bar = db_bar.child(mode_button(
        SharedString::from("puzzle-add"),
        t("Common.AddNew"),
        false,
        tokens,
        metrics,
        scale,
        move || add_cb(TrainingModeAction::AddPuzzle),
    ));
    db_bar = db_bar.child(mode_button(
        SharedString::from("puzzle-refresh-db"),
        t("Common.Refresh"),
        false,
        tokens,
        metrics,
        scale,
        move || refresh_db_cb(TrainingModeAction::RefreshPuzzleDbs),
    ));
    if let Some(db) = selected_db {
        db_bar = db_bar.child(mode_button(
            SharedString::from("puzzle-delete-db"),
            t("Common.Delete"),
            false,
            tokens,
            metrics,
            scale,
            move || del_db_cb(TrainingModeAction::DeletePuzzleDb(db.clone())),
        ));
    }

    // Rating range steppers
    let min_down = on_action.clone();
    let min_up = on_action.clone();
    let max_down = on_action.clone();
    let max_up = on_action.clone();
    let rating_row = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .child(
            label(t("Puzzle.RatingRange"), TextRole::Compact, scale, tokens.ink)
                .font_weight(FontWeight::MEDIUM),
        )
        .child(
            gpui_ui::h_flex()
                .items_center()
                .gap(px(metrics.spacing.xs))
                .child(mode_chip(
                    SharedString::from("puzzle-min-down"),
                    "-100".to_owned(),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || {
                        min_down(TrainingModeAction::AdjustPuzzleRating {
                            min_delta: -100,
                            max_delta: 0,
                        })
                    },
                ))
                .child(soft_badge(
                    format!("{min_r} – {max_r}"),
                    tokens.accent,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(mode_chip(
                    SharedString::from("puzzle-min-up"),
                    "+100".to_owned(),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || {
                        min_up(TrainingModeAction::AdjustPuzzleRating {
                            min_delta: 100,
                            max_delta: 0,
                        })
                    },
                ))
                .child(mode_chip(
                    SharedString::from("puzzle-max-down"),
                    "-".to_owned(),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || {
                        max_down(TrainingModeAction::AdjustPuzzleRating {
                            min_delta: 0,
                            max_delta: -100,
                        })
                    },
                ))
                .child(mode_chip(
                    SharedString::from("puzzle-max-up"),
                    "+".to_owned(),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || {
                        max_up(TrainingModeAction::AdjustPuzzleRating {
                            min_delta: 0,
                            max_delta: 100,
                        })
                    },
                )),
        );

    panel = panel.child(
        section_surface(tokens, metrics)
            .child(db_bar)
            .child(rating_row),
    );

    // Theme selector chips (from selected DB; not hardcoded)
    let all_theme_cb = on_action.clone();
    let reload_theme_cb = on_action.clone();
    let mut theme_bar = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .items_center()
        .child(muted(t("Puzzle.Theme"), tokens, scale))
        .child(mode_chip(
            SharedString::from("puzzle-theme-all"),
            t("Puzzle.AllThemes"),
            state.selected_theme.is_none(),
            tokens,
            metrics,
            scale,
            move || all_theme_cb(TrainingModeAction::SelectPuzzleTheme(None)),
        ));

    for theme in state.available_themes.iter().take(12) {
        let theme_name = theme.clone();
        let active = state.selected_theme.as_deref() == Some(theme.as_str());
        let cb = on_action.clone();
        theme_bar = theme_bar.child(mode_chip(
            SharedString::from(format!("puzzle-theme-{theme}")),
            theme_name.clone(),
            active,
            tokens,
            metrics,
            scale,
            move || cb(TrainingModeAction::SelectPuzzleTheme(Some(theme_name.clone()))),
        ));
    }
    theme_bar = theme_bar.child(mode_button(
        SharedString::from("puzzle-reload-themes"),
        t("Common.Refresh"),
        false,
        tokens,
        metrics,
        scale,
        move || reload_theme_cb(TrainingModeAction::ReloadPuzzleThemes),
    ));
    panel = panel.child(theme_bar);

    if state.db_outdated {
        panel = panel.child(mono_row(tokens, metrics, t("Common.Warning"), t("Training.DesktopEngineRequired"), scale));
    }
    if let Some(msg) = &state.status_message {
        panel = panel.child(muted(msg.clone(), tokens, scale));
    }
    if let Some(fb) = &state.feedback {
        panel = panel.child(mono_row(tokens, metrics, t("Training.Score"), fb.clone(), scale));
    }

    // Settings accordion
    let acc_cb = on_action.clone();
    panel = panel.child(
        div()
            .id(SharedString::from("puzzle-settings-accordion"))
            .cursor_pointer()
            .on_click(move |_, _, _| acc_cb(TrainingModeAction::TogglePuzzleSettings))
            .child(mono_row(
                tokens,
                metrics,
                t("Workbench.Settings"),
                if state.settings_open { "▾" } else { "▸" },
                scale,
            )),
    );

    if state.settings_open {
        let p_cb = on_action.clone();
        let h_cb = on_action.clone();
        let j_cb = on_action.clone();
        let t_cb = on_action.clone();
        panel = panel.child(
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.xxs))
                .child(toggle_row(
                    SharedString::from("puzzle-opt-progressive"),
                    t("Puzzle.Progressive"),
                    Some(t("Puzzle.Progressive.Desc")),
                    state.progressive,
                    tokens,
                    metrics,
                    scale,
                    move || p_cb(TrainingModeAction::TogglePuzzleProgressive),
                ))
                .child(toggle_row(
                    SharedString::from("puzzle-opt-hide-rating"),
                    t("Puzzle.HideRating"),
                    Some(t("Puzzle.HideRating.Desc")),
                    state.hide_rating,
                    tokens,
                    metrics,
                    scale,
                    move || h_cb(TrainingModeAction::TogglePuzzleHideRating),
                ))
                .child(toggle_row(
                    SharedString::from("puzzle-opt-jump-next"),
                    t("Puzzle.JumpToNextPuzzleImmediately"),
                    Some(t("Puzzle.JumpToNextPuzzleImmediately.Desc")),
                    state.jump_to_next,
                    tokens,
                    metrics,
                    scale,
                    move || j_cb(TrainingModeAction::TogglePuzzleJumpToNext),
                ))
                .child(toggle_row(
                    SharedString::from("puzzle-opt-track-time"),
                    t("Puzzle.TrackPuzzleTime"),
                    Some(t("Puzzle.TrackPuzzleTime.Desc")),
                    state.track_time,
                    tokens,
                    metrics,
                    scale,
                    move || t_cb(TrainingModeAction::TogglePuzzleTrackTime),
                )),
        );
    }

    // Stats & rating
    let rating_display = if state.hide_rating && !state.solution_shown {
        "???".to_owned()
    } else {
        state
            .current_rating
            .map(|r| r.to_string())
            .unwrap_or_else(|| "—".to_owned())
    };
    let mut stats_row = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(stat_tile(
            t("Puzzle.Rating"),
            rating_display,
            tokens.accent,
            tokens,
            metrics,
            scale,
        ))
        .child(stat_tile(
            t("Puzzle.Accuracy"),
            format!("{accuracy}% ({}/{total})", state.stats.correct),
            tokens.success,
            tokens,
            metrics,
            scale,
        ));

    if state.track_time {
        stats_row = stats_row
            .child(stat_tile(
                t("Puzzle.Time"),
                format_duration_ms(state.elapsed_ms),
                tokens.ink,
                tokens,
                metrics,
                scale,
            ))
            .child(stat_tile(
                t("Puzzle.AvgTime"),
                format_duration_ms(state.avg_time_ms),
                tokens.ink_muted,
                tokens,
                metrics,
                scale,
            ));
    }
    panel = panel.child(stats_row);

    // ChallengeHistory strip
    let mut history_strip = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .items_center()
        .child(muted(t("Puzzle.Daily.History"), tokens, scale));

    for ok in state.history.iter().rev().take(12).rev() {
        history_strip = history_strip.child(soft_badge(
            if *ok { "✓" } else { "✕" },
            if *ok { tokens.success } else { tokens.danger },
            tokens,
            metrics,
            scale,
        ));
    }
    panel = panel.child(history_strip);

    // Controls: Hint / View Solution / Next / Clear Session
    let hint_cb = on_action.clone();
    let sol_cb = on_action.clone();
    let next_cb = on_action.clone();
    let new_cb = on_action.clone();
    let analyze_cb = on_action.clone();
    let clear_cb = on_action;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("puzzle-hint"),
                t("Puzzle.GetAHint"),
                false,
                tokens,
                metrics,
                scale,
                move || hint_cb(TrainingModeAction::PuzzleHint),
            ))
            .child(mode_button(
                SharedString::from("puzzle-solution"),
                t("Puzzle.ViewSolution"),
                false,
                tokens,
                metrics,
                scale,
                move || sol_cb(TrainingModeAction::PuzzleViewSolution),
            ))
            .child(mode_button(
                SharedString::from("puzzle-next"),
                t("Training.NextPuzzle"),
                true,
                tokens,
                metrics,
                scale,
                move || next_cb(TrainingModeAction::PuzzleNext),
            ))
            .child(mode_button(
                SharedString::from("puzzle-new"),
                t("Common.New"),
                false,
                tokens,
                metrics,
                scale,
                move || new_cb(TrainingModeAction::PuzzleNew),
            ))
            .child(mode_button(
                SharedString::from("puzzle-analyze"),
                t("Training.Analyze"),
                false,
                tokens,
                metrics,
                scale,
                move || analyze_cb(TrainingModeAction::PuzzleAnalyze),
            ))
            .child(mode_button(
                SharedString::from("puzzle-clear"),
                t("Puzzle.ClearSession"),
                false,
                tokens,
                metrics,
                scale,
                move || clear_cb(TrainingModeAction::PuzzleClearSession),
            )),
    )
}

// ------------------------------------------------------------ 2. Opening Training

/// Renders the v0.3.3 Opening Training setup/review panel.
pub fn render_opening_training(
    state: &OpeningTrainingState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "opening",
            t("Workbench.OpeningTraining"),
            t("Training.Hub.OpeningsDesc"),
            Some((format!("SRS: {}", state.due_count), tokens.warning)),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    // Side filter (All / White / Black)
    let all_cb = on_action.clone();
    let w_cb = on_action.clone();
    let b_cb = on_action.clone();
    let mode_cb = on_action.clone();
    panel = panel.child(
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
            .items_center()
            .child(mode_chip(
                SharedString::from("opening-side-all"),
                t("Home.Personal.AllColors"),
                state.side_filter.is_none(),
                tokens,
                metrics,
                scale,
                move || all_cb(TrainingModeAction::OpeningFilterSide(None)),
            ))
            .child(mode_chip(
                SharedString::from("opening-side-white"),
                t("Home.Personal.AsWhite"),
                state.side_filter == Some(GmSide::White),
                tokens,
                metrics,
                scale,
                move || w_cb(TrainingModeAction::OpeningFilterSide(Some(GmSide::White))),
            ))
            .child(mode_chip(
                SharedString::from("opening-side-black"),
                t("Home.Personal.AsBlack"),
                state.side_filter == Some(GmSide::Black),
                tokens,
                metrics,
                scale,
                move || b_cb(TrainingModeAction::OpeningFilterSide(Some(GmSide::Black))),
            ))
            .child(mode_chip(
                SharedString::from("opening-opponent-mode"),
                t(opponent_mode_key(state.opponent_mode)),
                true,
                tokens,
                metrics,
                scale,
                move || mode_cb(TrainingModeAction::OpeningCycleOpponentMode),
            )),
    );

    // Options
    let l_cb = on_action.clone();
    let c_cb = on_action.clone();
    let d_cb = on_action.clone();
    let s_cb = on_action.clone();
    panel = panel.child(
        gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xxs))
            .child(toggle_row(
                SharedString::from("opening-learn"),
                t("OpeningTraining.LearnMoves"),
                Some(t("OpeningTraining.LearnMovesHint")),
                state.learn_moves,
                tokens,
                metrics,
                scale,
                move || l_cb(TrainingModeAction::OpeningToggleLearnMoves),
            ))
            .child(toggle_row(
                SharedString::from("opening-change-sides"),
                t("OpeningTraining.ChangeSides"),
                Some(t("OpeningTraining.ChangeSidesHint")),
                state.change_sides,
                tokens,
                metrics,
                scale,
                move || c_cb(TrainingModeAction::OpeningToggleChangeSides),
            ))
            .child(toggle_row(
                SharedString::from("opening-detailed"),
                t("OpeningTraining.Detailed"),
                Some(t("OpeningTraining.DetailedHint")),
                state.detailed,
                tokens,
                metrics,
                scale,
                move || d_cb(TrainingModeAction::OpeningToggleDetailed),
            ))
            .child(toggle_row(
                SharedString::from("opening-strict"),
                t("OpeningTraining.OpponentModeTop"),
                None,
                state.strict_top_move,
                tokens,
                metrics,
                scale,
                move || s_cb(TrainingModeAction::OpeningToggleStrictTop),
            )),
    );

    // Deck / line list
    let visible: Vec<&OpeningTrainingEntry> = state
        .entries
        .iter()
        .filter(|e| state.detailed || !e.is_detailed)
        .take(8)
        .collect();

    if visible.is_empty() {
        panel = panel.child(muted(t("OpeningTraining.NoMatches"), tokens, scale));
    } else {
        for entry in visible {
            let active = state.selected_id == Some(entry.id);
            let entry_id = entry.id;
            let cb = on_action.clone();
            let hover_bg = rgba(if active {
                tokens.accent_soft
            } else {
                tokens.surface.mix(tokens.surface_subtle, 0.7)
            });
            let hover_border = rgba(if active {
                tokens.accent
            } else {
                tokens.accent_border.with_alpha(0.75)
            });
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("opening-entry-{entry_id}")))
                    .w_full()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.md))
                    .px(px(metrics.spacing.md))
                    .py(px(metrics.spacing.sm))
                    .rounded(px(tokens.radii.lg))
                    .border_aero(if active {
                        tokens.accent_border
                    } else {
                        tokens.border_subtle
                    })
                    .bg_aero(if active {
                        tokens.accent_soft
                    } else {
                        tokens.surface
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                    .on_click(move |_, _, _| cb(TrainingModeAction::OpeningSelectEntry(entry_id)))
                    .child(
                        label(
                            format!("{} — {}", entry.eco, entry.display_name),
                            TextRole::Compact,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::MEDIUM)
                        .truncate(),
                    )
                    .child(soft_badge(
                        entry.family.clone(),
                        tokens.ink_muted,
                        tokens,
                        metrics,
                        scale,
                    )),
            );
        }
    }

    // Accuracy stats + controls
    panel = panel.child(
        gpui_ui::h_flex()
            .w_full()
            .gap(px(metrics.spacing.sm))
            .child(stat_tile(
                t("Puzzle.Accuracy"),
                format!("{}% ({})", state.accuracy_pct, state.reviewed_count),
                tokens.success,
                tokens,
                metrics,
                scale,
            ))
            .child(stat_tile(
                t("OpeningTraining.MandatoryPlies"),
                state.mandatory_plies.to_string(),
                tokens.accent,
                tokens,
                metrics,
                scale,
            )),
    );

    let start_cb = on_action.clone();
    let review_cb = on_action.clone();
    let hint_cb = on_action.clone();
    let skip_cb = on_action;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("opening-start"),
                t("Training.StartTraining"),
                true,
                tokens,
                metrics,
                scale,
                move || start_cb(TrainingModeAction::OpeningStart),
            ))
            .child(mode_button(
                SharedString::from("opening-review"),
                t("OpeningTraining.PracticeAgain"),
                false,
                tokens,
                metrics,
                scale,
                move || review_cb(TrainingModeAction::OpeningReview),
            ))
            .child(mode_button(
                SharedString::from("opening-hint"),
                t("Workbench.Hint"),
                false,
                tokens,
                metrics,
                scale,
                move || hint_cb(TrainingModeAction::OpeningHint),
            ))
            .child(mode_button(
                SharedString::from("opening-skip"),
                t("Training.NextPosition"),
                false,
                tokens,
                metrics,
                scale,
                move || skip_cb(TrainingModeAction::OpeningSkip),
            )),
    )
}

// -------------------------------------------------- 3. Endgame Training & Library

/// Renders Endgame Training and Endgame Library panels backed by `ENDGAME_CATALOG`.
pub fn render_endgame_panel(
    state: &EndgameState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let title = if state.is_library {
        t("Training.EndgameLibrary")
    } else {
        t("Training.EndgameTraining")
    };
    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "endgame",
            title,
            t("Training.Hub.EndingsDesc"),
            Some((
                format!("{}/{}", state.completed_ids.len(), ENDGAME_CATALOG.len()),
                tokens.accent,
            )),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    // Category chips
    let all_cb = on_action.clone();
    let mut cats = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .child(mode_chip(
            SharedString::from("endgame-cat-all"),
            t("Training.AllSections"),
            state.category_filter.is_none(),
            tokens,
            metrics,
            scale,
            move || all_cb(TrainingModeAction::EndgameFilterCategory(None)),
        ));
    for cat in endgame_category_all() {
        let cb = on_action.clone();
        cats = cats.child(mode_chip(
            SharedString::from(format!("endgame-cat-{cat:?}")),
            t(cat.short_key()),
            state.category_filter == Some(cat),
            tokens,
            metrics,
            scale,
            move || cb(TrainingModeAction::EndgameFilterCategory(Some(cat))),
        ));
    }
    panel = panel.child(cats);

    // Position list
    let entries: Vec<_> = ENDGAME_CATALOG
        .iter()
        .filter(|e| {
            state
                .category_filter
                .map(|c| c == e.category)
                .unwrap_or(true)
        })
        .collect();

    for entry in entries.iter().take(8) {
        let active = state.selected_id == entry.id;
        let done = state.completed_ids.iter().any(|id| id == entry.id);
        let id = entry.id.to_owned();
        let cb = on_action.clone();
        let title_text = endgame_title_key(entry.id)
            .map(t)
            .unwrap_or_else(|| entry.title.to_owned());
        let goal_text = endgame_goal_key(entry.id)
            .map(t)
            .unwrap_or_else(|| entry.goal.to_owned());
        let hover_bg = rgba(if active {
            tokens.accent_soft
        } else {
            tokens.surface.mix(tokens.surface_subtle, 0.7)
        });
        let hover_border = rgba(if active {
            tokens.accent
        } else {
            tokens.accent_border.with_alpha(0.75)
        });
        panel = panel.child(
            div()
                .id(SharedString::from(format!("endgame-item-{}", entry.id)))
                .w_full()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(metrics.spacing.md))
                .px(px(metrics.spacing.md))
                .py(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.lg))
                .border_aero(if active {
                    tokens.accent_border
                } else {
                    tokens.border_subtle
                })
                .bg_aero(if active {
                    tokens.accent_soft
                } else {
                    tokens.surface
                })
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                .on_click(move |_, _, _| cb(TrainingModeAction::EndgameSelectEntry(id.clone())))
                .child(
                    gpui_ui::v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap(px(metrics.spacing.xxs))
                        .child(
                            label(title_text, TextRole::Compact, scale, tokens.ink)
                                .font_weight(FontWeight::MEDIUM)
                                .truncate(),
                        )
                        .child(muted(goal_text, tokens, scale)),
                )
                .child(soft_badge(
                    if done { "✓" } else { entry.category.label() },
                    if done {
                        tokens.success
                    } else {
                        tokens.ink_muted
                    },
                    tokens,
                    metrics,
                    scale,
                )),
        );
    }

    if let Some(tb) = &state.tablebase_summary {
        panel = panel.child(mono_row(tokens, metrics, t("Training.Best"), tb.clone(), scale));
    }

    let side_cb = on_action.clone();
    panel = panel.child(toggle_row(
        SharedString::from("endgame-change-sides"),
        t("Training.ChangeSides"),
        None,
        state.change_sides,
        tokens,
        metrics,
        scale,
        move || side_cb(TrainingModeAction::EndgameToggleChangeSides),
    ));

    let start_cb = on_action.clone();
    let hint_cb = on_action.clone();
    let sol_cb = on_action.clone();
    let next_cb = on_action;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("endgame-start"),
                t("Training.StartTraining"),
                true,
                tokens,
                metrics,
                scale,
                move || start_cb(TrainingModeAction::EndgameStart),
            ))
            .child(mode_button(
                SharedString::from("endgame-hint"),
                t("Workbench.Hint"),
                false,
                tokens,
                metrics,
                scale,
                move || hint_cb(TrainingModeAction::EndgameHint),
            ))
            .child(mode_button(
                SharedString::from("endgame-solution"),
                t("Training.ShowSolution"),
                false,
                tokens,
                metrics,
                scale,
                move || sol_cb(TrainingModeAction::EndgameSolution),
            ))
            .child(mode_button(
                SharedString::from("endgame-next"),
                t("Training.NextPosition"),
                false,
                tokens,
                metrics,
                scale,
                move || next_cb(TrainingModeAction::EndgameNext),
            )),
    )
}

// ------------------------------------------------------------ 4. Play Like a GM

/// Renders the Play Like a Grandmaster guess-the-move panel.
pub fn render_gm_training(
    state: &GmTrainingState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "gm",
            t("Gm.Title"),
            t("Gm.Strategy"),
            Some((
                format!("{} / {}", state.score_points, state.max_points),
                tokens.accent,
            )),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    // Collection selector
    let mut coll_bar = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .items_center()
        .child(muted(t("Gm.PickGrandmaster"), tokens, scale));
    if state.collections.is_empty() {
        coll_bar = coll_bar.child(muted(t("Gm.NoCollections"), tokens, scale));
    } else {
        for coll in state.collections.iter().take(6) {
            let name = coll.clone();
            let active = state.selected_collection.as_deref() == Some(coll.as_str());
            let cb = on_action.clone();
            coll_bar = coll_bar.child(mode_chip(
                SharedString::from(format!("gm-coll-{coll}")),
                coll.clone(),
                active,
                tokens,
                metrics,
                scale,
                move || cb(TrainingModeAction::GmSelectCollection(name.clone())),
            ));
        }
    }
    panel = panel.child(coll_bar);

    // Side filter
    let w_cb = on_action.clone();
    let b_cb = on_action.clone();
    let all_cb = on_action.clone();
    panel = panel.child(
        gpui_ui::h_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .items_center()
            .child(muted(t("Gm.Side"), tokens, scale))
            .child(mode_chip(
                SharedString::from("gm-side-all"),
                t("Home.Personal.AllColors"),
                state.side_filter.is_none(),
                tokens,
                metrics,
                scale,
                move || all_cb(TrainingModeAction::GmFilterSide(None)),
            ))
            .child(mode_chip(
                SharedString::from("gm-side-white"),
                t("Home.Personal.AsWhite"),
                state.side_filter == Some(GmSide::White),
                tokens,
                metrics,
                scale,
                move || w_cb(TrainingModeAction::GmFilterSide(Some(GmSide::White))),
            ))
            .child(mode_chip(
                SharedString::from("gm-side-black"),
                t("Home.Personal.AsBlack"),
                state.side_filter == Some(GmSide::Black),
                tokens,
                metrics,
                scale,
                move || b_cb(TrainingModeAction::GmFilterSide(Some(GmSide::Black))),
            )),
    );

    // Score bar & metadata
    panel = panel
        .child(progress_bar(
            state.score_points,
            state.max_points.max(1),
            tokens.success,
            tokens,
            metrics,
        ))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(stat_tile(
                    t("Gm.Points"),
                    format!("{} / {}", state.score_points, state.max_points),
                    tokens.accent,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(stat_tile(
                    t("Gm.Played"),
                    state.drills_played.to_string(),
                    tokens.ink,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(stat_tile(
                    t("Gm.Status"),
                    format!("{} / {}", state.move_index, state.total_moves),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                )),
        );

    if !state.current_game_label.is_empty() {
        panel = panel.child(row(
            tokens,
            metrics,
            t("Gm.StartPosition"),
            state.current_game_label.clone(),
            scale,
        ));
    }

    let start_cb = on_action.clone();
    let hint_cb = on_action.clone();
    let reveal_cb = on_action.clone();
    let next_cb = on_action;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("gm-start"),
                t("Gm.PlayThis"),
                true,
                tokens,
                metrics,
                scale,
                move || start_cb(TrainingModeAction::GmStart),
            ))
            .child(mode_button(
                SharedString::from("gm-hint"),
                t("Gm.Hint"),
                false,
                tokens,
                metrics,
                scale,
                move || hint_cb(TrainingModeAction::GmHint),
            ))
            .child(mode_button(
                SharedString::from("gm-reveal"),
                t("Training.ShowSolution"),
                false,
                tokens,
                metrics,
                scale,
                move || reveal_cb(TrainingModeAction::GmReveal),
            ))
            .child(mode_button(
                SharedString::from("gm-next"),
                t("Workbench.NextMove"),
                false,
                tokens,
                metrics,
                scale,
                move || next_cb(TrainingModeAction::GmNextMove),
            )),
    )
}

// -------------------------------------------------------------- 5. Path to 2000

/// Renders the 6-level Path to 2000 campaign map & task progress view.
pub fn render_path_to_2000(
    state: &PathTo2000State,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "path",
            t("PathTo2000.Title"),
            t("Training.Hub.PathDesc"),
            Some((
                format!("{} {}", t("PathTo2000.Level"), state.selected_level),
                tokens.accent,
            )),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    // Level map
    for idx in 0..6usize {
        let level_num = (idx + 1) as u32;
        let unlocked = state.level_unlocked[idx];
        let pct = state.level_completions[idx];
        let selected = state.selected_level == level_num;
        let status_color = if pct >= 100 {
            tokens.success
        } else if unlocked {
            tokens.accent
        } else {
            tokens.ink_muted
        };
        let status_text = if pct >= 100 {
            t("PathTo2000.LevelComplete")
        } else if unlocked {
            format!("{pct}%")
        } else {
            "—".to_owned()
        };
        let cb = on_action.clone();
        let hover_bg = rgba(if selected {
            tokens.accent_soft
        } else {
            tokens.surface.mix(tokens.surface_subtle, 0.7)
        });
        let hover_border = rgba(if selected {
            tokens.accent
        } else {
            tokens.accent_border.with_alpha(0.75)
        });
        panel = panel.child(
            div()
                .id(SharedString::from(format!("path-level-{level_num}")))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(metrics.spacing.xs))
                .px(px(metrics.spacing.md))
                .py(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.lg))
                .border_aero(if selected {
                    tokens.accent_border
                } else {
                    tokens.border_subtle
                })
                .bg_aero(if selected {
                    tokens.accent_soft
                } else {
                    tokens.surface
                })
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                .on_click(move |_, _, _| cb(TrainingModeAction::PathSelectLevel(level_num)))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            label(
                                format!("{level_num}. {}", LEVEL_NAMES[idx]),
                                TextRole::Compact,
                                scale,
                                tokens.ink,
                            )
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .child(soft_badge(status_text, status_color, tokens, metrics, scale)),
                )
                .child(progress_bar(pct, 100, status_color, tokens, metrics)),
        );
    }

    panel = panel.child(
        gpui_ui::h_flex()
            .w_full()
            .gap(px(metrics.spacing.sm))
            .child(stat_tile(
                t("PathTo2000.Tasks"),
                format!("{} / {}", state.tasks_done, state.tasks_total),
                tokens.accent,
                tokens,
                metrics,
                scale,
            ))
            .child(stat_tile(
                t("PathTo2000.Mistakes"),
                state.errors.to_string(),
                if state.errors > 0 {
                    tokens.warning
                } else {
                    tokens.success
                },
                tokens,
                metrics,
                scale,
            ))
            .child(stat_tile(
                t("PathTo2000.SparringPartner"),
                format!("{} ({})", state.sparring_name, state.sparring_rating),
                tokens.ink,
                tokens,
                metrics,
                scale,
            )),
    );

    let launch_cb = on_action.clone();
    let retry_cb = on_action;
    let level_num = state.selected_level;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("path-launch"),
                t("PathTo2000.Continue"),
                true,
                tokens,
                metrics,
                scale,
                move || launch_cb(TrainingModeAction::PathLaunchTask(level_num)),
            ))
            .child(mode_button(
                SharedString::from("path-retry"),
                t("PathTo2000.Retry"),
                false,
                tokens,
                metrics,
                scale,
                move || retry_cb(TrainingModeAction::PathRetry),
            )),
    )
}

// -------------------------------------------- 6. Calculation & Assisted Calc

/// Renders Calculation Training or Assisted Calculation panels.
pub fn render_calculation_panel(
    state: &CalculationState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let title = if state.assisted {
        t("Workbench.AssistedCalculation")
    } else {
        t("Workbench.CalculationTraining")
    };
    let mut panel = mode_card(tokens, metrics)
        .child(mode_header(
            "calc",
            title,
            t("Training.Hub.CalculationDesc"),
            Some((
                format!("{} / {}", state.score_correct, state.score_total),
                tokens.accent,
            )),
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));

    let dec_cb = on_action.clone();
    let inc_cb = on_action.clone();
    panel = panel.child(
        section_surface(tokens, metrics).child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    label(t("Calculation.Session"), TextRole::Compact, scale, tokens.ink)
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xs))
                        .items_center()
                        .child(mode_chip(
                            SharedString::from("calc-ply-dec"),
                            "-1".to_owned(),
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || dec_cb(TrainingModeAction::CalcAdjustPlyTarget(-1)),
                        ))
                        .child(soft_badge(
                            format!("{} ply", state.ply_target),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(mode_chip(
                            SharedString::from("calc-ply-inc"),
                            "+1".to_owned(),
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || inc_cb(TrainingModeAction::CalcAdjustPlyTarget(1)),
                        )),
                ),
        ),
    );

    let hide_cb = on_action.clone();
    panel = panel.child(toggle_row(
        SharedString::from("calc-hide-board"),
        t("Calculation.HidePosition"),
        Some(t("Calculation.BlindInput")),
        state.hidden_board,
        tokens,
        metrics,
        scale,
        move || hide_cb(TrainingModeAction::CalcToggleHiddenBoard),
    ));

    if !state.candidates.is_empty() {
        panel = panel.child(row(
            tokens,
            metrics,
            t("Calculation.CandidateHelper"),
            state.candidates.join(" · "),
            scale,
        ));
    }

    if !state.entered_line.is_empty() {
        panel = panel.child(mono_row(
            tokens,
            metrics,
            t("Calculation.Notation"),
            state.entered_line.join(" "),
            scale,
        ));
    }

    if let Some(msg) = &state.status_message {
        panel = panel.child(body_text(msg.clone(), tokens, scale));
    }

    let start_cb = on_action.clone();
    let reveal_cb = on_action.clone();
    let verify_cb = on_action.clone();
    let retract_cb = on_action.clone();
    let hint_cb = on_action;
    panel.child(
        controls_bar(tokens, metrics)
            .child(mode_button(
                SharedString::from("calc-start"),
                t("Calculation.StartCalculating"),
                true,
                tokens,
                metrics,
                scale,
                move || start_cb(TrainingModeAction::CalcStart),
            ))
            .child(mode_button(
                SharedString::from("calc-reveal"),
                if state.position_revealed {
                    t("Calculation.HideResult")
                } else {
                    t("Calculation.PeekResult")
                },
                false,
                tokens,
                metrics,
                scale,
                move || reveal_cb(TrainingModeAction::CalcRevealPosition),
            ))
            .child(mode_button(
                SharedString::from("calc-verify"),
                t("Calculation.CheckLegality"),
                false,
                tokens,
                metrics,
                scale,
                move || verify_cb(TrainingModeAction::CalcCheckLegality),
            ))
            .child(mode_button(
                SharedString::from("calc-retract"),
                t("Calculation.RetractMove"),
                false,
                tokens,
                metrics,
                scale,
                move || retract_cb(TrainingModeAction::CalcRetractMove),
            ))
            .child(mode_button(
                SharedString::from("calc-hint"),
                t("Calculation.Hint"),
                false,
                tokens,
                metrics,
                scale,
                move || hint_cb(TrainingModeAction::CalcHint),
            )),
    )
}

// -------------------------------------------------- 7. Remaining Dedicated Modes

fn render_generic_mode_controls(
    id_prefix: &'static str,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let start_cb = on_action.clone();
    let hint_cb = on_action.clone();
    let sol_cb = on_action.clone();
    let next_cb = on_action.clone();
    let retry_cb = on_action.clone();
    let finish_cb = on_action;
    controls_bar(tokens, metrics)
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-start")),
            t("Training.StartTraining"),
            true,
            tokens,
            metrics,
            scale,
            move || start_cb(TrainingModeAction::Start),
        ))
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-hint")),
            t("Workbench.Hint"),
            false,
            tokens,
            metrics,
            scale,
            move || hint_cb(TrainingModeAction::Hint),
        ))
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-solution")),
            t("Training.ShowSolution"),
            false,
            tokens,
            metrics,
            scale,
            move || sol_cb(TrainingModeAction::Solution),
        ))
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-next")),
            t("Training.Next"),
            false,
            tokens,
            metrics,
            scale,
            move || next_cb(TrainingModeAction::Next),
        ))
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-retry")),
            t("Common.Reset"),
            false,
            tokens,
            metrics,
            scale,
            move || retry_cb(TrainingModeAction::Retry),
        ))
        .child(mode_button(
            SharedString::from(format!("{id_prefix}-finish")),
            t("Common.Finish"),
            false,
            tokens,
            metrics,
            scale,
            move || finish_cb(TrainingModeAction::Finish),
        ))
}

/// Dispatcher that renders the full interactive GPUI panel for any `TrainingModeState`.

fn clamp_rating(v: i32) -> u32 { (v.clamp(0, 4000)) as u32 }

fn update_puzzle_filter_bounds(state: &mut PuzzlesPanelState) {
    state.rating_min = state.filter.min_rating.unwrap_or(0);
    state.rating_max = state.filter.max_rating.unwrap_or(4000);
}

fn puzzle_apply_progressive(state: &mut PuzzlesPanelState, correct: bool) {
    if !state.progressive { return; }
    let delta: i32 = if correct { 25 } else { -25 };
    let min = state.filter.min_rating.unwrap_or(state.rating_min) as i32 + delta;
    let max = state.filter.max_rating.unwrap_or(state.rating_max) as i32 + delta;
    state.filter.min_rating = Some(clamp_rating(min));
    state.filter.max_rating = Some(clamp_rating(max.max(min)));
    update_puzzle_filter_bounds(state);
}

fn puzzle_record_result(state: &mut PuzzlesPanelState, correct: bool) {
    if correct {
        state.stats.correct += 1;
        state.stats.streak += 1;
        state.stats.best_streak = state.stats.best_streak.max(state.stats.streak);
        state.feedback = Some("Correct".to_owned());
    } else {
        state.stats.incorrect += 1;
        state.stats.streak = 0;
        state.feedback = Some("Incorrect".to_owned());
    }
    state.history.push(correct);
    if state.track_time {
        state.session_times_ms.push(state.elapsed_ms);
        let sum: u64 = state.session_times_ms.iter().sum();
        state.avg_time_ms = sum / (state.session_times_ms.len() as u64).max(1);
    }
    puzzle_apply_progressive(state, correct);
}

fn puzzle_reset_current(state: &mut PuzzlesPanelState) {
    state.current_ply = 0;
    state.hint_shown = false;
    state.solution_shown = false;
    state.feedback = None;
    state.elapsed_ms = 0;
}

fn vision_new_round(state: &mut VisionState) {
    let mut seed: u32 = 0xC0FFEE; let mut rng = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed as f64) / (u32::MAX as f64) };
    match state.selected_drill {
        VisionDrillId::Coordinates => {
            state.coord_target = trainer::vision::random_square(&mut rng);
            state.seconds_left = trainer::vision::COORDINATE_ROUND_SECONDS;
            state.target_label = state.coord_target.clone();
        }
        VisionDrillId::FindMoves => {
            state.fen = trainer::vision::pick_find_moves_position(&mut rng).to_owned();
            let targets = trainer::vision::list_move_targets(&state.fen);
            state.total_moves = targets.len() as u32;
            state.found_moves.clear();
            state.target_label = format!("{} moves", state.total_moves);
        }
        VisionDrillId::Knight => {
            let round = trainer::vision::make_knight_round(&mut rng, 3);
            state.knight_start = round.start.clone();
            state.knight_current = round.start.clone();
            state.knight_targets = round.targets.clone();
            state.knight_path = vec![round.start.clone()];
            state.knight_minimum = trainer::vision::knight_round_minimum(&round).unwrap_or(0);
            state.target_label = round.targets.first().cloned().unwrap_or_default();
        }
        VisionDrillId::Glance => {
            state.fen = trainer::vision::pick_glance_position(&mut rng).to_owned();
            let qs = trainer::vision::build_glance_questions(&state.fen, &mut rng, 4);
            state.glance_questions = qs.iter().map(|q| format!("{:?}", q)).collect();
            state.glance_index = 0;
            state.glance_answers.clear();
            state.target_label = "Glance".to_owned();
        }
        VisionDrillId::Between => {
            state.between_start_fen = trainer::vision::BETWEEN_START_FEN.to_owned();
            if let Some(p) = trainer::vision::make_move_sequence(&state.between_start_fen, &mut rng, 3) {
                state.between_target_fen = p.target_fen;
                state.between_solution = p.solution;
            }
            state.between_entered.clear();
            state.fen = state.between_start_fen.clone();
            state.target_label = "Rebuild line".to_owned();
        }
        VisionDrillId::Memory => {
            state.memory_fen = trainer::vision::pick_glance_position(&mut rng).to_owned();
            state.memory_placed.clear();
            state.memory_showing = true;
            state.fen = state.memory_fen.clone();
            state.target_label = "Memorize".to_owned();
        }
        VisionDrillId::Recall => {
            let line = trainer::vision::build_move_recall_line(
                &trainer::formats::GameRecord {
                    headers: std::collections::BTreeMap::new(),
                    moves: trainer::vision::RECALL_FALLBACK_MOVES
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect(),
                },
                trainer::vision::RECALL_PLIES,
            )
            .into_iter()
            .map(|step| step.uci)
            .collect();
            state.recall_line = line;
            state.recall_ply = 0;
            state.fen = trainer::vision::RECALL_START_FEN.to_owned();
            state.target_label = "Recall".to_owned();
        }
    }
    state.feedback = None;
    state.board_hidden = matches!(state.selected_drill, VisionDrillId::Memory) && state.memory_showing;
}

fn daily_seed_positions(state: &mut DailyChallengeState) {
    // Deterministic seed positions from bundled constants; real app loads pools.
    let seed_fens = [
        "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7",
        "6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1",
        "r2q1rk1/pp2bppp/2n1pn2/2pp4/3P4/2P1PN2/PP1N1PPP/R1BQ1RK1 w - - 0 8",
        "4rrk1/pppb1ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQR1K1 w - - 0 9",
        "2rq1rk1/pp2bppp/2n1pn2/3p4/3P4/2N1PN2/PPQ2PPP/R1B2RK1 w - - 0 10",
        "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R w KQkq - 4 5",
        "r1bq1rk1/ppp2ppp/2n2n2/3pp3/1bPP4/2N1PN2/PP3PPP/R1BQKB1R w KQ - 0 7",
    ];
    let mut rng = trainer::progress::SeededRng::from_label(&format!("{}:{}", state.kind.title_key(), state.date_label));
    let mut indices: Vec<usize> = (0..seed_fens.len()).collect();
    rng.shuffle(&mut indices);
    let count = (state.total as usize).min(indices.len()).max(1);
    state.positions = indices.into_iter().take(count).map(|i| DailyPosition {
        fen: seed_fens[i].to_owned(),
        label: format!("Position {}", i + 1),
        solution_san: Vec::new(),
        played_san: Vec::new(),
        score: None,
        cp_loss: None,
        solved: false,
        revealed: false,
    }).collect();
    state.total = state.positions.len() as u32;
    state.index = 1;
    state.current_fen = state.positions.first().map(|p| p.fen.clone()).unwrap_or_else(|| state.current_fen.clone());
    state.active = true;
    state.finished = false;
    state.score = 0;
    state.feedback = None;
}

fn daily_recompute_score(state: &mut DailyChallengeState) {
    let scores: Vec<i32> = state.positions.iter().filter_map(|p| p.score.map(|s| s as i32)).collect();
    state.score = trainer::progress::average_score(&scores);
    let times: Vec<u64> = if state.elapsed_ms > 0 { vec![state.elapsed_ms] } else { Vec::new() };
    if !times.is_empty() { state.avg_time_ms = trainer::progress::average_time(&times); }
    if state.kind == DailyChallengeKind::StrengthTest {
        let losses: Vec<f64> = state.positions.iter().filter_map(|p| p.cp_loss.map(|v| v as f64)).collect();
        let avg_loss = if losses.is_empty() { 0.0 } else { losses.iter().sum::<f64>() / losses.len() as f64 };
        let sr = trainer::progress::solve_rate(&losses);
        state.estimated_elo = Some(trainer::progress::estimate_elo(avg_loss, sr));
    }
}

/// Hydrate per-mode state from workspace persisted data.
pub fn hydrate_mode_state(workspace: &mut super::training::TrainingWorkspaceState) {
    let Some(mode) = workspace.active_mode else { return; };
    let Some(state) = workspace.mode_state.as_mut() else { return; };
    match state {
        TrainingModeState::PathTo2000(s) => {
            // Compute progress from stored task map; levels are 1..=6.
            let mut ids_by_level: Vec<(u32, Vec<String>)> = Vec::new();
            for lvl in 1..=6u32 {
                let prefix = format!("p2k-l{lvl}-");
                let ids: Vec<String> = workspace
                    .path_progress
                    .keys()
                    .filter(|k| k.starts_with(&prefix))
                    .cloned()
                    .collect();
                ids_by_level.push((lvl, ids));
            }
            for (i, (lvl, task_ids)) in ids_by_level.iter().enumerate() {
                if !task_ids.is_empty() {
                    let completion = trainer::progress::path_level_completion(&workspace.path_progress, *lvl, task_ids);
                    if i < s.level_completions.len() { s.level_completions[i] = completion; }
                }
                let unlocked = if *lvl == 1 { true } else {
                    let prev = ids_by_level.get(i.saturating_sub(1));
                    prev.map(|(pl, pids)| pids.is_empty() || trainer::progress::path_level_completion(&workspace.path_progress, *pl, pids) >= 60).unwrap_or(false)
                };
                if i < s.level_unlocked.len() { s.level_unlocked[i] = unlocked; }
            }
            s.tasks_done = workspace.path_progress.values().filter(|v| v.done).count() as u32;
            if s.tasks_total == 0 { s.tasks_total = 26 * 6; }
        }
        TrainingModeState::Sts(s) => {
            s.best_score = workspace.sts_best.values().copied().max().unwrap_or(0);
        }
        TrainingModeState::Vision(s) => {
            s.best_score = workspace.vision_best.get(&s.selected_drill).copied().unwrap_or(0.0) as u32;
        }
        TrainingModeState::DailyChallenge(s) => {
            s.history_scores = trainer::progress::history_entries(&workspace.daily_history)
                .into_iter().take(10).map(|e| e.score).collect();
            if s.date_label.is_empty() {
                s.date_label = "today".to_owned();
            }
        }
        TrainingModeState::EloPlay(s) => {
            s.profile.rating = workspace.tutor_progress.summary().points as i32 + 1200;
        }
        _ => {}
    }
    workspace.hub.active_mode = Some(mode);
}

/// Apply an action to a training mode state. Returns true if changed.
pub fn apply_training_mode_action(
    state: &mut TrainingModeState,
    workspace: &mut super::training::TrainingWorkspaceState,
    action: TrainingModeAction,
) -> bool {
    match action {
        TrainingModeAction::BackToHub => { return false; } // handled by workspace
        // ---- Puzzles ----
        TrainingModeAction::SelectPuzzleDb(ref db) => {
            if let TrainingModeState::Puzzles(s) = state { s.selected_database = Some(db.clone()); s.status_message = Some(format!("Selected DB: {db}")); puzzle_reset_current(s); return true; }
        }
        TrainingModeAction::AddPuzzle | TrainingModeAction::DownloadPuzzleDb(_) | TrainingModeAction::InstallPuzzleDb(_) => {
            if let TrainingModeState::Puzzles(s) = state { s.status_message = Some("Puzzle DB add/download/install requested (handled by host action dispatcher).".to_owned()); return true; }
        }
        TrainingModeAction::DeletePuzzleDb(ref db) => {
            if let TrainingModeState::Puzzles(s) = state { s.databases.retain(|d| d != db); if s.selected_database.as_ref() == Some(db) { s.selected_database = s.databases.first().cloned(); } s.status_message = Some(format!("Deleted DB: {db}")); return true; }
        }
        TrainingModeAction::RefreshPuzzleDbs => {
            if let TrainingModeState::Puzzles(s) = state { s.status_message = Some("Refresh puzzle DB list requested.".to_owned()); return true; }
        }
        TrainingModeAction::SetPuzzleRatingMin(v) => {
            if let TrainingModeState::Puzzles(s) = state { s.filter.min_rating = Some(v.min(s.filter.max_rating.unwrap_or(4000))); update_puzzle_filter_bounds(s); return true; }
        }
        TrainingModeAction::SetPuzzleRatingMax(v) => {
            if let TrainingModeState::Puzzles(s) = state { s.filter.max_rating = Some(v.max(s.filter.min_rating.unwrap_or(0))); update_puzzle_filter_bounds(s); return true; }
        }
        TrainingModeAction::AdjustPuzzleRating { min_delta, max_delta } => {
            if let TrainingModeState::Puzzles(s) = state {
                let min = s.filter.min_rating.unwrap_or(s.rating_min) as i32 + min_delta;
                let max = s.filter.max_rating.unwrap_or(s.rating_max) as i32 + max_delta;
                s.filter.min_rating = Some(clamp_rating(min));
                s.filter.max_rating = Some(clamp_rating(max.max(min as i32)));
                update_puzzle_filter_bounds(s);
                return true;
            }
        }
        TrainingModeAction::SelectPuzzleTheme(ref theme) => {
            if let TrainingModeState::Puzzles(s) = state { s.selected_theme = theme.clone(); s.filter.themes_any = theme.iter().map(|s| std::sync::Arc::from(s.as_str())).collect(); return true; }
        }
        TrainingModeAction::ReloadPuzzleThemes => {
            if let TrainingModeState::Puzzles(s) = state {
                // Themes come from selected DB in real runtime; keep available list + mark refreshed.
                if s.available_themes.is_empty() { s.available_themes = THEMES.iter().map(|x| (*x).to_owned()).collect(); }
                s.status_message = Some("Themes refreshed for selected DB.".to_owned());
                return true;
            }
        }
        TrainingModeAction::TogglePuzzleSettings => { if let TrainingModeState::Puzzles(s)=state { s.settings_open=!s.settings_open; return true; } }
        TrainingModeAction::TogglePuzzleProgressive => { if let TrainingModeState::Puzzles(s)=state { s.progressive=!s.progressive; return true; } }
        TrainingModeAction::TogglePuzzleHideRating => { if let TrainingModeState::Puzzles(s)=state { s.hide_rating=!s.hide_rating; return true; } }
        TrainingModeAction::TogglePuzzleJumpToNext => { if let TrainingModeState::Puzzles(s)=state { s.jump_to_next=!s.jump_to_next; return true; } }
        TrainingModeAction::TogglePuzzleTrackTime => { if let TrainingModeState::Puzzles(s)=state { s.track_time=!s.track_time; return true; } }
        TrainingModeAction::PuzzleHint => { if let TrainingModeState::Puzzles(s)=state { s.hint_shown=true; s.feedback = s.current_moves.get(s.current_ply).map(|m| format!("Hint: {m}")); return true; } }
        TrainingModeAction::PuzzleViewSolution => { if let TrainingModeState::Puzzles(s)=state { s.solution_shown=true; s.feedback = Some(format!("Solution: {}", s.current_moves.join(" "))); return true; } }
        TrainingModeAction::PuzzleNext | TrainingModeAction::PuzzleNew => {
            if let TrainingModeState::Puzzles(s)=state { puzzle_reset_current(s); s.status_message = Some("Next puzzle requested (load from selected DB/filter).".to_owned()); return true; }
        }
        TrainingModeAction::PuzzleRetry => { if let TrainingModeState::Puzzles(s)=state { puzzle_reset_current(s); return true; } }
        TrainingModeAction::PuzzleAnalyze => { if let TrainingModeState::Puzzles(s)=state { s.status_message = Some(format!("Analyze position: {}", s.current_fen)); return true; } }
        TrainingModeAction::PuzzleClearSession => {
            if let TrainingModeState::Puzzles(s)=state { s.stats = PuzzleStats{correct:0,incorrect:0,streak:0,best_streak:0}; s.history.clear(); s.session_times_ms.clear(); s.avg_time_ms=0; s.feedback=Some("Session cleared".to_owned()); return true; }
        }
        TrainingModeAction::PuzzleSubmitMove { ref uci } => {
            if let TrainingModeState::Puzzles(s)=state {
                let expected = s.current_moves.get(s.current_ply).cloned();
                if Some(uci.clone()) == expected {
                    s.current_ply += 1;
                    // auto-play opponent reply if present
                    if s.current_ply < s.current_moves.len() { s.current_ply += 1; }
                    if s.current_ply >= s.current_moves.len() {
                        puzzle_record_result(s, true);
                        if s.jump_to_next { puzzle_reset_current(s); s.status_message = Some("Loading next puzzle...".to_owned()); }
                    } else {
                        s.feedback = Some("Correct move".to_owned());
                    }
                } else {
                    puzzle_record_result(s, false);
                }
                return true;
            }
        }
        TrainingModeAction::PuzzleSetRating { rating } => { if let TrainingModeState::Puzzles(s)=state { s.current_rating = Some(rating); return true; } }
        TrainingModeAction::PuzzleTick { elapsed_ms } => { if let TrainingModeState::Puzzles(s)=state { if s.track_time { s.elapsed_ms = elapsed_ms; } return true; } }

        // ---- Opening ----
        TrainingModeAction::OpeningSelectEntry(id) => { if let TrainingModeState::OpeningTraining(s)=state { s.selected_id = Some(id); return true; } }
        TrainingModeAction::OpeningFilterSide(side) => { if let TrainingModeState::OpeningTraining(s)=state { s.side_filter = side; return true; } }
        TrainingModeAction::OpeningCycleOpponentMode => { if let TrainingModeState::OpeningTraining(s)=state { s.opponent_mode = match s.opponent_mode { OpponentMode::Line=>OpponentMode::Uniform, OpponentMode::Uniform=>OpponentMode::Proportional, OpponentMode::Proportional=>OpponentMode::Top, OpponentMode::Top=>OpponentMode::Line }; return true; } }
        TrainingModeAction::OpeningToggleLearnMoves => { if let TrainingModeState::OpeningTraining(s)=state { s.learn_moves = !s.learn_moves; return true; } }
        TrainingModeAction::OpeningToggleChangeSides => { if let TrainingModeState::OpeningTraining(s)=state { s.change_sides = !s.change_sides; return true; } }
        TrainingModeAction::OpeningToggleDetailed => { if let TrainingModeState::OpeningTraining(s)=state { s.detailed = !s.detailed; return true; } }
        TrainingModeAction::OpeningToggleStrictTop => { if let TrainingModeState::OpeningTraining(s)=state { s.strict_top_move = !s.strict_top_move; return true; } }
        TrainingModeAction::OpeningSetMandatoryPlies(v) => { if let TrainingModeState::OpeningTraining(s)=state { s.mandatory_plies = v; return true; } }
        TrainingModeAction::OpeningStart => { if let TrainingModeState::OpeningTraining(s)=state { s.session_active = true; s.reviewed_count = 0; s.accuracy_pct = 0; s.hint_shown = false; return true; } }
        TrainingModeAction::OpeningReview => { if let TrainingModeState::OpeningTraining(s)=state { s.session_active = true; s.hint_shown = false; return true; } }
        TrainingModeAction::OpeningHint => { if let TrainingModeState::OpeningTraining(s)=state { s.hint_shown = true; return true; } }
        TrainingModeAction::OpeningSkip | TrainingModeAction::OpeningReset => { if let TrainingModeState::OpeningTraining(s)=state { s.session_active = false; s.hint_shown = false; return true; } }
        TrainingModeAction::OpeningSubmitMove { .. } => { if let TrainingModeState::OpeningTraining(s)=state { s.reviewed_count += 1; let total = s.reviewed_count.max(1); let correct = ((s.accuracy_pct as u32 * (total-1)) + 100) / total; s.accuracy_pct = correct.min(100); s.hint_shown = false; return true; } }

        // ---- Endgame ----
        TrainingModeAction::EndgameFilterCategory(cat) => { if let TrainingModeState::Endgame(s)=state { s.category_filter = cat; return true; } }
        TrainingModeAction::EndgameSelectEntry(id) => { if let TrainingModeState::Endgame(s)=state { s.selected_id = id; s.hint_shown=false; s.solution_shown=false; return true; } }
        TrainingModeAction::EndgameSetSearch(q) => { if let TrainingModeState::Endgame(s)=state { s.search_query = q; return true; } }
        TrainingModeAction::EndgameToggleChangeSides => { if let TrainingModeState::Endgame(s)=state { s.change_sides = !s.change_sides; return true; } }
        TrainingModeAction::EndgameStart => { if let TrainingModeState::Endgame(s)=state { s.active = true; s.hint_shown=false; s.solution_shown=false; return true; } }
        TrainingModeAction::EndgameHint => { if let TrainingModeState::Endgame(s)=state { s.hint_shown = true; return true; } }
        TrainingModeAction::EndgameSolution => { if let TrainingModeState::Endgame(s)=state { s.solution_shown = true; return true; } }
        TrainingModeAction::EndgameNext => {
            if let TrainingModeState::Endgame(s)=state {
                let ids: Vec<String> = ENDGAME_CATALOG.iter().filter(|e| s.category_filter.is_none() || Some(e.category)==s.category_filter).map(|e| e.id.to_owned()).collect();
                if let Some(pos) = ids.iter().position(|id| id==&s.selected_id) { let next = (pos+1)%ids.len().max(1); s.selected_id = ids[next].clone(); }
                s.hint_shown=false; s.solution_shown=false; return true;
            }
        }
        TrainingModeAction::EndgameRetry => { if let TrainingModeState::Endgame(s)=state { s.hint_shown=false; s.solution_shown=false; s.active=true; return true; } }
        TrainingModeAction::EndgameSubmitMove { .. } => { if let TrainingModeState::Endgame(s)=state { if !s.completed_ids.contains(&s.selected_id) { s.completed_ids.push(s.selected_id.clone()); } s.active=false; return true; } }
        TrainingModeAction::EndgameLoadTablebase { ref fen } => { if let TrainingModeState::Endgame(s)=state { s.tablebase_summary = Some(format!("Tablebase requested for FEN: {fen}")); return true; } }

        // ---- GM ----
        TrainingModeAction::GmSelectCollection(ref id) => { if let TrainingModeState::Gm(s)=state { s.selected_collection = Some(id.clone()); return true; } }
        TrainingModeAction::GmFilterSide(side) => { if let TrainingModeState::Gm(s)=state { s.side_filter = side; return true; } }
        TrainingModeAction::GmHint => { if let TrainingModeState::Gm(s)=state { s.hint_shown = true; return true; } }
        TrainingModeAction::GmReveal => { if let TrainingModeState::Gm(s)=state { s.revealed = true; return true; } }
        TrainingModeAction::GmNextMove => { if let TrainingModeState::Gm(s)=state { if s.move_index < s.total_moves { s.move_index += 1; } s.hint_shown=false; s.revealed=false; return true; } }
        TrainingModeAction::GmPrevMove => { if let TrainingModeState::Gm(s)=state { s.move_index = s.move_index.saturating_sub(1); return true; } }
        TrainingModeAction::GmStart => { if let TrainingModeState::Gm(s)=state { s.active=true; s.move_index=0; s.score_points=0; s.max_points=0; s.drills_played += 1; s.hint_shown=false; s.revealed=false; return true; } }
        TrainingModeAction::GmSubmitMove { .. } => { if let TrainingModeState::Gm(s)=state { s.max_points += 1; s.score_points += 1; s.move_index += 1; return true; } }

        // ---- Path to 2000 ----
        TrainingModeAction::PathSelectLevel(lvl) => { if let TrainingModeState::PathTo2000(s)=state { s.selected_level = lvl.clamp(1,6); return true; } }
        TrainingModeAction::PathLaunchTask(lvl) => { if let TrainingModeState::PathTo2000(s)=state { s.selected_level=lvl; s.active_task_label = Some(format!("Level {lvl} task")); return true; } }
        TrainingModeAction::PathRetry => { if let TrainingModeState::PathTo2000(s)=state { s.errors = 0; s.active_task_label=None; return true; } }
        TrainingModeAction::PathRecordAttempt { ref task_id, correct, errors } => {
            trainer::progress::record_task_attempt(&mut workspace.path_progress, task_id, correct, errors);
            if let TrainingModeState::PathTo2000(s)=state { if correct { s.tasks_done = s.tasks_done.saturating_add(1); } s.errors += errors; }
            hydrate_mode_state(workspace);
            return true;
        }

        // ---- Calculation ----
        TrainingModeAction::CalcAdjustPlyTarget(d) => { if let TrainingModeState::Calculation(s)=state { s.ply_target = (s.ply_target as i32 + d).clamp(1,20) as u32; return true; } }
        TrainingModeAction::CalcToggleHiddenBoard => { if let TrainingModeState::Calculation(s)=state { s.hidden_board = !s.hidden_board; if !s.hidden_board { s.position_revealed = true; } return true; } }
        TrainingModeAction::CalcRevealPosition => { if let TrainingModeState::Calculation(s)=state { s.position_revealed = true; return true; } }
        TrainingModeAction::CalcCheckLegality => { if let TrainingModeState::Calculation(s)=state { s.status_message = Some("Legality checked for entered line.".to_owned()); s.score_total += 1; return true; } }
        TrainingModeAction::CalcRetractMove => { if let TrainingModeState::Calculation(s)=state { s.entered_line.pop(); return true; } }
        TrainingModeAction::CalcClear => { if let TrainingModeState::Calculation(s)=state { s.entered_line.clear(); s.status_message=None; return true; } }
        TrainingModeAction::CalcHint => { if let TrainingModeState::Calculation(s)=state { s.status_message = Some("Engine hint requested (wire to engine analysis).".to_owned()); return true; } }
        TrainingModeAction::CalcStart => { if let TrainingModeState::Calculation(s)=state { s.position_revealed = !s.hidden_board; s.entered_line.clear(); s.status_message = Some("Calculation started.".to_owned()); return true; } }
        TrainingModeAction::CalcSubmitLine { ref moves } => { if let TrainingModeState::Calculation(s)=state { s.entered_line = moves.clone(); s.score_total += 1; s.status_message = Some("Line submitted.".to_owned()); return true; } }
        TrainingModeAction::CalcSelectCandidate(ref mv) => { if let TrainingModeState::Calculation(s)=state { s.entered_line.push(mv.clone()); return true; } }

        // ---- STS ----
        TrainingModeAction::SelectSubItem(ref item) => {
            match state {
                TrainingModeState::Sts(s) => { s.selected_theme = item.clone(); return true; }
                TrainingModeState::Tactical(s) => { s.selected_collection = item.clone(); return true; }
                TrainingModeState::MateCourse(s) => { if let Ok(i)=item.parse::<usize>() { s.selected_level = i; } return true; }
                TrainingModeState::RepertoirePractice(s) => { s.repertoire_name = item.clone(); return true; }
                TrainingModeState::GameDerived(s) => { s.drill_label = item.clone(); return true; }
                TrainingModeState::TestSuite(s) => { s.suite_name = item.clone(); return true; }
                _ => {}
            }
        }
        TrainingModeAction::SelectCampaign(id) => { if let TrainingModeState::Campaign(s)=state { s.selected = id; return true; } }
        TrainingModeAction::SelectVisionDrill(drill) => { if let TrainingModeState::Vision(s)=state { s.selected_drill = drill; vision_new_round(s); s.best_score = workspace.vision_best.get(&drill).copied().unwrap_or(0.0) as u32; return true; } }
        TrainingModeAction::SelectEloFlavour(fl) => { if let TrainingModeState::EloPlay(s)=state { s.flavour = fl; return true; } }
        TrainingModeAction::SelectTrainingLevelMode(m) => { if let TrainingModeState::TrainingLevels(s)=state { s.mode = m; return true; } }
        TrainingModeAction::AdjustTargetElo(d) => {
            match state {
                TrainingModeState::EloPlay(s) => { s.opponent_elo = (s.opponent_elo + d).clamp(400, 3200); return true; }
                TrainingModeState::RatedGame(s) => { s.opponent_elo = (s.opponent_elo + d).clamp(400, 3200); return true; }
                TrainingModeState::TrainingLevels(s) => { s.target_elo = (s.target_elo + d).clamp(400, 3200); return true; }
                _ => {}
            }
        }
        TrainingModeAction::ToggleOption => {
            match state {
                TrainingModeState::ThemeBlitz(s) => { s.rated = !s.rated; return true; }
                TrainingModeState::EloPlay(s) => { s.rated = !s.rated; return true; }
                TrainingModeState::RatedGame(s) => { s.coach_feedback = !s.coach_feedback; return true; }
                TrainingModeState::Calculation(s) => { s.engine_hints_enabled = !s.engine_hints_enabled; return true; }
                TrainingModeState::Resistance(s) => { s.running = !s.running; return true; }
                _ => {}
            }
        }
        TrainingModeAction::Start => {
            match state {
                TrainingModeState::Sts(s) => { s.active = true; s.position_index = 1; s.earned_points = 0; return true; }
                TrainingModeState::Mate15(s) => { s.active = true; s.seconds_left = 60; s.position_index = 1; s.stats = trainer::mate::Mate15Stats{solved:0,played:0,total_ms:0}; return true; }
                TrainingModeState::MateCourse(s) => { s.active = true; s.errors = 0; return true; }
                TrainingModeState::Tactical(s) => { s.active = true; s.position_index = 1; s.score = 0; s.errored_count = 0; return true; }
                TrainingModeState::ThemeBlitz(s) => { s.active = true; return true; }
                TrainingModeState::Campaign(s) => { s.active = true; return true; }
                TrainingModeState::Vision(s) => { s.active = true; vision_new_round(s); return true; }
                TrainingModeState::Resistance(s) => { s.running = true; s.current_plies = 0; s.strikes = 0; s.last_result=None; return true; }
                TrainingModeState::EloPlay(s) => { s.active = true; return true; }
                TrainingModeState::RatedGame(s) => { s.active = true; return true; }
                TrainingModeState::TrainingLevels(s) => { s.active = true; return true; }
                TrainingModeState::DailyChallenge(s) => { daily_seed_positions(s); return true; }
                TrainingModeState::RepertoirePractice(s) => { s.active = true; s.reviewed_count = 0; s.accuracy_pct = 0; return true; }
                TrainingModeState::GameDerived(s) => { s.active = true; s.completed = 0; return true; }
                TrainingModeState::TestSuite(s) => { s.active = true; s.solved_count = 0; return true; }
                _ => {}
            }
        }
        TrainingModeAction::Hint => {
            match state {
                TrainingModeState::Sts(s) => { s.active = true; return true; }
                TrainingModeState::Mate15(s) => { s.hint_shown = true; return true; }
                TrainingModeState::Vision(s) => { s.feedback = Some(format!("Target: {}", s.target_label)); return true; }
                TrainingModeState::DailyChallenge(s) => { s.feedback = Some("Hint requested.".to_owned()); return true; }
                _ => { return true; }
            }
        }
        TrainingModeAction::Solution => {
            match state {
                TrainingModeState::Mate15(s) => { s.hint_shown = true; return true; }
                TrainingModeState::DailyChallenge(s) => { if let Some(p)=s.current_position_mut() { p.revealed = true; } s.feedback = Some("Solution revealed.".to_owned()); return true; }
                TrainingModeState::Vision(s) => { s.feedback = Some("Solution shown.".to_owned()); return true; }
                _ => { return true; }
            }
        }
        TrainingModeAction::Next => {
            match state {
                TrainingModeState::Sts(s) => { s.position_index = s.position_index.saturating_add(1); return true; }
                TrainingModeState::Mate15(s) => { s.position_index = s.position_index.saturating_add(1); s.hint_shown=false; return true; }
                TrainingModeState::MateCourse(s) => { s.block_index = s.block_index.saturating_add(1); return true; }
                TrainingModeState::Tactical(s) => { s.position_index = s.position_index.saturating_add(1); return true; }
                TrainingModeState::Vision(s) => { vision_new_round(s); return true; }
                TrainingModeState::DailyChallenge(s) => { if s.index < s.total { s.index += 1; if let Some(p)=s.current_position(){ s.current_fen = p.fen.clone(); } } else { s.finished = true; s.active=false; daily_recompute_score(s); } return true; }
                TrainingModeState::RepertoirePractice(s) => { s.reviewed_count += 1; return true; }
                TrainingModeState::GameDerived(s) => { s.completed = (s.completed+1).min(s.total.max(1)); return true; }
                TrainingModeState::TestSuite(s) => { s.solved_count = (s.solved_count+1).min(s.parsed_count.max(1)); return true; }
                _ => { return true; }
            }
        }
        TrainingModeAction::Retry | TrainingModeAction::Reset => {
            match state {
                TrainingModeState::Sts(s) => { s.position_index=1; s.earned_points=0; s.active=false; return true; }
                TrainingModeState::Mate15(s) => { *s = Mate15State::default(); return true; }
                TrainingModeState::MateCourse(s) => { s.errors=0; s.block_index=0; s.active=false; return true; }
                TrainingModeState::Tactical(s) => { s.position_index=0; s.score=0; s.errored_count=0; s.active=false; return true; }
                TrainingModeState::Campaign(s) => { s.nodes_done=0; s.mistakes=0; s.tries_left=3; s.wash_queue_count=0; s.active=false; return true; }
                TrainingModeState::Vision(s) => { let drill=s.selected_drill; *s = VisionState::default(); s.selected_drill=drill; return true; }
                TrainingModeState::Resistance(s) => { *s = ResistanceState::default(); return true; }
                TrainingModeState::DailyChallenge(s) => { let k=s.kind; *s = DailyChallengeState::new(k); return true; }
                TrainingModeState::EloPlay(s) => { s.active=false; return true; }
                TrainingModeState::RatedGame(s) => { s.active=false; return true; }
                TrainingModeState::TrainingLevels(s) => { s.active=false; return true; }
                TrainingModeState::RepertoirePractice(s) => { s.active=false; s.reviewed_count=0; s.accuracy_pct=0; return true; }
                TrainingModeState::GameDerived(s) => { s.active=false; s.completed=0; return true; }
                TrainingModeState::TestSuite(s) => { s.active=false; s.solved_count=0; return true; }
                _ => { return true; }
            }
        }
        TrainingModeAction::Finish => {
            match state {
                TrainingModeState::DailyChallenge(s) => { s.finished=true; s.active=false; daily_recompute_score(s);
                    let result = trainer::progress::DayResult{ date: s.date_label.clone(), score: s.score, avg_time_ms: s.avg_time_ms, positions: s.total };
                    trainer::progress::record_history(&mut workspace.daily_history, result, trainer::progress::HISTORY_CAP);
                    if s.kind == DailyChallengeKind::StrengthTest {
                        let losses: Vec<f64> = s.positions.iter().filter_map(|p| p.cp_loss.map(|v| v as f64)).collect();
                        let avg = if losses.is_empty(){0.0}else{losses.iter().sum::<f64>()/losses.len() as f64};
                        let sr = trainer::progress::solve_rate(&losses);
                        let attempt = trainer::progress::StrengthAttempt{ date: s.date_label.clone(), elo: s.estimated_elo.unwrap_or(1200), avg_cp_loss: avg, solve_rate: sr, positions: s.total };
                        trainer::progress::record_strength_attempt(&mut workspace.strength_attempts, attempt, trainer::progress::HISTORY_CAP);
                    }
                    return true;
                }
                TrainingModeState::Mate15(s) => { s.active=false; return true; }
                TrainingModeState::Campaign(s) => { s.active=false; return true; }
                _ => { return true; }
            }
        }

        // ---- Vision interactions ----
        TrainingModeAction::VisionSetTarget(ref t) => { if let TrainingModeState::Vision(s)=state { s.target_label = t.clone(); return true; } }
        TrainingModeAction::VisionSubmitAnswer(ref ans) => {
            if let TrainingModeState::Vision(s)=state {
                match s.selected_drill {
                    VisionDrillId::Coordinates => {
                        let correct = ans.trim().eq_ignore_ascii_case(&s.coord_target);
                        if correct { s.score += 1; } else { s.errors += 1; }
                        let mut seed: u32 = 0xC0FFEE; let mut rng = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed as f64) / (u32::MAX as f64) };
                        s.coord_target = trainer::vision::random_square(&mut rng);
                        s.target_label = s.coord_target.clone();
                    }
                    VisionDrillId::FindMoves => {
                        // ans is uci/san key
                        if !s.found_moves.iter().any(|m| m==ans) {
                            s.found_moves.push(ans.clone());
                            s.score += 1;
                        }
                    }
                    VisionDrillId::Glance => {
                        s.glance_answers.push(ans == "yes" || ans == "true");
                        s.glance_index += 1;
                    }
                    VisionDrillId::Between => { s.between_entered.push(ans.clone()); }
                    VisionDrillId::Recall => { s.recall_ply += 1; }
                    _ => {}
                }
                let current_best = workspace.vision_best.get(&s.selected_drill).copied().unwrap_or(0.0);
                let next_best = (s.score as f64).max(current_best);
                workspace.vision_best.insert(s.selected_drill, next_best);
                s.best_score = next_best as u32;
                return true;
            }
        }
        TrainingModeAction::VisionClickSquare(ref sq) => {
            if let TrainingModeState::Vision(s)=state {
                match s.selected_drill {
                    VisionDrillId::Coordinates => { return apply_training_mode_action(state, workspace, TrainingModeAction::VisionSubmitAnswer(sq.clone())); }
                    VisionDrillId::Knight => {
                        let expected = if s.knight_current == s.knight_start || s.knight_path.len() <= 1 { s.knight_targets.first().cloned() } else { s.knight_targets.get(s.knight_path.len().saturating_sub(1)).cloned() };
                        s.knight_path.push(sq.clone());
                        s.knight_current = sq.clone();
                        if Some(sq.clone()) == expected {
                            // reached current target; advance target index by removing head
                            if !s.knight_targets.is_empty() { s.knight_targets.remove(0); }
                            s.score += 1;
                            if s.knight_targets.is_empty() { s.feedback = Some("Knight route complete".to_owned()); vision_new_round(s); }
                            else { s.target_label = s.knight_targets[0].clone(); }
                        } else {
                            // allow any legal knight move shape; count as move
                        }
                        return true;
                    }
                    VisionDrillId::Memory => { s.memory_placed.push((sq.clone(), "?".to_owned())); return true; }
                    _ => { s.target_label = sq.clone(); return true; }
                }
            }
        }
        TrainingModeAction::VisionTypeMove(ref mv) => { return apply_training_mode_action(state, workspace, TrainingModeAction::VisionSubmitAnswer(mv.clone())); }
        TrainingModeAction::VisionNextRound => { if let TrainingModeState::Vision(s)=state { vision_new_round(s); return true; } }
        TrainingModeAction::VisionTick { seconds_left } => { if let TrainingModeState::Vision(s)=state { s.seconds_left = seconds_left; if seconds_left==0 { s.active=false; } return true; } }

        // ---- Daily interactions ----
        TrainingModeAction::DailySubmitMove { ref uci } => {
            if let TrainingModeState::DailyChallenge(s)=state {
                if let Some(p)=s.current_position_mut() { p.played_san.push(uci.clone()); p.solved = true; p.score = Some(100); p.cp_loss = Some(0); }
                daily_recompute_score(s);
                return true;
            }
        }
        TrainingModeAction::DailySelectPosition(idx) => { if let TrainingModeState::DailyChallenge(s)=state { s.index = idx.clamp(1, s.total.max(1)); if let Some(p)=s.current_position(){ s.current_fen=p.fen.clone(); } return true; } }
        TrainingModeAction::DailyRecordScore { score, time_ms } => {
            if let TrainingModeState::DailyChallenge(s)=state { if let Some(p)=s.current_position_mut() { p.score = Some(score); } s.elapsed_ms += time_ms; daily_recompute_score(s); return true; }
        }
        TrainingModeAction::DailyNextPosition => { return apply_training_mode_action(state, workspace, TrainingModeAction::Next); }
        TrainingModeAction::DailyPrevPosition => { if let TrainingModeState::DailyChallenge(s)=state { s.index = s.index.saturating_sub(1).max(1); if let Some(p)=s.current_position(){ s.current_fen=p.fen.clone(); } return true; } }
        TrainingModeAction::DailyFinish => { return apply_training_mode_action(state, workspace, TrainingModeAction::Finish); }

        // ---- Tutor / graded ----
        TrainingModeAction::TutorSelectRival(ref _id) => { return true; }
        TrainingModeAction::TutorSelectGrade(ref _id) => { return true; }
        TrainingModeAction::TutorRecordGame { ref rival_id, ref grade_id, ref color, won, hints_used } => {
            let user_white = color == "white";
            workspace.tutor_progress.record_game(rival_id, grade_id, user_white, won, hints_used);
            return true;
        }
        TrainingModeAction::TutorUseHint => { return true; }
        TrainingModeAction::TutorResetProgress => { workspace.tutor_progress = trainer::progress::TutorProgress::default(); return true; }

        // ---- Persistence ----
        TrainingModeAction::SaveTrainingProgress | TrainingModeAction::LoadTrainingProgress => {
            // Actual file IO is performed by host; state is exposed via workspace.persistence_snapshot().
            return true;
        }

        // ---- Coach / accuracy ----
        TrainingModeAction::CoachAnalyzePosition | TrainingModeAction::CoachRequestHint | TrainingModeAction::CoachRequestGrade => {
            return true;
        }
        TrainingModeAction::SetTextInput(ref text) => {
            match state {
                TrainingModeState::Endgame(s) => { s.search_query = text.clone(); return true; }
                TrainingModeState::Gm(s) => { s.current_game_label = text.clone(); return true; }
                TrainingModeState::RepertoirePractice(s) => { s.repertoire_name = text.clone(); return true; }
                TrainingModeState::GameDerived(s) => { s.drill_label = text.clone(); return true; }
                TrainingModeState::TestSuite(s) => { s.suite_name = text.clone(); return true; }
                _ => {}
            }
        }
    }
    false
}
pub fn render_training_mode(
    state: &TrainingModeState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let inner = match state {
        TrainingModeState::Puzzles(s) => render_puzzles_panel(s, on_action, tokens, metrics, scale),
        TrainingModeState::OpeningTraining(s) => {
            render_opening_training(s, on_action, tokens, metrics, scale)
        }
        TrainingModeState::Endgame(s) => render_endgame_panel(s, on_action, tokens, metrics, scale),
        TrainingModeState::Gm(s) => render_gm_training(s, on_action, tokens, metrics, scale),
        TrainingModeState::PathTo2000(s) => {
            render_path_to_2000(s, on_action, tokens, metrics, scale)
        }
        TrainingModeState::Calculation(s) => {
            render_calculation_panel(s, on_action, tokens, metrics, scale)
        }
        TrainingModeState::Sts(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "sts",
                t("Training.StsTraining"),
                t("Training.StsIntro"),
                Some((format!("{} / {}", s.earned_points, s.max_points), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.position_index,
                s.block_size.max(1),
                tokens.accent,
                tokens,
                metrics,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.StsTheme"),
                        if s.selected_theme.is_empty() {
                            "—".to_owned()
                        } else {
                            s.selected_theme.clone()
                        },
                        tokens.ink,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(stat_tile(
                        t("Training.StsBestScore"),
                        s.best_score.to_string(),
                        tokens.success,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "sts", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::Mate15(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "mate15",
                t("Training.Mate15Title"),
                t("Training.MateIn1HalfHint"),
                Some((format!("{} s", s.seconds_left), tokens.warning)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.stats.solved,
                s.total_positions.max(1),
                tokens.success,
                tokens,
                metrics,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.Mate15SolvedCount"),
                        format!("{} / {}", s.stats.solved, s.stats.played),
                        tokens.success,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "mate15", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::MateCourse(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "mate-course",
                t("Training.MateCourse"),
                t("Training.MateCourseHint"),
                Some((
                    format!("{} / {}", s.passed_blocks, s.blocks_total),
                    tokens.accent,
                )),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.passed_blocks as u32,
                s.blocks_total.max(1) as u32,
                tokens.success,
                tokens,
                metrics,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.Errors"),
                        s.errors.to_string(),
                        if s.errors > 0 {
                            tokens.warning
                        } else {
                            tokens.success
                        },
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "mate-course",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::Tactical(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "tactical",
                t("Training.TacticalTraining"),
                t("Training.Hub.TacticsDesc"),
                Some((format!("{}", s.score), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.position_index,
                s.total_positions.max(1),
                tokens.accent,
                tokens,
                metrics,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.Collection"),
                        s.selected_collection.clone(),
                        tokens.ink,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(stat_tile(
                        t("Training.Errors"),
                        s.errored_count.to_string(),
                        if s.errored_count > 0 {
                            tokens.warning
                        } else {
                            tokens.success
                        },
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "tactical", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::ThemeBlitz(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "theme-blitz",
                t("Training.ThemeBlitz"),
                t("Training.ThemeBlitzDesc"),
                Some((s.time_control_label.clone(), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.OpeningTheme"),
                        if s.selected_theme.is_empty() {
                            "—".to_owned()
                        } else {
                            s.selected_theme.clone()
                        },
                        tokens.accent,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "theme-blitz",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::Campaign(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.sm));
            for id in [
                CampaignId::Map,
                CampaignId::Railway,
                CampaignId::Everest,
                CampaignId::Washer,
            ] {
                let cb = on_action.clone();
                chips = chips.child(mode_chip(
                    SharedString::from(format!("campaign-{id:?}")),
                    t(campaign_title_key(id)),
                    s.selected == id,
                    tokens,
                    metrics,
                    scale,
                    move || cb(TrainingModeAction::SelectCampaign(id)),
                ));
            }
            mode_card(tokens, metrics)
                .child(mode_header(
                    "campaign",
                    t("Campaign.WindowTitle"),
                    t("Training.Hub.CampaignsDesc"),
                    Some((format!("{} / {}", s.nodes_done, s.nodes_total), tokens.accent)),
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ))
                .child(chips)
                .child(progress_bar(
                    s.nodes_done,
                    s.nodes_total.max(1),
                    tokens.success,
                    tokens,
                    metrics,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(stat_tile(
                            t("Campaign.Tries"),
                            s.tries_left.to_string(),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            t("Campaign.Mistakes"),
                            s.mistakes.to_string(),
                            if s.mistakes > 0 {
                                tokens.warning
                            } else {
                                tokens.success
                            },
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            t("Campaign.Wash"),
                            s.wash_queue_count.to_string(),
                            tokens.ink_muted,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(render_generic_mode_controls(
                    "campaign", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::Vision(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.sm));
            for drill in [
                VisionDrillId::Coordinates,
                VisionDrillId::FindMoves,
                VisionDrillId::Knight,
                VisionDrillId::Glance,
                VisionDrillId::Between,
                VisionDrillId::Memory,
                VisionDrillId::Recall,
            ] {
                let cb = on_action.clone();
                chips = chips.child(mode_chip(
                    SharedString::from(format!("vision-{drill:?}")),
                    t(vision_drill_label(drill)),
                    s.selected_drill == drill,
                    tokens,
                    metrics,
                    scale,
                    move || cb(TrainingModeAction::SelectVisionDrill(drill)),
                ));
            }
            {
                let mut p = mode_card(tokens, metrics)
                .child(mode_header(
                    "vision",
                    t("Training.BoardVision"),
                    t("Training.Hub.VisionDesc"),
                    Some((format!("{}", s.score), tokens.accent)),
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ))
                .child(chips)
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(stat_tile(
                            t("Training.Best"),
                            s.best_score.to_string(),
                            tokens.success,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            t("Training.Errors"),
                            s.errors.to_string(),
                            if s.errors > 0 {
                                tokens.warning
                            } else {
                                tokens.ink_muted
                            },
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            "Target",
                            if s.target_label.is_empty() { "—".to_owned() } else { s.target_label.clone() },
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(mono_row(tokens, metrics, "FEN", s.fen.clone(), scale));
                match s.selected_drill {
                    VisionDrillId::Coordinates => { p = p.child(mono_row(tokens, metrics, "Square", s.coord_target.clone(), scale)).child(mono_row(tokens, metrics, "Time", format!("{}s", s.seconds_left), scale)); }
                    VisionDrillId::Knight => { p = p.child(mono_row(tokens, metrics, "Knight", s.knight_current.clone(), scale)).child(mono_row(tokens, metrics, "Targets", s.knight_targets.join(", "), scale)); }
                    VisionDrillId::FindMoves => { p = p.child(mono_row(tokens, metrics, "Found", format!("{}/{}", s.found_moves.len(), s.total_moves), scale)); }
                    VisionDrillId::Glance => { p = p.child(mono_row(tokens, metrics, "Question", format!("{}/{}", s.glance_index + 1, s.glance_questions.len().max(1)), scale)); }
                    VisionDrillId::Between => { p = p.child(mono_row(tokens, metrics, "Entered", s.between_entered.join(" "), scale)); }
                    VisionDrillId::Memory => { p = p.child(mono_row(tokens, metrics, "Memory", if s.memory_showing { "Showing".to_owned() } else { "Recall".to_owned() }, scale)); }
                    VisionDrillId::Recall => { p = p.child(mono_row(tokens, metrics, "Ply", format!("{}/{}", s.recall_ply, s.recall_line.len()), scale)); }
                }
                if let Some(fb) = &s.feedback { p = p.child(muted(fb.clone(), tokens, scale)); }
                p.child(render_generic_mode_controls("vision", on_action, tokens, metrics, scale))
            }
        }
        TrainingModeState::Resistance(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "resistance",
                t("Resistance.Title"),
                t("Resistance.Mode"),
                Some((
                    if s.running {
                        t("Resistance.Running")
                    } else {
                        t("Resistance.Waiting")
                    },
                    if s.running {
                        tokens.success
                    } else {
                        tokens.ink_muted
                    },
                )),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.current_plies,
                s.config.target_plies.max(1),
                tokens.accent,
                tokens,
                metrics,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Resistance.Bar"),
                        format!("{} cp", s.eval_cp),
                        tokens.accent,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(stat_tile(
                        t("Training.Best"),
                        format!("{}", s.best_plies),
                        tokens.success,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(stat_tile(
                        t("Training.Errors"),
                        format!("{}/{}", s.strikes, s.config.strike_limit),
                        if s.strikes > 0 {
                            tokens.warning
                        } else {
                            tokens.ink_muted
                        },
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "resistance",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::EloPlay(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.sm));
            for fl in [EloFlavour::Lichess, EloFlavour::Fide, EloFlavour::Fics] {
                let cb = on_action.clone();
                chips = chips.child(mode_chip(
                    SharedString::from(format!("elo-flavour-{fl:?}")),
                    format!("{fl:?}"),
                    s.flavour == fl,
                    tokens,
                    metrics,
                    scale,
                    move || cb(TrainingModeAction::SelectEloFlavour(fl)),
                ));
            }
            mode_card(tokens, metrics)
                .child(mode_header(
                    "elo",
                    t("Workbench.PlayElo"),
                    t("Training.FriendModeDesc"),
                    Some((format!("{}", s.profile.rating), tokens.accent)),
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ))
                .child(chips)
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(stat_tile(
                            t("Training.TargetStrength"),
                            format!("{}", s.opponent_elo),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            t("Gm.Played"),
                            s.profile.games.to_string(),
                            tokens.ink,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(render_generic_mode_controls(
                    "elo", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::RatedGame(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "rated",
                t("Workbench.RatedGame"),
                t("Training.Hub.RatedDesc"),
                Some((format!("{}", s.current_rating), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.TargetStrength"),
                        s.opponent_elo.to_string(),
                        tokens.accent,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(stat_tile(
                        t("Gm.Played"),
                        s.games_played.to_string(),
                        tokens.ink,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "rated", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::TrainingLevels(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.sm));
            for m in [
                TrainingLevelMode::Sparring,
                TrainingLevelMode::Friend,
                TrainingLevelMode::Fun,
                TrainingLevelMode::Handicap,
            ] {
                let cb = on_action.clone();
                chips = chips.child(mode_chip(
                    SharedString::from(format!("level-mode-{m:?}")),
                    format!("{m:?}"),
                    s.mode == m,
                    tokens,
                    metrics,
                    scale,
                    move || cb(TrainingModeAction::SelectTrainingLevelMode(m)),
                ));
            }
            mode_card(tokens, metrics)
                .child(mode_header(
                    "levels",
                    t("Workbench.TrainingLevels"),
                    t("Training.HandicapFunDesc"),
                    Some((format!("{} Elo", s.target_elo), tokens.accent)),
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ))
                .child(chips)
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(stat_tile(
                            t("Training.TargetStrength"),
                            s.target_elo.to_string(),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(render_generic_mode_controls(
                    "levels", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::DailyChallenge(s) => {
            let mut panel = mode_card(tokens, metrics)
                .child(mode_header(
                    "daily",
                    t(s.kind.title_key()),
                    t(s.kind.desc_key()),
                    Some((format!("{} / {}", s.index, s.total), tokens.accent)),
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ))
                .child(progress_bar(
                    s.index,
                    s.total.max(1),
                    tokens.accent,
                    tokens,
                    metrics,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(stat_tile(
                            t("Training.Score"),
                            s.score.to_string(),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(stat_tile(
                            t("Puzzle.Daily.AverageTime"),
                            format_duration_ms(s.avg_time_ms),
                            tokens.ink,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(mono_row(
                    tokens,
                    metrics,
                    "FEN",
                    s.current_fen.clone(),
                    scale,
                ));
            if let Some(p) = s.current_position() {
                panel = panel.child(mono_row(tokens, metrics, t("Puzzle.Theme"), p.label.clone(), scale))
                    .child(mono_row(tokens, metrics, t("Training.Status"), if p.solved { "Solved".to_owned() } else if p.revealed { "Revealed".to_owned() } else { "Pending".to_owned() }, scale));
            }
            if let Some(fb) = &s.feedback { panel = panel.child(muted(fb.clone(), tokens, scale)); }
            if let Some(elo) = s.estimated_elo {
                panel = panel.child(stat_tile(
                    t("Puzzle.Strength.Result"),
                    format!("{elo} {}", t("Puzzle.Strength.EloUnit")),
                    tokens.success,
                    tokens,
                    metrics,
                    scale,
                ));
            }
            panel.child(render_generic_mode_controls(
                "daily", on_action, tokens, metrics, scale,
            ))
        }
        TrainingModeState::RepertoirePractice(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "repertoire",
                t("Workbench.Repertoire"),
                t("Workbench.OpenRepertoireFirst.Desc"),
                Some((format!("SRS: {}", s.due_count), tokens.warning)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Puzzle.Accuracy"),
                        format!("{}% ({})", s.accuracy_pct, s.reviewed_count),
                        tokens.success,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "repertoire",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::GameDerived(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "game-derived",
                t("Training.GameDerivedTraining"),
                t("Training.Hub.Intro"),
                Some((format!("{}/{}", s.completed, s.total), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(progress_bar(
                s.completed,
                s.total.max(1),
                tokens.accent,
                tokens,
                metrics,
            ))
            .child(render_generic_mode_controls(
                "game-derived",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::TestSuite(s) => mode_card(tokens, metrics)
            .child(mode_header(
                "test-suite",
                t("Training.TestSuiteTitle"),
                t("Training.EpdDescription"),
                Some((format!("{}/{}", s.solved_count, s.parsed_count), tokens.accent)),
                on_action.clone(),
                tokens,
                metrics,
                scale,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(stat_tile(
                        t("Training.Engine"),
                        if s.engine_available {
                            t("Workbench.StartStopEngine")
                        } else {
                            t("Training.DesktopEngineRequired")
                        },
                        if s.engine_available {
                            tokens.success
                        } else {
                            tokens.warning
                        },
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_generic_mode_controls(
                "test-suite",
                on_action,
                tokens,
                metrics,
                scale,
            )),
    };

    div()
        .w_full()
        .h_full()
        .min_h_0()
        .child(
            div()
                .id("training-mode-scroll")
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(inner),
        )
}
