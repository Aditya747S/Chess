//! Pure application-shell state for the GPUI front end.
//!
//! This module has no GPUI dependency. It owns the persisted chrome flags,
//! ribbon tab definitions/skeleton groups, page navigation tabs, window
//! geometry restoration, the notification/modal queues and the `EngineEvent`
//! subscription boundary. The GPUI layer only renders these values and routes
//! input through them.

use std::collections::VecDeque;
use std::path::Path;

use engine::{EngineEvent, EngineEventKind, EventReceiver};
use platform::atomic::{WriteOutcome, atomic_write_json};
use platform::paths::PlatformKind;
use platform::settings::LegacySettings;
use serde_json::{Map, Number, Value};

use crate::engine_state::{EngineStateModel, EventApply, IgnoreReason};
use crate::keybinds::{KeyAction, normalize_keys_for_platform};
use crate::layout::PaneId;
use crate::route::Route;

pub const APP_IDENTIFIER: &str = platform::paths::APP_IDENTIFIER;
pub const PRODUCT_NAME: &str = "Chess";

pub const RIBBON_COLLAPSED_KEY: &str = "wb-ribbon-collapsed";
pub const SHOW_STATUS_BAR_KEY: &str = "wb-show-statusbar";
pub const NATIVE_TITLE_BAR_KEY: &str = "native-bar";

pub const DEFAULT_WINDOW_WIDTH: f32 = 1440.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 900.0;
pub const MIN_WINDOW_WIDTH: f32 = 1024.0;
pub const MIN_WINDOW_HEIGHT: f32 = 680.0;
pub const MAX_WINDOW_WIDTH: f32 = 7680.0;
pub const MAX_WINDOW_HEIGHT: f32 = 4320.0;
pub const WINDOW_STATE_LABEL: &str = "main";

pub const MAX_NOTIFICATIONS: usize = 8;

/// Stable i18n keys for shell/menu actions (v0.3.3 parity). Use these instead
/// of hardcoded UI strings in view code.
pub mod i18n_keys {
    pub const MENU_FILE: &str = "Menu.File";
    pub const MENU_EDIT: &str = "Menu.Edit";
    pub const MENU_VIEW: &str = "Menu.View";
    pub const MENU_HELP: &str = "Menu.Help";
    pub const MENU_FILE_NEW_TAB: &str = "Menu.File.NewTab";
    pub const MENU_FILE_NEW_WINDOW: &str = "Menu.File.NewWindow";
    pub const MENU_FILE_OPEN_FILE: &str = "Menu.File.OpenFile";
    pub const MENU_FILE_SAVE: &str = "Menu.File.Save";
    pub const MENU_FILE_CLOSE_TAB: &str = "Menu.File.CloseTab";
    pub const MENU_FILE_EXIT: &str = "Menu.File.Exit";
    pub const MENU_EDIT_UNDO: &str = "Menu.Edit.Undo";
    pub const MENU_EDIT_REDO: &str = "Menu.Edit.Redo";
    pub const MENU_VIEW_RELOAD: &str = "Menu.View.Reload";
    pub const MENU_HELP_ABOUT: &str = "Menu.Help.About";
    pub const MENU_HELP_CHECK_UPDATE: &str = "Menu.Help.CheckUpdate";
    pub const SIDEBAR_SETTINGS: &str = "SideBar.Settings";
    pub const WORKBENCH_PRINT: &str = "Workbench.Print";
    pub const WORKBENCH_FULLSCREEN: &str = "Workbench.FullScreen";
    pub const WORKBENCH_TOGGLE_RIBBON: &str = "Workbench.ToggleRibbon";
    pub const WORKBENCH_STATUS_BAR: &str = "Workbench.StatusBar";
    pub const WORKBENCH_FLIP_BOARD: &str = "Workbench.FlipBoard";
    pub const WORKBENCH_ENGINE_LOGS: &str = "Workbench.EngineLogs";
    pub const COMMON_BACK: &str = "Common.Back";
    pub const TAB_DUPLICATE: &str = "Tabs.Duplicate";
    pub const TAB_RENAME: &str = "Tabs.Rename";
    pub const TAB_CLOSE: &str = "Tabs.Close";
    pub const TAB_CLOSE_OTHERS: &str = "Tabs.CloseOthers";
    pub const UNSAVED_CHANGES_TITLE: &str = "Tabs.UnsavedChanges";
    pub const UNSAVED_CHANGES_SAVE_AND_CLOSE: &str = "Tabs.SaveAndClose";
    pub const UNSAVED_CHANGES_DISCARD: &str = "Tabs.Discard";
    pub const REPORT_IN_PROGRESS_TITLE: &str = "Reports.InProgress";
}

/// Settings categories implemented by the native shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCategory {
    Board,
    Inputs,
    Appearance,
    Sound,
    Engines,
    Kibitzers,
    Keybinds,
    Directories,
    Repertoire,
    Training,
}

impl Default for SettingsCategory {
    fn default() -> Self {
        Self::Appearance
    }
}

impl SettingsCategory {
    pub const ALL: [Self; 10] = [
        Self::Board,
        Self::Inputs,
        Self::Appearance,
        Self::Sound,
        Self::Engines,
        Self::Kibitzers,
        Self::Keybinds,
        Self::Directories,
        Self::Repertoire,
        Self::Training,
    ];

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Board => "Settings.Board",
            Self::Inputs => "Settings.Inputs",
            Self::Appearance => "Settings.Appearance",
            Self::Sound => "Settings.Sound",
            Self::Engines => "SideBar.Engines",
            Self::Kibitzers => "Kibitzers.Title",
            Self::Keybinds => "Settings.Keybinds",
            Self::Directories => "Settings.Directories",
            Self::Repertoire => "Settings.Repertoire",
            Self::Training => "Settings.Training",
        }
    }

    pub const fn description_key(self) -> &'static str {
        match self {
            Self::Board => "Settings.Board.Desc",
            Self::Inputs => "Settings.Inputs.Desc",
            Self::Appearance => "Settings.Appearance.Desc",
            Self::Sound => "Settings.Sound.Desc",
            Self::Engines => "SideBar.Engines",
            Self::Kibitzers => "Settings.Kibitzers.Desc",
            Self::Keybinds => "Settings.Keybinds.Desc",
            Self::Directories => "Settings.Directories.Desc",
            Self::Repertoire => "Settings.Repertoire.Desc",
            Self::Training => "Settings.Training.Desc",
        }
    }
}

/// Ribbon tabs in v0.3.3 order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RibbonTab {
    Home,
    Insert,
    Board,
    Training,
    Coach,
    Analysis,
    Engine,
    Library,
    Users,
    View,
}

impl Default for RibbonTab {
    fn default() -> Self {
        Self::Home
    }
}

impl RibbonTab {
    pub const ALL: [Self; 10] = [
        Self::Home,
        Self::Insert,
        Self::Board,
        Self::Training,
        Self::Coach,
        Self::Analysis,
        Self::Engine,
        Self::Library,
        Self::Users,
        Self::View,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Insert => "insert",
            Self::Board => "board",
            Self::Training => "training",
            Self::Coach => "coach",
            Self::Analysis => "analysis",
            Self::Engine => "engine",
            Self::Library => "library",
            Self::Users => "users",
            Self::View => "view",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Home => "Workbench.Home",
            Self::Insert => "Workbench.Insert",
            Self::Board => "Workbench.Board",
            Self::Training => "Workbench.Training",
            Self::Coach => "Workbench.Coach",
            Self::Analysis => "Workbench.Analysis",
            Self::Engine => "Workbench.Engine",
            Self::Library => "Workbench.Library",
            Self::Users => "Workbench.Users",
            Self::View => "Common.View",
        }
    }
}

/// What pressing a ribbon item does. Pure key actions route through
/// `KeyAction` dispatch; the rest are explicit shell commands handled by the
/// GPUI view (real state transitions, no placeholder "unavailable" path).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonCommand {
    Navigate(&'static str),
    NewAnalysis,
    NewGame,
    PositionSetup,
    ToggleRibbon,
    ToggleStatusBar,
    ToggleTheme,
    RestoreFontSize,
    ToggleFullscreen,
    About,
    Key(KeyAction),
    /// Open/create a training tab. Value is `TabType::as_str()`.
    NewTraining(&'static str),
    /// Open a play tab with a named mode (rated/sparring/friend/handicap/elo/blitz/long/custom).
    NewPlayMode(&'static str),
    /// Toggle a named shell setting (board sounds, promote queen, auto-flip, etc.).
    ToggleSetting(&'static str),
    /// Toggle visibility of a named pane in the board layout.
    TogglePane(&'static str),
    /// Apply a named layout preset.
    LayoutPreset(&'static str),
    /// Open a named modal/dialog surface.
    OpenModal(&'static str),
    /// Engine control action (start/stop/kill/analyze).
    EngineAction(&'static str),
    /// File action (open/save/export/copy-game/insert-null-move).
    FileAction(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RibbonItemDef {
    pub label_key: &'static str,
    pub command: RibbonCommand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RibbonGroupDef {
    pub label_key: &'static str,
    pub items: &'static [RibbonItemDef],
}

const fn item(label_key: &'static str, command: RibbonCommand) -> RibbonItemDef {
    RibbonItemDef {
        label_key,
        command,
    }
}

const fn group(label_key: &'static str, items: &'static [RibbonItemDef]) -> RibbonGroupDef {
    RibbonGroupDef { label_key, items }
}

macro_rules! items {
    ($(($key:literal, $cmd:expr)),* $(,)?) => {
        &[$(item($key, $cmd)),*]
    };
}

static HOME_CLIPBOARD: &[RibbonItemDef] = items![
    ("Workbench.CopyPGN", RibbonCommand::Key(KeyAction::CopyPgn)),
    ("Workbench.CopyGame", RibbonCommand::FileAction("copy-game")),
    ("Workbench.SaveGame", RibbonCommand::Key(KeyAction::SaveFile)),
    ("Workbench.OpenPGN", RibbonCommand::Key(KeyAction::OpenFile)),
];
static HOME_GAME: &[RibbonItemDef] = items![
    ("Workbench.NewGame", RibbonCommand::NewGame),
    ("Workbench.PositionSetup", RibbonCommand::PositionSetup),
    ("Workbench.CancelMove", RibbonCommand::Key(KeyAction::PreviousMove)),
    ("Workbench.FlipBoard", RibbonCommand::Key(KeyAction::SwapOrientation)),
    ("Workbench.FirstMove", RibbonCommand::Key(KeyAction::GoToStart)),
    ("Workbench.NextMove", RibbonCommand::Key(KeyAction::NextMove)),
    ("Workbench.LastMove", RibbonCommand::Key(KeyAction::GoToEnd)),
];
static HOME_GAME_CONTROL: &[RibbonItemDef] = items![
    ("Workbench.Resign", RibbonCommand::OpenModal("resign")),
    ("Workbench.OfferDraw", RibbonCommand::OpenModal("offer-draw")),
    ("Workbench.EngineLogs", RibbonCommand::OpenModal("engine-logs")),
];
static HOME_TIME: &[RibbonItemDef] = items![
    ("Workbench.InfiniteAnalysis", RibbonCommand::NewAnalysis),
    ("Workbench.BlitzGame", RibbonCommand::NewGame),
    ("Workbench.LongGame", RibbonCommand::NewGame),
    ("Workbench.CustomTime", RibbonCommand::NewGame),
];

static INSERT_MOVES: &[RibbonItemDef] = items![
    ("Workbench.First", RibbonCommand::Key(KeyAction::GoToStart)),
    ("Common.Back", RibbonCommand::Key(KeyAction::PreviousMove)),
    ("Common.Forward", RibbonCommand::Key(KeyAction::NextMove)),
    ("Workbench.Last", RibbonCommand::Key(KeyAction::GoToEnd)),
];
static INSERT_ANNOTATIONS: &[RibbonItemDef] = items![
    ("Workbench.AnnotateMove", RibbonCommand::Key(KeyAction::AnnotateTab)),
    ("Workbench.ClearShapes", RibbonCommand::Key(KeyAction::ClearShapes)),
    (
        "Workbench.InsertNullMove",
        RibbonCommand::FileAction("insert-null-move")
    ),
    (
        "Workbench.Brilliant",
        RibbonCommand::Key(KeyAction::AnnotationBrilliant)
    ),
    (
        "Workbench.Good",
        RibbonCommand::Key(KeyAction::AnnotationGood)
    ),
    (
        "Workbench.Mistake",
        RibbonCommand::Key(KeyAction::AnnotationMistake)
    ),
];
static INSERT_LIBRARY: &[RibbonItemDef] = items![
    ("Workbench.NewAnalysis", RibbonCommand::NewAnalysis),
    ("Workbench.GameInfo", RibbonCommand::OpenModal("game-info")),
];

static BOARD_BOARD: &[RibbonItemDef] = items![
    ("Workbench.FlipBoard", RibbonCommand::Key(KeyAction::SwapOrientation)),
    ("Workbench.BoardSounds", RibbonCommand::ToggleSetting("board-sounds")),
    (
        "Workbench.AlwaysPromoteToQ",
        RibbonCommand::ToggleSetting("always-promote-queen")
    ),
];
static BOARD_DESIGN: &[RibbonItemDef] = items![
    ("Workbench.PieceSets2D", RibbonCommand::OpenModal("piece-sets")),
    (
        "Workbench.BoardColorPresets",
        RibbonCommand::OpenModal("board-presets")
    ),
    (
        "Workbench.SurfacePresets3D",
        RibbonCommand::OpenModal("surface-presets")
    ),
];
static BOARD_VIEW: &[RibbonItemDef] = items![
    ("Workbench.Board2D", RibbonCommand::ToggleSetting("board-2d")),
    ("Workbench.Board3D", RibbonCommand::ToggleSetting("board-3d")),
    ("Workbench.ClearMarks", RibbonCommand::Key(KeyAction::ClearShapes)),
];

static TRAINING_LEVELS: &[RibbonItemDef] = items![
    ("Workbench.RatedGame", RibbonCommand::NewPlayMode("rated")),
    ("Workbench.Sparring", RibbonCommand::NewPlayMode("sparring")),
    ("Workbench.FriendMode", RibbonCommand::NewPlayMode("friend")),
    ("Workbench.HandicapAndFun", RibbonCommand::NewPlayMode("handicap")),
    ("Workbench.HandicapPosition", RibbonCommand::OpenModal("handicap-position")),
    ("Workbench.PlayTutor", RibbonCommand::NewPlayMode("tutor")),
    ("Workbench.PlayElo", RibbonCommand::NewPlayMode("elo")),
];
static TRAINING_NEW: &[RibbonItemDef] = items![
    ("Training.BoardVision", RibbonCommand::NewTraining("vision")),
    ("PathTo2000.Title", RibbonCommand::NewTraining("path")),
    ("Campaign.Open", RibbonCommand::NewTraining("campaign")),
    ("Home.Card.Puzzle.Title", RibbonCommand::NewTraining("puzzles")),
    ("Gm.Title", RibbonCommand::NewTraining("gm")),
];
static TRAINING_CALC: &[RibbonItemDef] = items![(
    "Workbench.CalculationTraining",
    RibbonCommand::NewTraining("puzzles")
)];
static TRAINING_GAMES: &[RibbonItemDef] = items![
    ("Workbench.ThemeBlitz", RibbonCommand::NewTraining("puzzles")),
    ("Workbench.OpeningTraining", RibbonCommand::NewTraining("analysis")),
    ("Workbench.EndgameTraining", RibbonCommand::NewTraining("mateCourse")),
];
static TRAINING_TACTICS: &[RibbonItemDef] = items![
    ("Training.TacticalTraining", RibbonCommand::NewTraining("tactics")),
    ("Workbench.AttackTraining", RibbonCommand::NewTraining("tactics")),
    ("Workbench.DefenceTraining", RibbonCommand::NewTraining("tactics")),
    ("Workbench.CheckTraining", RibbonCommand::NewTraining("tactics")),
    ("Training.StsTraining", RibbonCommand::NewTraining("sts")),
    ("Training.MateCourse", RibbonCommand::NewTraining("mateCourse")),
    ("Training.Mate15Title", RibbonCommand::NewTraining("mate15")),
    ("Training.MateIn1Half", RibbonCommand::NewTraining("mateHalf")),
];

static COACH_GUIDANCE: &[RibbonItemDef] = items![
    ("Workbench.Hint", RibbonCommand::OpenModal("coach-hint")),
    ("Workbench.Suggestion", RibbonCommand::OpenModal("coach-suggestion")),
    ("Workbench.ExplainMoves", RibbonCommand::OpenModal("explain-moves")),
    (
        "Workbench.AssistedCalculation",
        RibbonCommand::OpenModal("assisted-calculation")
    ),
];
static COACH_OVERLAYS: &[RibbonItemDef] = items![
    ("Workbench.Threat", RibbonCommand::ToggleSetting("threat-overlay")),
    (
        "Workbench.CoachIsWatching",
        RibbonCommand::ToggleSetting("coach-watching")
    ),
    (
        "Workbench.DynamicHints",
        RibbonCommand::ToggleSetting("dynamic-hints")
    ),
    ("Workbench.Spy", RibbonCommand::ToggleSetting("spy-overlay")),
    (
        "Workbench.OpeningHints",
        RibbonCommand::ToggleSetting("opening-hints")
    ),
    (
        "Workbench.ThreatenedSquares",
        RibbonCommand::ToggleSetting("threatened-squares")
    ),
    ("Workbench.ShowPlans", RibbonCommand::ToggleSetting("show-plans")),
];
static COACH_REPERTOIRE: &[RibbonItemDef] = items![
    ("Workbench.Practice", RibbonCommand::Key(KeyAction::PracticeTab)),
    ("Workbench.Repertoires", RibbonCommand::Navigate("/files")),
    ("Workbench.PlayTutor", RibbonCommand::NewPlayMode("tutor")),
];

static ANALYSIS_ANALYSIS: &[RibbonItemDef] = items![
    ("Workbench.DeepAnalysis", RibbonCommand::EngineAction("deep-analysis")),
    ("Workbench.AnalyzeDataset", RibbonCommand::OpenModal("analyze-dataset")),
    ("Workbench.FullAnalysis", RibbonCommand::Key(KeyAction::GenerateReport)),
    ("Workbench.ExplainMoves", RibbonCommand::OpenModal("explain-moves")),
    (
        "Workbench.StartStopEngine",
        RibbonCommand::Key(KeyAction::ToggleAllEngines)
    ),
    ("Workbench.ThreatCheck", RibbonCommand::EngineAction("threat-check")),
    (
        "Workbench.ToggleEngineArrows",
        RibbonCommand::ToggleSetting("engine-arrows")
    ),
];
static ANALYSIS_BOOKS: &[RibbonItemDef] = items![
    ("Workbench.OpeningsBook", RibbonCommand::OpenModal("openings-book")),
    ("Workbench.DatabaseManager", RibbonCommand::Navigate("/databases")),
    ("Workbench.OpeningTraining", RibbonCommand::OpenModal("opening-training")),
];
static ANALYSIS_OUTPUT: &[RibbonItemDef] = items![
    ("Workbench.CopyPGN", RibbonCommand::Key(KeyAction::CopyPgn)),
    ("Workbench.SavePGN", RibbonCommand::Key(KeyAction::SaveFile)),
    ("Workbench.ManageEngines", RibbonCommand::Navigate("/engines")),
];

static ENGINE_ENGINES: &[RibbonItemDef] = items![
    ("Workbench.EngineManager", RibbonCommand::Navigate("/engines")),
    ("Workbench.GoStop", RibbonCommand::Key(KeyAction::ToggleAllEngines)),
    ("Workbench.EngineLogs", RibbonCommand::OpenModal("engine-logs")),
    ("Kibitzers.Title", RibbonCommand::OpenModal("kibitzers")),
];
static ENGINE_EVENTS: &[RibbonItemDef] = items![
    ("Workbench.EngineMatch", RibbonCommand::OpenModal("engine-match")),
    ("Workbench.Tournament", RibbonCommand::OpenModal("tournament")),
];
static ENGINE_LIVE: &[RibbonItemDef] = items![(
    "Workbench.ToggleEngineArrows",
    RibbonCommand::ToggleSetting("engine-arrows")
)];
static ENGINE_TOOLS: &[RibbonItemDef] = items![(
    "Workbench.EPDTestSuite",
    RibbonCommand::OpenModal("epd-suite")
)];

static LIBRARY_FILES: &[RibbonItemDef] = items![
    ("Workbench.FilesBrowser", RibbonCommand::Navigate("/files")),
    ("Training.EndgameLibrary", RibbonCommand::OpenModal("endgame-library")),
    ("Workbench.PuzzleCollections", RibbonCommand::Navigate("/files")),
];
static LIBRARY_DATABASES: &[RibbonItemDef] = items![
    ("Workbench.Databases", RibbonCommand::Navigate("/databases")),
    ("Workbench.OpeningsBook", RibbonCommand::OpenModal("openings-book")),
    ("Workbench.BoardWorkspace", RibbonCommand::Navigate("/")),
    ("Workbench.GameInfo", RibbonCommand::OpenModal("game-info")),
];

static USERS_ACCOUNTS: &[RibbonItemDef] = items![(
    "Workbench.UserAccounts",
    RibbonCommand::Navigate("/accounts")
)];
static USERS_PREFERENCES: &[RibbonItemDef] = items![
    ("Workbench.Settings", RibbonCommand::Navigate("/settings")),
    ("Workbench.About", RibbonCommand::About),
];

static VIEW_PANES: &[RibbonItemDef] = items![
    ("Workbench.Clocks", RibbonCommand::TogglePane("clocks")),
    (
        "Workbench.GameSetupNotation",
        RibbonCommand::TogglePane("game-setup-notation")
    ),
    (
        "Workbench.MovesControls",
        RibbonCommand::TogglePane("moves-controls")
    ),
    (
        "Workbench.MaterialBalance",
        RibbonCommand::TogglePane("material")
    ),
    (
        "Workbench.EvaluationChart",
        RibbonCommand::TogglePane("eval-chart")
    ),
    (
        "Workbench.HideEvalBar",
        RibbonCommand::TogglePane("eval-bar")
    ),
    (
        "Workbench.ShowLine",
        RibbonCommand::ToggleSetting("show-engine-line")
    ),
    (
        "Workbench.AutoFlipBoard",
        RibbonCommand::ToggleSetting("auto-flip-board")
    ),
    ("Workbench.StatusBar", RibbonCommand::ToggleStatusBar),
    (
        "Workbench.AnalysisBoard",
        RibbonCommand::TogglePane("analysis-board")
    ),
];
static VIEW_LAYOUT: &[RibbonItemDef] = items![
    ("Workbench.StandardLayout", RibbonCommand::LayoutPreset("standard")),
    ("Workbench.RestoreFontSize", RibbonCommand::RestoreFontSize),
    ("Workbench.FullScreen", RibbonCommand::ToggleFullscreen),
];
static VIEW_STYLE: &[RibbonItemDef] = items![
    ("Workbench.WorkbenchStyle", RibbonCommand::Navigate("/settings")),
    ("Workbench.DarkTheme", RibbonCommand::ToggleTheme),
    ("Workbench.LightTheme", RibbonCommand::ToggleTheme),
];

static HOME_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Clipboard", HOME_CLIPBOARD),
    group("Workbench.Game", HOME_GAME),
    group("Workbench.GameControl", HOME_GAME_CONTROL),
    group("Workbench.TimeControl", HOME_TIME),
];
static INSERT_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Moves", INSERT_MOVES),
    group("Workbench.Annotations", INSERT_ANNOTATIONS),
    group("Workbench.LibraryTabs", INSERT_LIBRARY),
];
static BOARD_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Board", BOARD_BOARD),
    group("Workbench.BoardDesign", BOARD_DESIGN),
    group("Common.View", BOARD_VIEW),
];
static TRAINING_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.TrainingLevels", TRAINING_LEVELS),
    group("Workbench.NewTraining", TRAINING_NEW),
    group("Workbench.CalculationTraining", TRAINING_CALC),
    group("Workbench.Games", TRAINING_GAMES),
    group("Workbench.Tactics", TRAINING_TACTICS),
];
static COACH_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Guidance", COACH_GUIDANCE),
    group("Workbench.Overlays", COACH_OVERLAYS),
    group("Workbench.Repertoire", COACH_REPERTOIRE),
];
static ANALYSIS_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Analysis", ANALYSIS_ANALYSIS),
    group("Workbench.OpeningsBook", ANALYSIS_BOOKS),
    group("Workbench.Output", ANALYSIS_OUTPUT),
];
static ENGINE_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Engines", ENGINE_ENGINES),
    group("Workbench.MatchesEvents", ENGINE_EVENTS),
    group("Workbench.LiveAnalysis", ENGINE_LIVE),
    group("Workbench.ToolsGroup", ENGINE_TOOLS),
];
static LIBRARY_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Files", LIBRARY_FILES),
    group("Workbench.Databases", LIBRARY_DATABASES),
];
static USERS_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Accounts", USERS_ACCOUNTS),
    group("Workbench.Preferences", USERS_PREFERENCES),
];
static VIEW_GROUPS: &[RibbonGroupDef] = &[
    group("Workbench.Panes", VIEW_PANES),
    group("Workbench.DefaultLayout", VIEW_LAYOUT),
    group("Workbench.Style", VIEW_STYLE),
];

/// Skeleton ribbon groups for one tab, matching the v0.3.3 group and item
/// labels. Items whose screens are not ported yet report unavailability or
/// route through the pure keymap.
pub fn ribbon_groups(tab: RibbonTab) -> &'static [RibbonGroupDef] {
    match tab {
        RibbonTab::Home => HOME_GROUPS,
        RibbonTab::Insert => INSERT_GROUPS,
        RibbonTab::Board => BOARD_GROUPS,
        RibbonTab::Training => TRAINING_GROUPS,
        RibbonTab::Coach => COACH_GROUPS,
        RibbonTab::Analysis => ANALYSIS_GROUPS,
        RibbonTab::Engine => ENGINE_GROUPS,
        RibbonTab::Library => LIBRARY_GROUPS,
        RibbonTab::Users => USERS_GROUPS,
        RibbonTab::View => VIEW_GROUPS,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageTabDef {
    pub path: &'static str,
    pub label_key: &'static str,
}

/// Page tabs in the Workbench page-pane header (v0.3.3 `PAGE_TABS`).
pub const PAGE_TABS: [PageTabDef; 5] = [
    PageTabDef {
        path: "/accounts",
        label_key: "Workbench.Accounts",
    },
    PageTabDef {
        path: "/databases",
        label_key: "SideBar.Databases",
    },
    PageTabDef {
        path: "/files",
        label_key: "SideBar.Files",
    },
    PageTabDef {
        path: "/engines",
        label_key: "SideBar.Engines",
    },
    PageTabDef {
        path: "/settings",
        label_key: "SideBar.Settings",
    },
];

pub fn page_tab_active(route: &Route, path: &str) -> bool {
    match path {
        "/accounts" => matches!(route, Route::Accounts),
        "/databases" => matches!(route, Route::Databases | Route::DatabaseDetail { .. }),
        "/files" => matches!(route, Route::Files),
        "/engines" => matches!(route, Route::Engines { .. }),
        "/settings" => matches!(route, Route::Settings),
        "/" => matches!(route, Route::Workbench),
        _ => false,
    }
}

pub fn page_title_key(route: &Route) -> &'static str {
    match route {
        Route::Workbench => "Workbench.BoardWorkspace",
        Route::Accounts => "Workbench.Accounts",
        Route::Databases | Route::DatabaseDetail { .. } => "SideBar.Databases",
        Route::Files => "SideBar.Files",
        Route::Engines { .. } => "SideBar.Engines",
        Route::Settings => "SideBar.Settings",
    }
}

pub fn pane_label_key(pane: PaneId) -> &'static str {
    match pane {
        PaneId::Left => "SideBar.Board",
        PaneId::ExplainMoves => "Workbench.ExplainMoves",
        PaneId::PositionSetup => "Workbench.PositionSetup",
        PaneId::AnalysisBoard => "Workbench.AnalysisBoard",
        PaneId::Clocks => "Workbench.Clocks",
        PaneId::TopRight | PaneId::BottomRight => "Workbench.Panel",
        PaneId::Material => "Workbench.MaterialBalance",
        PaneId::EvalChart => "Workbench.EvaluationChart",
        PaneId::EvalBarWhite | PaneId::EvalBarBlack => "Workbench.ShowEvalBar",
    }
}

/// Window geometry restored from the Tauri window-state v2.5 file
/// (`<app config>/.window-state.json`), label `main`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowGeometry {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl WindowGeometry {
    pub fn clamp(self) -> Self {
        let width = if self.width.is_finite() {
            self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH)
        } else {
            DEFAULT_WINDOW_WIDTH
        };
        let height = if self.height.is_finite() {
            self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT)
        } else {
            DEFAULT_WINDOW_HEIGHT
        };
        let x = self.x.filter(|value| value.is_finite() && *value >= 0.0);
        let y = self.y.filter(|value| value.is_finite() && *value >= 0.0);
        Self {
            width,
            height,
            x,
            y,
            maximized: self.maximized,
        }
    }

    /// Tolerant reader for the window-state map. Missing/malformed entries
    /// fall back to defaults rather than failing startup.
    pub fn parse_window_state_json(json_text: &str, label: &str) -> Option<Self> {
        let root: Value = serde_json::from_str(json_text).ok()?;
        let entry = root.get(label)?.as_object()?;
        let number = |key: &str| -> Option<f32> {
            let value = entry.get(key)?;
            let parsed = match value {
                Value::Number(number) => number.as_f64(),
                Value::String(text) => text.trim().parse::<f64>().ok(),
                _ => None,
            }?;
            parsed
                .is_finite()
                .then_some(parsed.clamp(f32::MIN as f64, f32::MAX as f64) as f32)
        };
        let geometry = Self {
            width: number("width").unwrap_or(DEFAULT_WINDOW_WIDTH),
            height: number("height").unwrap_or(DEFAULT_WINDOW_HEIGHT),
            x: number("x"),
            y: number("y"),
            maximized: entry
                .get("maximized")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };
        Some(geometry.clamp())
    }

    pub fn load_from_path(path: &Path, label: &str) -> Option<Self> {
        const MAX_WINDOW_STATE_BYTES: u64 = 1024 * 1024;
        let metadata = std::fs::metadata(path).ok()?;
        if metadata.len() > MAX_WINDOW_STATE_BYTES {
            return None;
        }
        let text = std::fs::read_to_string(path).ok()?;
        Self::parse_window_state_json(&text, label)
    }

    /// Updates `label` in the Tauri window-state v2.5 JSON map, preserving
    /// every other window label and unknown field. The previous `x`/`y` move
    /// into `prev_x`/`prev_y` exactly like the Tauri plugin.
    pub fn write_to_path(
        &self,
        path: &Path,
        label: &str,
        decorated: bool,
    ) -> Result<WriteOutcome, platform::PlatformError> {
        const MAX_WINDOW_STATE_BYTES: u64 = 1024 * 1024;
        let mut root = match std::fs::metadata(path) {
            Ok(meta) if meta.len() <= MAX_WINDOW_STATE_BYTES => std::fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default(),
            _ => Map::new(),
        };
        let entry = root
            .entry(label.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let object = entry.as_object_mut().expect("entry is an object");
        let width = self.width.round().max(1.0) as u32;
        let height = self.height.round().max(1.0) as u32;
        let x = self.x.unwrap_or(0.0).round() as i64;
        let y = self.y.unwrap_or(0.0).round() as i64;
        let old_x = object.get("x").and_then(Value::as_i64);
        let old_y = object.get("y").and_then(Value::as_i64);
        if old_x.is_some_and(|old| old != x) {
            object.insert("prev_x".to_owned(), Value::Number(Number::from(old_x.unwrap())));
        } else if !object.contains_key("prev_x") {
            object.insert(
                "prev_x".to_owned(),
                Value::Number(Number::from(old_x.unwrap_or(x))),
            );
        }
        if old_y.is_some_and(|old| old != y) {
            object.insert("prev_y".to_owned(), Value::Number(Number::from(old_y.unwrap())));
        } else if !object.contains_key("prev_y") {
            object.insert(
                "prev_y".to_owned(),
                Value::Number(Number::from(old_y.unwrap_or(y))),
            );
        }
        object.insert("width".to_owned(), Value::Number(Number::from(width)));
        object.insert("height".to_owned(), Value::Number(Number::from(height)));
        object.insert("x".to_owned(), Value::Number(Number::from(x)));
        object.insert("y".to_owned(), Value::Number(Number::from(y)));
        object.insert("maximized".to_owned(), Value::Bool(self.maximized));
        object
            .entry("visible".to_owned())
            .or_insert(Value::Bool(true));
        object
            .entry("decorated".to_owned())
            .or_insert(Value::Bool(decorated));
        object
            .entry("fullscreen".to_owned())
            .or_insert(Value::Bool(false));
        atomic_write_json(path, &Value::Object(root))
    }
}

/// Visual tokens for a stored shortcut, matching `KeybindInput.tsx::mapToOs`:
/// non-macOS shows `meta` as `ctrl`; macOS uses ⌘/⌃/⇧/⌥ glyphs. Keys are
/// otherwise shown exactly as stored.
pub fn shortcut_display_tokens(keys: &str, platform: PlatformKind) -> Vec<String> {
    if keys.trim().is_empty() {
        return Vec::new();
    }
    keys.split('+')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(|token| match (platform, token.to_ascii_lowercase().as_str()) {
            (PlatformKind::MacOs, "meta" | "cmd") => "⌘".to_owned(),
            (PlatformKind::MacOs, "ctrl" | "control") => "⌃".to_owned(),
            (PlatformKind::MacOs, "shift") => "⇧".to_owned(),
            (PlatformKind::MacOs, "alt" | "option") => "⌥".to_owned(),
            (_, "meta") => "ctrl".to_owned(),
            _ => token.to_owned(),
        })
        .collect()
}

pub fn shortcut_display(keys: &str, platform: PlatformKind) -> String {
    shortcut_display_tokens(keys, platform).join("+")
}

/// Converts a GPUI key press into the stored v0.3.3 shortcut format
/// (`ctrl+shift+o`, `arrowleft`, `f12`). Returns `None` for modifier-only or
/// empty keys. Modifiers are normalized through [`normalize_keys_for_platform`]
/// and de-duplicated.
pub fn shortcut_from_key(
    key: &str,
    ctrl: bool,
    meta: bool,
    shift: bool,
    alt: bool,
    platform: PlatformKind,
) -> Option<String> {
    let normalized_key = match key.trim().to_ascii_lowercase().as_str() {
        "" | "shift" | "control" | "alt" | "platform" | "function" | "cmd" | "ctrl"
        | "super" | "meta" => return None,
        "left" => "arrowleft".to_owned(),
        "right" => "arrowright".to_owned(),
        "up" => "arrowup".to_owned(),
        "down" => "arrowdown".to_owned(),
        other => other.to_owned(),
    };
    let mut tokens = Vec::with_capacity(5);
    if ctrl {
        tokens.push("ctrl".to_owned());
    }
    if meta {
        tokens.push(if platform == PlatformKind::MacOs {
            "cmd".to_owned()
        } else {
            "meta".to_owned()
        });
    }
    if alt {
        tokens.push("alt".to_owned());
    }
    if shift {
        tokens.push("shift".to_owned());
    }
    tokens.push(normalized_key);
    let raw = tokens.join("+");
    let normalized = normalize_keys_for_platform(&raw, platform);
    let mut deduped: Vec<&str> = Vec::with_capacity(6);
    for token in normalized.split('+') {
        if !token.is_empty() && !deduped.contains(&token) {
            deduped.push(token);
        }
    }
    Some(deduped.join("+"))
}

/// Native language names from the v0.3.3 Settings language select (there are
/// no i18n keys for language names in the shipped catalogues).
pub fn locale_display_name(code: &str) -> &'static str {
    match code {
        "be-BY" => "Belarusian",
        "zh-CN" => "Chinese (Simplified)",
        "zh-TW" => "Chinese (Traditional)",
        "en-GB" => "English (UK)",
        "en-US" => "English (US)",
        "fr-FR" => "Français",
        "pl-PL" => "Polish",
        "nb-NO" => "Norsk bokmål",
        "pt-PT" => "Portuguese",
        "ru-RU" => "Russian",
        "es-ES" => "Spanish",
        "it-IT" => "Italian",
        "uk-UA" => "Ukrainian",
        "tr-TR" => "Türkçe",
        "ko-KR" => "한국어",
        "de-DE" => "Deutsch",
        "cs-CZ" => "Čeština",
        "ar-EG" => "العربية",
        "hi-IN" => "हिन्दी",
        _ => "English (US)",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Info,
    Warning,
    Error,
    Success,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationAction {
    pub label_key: &'static str,
    pub command: RibbonCommand,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellNotification {
    pub id: u64,
    pub title_key: &'static str,
    pub message: String,
    pub kind: NotificationKind,
    pub actions: Vec<NotificationAction>,
    pub read: bool,
}

impl ShellNotification {
    pub fn new(id: u64, title_key: &'static str, message: impl Into<String>, kind: NotificationKind) -> Self {
        Self { id, title_key, message: message.into(), kind, actions: Vec::new(), read: false }
    }
}

/// Command palette entry (searchable by label key / id / keywords).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandPaletteItem {
    pub id: &'static str,
    pub label_key: &'static str,
    pub category_key: &'static str,
    pub command: RibbonCommand,
    pub keywords: &'static [&'static str],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandPaletteModel {
    pub query: String,
    pub selected: usize,
}

impl CommandPaletteModel {
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.selected = 0;
    }

    pub fn filtered<'a>(&'a self, items: &'a [CommandPaletteItem]) -> Vec<&'a CommandPaletteItem> {
        let q = self.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return items.iter().collect();
        }
        items
            .iter()
            .filter(|item| {
                item.label_key.to_ascii_lowercase().contains(&q)
                    || item.id.to_ascii_lowercase().contains(&q)
                    || item.category_key.to_ascii_lowercase().contains(&q)
                    || item.keywords.iter().any(|k| k.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }
}

/// Top-level menu model (File/Edit/View/Help) with parity actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub id: &'static str,
    pub label_key: &'static str,
    pub shortcut_action: Option<KeyAction>,
    pub command: Option<RibbonCommand>,
    pub divider_before: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGroupModel {
    pub id: &'static str,
    pub label_key: &'static str,
    pub entries: Vec<MenuEntry>,
}

pub fn default_menu_model() -> Vec<MenuGroupModel> {
    vec![
        MenuGroupModel {
            id: "file",
            label_key: "Menu.File",
            entries: vec![
                MenuEntry { id: "file.new", label_key: "Menu.File.NewTab", shortcut_action: Some(KeyAction::NewAnalysisTab), command: Some(RibbonCommand::NewAnalysis), divider_before: false },
                MenuEntry { id: "file.new_window", label_key: "Menu.File.NewWindow", shortcut_action: Some(KeyAction::NewWindow), command: Some(RibbonCommand::OpenModal("new-window")), divider_before: false },
                MenuEntry { id: "file.open", label_key: "Menu.File.OpenFile", shortcut_action: Some(KeyAction::OpenFile), command: Some(RibbonCommand::Key(KeyAction::OpenFile)), divider_before: false },
                MenuEntry { id: "file.save", label_key: "Menu.File.Save", shortcut_action: Some(KeyAction::SaveFile), command: Some(RibbonCommand::Key(KeyAction::SaveFile)), divider_before: true },
                MenuEntry { id: "file.print", label_key: "Workbench.Print", shortcut_action: None, command: Some(RibbonCommand::FileAction("print")), divider_before: false },
                MenuEntry { id: "file.close_tab", label_key: "Menu.File.CloseTab", shortcut_action: Some(KeyAction::CloseTab), command: Some(RibbonCommand::FileAction("close-tab")), divider_before: true },
                MenuEntry { id: "file.hide", label_key: "Menu.Application.Hide", shortcut_action: None, command: Some(RibbonCommand::FileAction("hide")), divider_before: false },
                MenuEntry { id: "file.quit", label_key: "Menu.File.Exit", shortcut_action: None, command: Some(RibbonCommand::FileAction("quit")), divider_before: true },
            ],
        },
        MenuGroupModel {
            id: "edit",
            label_key: "Menu.Edit",
            entries: vec![
                MenuEntry { id: "edit.undo", label_key: "Menu.Edit.Undo", shortcut_action: None, command: Some(RibbonCommand::FileAction("undo")), divider_before: false },
                MenuEntry { id: "edit.redo", label_key: "Menu.Edit.Redo", shortcut_action: None, command: Some(RibbonCommand::FileAction("redo")), divider_before: false },
                MenuEntry { id: "edit.copy_pgn", label_key: "Workbench.CopyPGN", shortcut_action: Some(KeyAction::CopyPgn), command: Some(RibbonCommand::Key(KeyAction::CopyPgn)), divider_before: true },
            ],
        },
        MenuGroupModel {
            id: "view",
            label_key: "Menu.View",
            entries: vec![
                MenuEntry { id: "view.reload", label_key: "Menu.View.Reload", shortcut_action: Some(KeyAction::ReloadWindow), command: Some(RibbonCommand::FileAction("reload")), divider_before: false },
                MenuEntry { id: "view.fullscreen", label_key: "Workbench.FullScreen", shortcut_action: Some(KeyAction::ToggleFullscreen), command: Some(RibbonCommand::ToggleFullscreen), divider_before: false },
                MenuEntry { id: "view.ribbon", label_key: "Workbench.ToggleRibbon", shortcut_action: Some(KeyAction::ToggleRibbon), command: Some(RibbonCommand::ToggleRibbon), divider_before: true },
                MenuEntry { id: "view.status_bar", label_key: "Workbench.StatusBar", shortcut_action: Some(KeyAction::ToggleStatusBar), command: Some(RibbonCommand::ToggleStatusBar), divider_before: false },
                MenuEntry { id: "view.flip", label_key: "Workbench.FlipBoard", shortcut_action: Some(KeyAction::SwapOrientation), command: Some(RibbonCommand::Key(KeyAction::SwapOrientation)), divider_before: true },
                MenuEntry { id: "view.prev", label_key: "Common.Back", shortcut_action: Some(KeyAction::PreviousMove), command: Some(RibbonCommand::Key(KeyAction::PreviousMove)), divider_before: false },
                MenuEntry { id: "view.logs", label_key: "Workbench.EngineLogs", shortcut_action: Some(KeyAction::ShowLogs), command: Some(RibbonCommand::OpenModal("engine-logs")), divider_before: true },
            ],
        },
        MenuGroupModel {
            id: "help",
            label_key: "Menu.Help",
            entries: vec![
                MenuEntry { id: "help.about", label_key: "Menu.Help.About", shortcut_action: None, command: Some(RibbonCommand::About), divider_before: false },
                MenuEntry { id: "help.update", label_key: "Menu.Help.CheckUpdate", shortcut_action: None, command: Some(RibbonCommand::FileAction("check-update")), divider_before: false },
                MenuEntry { id: "help.settings", label_key: "SideBar.Settings", shortcut_action: Some(KeyAction::OpenSettings), command: Some(RibbonCommand::Navigate("/settings")), divider_before: true },
            ],
        },
    ]
}

pub fn command_palette_items() -> Vec<CommandPaletteItem> {
    vec![
        CommandPaletteItem { id: "new-analysis", label_key: "Workbench.NewAnalysis", category_key: "Workbench.Home", command: RibbonCommand::NewAnalysis, keywords: &["new", "analysis", "tab"] },
        CommandPaletteItem { id: "new-game", label_key: "Workbench.NewGame", category_key: "Workbench.Home", command: RibbonCommand::NewGame, keywords: &["new", "game", "play"] },
        CommandPaletteItem { id: "open-file", label_key: "Menu.File.OpenFile", category_key: "Menu.File", command: RibbonCommand::Key(KeyAction::OpenFile), keywords: &["open", "pgn", "file"] },
        CommandPaletteItem { id: "save-file", label_key: "Menu.File.Save", category_key: "Menu.File", command: RibbonCommand::Key(KeyAction::SaveFile), keywords: &["save", "pgn"] },
        CommandPaletteItem { id: "settings", label_key: "SideBar.Settings", category_key: "Menu.Help", command: RibbonCommand::Navigate("/settings"), keywords: &["settings", "preferences"] },
        CommandPaletteItem { id: "toggle-ribbon", label_key: "Workbench.ToggleRibbon", category_key: "Menu.View", command: RibbonCommand::ToggleRibbon, keywords: &["ribbon", "toggle"] },
        CommandPaletteItem { id: "toggle-status-bar", label_key: "Workbench.StatusBar", category_key: "Menu.View", command: RibbonCommand::ToggleStatusBar, keywords: &["status", "bar"] },
        CommandPaletteItem { id: "toggle-fullscreen", label_key: "Workbench.FullScreen", category_key: "Menu.View", command: RibbonCommand::ToggleFullscreen, keywords: &["fullscreen"] },
        CommandPaletteItem { id: "reload", label_key: "Menu.View.Reload", category_key: "Menu.View", command: RibbonCommand::FileAction("reload"), keywords: &["reload"] },
        CommandPaletteItem { id: "logs", label_key: "Workbench.EngineLogs", category_key: "Menu.View", command: RibbonCommand::OpenModal("engine-logs"), keywords: &["logs", "engine"] },
        CommandPaletteItem { id: "about", label_key: "Menu.Help.About", category_key: "Menu.Help", command: RibbonCommand::About, keywords: &["about", "version"] },
        CommandPaletteItem { id: "check-update", label_key: "Menu.Help.CheckUpdate", category_key: "Menu.Help", command: RibbonCommand::FileAction("check-update"), keywords: &["update", "check"] },
        CommandPaletteItem { id: "flip-board", label_key: "Workbench.FlipBoard", category_key: "Menu.View", command: RibbonCommand::Key(KeyAction::SwapOrientation), keywords: &["flip", "board"] },
        CommandPaletteItem { id: "prev-move", label_key: "Common.Back", category_key: "Menu.View", command: RibbonCommand::Key(KeyAction::PreviousMove), keywords: &["previous", "back", "move"] },
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellModal {
    About,
    QuitConfirm {
        dirty_tabs: usize,
        running_reports: usize,
    },
    CloseTabConfirm {
        tab_id: String,
        tab_name: String,
    },
    /// Generic named modal/panel surface opened from ribbon/menu actions.
    /// `id` is a stable action id (e.g. "game-info", "kibitzers").
    Named {
        id: &'static str,
        title_key: &'static str,
    },
}

/// Persisted shell chrome and transient host state. Nothing here is GPUI
/// specific; the view mutates these values and asks for a redraw.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellChromeState {
    pub active_ribbon: RibbonTab,
    pub ribbon_collapsed: bool,
    pub show_status_bar: bool,
    pub native_title_bar: bool,
    pub last_action: Option<String>,
    pub notifications: VecDeque<ShellNotification>,
    pub notification_history: VecDeque<ShellNotification>,
    pub next_notification_id: u64,
    pub modal: Option<ShellModal>,
    pub command_palette: CommandPaletteModel,
    pub command_palette_open: bool,
    pub page_minimized: bool,
    pub page_maximized: bool,
    // Board / view toggles
    pub board_sounds: bool,
    pub always_promote_queen: bool,
    pub board_2d: bool,
    pub auto_flip_board: bool,
    pub engine_arrows: bool,
    // Coach overlays
    pub threat_overlay: bool,
    pub coach_watching: bool,
    pub dynamic_hints: bool,
    pub spy_overlay: bool,
    pub opening_hints: bool,
    pub threatened_squares: bool,
    pub show_plans: bool,
    // Pane visibility (true = visible). Defaults on.
    pub pane_clocks: bool,
    pub pane_game_setup_notation: bool,
    pub pane_moves_controls: bool,
    pub pane_material: bool,
    pub pane_eval_chart: bool,
    pub pane_eval_bar: bool,
    pub pane_analysis_board: bool,
}

impl Default for ShellChromeState {
    fn default() -> Self {
        Self {
            active_ribbon: RibbonTab::Home,
            ribbon_collapsed: false,
            show_status_bar: true,
            native_title_bar: false,
            last_action: None,
            notifications: VecDeque::new(),
            notification_history: VecDeque::new(),
            next_notification_id: 0,
            modal: None,
            command_palette: CommandPaletteModel::default(),
            command_palette_open: false,
            page_minimized: false,
            page_maximized: false,
            board_sounds: true,
            always_promote_queen: false,
            board_2d: true,
            auto_flip_board: false,
            engine_arrows: true,
            threat_overlay: false,
            coach_watching: false,
            dynamic_hints: false,
            spy_overlay: false,
            opening_hints: false,
            threatened_squares: false,
            show_plans: false,
            pane_clocks: true,
            pane_game_setup_notation: true,
            pane_moves_controls: true,
            pane_material: true,
            pane_eval_chart: true,
            pane_eval_bar: true,
            pane_analysis_board: true,
        }
    }
}

impl ShellChromeState {
    pub fn restore(settings: &LegacySettings) -> Self {
        let d = Self::default();
        Self {
            ribbon_collapsed: settings
                .get_bool(RIBBON_COLLAPSED_KEY)
                .unwrap_or(d.ribbon_collapsed),
            show_status_bar: settings
                .get_bool(SHOW_STATUS_BAR_KEY)
                .unwrap_or(d.show_status_bar),
            native_title_bar: settings
                .get_bool(NATIVE_TITLE_BAR_KEY)
                .unwrap_or(d.native_title_bar),
            board_sounds: settings.get_bool("wb-board-sounds").unwrap_or(d.board_sounds),
            always_promote_queen: settings
                .get_bool("wb-always-promote-queen")
                .unwrap_or(d.always_promote_queen),
            board_2d: settings.get_bool("wb-board-2d").unwrap_or(d.board_2d),
            auto_flip_board: settings
                .get_bool("wb-auto-flip-board")
                .unwrap_or(d.auto_flip_board),
            engine_arrows: settings
                .get_bool("wb-engine-arrows")
                .unwrap_or(d.engine_arrows),
            threat_overlay: settings
                .get_bool("wb-threat-overlay")
                .unwrap_or(d.threat_overlay),
            coach_watching: settings
                .get_bool("wb-coach-watching")
                .unwrap_or(d.coach_watching),
            dynamic_hints: settings
                .get_bool("wb-dynamic-hints")
                .unwrap_or(d.dynamic_hints),
            spy_overlay: settings.get_bool("wb-spy-overlay").unwrap_or(d.spy_overlay),
            opening_hints: settings
                .get_bool("wb-opening-hints")
                .unwrap_or(d.opening_hints),
            threatened_squares: settings
                .get_bool("wb-threatened-squares")
                .unwrap_or(d.threatened_squares),
            show_plans: settings.get_bool("wb-show-plans").unwrap_or(d.show_plans),
            pane_clocks: settings.get_bool("wb-pane-clocks").unwrap_or(d.pane_clocks),
            pane_game_setup_notation: settings
                .get_bool("wb-pane-game-setup-notation")
                .unwrap_or(d.pane_game_setup_notation),
            pane_moves_controls: settings
                .get_bool("wb-pane-moves-controls")
                .unwrap_or(d.pane_moves_controls),
            pane_material: settings
                .get_bool("wb-pane-material")
                .unwrap_or(d.pane_material),
            pane_eval_chart: settings
                .get_bool("wb-pane-eval-chart")
                .unwrap_or(d.pane_eval_chart),
            pane_eval_bar: settings
                .get_bool("wb-pane-eval-bar")
                .unwrap_or(d.pane_eval_bar),
            pane_analysis_board: settings
                .get_bool("wb-pane-analysis-board")
                .unwrap_or(d.pane_analysis_board),
            ..d
        }
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        settings.set(RIBBON_COLLAPSED_KEY, Value::Bool(self.ribbon_collapsed));
        settings.set(SHOW_STATUS_BAR_KEY, Value::Bool(self.show_status_bar));
        settings.set(NATIVE_TITLE_BAR_KEY, Value::Bool(self.native_title_bar));
        settings.set("wb-board-sounds", Value::Bool(self.board_sounds));
        settings.set("wb-always-promote-queen", Value::Bool(self.always_promote_queen));
        settings.set("wb-board-2d", Value::Bool(self.board_2d));
        settings.set("wb-auto-flip-board", Value::Bool(self.auto_flip_board));
        settings.set("wb-engine-arrows", Value::Bool(self.engine_arrows));
        settings.set("wb-threat-overlay", Value::Bool(self.threat_overlay));
        settings.set("wb-coach-watching", Value::Bool(self.coach_watching));
        settings.set("wb-dynamic-hints", Value::Bool(self.dynamic_hints));
        settings.set("wb-spy-overlay", Value::Bool(self.spy_overlay));
        settings.set("wb-opening-hints", Value::Bool(self.opening_hints));
        settings.set("wb-threatened-squares", Value::Bool(self.threatened_squares));
        settings.set("wb-show-plans", Value::Bool(self.show_plans));
        settings.set("wb-pane-clocks", Value::Bool(self.pane_clocks));
        settings.set(
            "wb-pane-game-setup-notation",
            Value::Bool(self.pane_game_setup_notation),
        );
        settings.set("wb-pane-moves-controls", Value::Bool(self.pane_moves_controls));
        settings.set("wb-pane-material", Value::Bool(self.pane_material));
        settings.set("wb-pane-eval-chart", Value::Bool(self.pane_eval_chart));
        settings.set("wb-pane-eval-bar", Value::Bool(self.pane_eval_bar));
        settings.set("wb-pane-analysis-board", Value::Bool(self.pane_analysis_board));
    }

    pub fn toggle_ribbon(&mut self) {
        self.ribbon_collapsed = !self.ribbon_collapsed;
    }

    pub fn toggle_status_bar(&mut self) {
        self.show_status_bar = !self.show_status_bar;
    }

    pub fn on_route_changed(&mut self) {
        self.page_minimized = false;
        self.page_maximized = false;
    }

    pub fn push_notification(
        &mut self,
        title_key: &'static str,
        message: impl Into<String>,
        kind: NotificationKind,
    ) -> u64 {
        let id = self.next_notification_id;
        self.next_notification_id = self.next_notification_id.wrapping_add(1);
        let n = ShellNotification::new(id, title_key, message, kind);
        self.notification_history.push_back(n.clone());
        while self.notification_history.len() > 100 {
            let _ = self.notification_history.pop_front();
        }
        while self.notifications.len() >= MAX_NOTIFICATIONS {
            let _ = self.notifications.pop_front();
        }
        self.notifications.push_back(n);
        id
    }

    pub fn push_notification_with_actions(
        &mut self,
        title_key: &'static str,
        message: impl Into<String>,
        kind: NotificationKind,
        actions: Vec<NotificationAction>,
    ) -> u64 {
        let id = self.next_notification_id;
        self.next_notification_id = self.next_notification_id.wrapping_add(1);
        let mut n = ShellNotification::new(id, title_key, message, kind);
        n.actions = actions;
        self.notification_history.push_back(n.clone());
        while self.notification_history.len() > 100 {
            let _ = self.notification_history.pop_front();
        }
        while self.notifications.len() >= MAX_NOTIFICATIONS {
            let _ = self.notifications.pop_front();
        }
        self.notifications.push_back(n);
        id
    }

    pub fn dismiss_notification(&mut self, id: u64) {
        self.notifications.retain(|n| n.id != id);
        if let Some(n) = self.notification_history.iter_mut().find(|n| n.id == id) {
            n.read = true;
        }
    }

    pub fn notification_history(&self) -> &VecDeque<ShellNotification> {
        &self.notification_history
    }

    pub fn dismiss_notification(&mut self, id: u64) {
        self.notifications.retain(|notification| notification.id != id);
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
    }

    pub fn open_named_modal(&mut self, id: &'static str) {
        let title_key = match id {
            "game-info" => "Workbench.GameInfo",
            "piece-sets" => "Workbench.PieceSets2D",
            "board-presets" => "Workbench.BoardColorPresets",
            "surface-presets" => "Workbench.SurfacePresets3D",
            "coach-hint" => "Workbench.Hint",
            "coach-suggestion" => "Workbench.Suggestion",
            "explain-moves" => "Workbench.ExplainMoves",
            "assisted-calculation" => "Workbench.AssistedCalculation",
            "analyze-dataset" => "Workbench.AnalyzeDataset",
            "openings-book" => "Workbench.OpeningsBook",
            "opening-training" => "Workbench.OpeningTraining",
            "kibitzers" => "Kibitzers.Title",
            "engine-match" => "Workbench.EngineMatch",
            "tournament" => "Workbench.Tournament",
            "epd-suite" => "Workbench.EPDTestSuite",
            "endgame-library" => "Training.EndgameLibrary",
            "print-game" => "Menu.File.PrintGame",
            "print-diagram" => "Menu.File.PrintDiagram",
            "print-evaluation" => "Menu.File.PrintEvaluation",
            "print-scoresheet" => "Menu.File.PrintScoresheet",
            "check-update" => "Menu.Help.CheckUpdate",
            _ => "Board.Tabs.Info",
        };
        self.modal = Some(ShellModal::Named { id, title_key });
    }

    /// Toggles a named boolean setting. Returns the new value when recognized.
    pub fn toggle_setting(&mut self, name: &str) -> Option<bool> {
        let slot = match name {
            "board-sounds" => &mut self.board_sounds,
            "always-promote-queen" => &mut self.always_promote_queen,
            "board-2d" => &mut self.board_2d,
            "auto-flip-board" => &mut self.auto_flip_board,
            "engine-arrows" => &mut self.engine_arrows,
            "threat-overlay" => &mut self.threat_overlay,
            "coach-watching" => &mut self.coach_watching,
            "dynamic-hints" => &mut self.dynamic_hints,
            "spy-overlay" => &mut self.spy_overlay,
            "opening-hints" => &mut self.opening_hints,
            "threatened-squares" => &mut self.threatened_squares,
            "show-plans" => &mut self.show_plans,
            _ => return None,
        };
        *slot = !*slot;
        Some(*slot)
    }

    /// Toggles a named pane visibility. Returns the new value when recognized.
    pub fn toggle_pane(&mut self, name: &str) -> Option<bool> {
        let slot = match name {
            "clocks" => &mut self.pane_clocks,
            "game-setup-notation" | "moves-controls" => &mut self.pane_game_setup_notation,
            "material" => &mut self.pane_material,
            "eval-chart" => &mut self.pane_eval_chart,
            "eval-bar" => &mut self.pane_eval_bar,
            "analysis-board" => &mut self.pane_analysis_board,
            _ => return None,
        };
        *slot = !*slot;
        Some(*slot)
    }
}

/// Pure `EngineEvent` subscription boundary: consumers feed events received
/// from an `engine::EventReceiver` into the `EngineStateModel`. This crate
/// never starts or signals an engine process.
#[derive(Clone, Debug, Default)]
pub struct EngineEventBridge {
    model: EngineStateModel,
    applied: u64,
    ignored: u64,
    last_ignored: Option<IgnoreReason>,
}

impl EngineEventBridge {
    pub fn new(model: EngineStateModel) -> Self {
        Self {
            model,
            applied: 0,
            ignored: 0,
            last_ignored: None,
        }
    }

    pub fn model(&self) -> &EngineStateModel {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut EngineStateModel {
        &mut self.model
    }

    pub fn applied_count(&self) -> u64 {
        self.applied
    }

    pub fn ignored_count(&self) -> u64 {
        self.ignored
    }

    pub fn last_ignored(&self) -> Option<IgnoreReason> {
        self.last_ignored
    }

    pub fn apply(&mut self, event: &EngineEvent) -> EventApply {
        let outcome = self.model.apply_event(event);
        match &outcome {
            EventApply::Applied(_) => self.applied = self.applied.saturating_add(1),
            EventApply::Ignored(reason) => {
                self.ignored = self.ignored.saturating_add(1);
                self.last_ignored = Some(*reason);
            }
        }
        outcome
    }

    /// Drains at most one bounded subscriber queue without blocking. Returns
    /// the number of events processed.
    pub fn drain_receiver(&mut self, receiver: &EventReceiver) -> usize {
        let mut processed = 0;
        while processed < engine::EVENT_QUEUE_CAPACITY {
            let Ok(event) = receiver.try_recv() else {
                break;
            };
            let _ = self.apply(&event);
            processed += 1;
        }
        processed
    }
}

/// Convenience for the shell: whether an event only affects rendering state
/// that is not yet shown by the skeleton screens.
pub fn is_engine_activity_event(kind: &EngineEventKind) -> bool {
    matches!(
        kind,
        EngineEventKind::AnalysisInfo(_)
            | EngineEventKind::BestMove { .. }
            | EngineEventKind::StateChanged(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{EngineEvent, EngineEventKind, EngineId, EngineInfo, EngineState, Generation};
    use platform::settings::LegacySettings;
    use serde_json::json;

    use crate::engine_state::InstanceId;

    #[test]
    fn ribbon_and_page_definitions_cover_all_v033_entries() {
        assert_eq!(RibbonTab::ALL.len(), 10);
        let ids: Vec<&str> = RibbonTab::ALL.iter().map(|tab| tab.id()).collect();
        assert_eq!(
            ids,
            vec![
                "home", "insert", "board", "training", "coach", "analysis", "engine",
                "library", "users", "view"
            ]
        );
        for tab in RibbonTab::ALL {
            assert!(!tab.label_key().is_empty());
            let groups = ribbon_groups(tab);
            assert!(!groups.is_empty(), "{} has groups", tab.id());
            for group in groups {
                assert!(!group.label_key.is_empty());
                assert!(!group.items.is_empty());
                for item in group.items {
                    assert!(!item.label_key.is_empty());
                }
            }
        }
        assert_eq!(PAGE_TABS.len(), 5);
        assert!(page_tab_active(&Route::DatabaseDetail { database_id: "x".into() }, "/databases"));
        assert!(!page_tab_active(&Route::Settings, "/databases"));
        assert!(page_tab_active(&Route::Engines { selected: Some(2) }, "/engines"));
        assert!(page_tab_active(&Route::Workbench, "/"));
        assert!(!page_tab_active(&Route::Accounts, "/"));
        assert_eq!(page_title_key(&Route::Workbench), "Workbench.BoardWorkspace");
        assert_eq!(pane_label_key(PaneId::Left), "SideBar.Board");
    }

    #[test]
    fn chrome_flags_restore_persist_and_toggle_without_touching_unknown_keys() {
        let mut settings = LegacySettings::new();
        settings.set(RIBBON_COLLAPSED_KEY, json!("true"));
        settings.set(SHOW_STATUS_BAR_KEY, json!(false));
        settings.set("future-key", json!({"keep": true}));
        let mut chrome = ShellChromeState::restore(&settings);
        assert!(chrome.ribbon_collapsed);
        assert!(!chrome.show_status_bar);
        assert!(!chrome.native_title_bar);
        chrome.toggle_ribbon();
        chrome.toggle_status_bar();
        chrome.native_title_bar = true;
        chrome.persist(&mut settings);
        assert_eq!(settings.get_bool(RIBBON_COLLAPSED_KEY), Some(false));
        assert_eq!(settings.get_bool(SHOW_STATUS_BAR_KEY), Some(true));
        assert_eq!(settings.get_bool(NATIVE_TITLE_BAR_KEY), Some(true));
        assert_eq!(settings.get_raw("future-key"), Some(&json!({"keep": true})));
    }

    #[test]
    fn notification_queue_is_bounded_and_dismissable() {
        let mut chrome = ShellChromeState::default();
        for i in 0..(MAX_NOTIFICATIONS + 4) {
            chrome.push_notification(
                "Common.Error",
                format!("message {i}"),
                NotificationKind::Error,
            );
        }
        assert_eq!(chrome.notifications.len(), MAX_NOTIFICATIONS);
        let first = chrome.notifications.front().unwrap().clone();
        assert_eq!(first.message, "message 4");
        chrome.dismiss_notification(first.id);
        assert_eq!(chrome.notifications.len(), MAX_NOTIFICATIONS - 1);
        assert!(chrome.notifications.iter().all(|n| n.id != first.id));
    }

    #[test]
    fn window_geometry_restores_from_window_state_and_clamps() {
        let saved = WindowGeometry::load_from_path(Path::new("/missing/window-state.json"), "main");
        assert_eq!(saved, None);

        let json = r#"{
            "main": {
                "width": 1600, "height": 1000,
                "x": 40, "y": 60, "maximized": true
            },
            "other": {"width": 10}
        }"#;
        let geometry = WindowGeometry::parse_window_state_json(json, "main").unwrap();
        assert_eq!(geometry.width, 1600.0);
        assert_eq!(geometry.height, 1000.0);
        assert_eq!(geometry.x, Some(40.0));
        assert_eq!(geometry.y, Some(60.0));
        assert!(geometry.maximized);

        let tiny = WindowGeometry::parse_window_state_json(
            r#"{"main":{"width":10,"height":20,"x":-5,"y":"30"}}"#,
            "main",
        )
        .unwrap();
        assert_eq!(tiny.width, MIN_WINDOW_WIDTH);
        assert_eq!(tiny.height, MIN_WINDOW_HEIGHT);
        assert_eq!(tiny.x, None);
        assert_eq!(tiny.y, Some(30.0));
        assert!(!tiny.maximized);

        let missing = WindowGeometry::parse_window_state_json(
            r#"{"main":{"width":"bad","height":null}}"#,
            "main",
        )
        .unwrap();
        assert_eq!(missing, WindowGeometry::default());
        assert_eq!(
            WindowGeometry::parse_window_state_json("not json", "main"),
            None
        );
        assert_eq!(
            WindowGeometry::parse_window_state_json(r#"{"other":{}}"#, "main"),
            None
        );
        assert_eq!(
            WindowGeometry::default().clamp(),
            WindowGeometry::default()
        );
    }

    #[test]
    fn engine_bridge_applies_events_and_counts_stale_ignores() {
        let mut bridge = EngineEventBridge::default();
        bridge.model_mut().register_host(
            "tab-1",
            InstanceId::new("sf"),
            EngineId::new(1),
            Generation::new(2),
        );
        let ready = EngineEvent {
            engine_id: EngineId::new(1),
            generation: Generation::new(2),
            search_id: None,
            kind: EngineEventKind::Ready(EngineInfo {
                name: "Stockfish".to_owned(),
                author: "Test".to_owned(),
                options: vec![],
            }),
        };
        assert!(matches!(bridge.apply(&ready), EventApply::Applied(_)));
        assert_eq!(bridge.applied_count(), 1);
        assert_eq!(
            bridge.model().host("tab-1", &InstanceId::new("sf")).unwrap().state,
            EngineState::Ready
        );

        let stale = EngineEvent {
            generation: Generation::new(1),
            ..ready.clone()
        };
        assert_eq!(
            bridge.apply(&stale),
            EventApply::Ignored(IgnoreReason::StaleGeneration)
        );
        assert_eq!(bridge.ignored_count(), 1);
        assert_eq!(bridge.last_ignored(), Some(IgnoreReason::StaleGeneration));
        assert!(is_engine_activity_event(&EngineEventKind::StateChanged(
            EngineState::Searching
        )));
        assert!(!is_engine_activity_event(&EngineEventKind::Ready(
            EngineInfo {
                name: String::new(),
                author: String::new(),
                options: vec![],
            }
        )));
    }

    #[test]
    fn route_changes_reset_page_window_state() {
        let mut chrome = ShellChromeState::default();
        chrome.page_minimized = true;
        chrome.page_maximized = true;
        chrome.on_route_changed();
        assert!(!chrome.page_minimized);
        assert!(!chrome.page_maximized);
    }

    #[test]
    fn shortcut_display_and_recording_match_v033_format() {
        assert_eq!(
            shortcut_display_tokens("meta+shift+o", PlatformKind::Linux),
            vec!["ctrl", "shift", "o"]
        );
        assert_eq!(
            shortcut_display_tokens("cmd+shift+o", PlatformKind::MacOs),
            vec!["⌘", "⇧", "o"]
        );
        assert_eq!(
            shortcut_display_tokens("ctrl+alt+arrowup", PlatformKind::MacOs),
            vec!["⌃", "⌥", "arrowup"]
        );
        assert_eq!(shortcut_display("", PlatformKind::Linux), "");
        assert_eq!(
            shortcut_from_key("O", true, false, true, false, PlatformKind::Linux),
            Some("ctrl+shift+o".to_owned())
        );
        assert_eq!(
            shortcut_from_key("o", false, true, false, false, PlatformKind::MacOs),
            Some("cmd+o".to_owned())
        );
        assert_eq!(
            shortcut_from_key("o", false, true, false, false, PlatformKind::Linux),
            Some("ctrl+o".to_owned())
        );
        assert_eq!(
            shortcut_from_key("left", false, false, true, false, PlatformKind::Linux),
            Some("shift+arrowleft".to_owned())
        );
        assert_eq!(
            shortcut_from_key("F12", false, false, false, false, PlatformKind::Linux),
            Some("f12".to_owned())
        );
        assert_eq!(
            shortcut_from_key("control", true, false, false, false, PlatformKind::Linux),
            None
        );
        assert_eq!(locale_display_name("de-DE"), "Deutsch");
        assert_eq!(locale_display_name("en-US"), "English (US)");
    }

    #[test]
    fn window_state_writeback_preserves_other_labels_and_previous_xy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".window-state.json");
        std::fs::write(
            &path,
            r#"{
                "other": {"width": 10, "x": 7},
                "main": {"width": 1200, "height": 800, "x": 10, "y": 20, "visible": false, "future": "keep"}
            }"#,
        )
        .unwrap();
        let geometry = WindowGeometry {
            width: 1440.0,
            height: 900.0,
            x: Some(40.0),
            y: Some(60.0),
            maximized: true,
        };
        assert_eq!(
            geometry.write_to_path(&path, "main", true).unwrap(),
            WriteOutcome::Written
        );
        let root: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(root["other"]["width"], 10);
        assert_eq!(root["other"]["x"], 7);
        let main = &root["main"];
        assert_eq!(main["width"], 1440);
        assert_eq!(main["height"], 900);
        assert_eq!(main["x"], 40);
        assert_eq!(main["y"], 60);
        assert_eq!(main["prev_x"], 10);
        assert_eq!(main["prev_y"], 20);
        assert_eq!(main["maximized"], true);
        assert_eq!(main["visible"], false);
        assert_eq!(main["future"], "keep");
        assert_eq!(main["decorated"], true);

        let restored = WindowGeometry::load_from_path(&path, "main").unwrap();
        assert_eq!(restored, geometry);
        assert_eq!(
            geometry.write_to_path(&path, "main", true).unwrap(),
            WriteOutcome::Unchanged
        );
    }

    #[test]
    fn settings_categories_cover_implemented_shell_sections() {
        assert_eq!(SettingsCategory::ALL.len(), 3);
        for category in SettingsCategory::ALL {
            assert!(!category.label_key().is_empty());
            assert!(!category.description_key().is_empty());
        }
        assert_eq!(SettingsCategory::default(), SettingsCategory::Appearance);
    }
}
