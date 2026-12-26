//! Keybindings matching v0.3.3 `src/state/keybinds.ts`.
//!
//! - Default actions, names and keys are copied verbatim.
//! - A `meta` token normalizes to `cmd` on macOS and `ctrl` elsewhere, matching
//!   the current `defaultStorage.setItem` replacement.
//! - The persisted format is the same `chess-keybinds-v1` localStorage JSON
//!   object (`{ "ACTION": { "name": "...", "keys": "..." } }`).

use std::collections::BTreeMap;

use platform::paths::PlatformKind;
use platform::settings::LegacySettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const KEYBINDS_STORAGE_KEY: &str = "chess-keybinds-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KeyAction {
    OpenFile,
    SaveFile,
    CopyPgn,
    SwapOrientation,
    ClearShapes,
    NextMove,
    PreviousMove,
    GoToBranchStart,
    GoToBranchEnd,
    GoToStart,
    GoToEnd,
    NextBranch,
    PreviousBranch,
    NextBranching,
    PreviousBranching,
    DeleteMove,
    ToggleEvalBar,
    PracticeTab,
    AnalysisTab,
    DatabaseTab,
    AnnotateTab,
    InfoTab,
    AnnotationBrilliant,
    AnnotationGood,
    AnnotationInteresting,
    AnnotationDubious,
    AnnotationMistake,
    AnnotationBlunder,
    ToggleAllEngines,
    ToggleBlur,
    GenerateReport,
    PreviousGame,
    NextGame,
    // Shell/menu/navigation parity actions
    CloseTab,
    CycleTabNext,
    CycleTabPrev,
    #[serde(rename = "SELECT_TAB_1")]
    SelectTab1,
    #[serde(rename = "SELECT_TAB_2")]
    SelectTab2,
    #[serde(rename = "SELECT_TAB_3")]
    SelectTab3,
    #[serde(rename = "SELECT_TAB_4")]
    SelectTab4,
    #[serde(rename = "SELECT_TAB_5")]
    SelectTab5,
    #[serde(rename = "SELECT_TAB_6")]
    SelectTab6,
    #[serde(rename = "SELECT_TAB_7")]
    SelectTab7,
    #[serde(rename = "SELECT_TAB_8")]
    SelectTab8,
    #[serde(rename = "SELECT_TAB_9")]
    SelectTab9,
    NewWindow,
    OpenSettings,
    ReloadWindow,
    ToggleFullscreen,
    ToggleRibbon,
    ToggleStatusBar,
    ShowLogs,
    CommandPalette,
    NewAnalysisTab,
}

impl KeyAction {
    pub const ALL: [Self; 54] = [
        Self::OpenFile,
        Self::SaveFile,
        Self::CopyPgn,
        Self::SwapOrientation,
        Self::ClearShapes,
        Self::NextMove,
        Self::PreviousMove,
        Self::GoToBranchStart,
        Self::GoToBranchEnd,
        Self::GoToStart,
        Self::GoToEnd,
        Self::NextBranch,
        Self::PreviousBranch,
        Self::NextBranching,
        Self::PreviousBranching,
        Self::DeleteMove,
        Self::ToggleEvalBar,
        Self::PracticeTab,
        Self::AnalysisTab,
        Self::DatabaseTab,
        Self::AnnotateTab,
        Self::InfoTab,
        Self::AnnotationBrilliant,
        Self::AnnotationGood,
        Self::AnnotationInteresting,
        Self::AnnotationDubious,
        Self::AnnotationMistake,
        Self::AnnotationBlunder,
        Self::ToggleAllEngines,
        Self::ToggleBlur,
        Self::GenerateReport,
        Self::PreviousGame,
        Self::NextGame,
        Self::CloseTab,
        Self::CycleTabNext,
        Self::CycleTabPrev,
        Self::SelectTab1,
        Self::SelectTab2,
        Self::SelectTab3,
        Self::SelectTab4,
        Self::SelectTab5,
        Self::SelectTab6,
        Self::SelectTab7,
        Self::SelectTab8,
        Self::SelectTab9,
        Self::NewWindow,
        Self::OpenSettings,
        Self::ReloadWindow,
        Self::ToggleFullscreen,
        Self::ToggleRibbon,
        Self::ToggleStatusBar,
        Self::ShowLogs,
        Self::CommandPalette,
        Self::NewAnalysisTab,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenFile => "OPEN_FILE",
            Self::SaveFile => "SAVE_FILE",
            Self::CopyPgn => "COPY_PGN",
            Self::SwapOrientation => "SWAP_ORIENTATION",
            Self::ClearShapes => "CLEAR_SHAPES",
            Self::NextMove => "NEXT_MOVE",
            Self::PreviousMove => "PREVIOUS_MOVE",
            Self::GoToBranchStart => "GO_TO_BRANCH_START",
            Self::GoToBranchEnd => "GO_TO_BRANCH_END",
            Self::GoToStart => "GO_TO_START",
            Self::GoToEnd => "GO_TO_END",
            Self::NextBranch => "NEXT_BRANCH",
            Self::PreviousBranch => "PREVIOUS_BRANCH",
            Self::NextBranching => "NEXT_BRANCHING",
            Self::PreviousBranching => "PREVIOUS_BRANCHING",
            Self::DeleteMove => "DELETE_MOVE",
            Self::ToggleEvalBar => "TOGGLE_EVAL_BAR",
            Self::PracticeTab => "PRACTICE_TAB",
            Self::AnalysisTab => "ANALYSIS_TAB",
            Self::DatabaseTab => "DATABASE_TAB",
            Self::AnnotateTab => "ANNOTATE_TAB",
            Self::InfoTab => "INFO_TAB",
            Self::AnnotationBrilliant => "ANNOTATION_BRILLIANT",
            Self::AnnotationGood => "ANNOTATION_GOOD",
            Self::AnnotationInteresting => "ANNOTATION_INTERESTING",
            Self::AnnotationDubious => "ANNOTATION_DUBIOUS",
            Self::AnnotationMistake => "ANNOTATION_MISTAKE",
            Self::AnnotationBlunder => "ANNOTATION_BLUNDER",
            Self::ToggleAllEngines => "TOGGLE_ALL_ENGINES",
            Self::ToggleBlur => "TOGGLE_BLUR",
            Self::GenerateReport => "GENERATE_REPORT",
            Self::PreviousGame => "PREVIOUS_GAME",
            Self::NextGame => "NEXT_GAME",
            Self::CloseTab => "CLOSE_TAB",
            Self::CycleTabNext => "CYCLE_TAB_NEXT",
            Self::CycleTabPrev => "CYCLE_TAB_PREV",
            Self::SelectTab1 => "SELECT_TAB_1",
            Self::SelectTab2 => "SELECT_TAB_2",
            Self::SelectTab3 => "SELECT_TAB_3",
            Self::SelectTab4 => "SELECT_TAB_4",
            Self::SelectTab5 => "SELECT_TAB_5",
            Self::SelectTab6 => "SELECT_TAB_6",
            Self::SelectTab7 => "SELECT_TAB_7",
            Self::SelectTab8 => "SELECT_TAB_8",
            Self::SelectTab9 => "SELECT_TAB_9",
            Self::NewWindow => "NEW_WINDOW",
            Self::OpenSettings => "OPEN_SETTINGS",
            Self::ReloadWindow => "RELOAD_WINDOW",
            Self::ToggleFullscreen => "TOGGLE_FULLSCREEN",
            Self::ToggleRibbon => "TOGGLE_RIBBON",
            Self::ToggleStatusBar => "TOGGLE_STATUS_BAR",
            Self::ShowLogs => "SHOW_LOGS",
            Self::CommandPalette => "COMMAND_PALETTE",
            Self::NewAnalysisTab => "NEW_ANALYSIS_TAB",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::OpenFile => "Open File",
            Self::SaveFile => "Save File",
            Self::CopyPgn => "Copy PGN",
            Self::SwapOrientation => "Swap orientation",
            Self::ClearShapes => "Clear shapes",
            Self::NextMove => "Next move",
            Self::PreviousMove => "Previous move",
            Self::GoToBranchStart => "Go to start of branch",
            Self::GoToBranchEnd => "Go to end of branch",
            Self::GoToStart => "Go to start of game",
            Self::GoToEnd => "Go to end of game",
            Self::NextBranch => "Next branch",
            Self::PreviousBranch => "Previous branch",
            Self::NextBranching => "Next branching point",
            Self::PreviousBranching => "Previous branching point",
            Self::DeleteMove => "Delete move",
            Self::ToggleEvalBar => "Toggle Eval Bar and Arrows",
            Self::PracticeTab => "Go to practice tab",
            Self::AnalysisTab => "Go to analysis tab",
            Self::DatabaseTab => "Go to database tab",
            Self::AnnotateTab => "Go to annotate tab",
            Self::InfoTab => "Go to info tab",
            Self::AnnotationBrilliant => "Toggle brilliant move annotation",
            Self::AnnotationGood => "Toggle good move annotation",
            Self::AnnotationInteresting => "Toggle interesting move annotation",
            Self::AnnotationDubious => "Toggle dubious move annotation",
            Self::AnnotationMistake => "Toggle mistake move annotation",
            Self::AnnotationBlunder => "Toggle blunder move annotation",
            Self::ToggleAllEngines => "Toggle all engines",
            Self::ToggleBlur => "Toggle blur",
            Self::GenerateReport => "Generate game report",
            Self::PreviousGame => "Previous game",
            Self::NextGame => "Next game",
            Self::CloseTab => "Close tab",
            Self::CycleTabNext => "Next tab",
            Self::CycleTabPrev => "Previous tab",
            Self::SelectTab1 => "Select tab 1",
            Self::SelectTab2 => "Select tab 2",
            Self::SelectTab3 => "Select tab 3",
            Self::SelectTab4 => "Select tab 4",
            Self::SelectTab5 => "Select tab 5",
            Self::SelectTab6 => "Select tab 6",
            Self::SelectTab7 => "Select tab 7",
            Self::SelectTab8 => "Select tab 8",
            Self::SelectTab9 => "Select tab 9",
            Self::NewWindow => "New window",
            Self::OpenSettings => "Open settings",
            Self::ReloadWindow => "Reload window",
            Self::ToggleFullscreen => "Toggle fullscreen",
            Self::ToggleRibbon => "Toggle ribbon",
            Self::ToggleStatusBar => "Toggle status bar",
            Self::ShowLogs => "Show logs",
            Self::CommandPalette => "Command palette",
            Self::NewAnalysisTab => "New analysis tab",
        }
    }

    fn default_template(self) -> &'static str {
        match self {
            Self::OpenFile => "meta+o",
            Self::SaveFile => "meta+s",
            Self::CopyPgn => "meta+k",
            Self::SwapOrientation => "f",
            Self::ClearShapes => "ctrl+l",
            Self::NextMove => "arrowright",
            Self::PreviousMove => "arrowleft",
            Self::GoToBranchStart => "arrowup",
            Self::GoToBranchEnd => "arrowdown",
            Self::GoToStart => "shift+arrowup",
            Self::GoToEnd => "shift+arrowdown",
            Self::NextBranch => "c",
            Self::PreviousBranch => "x",
            Self::NextBranching => "shift+arrowright",
            Self::PreviousBranching => "shift+arrowleft",
            Self::DeleteMove => "delete",
            Self::ToggleEvalBar => "z",
            Self::PracticeTab => "p",
            Self::AnalysisTab => "a",
            Self::DatabaseTab => "b",
            Self::AnnotateTab => "d",
            Self::InfoTab => "i",
            Self::AnnotationBrilliant => "1",
            Self::AnnotationGood => "2",
            Self::AnnotationInteresting => "3",
            Self::AnnotationDubious => "4",
            Self::AnnotationMistake => "5",
            Self::AnnotationBlunder => "6",
            Self::ToggleAllEngines => "ctrl+a",
            Self::ToggleBlur => "ctrl+b",
            Self::GenerateReport => "f12",
            Self::PreviousGame => "pageup",
            Self::NextGame => "pagedown",
            Self::CloseTab => "meta+w",
            Self::CycleTabNext => "ctrl+tab",
            Self::CycleTabPrev => "ctrl+shift+tab",
            Self::SelectTab1 => "alt+1",
            Self::SelectTab2 => "alt+2",
            Self::SelectTab3 => "alt+3",
            Self::SelectTab4 => "alt+4",
            Self::SelectTab5 => "alt+5",
            Self::SelectTab6 => "alt+6",
            Self::SelectTab7 => "alt+7",
            Self::SelectTab8 => "alt+8",
            Self::SelectTab9 => "alt+9",
            Self::NewWindow => "meta+shift+n",
            Self::OpenSettings => "meta+,",
            Self::ReloadWindow => "meta+r",
            Self::ToggleFullscreen => "f11",
            Self::ToggleRibbon => "meta+alt+r",
            Self::ToggleStatusBar => "meta+alt+s",
            Self::ShowLogs => "meta+shift+l",
            Self::CommandPalette => "meta+shift+p",
            Self::NewAnalysisTab => "meta+t",
        }
    }

    pub fn default_keys(self, platform: PlatformKind) -> String {
        normalize_keys_for_platform(self.default_template(), platform)
    }

    pub fn scope(self) -> ActionScope {
        match self {
            Self::OpenFile => ActionScope::Global,
            Self::SaveFile => ActionScope::Analysis,
            Self::CopyPgn | Self::ToggleBlur => ActionScope::Board,
            Self::SwapOrientation | Self::ToggleEvalBar => ActionScope::Board,
            Self::ClearShapes => ActionScope::Analysis,
            Self::NextMove
            | Self::PreviousMove
            | Self::GoToBranchStart
            | Self::GoToBranchEnd
            | Self::GoToStart
            | Self::GoToEnd
            | Self::NextBranch
            | Self::PreviousBranch
            | Self::NextBranching
            | Self::PreviousBranching
            | Self::DeleteMove
            | Self::PreviousGame
            | Self::NextGame => ActionScope::Board,
            Self::PracticeTab => ActionScope::AnalysisRepertoire,
            Self::AnalysisTab
            | Self::DatabaseTab
            | Self::AnnotateTab
            | Self::InfoTab
            | Self::AnnotationBrilliant
            | Self::AnnotationGood
            | Self::AnnotationInteresting
            | Self::AnnotationDubious
            | Self::AnnotationMistake
            | Self::AnnotationBlunder
            | Self::ToggleAllEngines
            | Self::GenerateReport => ActionScope::Analysis,
            Self::CloseTab
            | Self::CycleTabNext
            | Self::CycleTabPrev
            | Self::SelectTab1
            | Self::SelectTab2
            | Self::SelectTab3
            | Self::SelectTab4
            | Self::SelectTab5
            | Self::SelectTab6
            | Self::SelectTab7
            | Self::SelectTab8
            | Self::SelectTab9
            | Self::NewWindow
            | Self::OpenSettings
            | Self::ReloadWindow
            | Self::ToggleFullscreen
            | Self::ToggleRibbon
            | Self::ToggleStatusBar
            | Self::ShowLogs
            | Self::CommandPalette
            | Self::NewAnalysisTab => ActionScope::Global,
        }
    }
}

/// Where an action is registered in the v0.3.3 screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionScope {
    /// Root layout, any route (`OPEN_FILE`).
    Global,
    /// Analysis or play tab board/notation/info (`TabType::has_board_features`).
    Board,
    /// Analysis tab only.
    Analysis,
    /// Analysis tab of a repertoire (`PRACTICE_TAB`).
    AnalysisRepertoire,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub name: String,
    pub keys: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMap {
    bindings: BTreeMap<KeyAction, KeyBinding>,
}

impl KeyMap {
    pub fn default_for(platform: PlatformKind) -> Self {
        let mut bindings = BTreeMap::new();
        for action in KeyAction::ALL {
            bindings.insert(
                action,
                KeyBinding {
                    name: action.display_name().to_owned(),
                    keys: action.default_keys(platform),
                },
            );
        }
        Self { bindings }
    }

    pub fn get(&self, action: KeyAction) -> Option<&KeyBinding> {
        self.bindings.get(&action)
    }

    pub fn keys(&self, action: KeyAction) -> &str {
        self.bindings
            .get(&action)
            .map(|binding| binding.keys.as_str())
            .unwrap_or("")
    }

    pub fn set_keys(&mut self, action: KeyAction, keys: impl Into<String>) {
        let entry = self.bindings.entry(action).or_insert_with(|| KeyBinding {
            name: action.display_name().to_owned(),
            keys: action.default_keys(PlatformKind::Linux),
        });
        entry.keys = keys.into();
    }

    pub fn reset(&mut self, platform: PlatformKind) {
        *self = Self::default_for(platform);
    }

    pub fn reset_action(&mut self, action: KeyAction, platform: PlatformKind) {
        self.bindings.insert(
            action,
            KeyBinding {
                name: action.display_name().to_owned(),
                keys: action.default_keys(platform),
            },
        );
    }

    /// Export as the v0.3.3-compatible JSON string (same shape as storage).
    pub fn export_json(&self, platform: PlatformKind) -> String {
        self.to_storage_json(platform)
    }

    /// Import from a v0.3.3-compatible JSON string; unknown keys ignored,
    /// missing keys filled with defaults.
    pub fn import_json(&mut self, json_text: &str, platform: PlatformKind) -> Result<(), serde_json::Error> {
        *self = Self::from_storage_json(json_text, platform)?;
        Ok(())
    }

    /// Search bindings by action id, display name, or key text.
    pub fn search(&self, query: &str) -> Vec<KeyAction> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return KeyAction::ALL.to_vec();
        }
        KeyAction::ALL
            .into_iter()
            .filter(|action| {
                let name = action.display_name().to_ascii_lowercase();
                let id = action.id().to_ascii_lowercase();
                let keys = self.keys(*action).to_ascii_lowercase();
                name.contains(&q) || id.contains(&q) || keys.contains(&q)
            })
            .collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (KeyAction, &KeyBinding)> {
        self.bindings.iter().map(|(a, b)| (*a, b))
    }

    /// Applies the `meta` -> platform primary replacement to every binding.
    pub fn normalize_platform(&mut self, platform: PlatformKind) {
        for binding in self.bindings.values_mut() {
            binding.keys = normalize_keys_for_platform(&binding.keys, platform);
        }
    }

    pub fn to_storage_json(&self, platform: PlatformKind) -> String {
        let mut normalized = self.clone();
        normalized.normalize_platform(platform);
        let mut map = BTreeMap::new();
        for action in KeyAction::ALL {
            if let Some(binding) = normalized.bindings.get(&action) {
                map.insert(action.id().to_owned(), binding.clone());
            }
        }
        serde_json::to_string(&map).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Parses stored JSON, fills missing actions from platform defaults and
    /// drops unknown action ids, matching `defaultStorage.getItem` cleanup.
    pub fn from_storage_json(
        json_text: &str,
        platform: PlatformKind,
    ) -> Result<Self, serde_json::Error> {
        let value: Value = serde_json::from_str(json_text)?;
        let Some(object) = value.as_object() else {
            return Ok(Self::default_for(platform));
        };
        let mut map = Self::default_for(platform);
        for action in KeyAction::ALL {
            let Some(stored) = object.get(action.id()) else {
                continue;
            };
            let Some(binding) = map.bindings.get_mut(&action) else {
                continue;
            };
            if let Some(name) = stored.get("name").and_then(Value::as_str) {
                binding.name = name.to_owned();
            }
            if let Some(keys) = stored.get("keys").and_then(Value::as_str) {
                binding.keys = normalize_keys_for_platform(keys, platform);
            }
        }
        Ok(map)
    }

    pub fn restore_from_settings(settings: &LegacySettings, platform: PlatformKind) -> Self {
        match settings.get(KEYBINDS_STORAGE_KEY) {
            Some(Value::Object(_)) => {
                let text = settings
                    .get_raw(KEYBINDS_STORAGE_KEY)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        settings
                            .get(KEYBINDS_STORAGE_KEY)
                            .and_then(|value| serde_json::to_string(&value).ok())
                            .unwrap_or_default()
                    });
                Self::from_storage_json(&text, platform).unwrap_or_else(|_| Self::default_for(platform))
            }
            Some(Value::String(text)) => {
                Self::from_storage_json(&text, platform).unwrap_or_else(|_| Self::default_for(platform))
            }
            _ => Self::default_for(platform),
        }
    }

    /// Writes the legacy plain localStorage JSON string under
    /// `chess-keybinds-v1`, normalizing `meta` for the platform first.
    pub fn write_to_settings(&self, settings: &mut LegacySettings, platform: PlatformKind) {
        settings.set(
            KEYBINDS_STORAGE_KEY,
            Value::String(self.to_storage_json(platform)),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKind {
    Normal,
    TextInput,
    TextArea,
    Select,
    ContentEditable,
}

impl FocusKind {
    pub fn suppresses_hotkeys(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyContext {
    pub route_is_workbench: bool,
    pub active_tab: Option<crate::tabs::TabType>,
    pub is_repertoire: bool,
    pub focus: FocusKind,
    pub recording_keybind: bool,
}

impl KeyContext {
    pub fn allows(self, action: KeyAction) -> bool {
        if !self.route_is_workbench {
            return action.scope() == ActionScope::Global;
        }
        match action.scope() {
            ActionScope::Global => true,
            ActionScope::Board => self
                .active_tab
                .is_some_and(crate::tabs::TabType::has_board_features),
            ActionScope::Analysis => self.active_tab == Some(crate::tabs::TabType::Analysis),
            ActionScope::AnalysisRepertoire => {
                self.active_tab == Some(crate::tabs::TabType::Analysis) && self.is_repertoire
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuppressReason {
    RecordingKeybind,
    TextFocus,
    OutOfContext,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyDispatch {
    Action(KeyAction),
    Suppressed(SuppressReason),
    Unbound,
}

fn is_macos(platform: PlatformKind) -> bool {
    platform == PlatformKind::MacOs
}

fn platform_primary(platform: PlatformKind) -> &'static str {
    if is_macos(platform) {
        "cmd"
    } else {
        "ctrl"
    }
}

/// Replaces each whole `meta` token with `cmd` on macOS and `ctrl` elsewhere.
/// All other tokens are left untouched so stored shortcuts are preserved.
pub fn normalize_keys_for_platform(keys: &str, platform: PlatformKind) -> String {
    let primary = platform_primary(platform);
    keys.split('+')
        .map(|part| {
            if part.eq_ignore_ascii_case("meta") {
                primary
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn normalize_key_name(key: &str) -> String {
    key.trim().to_ascii_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyInput {
    pub fn new(
        key: impl Into<String>,
        ctrl: bool,
        meta: bool,
        shift: bool,
        alt: bool,
    ) -> Self {
        Self {
            key: key.into(),
            ctrl,
            meta,
            shift,
            alt,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChord {
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl KeyChord {
    pub fn parse(combo: &str, platform: PlatformKind) -> Option<Self> {
        let combo = combo.trim();
        if combo.is_empty() {
            return None;
        }
        let parts: Vec<&str> = combo.split('+').map(str::trim).collect();
        let (key_part, modifier_parts) = parts.split_last()?;
        let key = normalize_key_name(key_part);
        if key.is_empty() {
            return None;
        }
        let mut chord = Self {
            ctrl: false,
            meta: false,
            shift: false,
            alt: false,
            key,
        };
        for modifier in modifier_parts {
            let modifier = modifier.to_ascii_lowercase();
            match modifier.as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "meta" => {
                    if is_macos(platform) {
                        chord.meta = true;
                    } else {
                        chord.ctrl = true;
                    }
                }
                "cmd" | "command" => chord.meta = true,
                "shift" => chord.shift = true,
                "alt" | "option" => chord.alt = true,
                _ => return None,
            }
        }
        Some(chord)
    }

    pub fn matches(&self, input: &KeyInput) -> bool {
        self.ctrl == input.ctrl
            && self.meta == input.meta
            && self.shift == input.shift
            && self.alt == input.alt
            && self.key == normalize_key_name(&input.key)
    }
}

/// Resolves one key press against the keymap with focus and context gating.
pub fn dispatch_key(
    keymap: &KeyMap,
    input: &KeyInput,
    context: KeyContext,
    platform: PlatformKind,
) -> KeyDispatch {
    if context.recording_keybind {
        return KeyDispatch::Suppressed(SuppressReason::RecordingKeybind);
    }
    if context.focus.suppresses_hotkeys() {
        return KeyDispatch::Suppressed(SuppressReason::TextFocus);
    }
    let mut matched_out_of_context = false;
    for action in KeyAction::ALL {
        let keys = keymap.keys(action);
        let Some(chord) = KeyChord::parse(keys, platform) else {
            continue;
        };
        if !chord.matches(input) {
            continue;
        }
        if context.allows(action) {
            return KeyDispatch::Action(action);
        }
        matched_out_of_context = true;
    }
    if matched_out_of_context {
        KeyDispatch::Suppressed(SuppressReason::OutOfContext)
    } else {
        KeyDispatch::Unbound
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::TabType;
    use std::collections::BTreeSet;

    fn context(tab: Option<TabType>) -> KeyContext {
        KeyContext {
            route_is_workbench: true,
            active_tab: tab,
            is_repertoire: false,
            focus: FocusKind::Normal,
            recording_keybind: false,
        }
    }

    fn input(key: &str, ctrl: bool, meta: bool, shift: bool, alt: bool) -> KeyInput {
        KeyInput::new(key, ctrl, meta, shift, alt)
    }

    #[test]
    fn defaults_match_current_action_ids_names_and_platform_keys() {
        let linux = KeyMap::default_for(PlatformKind::Linux);
        let mac = KeyMap::default_for(PlatformKind::MacOs);
        assert_eq!(KeyAction::ALL.len(), 54);
        assert_eq!(linux.get(KeyAction::OpenFile).unwrap().name, "Open File");
        assert_eq!(linux.keys(KeyAction::OpenFile), "ctrl+o");
        assert_eq!(mac.keys(KeyAction::OpenFile), "cmd+o");
        assert_eq!(linux.keys(KeyAction::SaveFile), "ctrl+s");
        assert_eq!(mac.keys(KeyAction::SaveFile), "cmd+s");
        assert_eq!(linux.keys(KeyAction::ClearShapes), "ctrl+l");
        assert_eq!(mac.keys(KeyAction::ClearShapes), "ctrl+l");
        assert_eq!(linux.keys(KeyAction::GoToStart), "shift+arrowup");
        assert_eq!(linux.keys(KeyAction::GenerateReport), "f12");
        assert_eq!(
            linux.keys(KeyAction::AnnotationBrilliant),
            "1"
        );
        assert_eq!(linux.keys(KeyAction::NextGame), "pagedown");
        assert_eq!(linux.keys(KeyAction::CloseTab), "ctrl+w");
        assert_eq!(mac.keys(KeyAction::CloseTab), "cmd+w");
        assert_eq!(linux.keys(KeyAction::SelectTab1), "alt+1");
        assert_eq!(linux.keys(KeyAction::SelectTab9), "alt+9");
        assert_eq!(linux.keys(KeyAction::ReloadWindow), "ctrl+r");
        assert_eq!(mac.keys(KeyAction::ReloadWindow), "cmd+r");
        assert_eq!(linux.keys(KeyAction::ToggleFullscreen), "f11");

        let mut ids = BTreeSet::new();
        for action in KeyAction::ALL {
            assert!(ids.insert(action.id()));
            assert!(!action.display_name().is_empty());
            assert!(!action.default_keys(PlatformKind::Linux).is_empty());
            let as_json = serde_json::to_string(&action).unwrap();
            assert_eq!(as_json, format!("\"{}\"", action.id()));
            assert_eq!(
                linux.get(action).unwrap().name,
                action.display_name()
            );
        }
    }

    #[test]
    fn meta_normalizes_per_platform_and_stored_custom_keys_survive() {
        assert_eq!(
            normalize_keys_for_platform("meta+shift+o", PlatformKind::MacOs),
            "cmd+shift+o"
        );
        assert_eq!(
            normalize_keys_for_platform("meta+shift+o", PlatformKind::Linux),
            "ctrl+shift+o"
        );
        assert_eq!(
            normalize_keys_for_platform("ctrl+l", PlatformKind::MacOs),
            "ctrl+l"
        );

        let stored = r#"{
            "OPEN_FILE": {"name": "Open File", "keys": "meta+p"},
            "SWAP_ORIENTATION": {"name": "Flip", "keys": "g"},
            "FUTURE_ACTION": {"name": "Future", "keys": "f9"}
        }"#;
        let linux = KeyMap::from_storage_json(stored, PlatformKind::Linux).unwrap();
        assert_eq!(linux.keys(KeyAction::OpenFile), "ctrl+p");
        assert_eq!(linux.keys(KeyAction::SwapOrientation), "g");
        assert_eq!(linux.get(KeyAction::SwapOrientation).unwrap().name, "Flip");
        // Missing actions are filled from defaults.
        assert_eq!(linux.keys(KeyAction::SaveFile), "ctrl+s");
        // Unknown action ids are dropped by cleaning.
        assert!(!linux.to_storage_json(PlatformKind::Linux).contains("FUTURE_ACTION"));

        let mac = KeyMap::from_storage_json(stored, PlatformKind::MacOs).unwrap();
        assert_eq!(mac.keys(KeyAction::OpenFile), "cmd+p");
        assert_eq!(mac.keys(KeyAction::SaveFile), "cmd+s");

        let mut settings = LegacySettings::new();
        settings.set("untouched", serde_json::json!({"x": 1}));
        linux.write_to_settings(&mut settings, PlatformKind::Linux);
        assert!(settings.get_raw("untouched").is_some());
        let expected = linux.to_storage_json(PlatformKind::Linux);
        assert_eq!(
            settings.get_raw(KEYBINDS_STORAGE_KEY).and_then(Value::as_str),
            Some(expected.as_str())
        );
        let restored = KeyMap::restore_from_settings(&settings, PlatformKind::Linux);
        assert_eq!(restored, linux);
        let broken = LegacySettings::from_storage_json(
            r#"{"chess-keybinds-v1": "{not json"}"#,
        )
        .unwrap();
        assert_eq!(
            KeyMap::restore_from_settings(&broken, PlatformKind::Linux),
            KeyMap::default_for(PlatformKind::Linux)
        );
    }

    #[test]
    fn dispatch_normalizes_platform_modifiers_and_special_keys() {
        let linux = KeyMap::default_for(PlatformKind::Linux);
        let mac = KeyMap::default_for(PlatformKind::MacOs);
        let ctx = context(Some(TabType::Analysis));

        assert_eq!(
            dispatch_key(
                &linux,
                &input("O", true, false, false, false),
                ctx,
                PlatformKind::Linux
            ),
            KeyDispatch::Action(KeyAction::OpenFile)
        );
        assert_eq!(
            dispatch_key(
                &mac,
                &input("o", false, true, false, false),
                ctx,
                PlatformKind::MacOs
            ),
            KeyDispatch::Action(KeyAction::OpenFile)
        );
        // ctrl+l stays ctrl on macOS.
        assert_eq!(
            dispatch_key(
                &mac,
                &input("l", true, false, false, false),
                ctx,
                PlatformKind::MacOs
            ),
            KeyDispatch::Action(KeyAction::ClearShapes)
        );
        assert_eq!(
            dispatch_key(
                &linux,
                &input("ArrowRight", false, false, false, false),
                ctx,
                PlatformKind::Linux
            ),
            KeyDispatch::Action(KeyAction::NextMove)
        );
        assert_eq!(
            dispatch_key(
                &linux,
                &input("ArrowUp", false, false, true, false),
                ctx,
                PlatformKind::Linux
            ),
            KeyDispatch::Action(KeyAction::GoToStart)
        );
        assert_eq!(
            dispatch_key(
                &linux,
                &input("F12", false, false, false, false),
                ctx,
                PlatformKind::Linux
            ),
            KeyDispatch::Action(KeyAction::GenerateReport)
        );
        assert_eq!(
            dispatch_key(
                &linux,
                &input("q", false, false, false, false),
                ctx,
                PlatformKind::Linux
            ),
            KeyDispatch::Unbound
        );
    }

    #[test]
    fn text_focus_and_keybind_recording_suppress_dispatch() {
        let linux = KeyMap::default_for(PlatformKind::Linux);
        let mut ctx = context(Some(TabType::Analysis));
        let ctrl_o = input("o", true, false, false, false);
        for focus in [
            FocusKind::TextInput,
            FocusKind::TextArea,
            FocusKind::Select,
            FocusKind::ContentEditable,
        ] {
            ctx.focus = focus;
            assert_eq!(
                dispatch_key(&linux, &ctrl_o, ctx, PlatformKind::Linux),
                KeyDispatch::Suppressed(SuppressReason::TextFocus)
            );
        }
        ctx.focus = FocusKind::Normal;
        ctx.recording_keybind = true;
        assert_eq!(
            dispatch_key(&linux, &ctrl_o, ctx, PlatformKind::Linux),
            KeyDispatch::Suppressed(SuppressReason::RecordingKeybind)
        );
    }

    #[test]
    fn dispatch_gates_actions_by_route_tab_and_repertoire() {
        let linux = KeyMap::default_for(PlatformKind::Linux);
        let save = input("s", true, false, false, false);
        let open = input("o", true, false, false, false);
        let annotation = input("1", false, false, false, false);
        let practice = input("p", false, false, false, false);

        let analysis = context(Some(TabType::Analysis));
        let play = context(Some(TabType::Play));
        let page = KeyContext {
            route_is_workbench: false,
            active_tab: Some(TabType::Analysis),
            is_repertoire: false,
            focus: FocusKind::Normal,
            recording_keybind: false,
        };

        assert_eq!(
            dispatch_key(&linux, &save, analysis, PlatformKind::Linux),
            KeyDispatch::Action(KeyAction::SaveFile)
        );
        assert_eq!(
            dispatch_key(&linux, &save, play, PlatformKind::Linux),
            KeyDispatch::Suppressed(SuppressReason::OutOfContext)
        );
        assert_eq!(
            dispatch_key(&linux, &annotation, analysis, PlatformKind::Linux),
            KeyDispatch::Action(KeyAction::AnnotationBrilliant)
        );
        assert_eq!(
            dispatch_key(&linux, &annotation, play, PlatformKind::Linux),
            KeyDispatch::Suppressed(SuppressReason::OutOfContext)
        );
        assert_eq!(
            dispatch_key(&linux, &practice, analysis, PlatformKind::Linux),
            KeyDispatch::Suppressed(SuppressReason::OutOfContext)
        );
        let mut repertoire = analysis;
        repertoire.is_repertoire = true;
        assert_eq!(
            dispatch_key(&linux, &practice, repertoire, PlatformKind::Linux),
            KeyDispatch::Action(KeyAction::PracticeTab)
        );
        // OPEN_FILE is global even on page routes; board shortcuts are not.
        assert_eq!(
            dispatch_key(&linux, &open, page, PlatformKind::Linux),
            KeyDispatch::Action(KeyAction::OpenFile)
        );
        assert_eq!(
            dispatch_key(&linux, &save, page, PlatformKind::Linux),
            KeyDispatch::Suppressed(SuppressReason::OutOfContext)
        );
    }
}
