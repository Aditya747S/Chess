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
use super::{badge, body_text, card, label, mono_row, muted, rgba, row, section_title, t};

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
}

impl DailyChallengeState {
    pub fn new(kind: DailyChallengeKind) -> Self {
        let total = match kind {
            DailyChallengeKind::DailyTest => trainer::daily::DAILY_TEST_COUNT as u32,
            DailyChallengeKind::Challenge101 => trainer::daily::CHALLENGE_101_COUNT as u32,
            DailyChallengeKind::StrengthTest => 8,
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
        }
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
    AdjustPuzzleRating { min_delta: i32, max_delta: i32 },
    SelectPuzzleTheme(Option<String>),
    TogglePuzzleSettings,
    TogglePuzzleProgressive,
    TogglePuzzleHideRating,
    TogglePuzzleJumpToNext,
    TogglePuzzleTrackTime,
    PuzzleHint,
    PuzzleViewSolution,
    PuzzleNext,
    PuzzleClearSession,
    // Opening Training
    OpeningSelectEntry(i64),
    OpeningFilterSide(Option<GmSide>),
    OpeningCycleOpponentMode,
    OpeningToggleLearnMoves,
    OpeningToggleChangeSides,
    OpeningToggleDetailed,
    OpeningToggleStrictTop,
    OpeningStart,
    OpeningReview,
    OpeningHint,
    OpeningSkip,
    // Endgame
    EndgameFilterCategory(Option<EndgameCategory>),
    EndgameSelectEntry(String),
    EndgameToggleChangeSides,
    EndgameStart,
    EndgameHint,
    EndgameSolution,
    EndgameNext,
    // GM
    GmSelectCollection(String),
    GmFilterSide(Option<GmSide>),
    GmHint,
    GmReveal,
    GmNextMove,
    GmStart,
    // Path to 2000
    PathSelectLevel(u32),
    PathLaunchTask(u32),
    PathRetry,
    // Calculation
    CalcAdjustPlyTarget(i32),
    CalcToggleHiddenBoard,
    CalcRevealPosition,
    CalcCheckLegality,
    CalcRetractMove,
    CalcClear,
    CalcHint,
    CalcStart,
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
}

// ------------------------------------------------------------------ primitives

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
        tokens.accent_ink
    } else {
        tokens.ink
    };
    let border = if primary {
        tokens.accent_border
    } else {
        tokens.border
    };
    let hover = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.hover
    });

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .border_1()
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(ink)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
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
        tokens.border
    };
    let bg = if active {
        tokens.accent_soft
    } else {
        tokens.surface_subtle
    };
    let ink = if active {
        tokens.accent
    } else {
        tokens.ink_muted
    };
    let hover = rgba(tokens.hover);

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_1()
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .text_aero(ink)
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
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
        .gap(px(metrics.spacing.xs));
    if let Some((text, color)) = badge_text {
        right = right.child(badge(text, color, tokens, metrics, scale));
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
        .gap(px(metrics.spacing.md))
        .child(
            gpui_ui::v_flex()
                .min_w_0()
                .gap(px(metrics.spacing.xxs))
                .child(section_title(title, tokens, scale))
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
    let bar_h = metrics.spacing.sm.max(4.0);
    div()
        .w_full()
        .h(px(bar_h))
        .rounded(px(tokens.radii.xs))
        .bg_aero(tokens.surface_subtle)
        .border_1()
        .border_aero(tokens.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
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
    let indicator_bg = if checked {
        tokens.accent
    } else {
        tokens.surface_subtle
    };
    let indicator_ink = if checked {
        tokens.accent_ink
    } else {
        tokens.ink_muted
    };
    let mark = if checked { "✓" } else { " " };

    let mut text_col = gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .child(label(title_text, TextRole::Compact, scale, tokens.ink).truncate());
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
        .gap(px(metrics.spacing.sm))
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, _| on_click())
        .child(text_col)
        .child(
            div()
                .flex_none()
                .px(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.xs))
                .border_1()
                .border_aero(if checked {
                    tokens.accent_border
                } else {
                    tokens.border
                })
                .bg_aero(indicator_bg)
                .text_role(TextRole::Caption, scale)
                .text_aero(indicator_ink)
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

    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
        db_bar = db_bar.child(badge(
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
    db_bar = db_bar.child(mode_button(
        SharedString::from("puzzle-add"),
        t("Common.AddNew"),
        false,
        tokens,
        metrics,
        scale,
        move || add_cb(TrainingModeAction::AddPuzzle),
    ));
    panel = panel.child(db_bar);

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
        .child(label(
            t("Puzzle.RatingRange"),
            TextRole::Compact,
            scale,
            tokens.ink,
        ))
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
                .child(badge(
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
    panel = panel.child(rating_row);

    // Theme selector chips
    let all_theme_cb = on_action.clone();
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

    for theme in THEMES.iter().take(6) {
        let theme_name = (*theme).to_owned();
        let active = state.selected_theme.as_deref() == Some(*theme);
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
    panel = panel.child(theme_bar);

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
    panel = panel
        .child(mono_row(
            tokens,
            metrics,
            t("Puzzle.Rating"),
            rating_display,
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Puzzle.Accuracy"),
            format!("{accuracy}% ({}/{total})", state.stats.correct),
            scale,
        ));

    if state.track_time {
        panel = panel
            .child(mono_row(
                tokens,
                metrics,
                t("Puzzle.Time"),
                format_duration_ms(state.elapsed_ms),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Puzzle.AvgTime"),
                format_duration_ms(state.avg_time_ms),
                scale,
            ));
    }

    // ChallengeHistory strip
    let mut history_strip = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .items_center()
        .child(muted(t("Puzzle.Daily.History"), tokens, scale));

    for ok in state.history.iter().rev().take(12).rev() {
        history_strip = history_strip.child(badge(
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
    let clear_cb = on_action;
    panel.child(
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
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
                t("Puzzle.NewPuzzle"),
                true,
                tokens,
                metrics,
                scale,
                move || next_cb(TrainingModeAction::PuzzleNext),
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
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
            let hover = rgba(tokens.hover);
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("opening-entry-{entry_id}")))
                    .w_full()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .border_1()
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
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, _, _| cb(TrainingModeAction::OpeningSelectEntry(entry_id)))
                    .child(
                        label(
                            format!("{} — {}", entry.eco, entry.display_name),
                            TextRole::Compact,
                            scale,
                            tokens.ink,
                        )
                        .truncate(),
                    )
                    .child(badge(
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
    panel = panel
        .child(mono_row(
            tokens,
            metrics,
            t("Puzzle.Accuracy"),
            format!("{}% ({})", state.accuracy_pct, state.reviewed_count),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("OpeningTraining.MandatoryPlies"),
            state.mandatory_plies.to_string(),
            scale,
        ));

    let start_cb = on_action.clone();
    let review_cb = on_action.clone();
    let hint_cb = on_action.clone();
    let skip_cb = on_action;
    panel.child(
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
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
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
        let hover = rgba(tokens.hover);
        panel = panel.child(
            div()
                .id(SharedString::from(format!("endgame-item-{}", entry.id)))
                .w_full()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_1()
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
                .hover(move |s| s.bg(hover))
                .on_click(move |_, _, _| cb(TrainingModeAction::EndgameSelectEntry(id.clone())))
                .child(
                    gpui_ui::v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(label(title_text, TextRole::Compact, scale, tokens.ink).truncate())
                        .child(muted(goal_text, tokens, scale)),
                )
                .child(badge(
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
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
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
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
        .child(mono_row(
            tokens,
            metrics,
            t("Gm.Points"),
            format!("{} / {}", state.score_points, state.max_points),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Gm.Played"),
            state.drills_played.to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Gm.Status"),
            format!("{} / {}", state.move_index, state.total_moves),
            scale,
        ));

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
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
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
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
        let hover = rgba(tokens.hover);
        panel = panel.child(
            div()
                .id(SharedString::from(format!("path-level-{level_num}")))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(metrics.spacing.xxs))
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_1()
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
                .hover(move |s| s.bg(hover))
                .on_click(move |_, _, _| cb(TrainingModeAction::PathSelectLevel(level_num)))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(label(
                            format!("{level_num}. {}", LEVEL_NAMES[idx]),
                            TextRole::Compact,
                            scale,
                            tokens.ink,
                        ))
                        .child(badge(status_text, status_color, tokens, metrics, scale)),
                )
                .child(progress_bar(pct, 100, status_color, tokens, metrics)),
        );
    }

    panel = panel
        .child(mono_row(
            tokens,
            metrics,
            t("PathTo2000.Tasks"),
            format!("{} / {}", state.tasks_done, state.tasks_total),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("PathTo2000.Mistakes"),
            state.errors.to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("PathTo2000.SparringPartner"),
            format!("{} ({})", state.sparring_name, state.sparring_rating),
            scale,
        ));

    let launch_cb = on_action.clone();
    let retry_cb = on_action;
    let level_num = state.selected_level;
    panel.child(
        gpui_ui::h_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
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
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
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
        gpui_ui::h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(label(
                t("Calculation.Session"),
                TextRole::Compact,
                scale,
                tokens.ink,
            ))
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
                    .child(badge(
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
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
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
    let retry_cb = on_action;
    gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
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
}

/// Dispatcher that renders the full interactive GPUI panel for any `TrainingModeState`.
pub fn render_training_mode(
    state: &TrainingModeState,
    on_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    match state {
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
        TrainingModeState::Sts(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.StsTheme"),
                if s.selected_theme.is_empty() {
                    "—".to_owned()
                } else {
                    s.selected_theme.clone()
                },
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Training.StsBestScore"),
                s.best_score.to_string(),
                scale,
            ))
            .child(render_generic_mode_controls(
                "sts", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::Mate15(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Mate15SolvedCount"),
                format!("{} / {}", s.stats.solved, s.stats.played),
                scale,
            ))
            .child(render_generic_mode_controls(
                "mate15", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::MateCourse(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Errors"),
                s.errors.to_string(),
                scale,
            ))
            .child(render_generic_mode_controls(
                "mate-course",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::Tactical(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Collection"),
                s.selected_collection.clone(),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Errors"),
                s.errored_count.to_string(),
                scale,
            ))
            .child(progress_bar(
                s.position_index,
                s.total_positions.max(1),
                tokens.accent,
                tokens,
                metrics,
            ))
            .child(render_generic_mode_controls(
                "tactical", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::ThemeBlitz(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.OpeningTheme"),
                if s.selected_theme.is_empty() {
                    "—".to_owned()
                } else {
                    s.selected_theme.clone()
                },
                scale,
            ))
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
                .gap(px(metrics.spacing.xs));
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
            card(tokens, metrics)
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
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
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Campaign.Tries"),
                    s.tries_left.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Campaign.Mistakes"),
                    s.mistakes.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Campaign.Wash"),
                    s.wash_queue_count.to_string(),
                    scale,
                ))
                .child(render_generic_mode_controls(
                    "campaign", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::Vision(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs));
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
            card(tokens, metrics)
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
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
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Training.Best"),
                    s.best_score.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Training.Errors"),
                    s.errors.to_string(),
                    scale,
                ))
                .child(render_generic_mode_controls(
                    "vision", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::Resistance(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Resistance.Bar"),
                format!("{} cp", s.eval_cp),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Best"),
                format!("{}", s.best_plies),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Errors"),
                format!("{}/{}", s.strikes, s.config.strike_limit),
                scale,
            ))
            .child(render_generic_mode_controls(
                "resistance",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::EloPlay(s) => {
            let mut chips = gpui_ui::h_flex().gap(px(metrics.spacing.xs));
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
            card(tokens, metrics)
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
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
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Training.TargetStrength"),
                    format!("{}", s.opponent_elo),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Gm.Played"),
                    s.profile.games.to_string(),
                    scale,
                ))
                .child(render_generic_mode_controls(
                    "elo", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::RatedGame(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.TargetStrength"),
                s.opponent_elo.to_string(),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Gm.Played"),
                s.games_played.to_string(),
                scale,
            ))
            .child(render_generic_mode_controls(
                "rated", on_action, tokens, metrics, scale,
            )),
        TrainingModeState::TrainingLevels(s) => {
            let mut chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs));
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
            card(tokens, metrics)
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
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
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Training.TargetStrength"),
                    s.target_elo.to_string(),
                    scale,
                ))
                .child(render_generic_mode_controls(
                    "levels", on_action, tokens, metrics, scale,
                ))
        }
        TrainingModeState::DailyChallenge(s) => {
            let mut panel = card(tokens, metrics)
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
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
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Training.Score"),
                    s.score.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Puzzle.Daily.AverageTime"),
                    format_duration_ms(s.avg_time_ms),
                    scale,
                ));
            if let Some(elo) = s.estimated_elo {
                panel = panel.child(mono_row(
                    tokens,
                    metrics,
                    t("Puzzle.Strength.Result"),
                    format!("{elo} {}", t("Puzzle.Strength.EloUnit")),
                    scale,
                ));
            }
            panel.child(render_generic_mode_controls(
                "daily", on_action, tokens, metrics, scale,
            ))
        }
        TrainingModeState::RepertoirePractice(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Puzzle.Accuracy"),
                format!("{}% ({})", s.accuracy_pct, s.reviewed_count),
                scale,
            ))
            .child(render_generic_mode_controls(
                "repertoire",
                on_action,
                tokens,
                metrics,
                scale,
            )),
        TrainingModeState::GameDerived(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
        TrainingModeState::TestSuite(s) => card(tokens, metrics)
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .child(mono_row(
                tokens,
                metrics,
                t("Training.Engine"),
                if s.engine_available {
                    t("Workbench.StartStopEngine")
                } else {
                    t("Training.DesktopEngineRequired")
                },
                scale,
            ))
            .child(render_generic_mode_controls(
                "test-suite",
                on_action,
                tokens,
                metrics,
                scale,
            )),
    }
}
