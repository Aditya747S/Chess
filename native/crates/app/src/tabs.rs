//! Workspace tabs, unsaved-change close guards, reopen stack and session
//! snapshot helpers matching v0.3.3 `atoms.ts`, `tabs.ts` and `tabClose.ts`.
//!
//! `tabs` and `activeTab` are sessionStorage keys. The tree state for a tab is
//! stored under the tab's own `value` key in sessionStorage.

use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

pub const TABS_SESSION_KEY: &str = "tabs";
pub const ACTIVE_TAB_SESSION_KEY: &str = "activeTab";
pub const EXPANDED_DIRECTORIES_SESSION_KEY: &str = "expanded-directories";
pub const TRAINING_TAB_CONFIG_PREFIX: &str = "training-tab-config:";

/// Bound for the in-memory reopen stack. v0.3.3 has no reopen UI, so this is
/// deliberately small and deterministic.
pub const MAX_CLOSED_TABS: usize = 16;

const DEFAULT_ANALYSIS_NAME: &str = "Analysis";

fn next_tab_number_from(tabs: &[Tab]) -> u64 {
    let mut max_id = 0u64;
    for tab in tabs {
        if let Some(n) = tab.value.strip_prefix("tab-").and_then(|n| n.parse::<u64>().ok()) {
            max_id = max_id.max(n);
        }
    }
    max_id
}


#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TabType {
    #[serde(rename = "new")]
    New,
    #[serde(rename = "play")]
    Play,
    #[serde(rename = "analysis")]
    Analysis,
    #[serde(rename = "puzzles")]
    Puzzles,
    #[serde(rename = "gm")]
    Gm,
    #[serde(rename = "vision")]
    Vision,
    #[serde(rename = "path")]
    Path,
    #[serde(rename = "campaign")]
    Campaign,
    #[serde(rename = "sts")]
    Sts,
    #[serde(rename = "mate15")]
    Mate15,
    #[serde(rename = "tactics")]
    Tactics,
    #[serde(rename = "mateCourse")]
    MateCourse,
    #[serde(rename = "mateHalf")]
    MateHalf,
}

impl Default for TabType {
    fn default() -> Self {
        Self::New
    }
}

impl TabType {
    pub const ALL: [Self; 13] = [
        Self::New,
        Self::Play,
        Self::Analysis,
        Self::Puzzles,
        Self::Gm,
        Self::Vision,
        Self::Path,
        Self::Campaign,
        Self::Sts,
        Self::Mate15,
        Self::Tactics,
        Self::MateCourse,
        Self::MateHalf,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Play => "play",
            Self::Analysis => "analysis",
            Self::Puzzles => "puzzles",
            Self::Gm => "gm",
            Self::Vision => "vision",
            Self::Path => "path",
            Self::Campaign => "campaign",
            Self::Sts => "sts",
            Self::Mate15 => "mate15",
            Self::Tactics => "tactics",
            Self::MateCourse => "mateCourse",
            Self::MateHalf => "mateHalf",
        }
    }

    /// Tabs that render the dockable mosaic workspace (`tabFeatures.ts`).
    pub fn has_dock_layout(self) -> bool {
        matches!(self, Self::Play | Self::Analysis | Self::Puzzles)
    }

    /// Tabs that mount the main board with coach/print/clipboard controllers.
    pub fn has_board_features(self) -> bool {
        matches!(self, Self::Play | Self::Analysis)
    }

    pub fn is_training(self) -> bool {
        matches!(
            self,
            Self::Gm
                | Self::Vision
                | Self::Path
                | Self::Campaign
                | Self::Sts
                | Self::Mate15
                | Self::Tactics
                | Self::MateCourse
                | Self::MateHalf
        )
    }

    pub fn category(self) -> TabCategory {
        match self {
            Self::New => TabCategory::Home,
            Self::Analysis => TabCategory::Analysis,
            Self::Play | Self::Puzzles => TabCategory::Game,
            _ => TabCategory::Training,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabCategory {
    Home,
    Analysis,
    Game,
    Training,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileType {
    Repertoire,
    Game,
    Tournament,
    Puzzle,
    Other,
}

impl Default for FileType {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfoMetadata {
    #[serde(rename = "type", default)]
    pub kind: FileType,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Default for FileInfoMetadata {
    fn default() -> Self {
        Self {
            kind: FileType::Other,
            tags: Vec::new(),
        }
    }
}

/// Subset of `FileMetadata` needed by a tab's `gameOrigin`; unknown extra
/// fields are ignored on read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMetadata {
    #[serde(rename = "type", default = "file_kind")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub path: String,
    #[serde(rename = "numGames", default)]
    pub num_games: u32,
    #[serde(default)]
    pub metadata: FileInfoMetadata,
    #[serde(rename = "lastModified", default)]
    pub last_modified: u64,
}

fn file_kind() -> String {
    "file".to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GameOrigin {
    None,
    File {
        file: FileMetadata,
        #[serde(rename = "gameNumber", default)]
        game_number: u32,
    },
    TempFile {
        file: FileMetadata,
        #[serde(rename = "gameNumber", default)]
        game_number: u32,
    },
    Database {
        database: String,
        #[serde(rename = "gameId", default)]
        game_id: i64,
    },
}

impl Default for GameOrigin {
    fn default() -> Self {
        Self::None
    }
}

impl GameOrigin {
    pub fn is_persistent(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn file(&self) -> Option<&FileMetadata> {
        match self {
            Self::File { file, .. } | Self::TempFile { file, .. } => Some(file),
            _ => None,
        }
    }

    pub fn game_number(&self) -> u32 {
        match self {
            Self::File { game_number, .. } | Self::TempFile { game_number, .. } => *game_number,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub name: String,
    pub value: String,
    #[serde(rename = "type")]
    pub kind: TabType,
    #[serde(rename = "gameOrigin", default)]
    pub game_origin: GameOrigin,
}

impl Tab {
    pub fn new(value: impl Into<String>, name: impl Into<String>, kind: TabType) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            kind,
            game_origin: GameOrigin::None,
        }
    }

    pub fn is_persistent_origin(&self) -> bool {
        self.game_origin.is_persistent()
    }

    /// `tabHasUnsavedChanges` in `utils/tabClose.ts`: only an Analysis tab
    /// backed by a persistent origin can be dirty.
    pub fn has_unsaved_changes(&self, dirty: bool) -> bool {
        self.kind == TabType::Analysis && self.is_persistent_origin() && dirty
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    pub tab: Tab,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseResult {
    Closed,
    ConfirmationRequired,
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CloseOthersResult {
    pub closed: Vec<String>,
    pub confirmation_required: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseMode {
    Discard,
    SaveAndClose,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingCloseRequest {
    pub tab_id: String,
    pub mode: CloseMode,
    /// True when a report/export is still running for this tab and must be
    /// confirmed/cancelled before close can proceed.
    pub report_in_progress: bool,
}

/// Open tabs, active selection, dirty marks, close confirmation queue and a
/// bounded reopen stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceState {
    tabs: Vec<Tab>,
    active_tab: Option<String>,
    dirty_tabs: BTreeSet<String>,
    pending_close: Vec<String>,
    pending_close_requests: Vec<PendingCloseRequest>,
    closed_tabs: VecDeque<ClosedTab>,
    next_tab_number: u64,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceState {
    pub fn new() -> Self {
        let mut state = Self {
            tabs: Vec::new(),
            active_tab: None,
            dirty_tabs: BTreeSet::new(),
            pending_close: Vec::new(),
            pending_close_requests: Vec::new(),
            closed_tabs: VecDeque::new(),
            next_tab_number: 0,
        };
        let id = state.allocate_id();
        let tab = Tab::new(id.clone(), DEFAULT_ANALYSIS_NAME, TabType::Analysis);
        state.tabs.push(tab);
        state.active_tab = Some(id);
        state
    }

    /// Restores tabs from a session snapshot, dropping duplicate ids and
    /// repairing a missing active id. An empty snapshot gets a fresh Analysis
    /// tab just like `WorkspaceState::new`.
    pub fn restore_session(tabs: Vec<Tab>, active_tab: Option<String>) -> Self {
        let mut seen = BTreeSet::new();
        let mut clean = Vec::with_capacity(tabs.len());
        for tab in tabs {
            if seen.insert(tab.value.clone()) {
                clean.push(tab);
            }
        }
        if clean.is_empty() {
            return Self::new();
        }
        let active = active_tab
            .filter(|id| clean.iter().any(|tab| &tab.value == id))
            .or_else(|| clean.first().map(|tab| tab.value.clone()));
        let next_tab_number = next_tab_number_from(&clean);
        Self {
            tabs: clean,
            active_tab: active,
            dirty_tabs: BTreeSet::new(),
            pending_close: Vec::new(),
            pending_close_requests: Vec::new(),
            closed_tabs: VecDeque::new(),
            next_tab_number,
        }
    }

    fn allocate_id(&mut self) -> String {
        loop {
            self.next_tab_number = self.next_tab_number.wrapping_add(1);
            let candidate = format!("tab-{}", self.next_tab_number);
            let in_open = self.tabs.iter().any(|tab| tab.value == candidate);
            let in_closed = self
                .closed_tabs
                .iter()
                .any(|entry| entry.tab.value == candidate);
            if !in_open && !in_closed {
                return candidate;
            }
        }
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_tab_id(&self) -> Option<&str> {
        self.active_tab.as_deref()
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        let id = self.active_tab.as_deref()?;
        self.tabs.iter().find(|tab| tab.value == id)
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.value == id)
    }

    pub fn pending_close(&self) -> &[String] {
        &self.pending_close
    }

    pub fn closed_tab_count(&self) -> usize {
        self.closed_tabs.len()
    }

    pub fn closed_tabs(&self) -> &VecDeque<ClosedTab> {
        &self.closed_tabs
    }

    /// Opens a tab, mirroring `createTab`: when the only tab is an untouched
    /// "new" home tab it is replaced instead of accumulating.
    pub fn create_tab(&mut self, kind: TabType, name: impl Into<String>) -> String {
        self.create_tab_with_origin(kind, name, GameOrigin::None)
    }

    pub fn create_tab_with_origin(
        &mut self,
        kind: TabType,
        name: impl Into<String>,
        origin: GameOrigin,
    ) -> String {
        let id = self.allocate_id();
        let tab = Tab {
            name: name.into(),
            value: id.clone(),
            kind,
            game_origin: origin,
        };
        if self.tabs.is_empty()
            || (self.tabs.len() == 1 && self.tabs[0].kind == TabType::New && kind != TabType::New)
        {
            self.tabs.clear();
            self.tabs.push(tab);
        } else {
            self.tabs.push(tab);
        }
        self.active_tab = Some(id.clone());
        id
    }

    pub fn select_tab(&mut self, id: &str) -> bool {
        if self.tabs.iter().any(|tab| tab.value == id) {
            self.active_tab = Some(id.to_owned());
            true
        } else {
            false
        }
    }

    pub fn rename_tab(&mut self, id: &str, name: impl Into<String>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.value == id) else {
            return false;
        };
        tab.name = name.into();
        true
    }

    /// Marks a tab dirty. Only persistent Analysis tabs can actually be dirty;
    /// marks on other tabs are ignored/removed so the set stays bounded by tabs.
    pub fn mark_dirty(&mut self, id: &str, dirty: bool) -> bool {
        let Some(tab) = self.tabs.iter().find(|tab| tab.value == id) else {
            return false;
        };
        let applicable = dirty && tab.kind == TabType::Analysis && tab.is_persistent_origin();
        if applicable {
            self.dirty_tabs.insert(id.to_owned());
        } else {
            self.dirty_tabs.remove(id);
        }
        true
    }

    pub fn is_dirty(&self, id: &str) -> bool {
        let Some(tab) = self.tab(id) else {
            return false;
        };
        tab.has_unsaved_changes(self.dirty_tabs.contains(id))
    }

    pub fn dirty_tab_count(&self) -> usize {
        self.tabs
            .iter()
            .filter(|tab| tab.has_unsaved_changes(self.dirty_tabs.contains(&tab.value)))
            .count()
    }

    /// Closes a tab using the v0.3.3 guards: an unsaved Analysis tab asks for
    /// confirmation unless `force`; the last tab is replaced by a fresh
    /// Analysis tab. Every closed tab is recorded on the bounded reopen stack.
    pub fn close_tab(&mut self, id: &str, force: bool) -> CloseResult {
        self.close_tab_with_mode(id, force, CloseMode::SaveAndClose)
    }

    pub fn close_tab_with_mode(&mut self, id: &str, force: bool, mode: CloseMode) -> CloseResult {
        let Some(index) = self.tabs.iter().position(|tab| tab.value == id) else {
            return CloseResult::NotFound;
        };
        let report_in_progress = self.report_in_progress(id);
        if !force && (self.is_dirty(id) || report_in_progress) {
            if !self.pending_close.iter().any(|item| item == id) {
                self.pending_close.push(id.to_owned());
            }
            if let Some(req) = self.pending_close_requests.iter_mut().find(|r| r.tab_id == id) {
                req.mode = mode;
                req.report_in_progress = report_in_progress;
            } else {
                self.pending_close_requests.push(PendingCloseRequest {
                    tab_id: id.to_owned(),
                    mode,
                    report_in_progress,
                });
            }
            return CloseResult::ConfirmationRequired;
        }
        self.pending_close.retain(|item| item != id);
        self.pending_close_requests.retain(|item| item.tab_id != id);
        self.dirty_tabs.remove(id);

        let tab = self.tabs.remove(index);
        self.closed_tabs.push_back(ClosedTab { tab, index });
        while self.closed_tabs.len() > MAX_CLOSED_TABS {
            let _ = self.closed_tabs.pop_front();
        }

        if self.tabs.is_empty() {
            let new_id = self.allocate_id();
            let replacement =
                Tab::new(new_id.clone(), DEFAULT_ANALYSIS_NAME, TabType::Analysis);
            self.tabs.push(replacement);
            self.active_tab = Some(new_id);
        } else if self.active_tab.as_deref() == Some(id) || self.active_tab.is_none() {
            let next_index = index.saturating_sub(1).min(self.tabs.len() - 1);
            self.active_tab = Some(self.tabs[next_index].value.clone());
        }
        CloseResult::Closed
    }

    pub fn dismiss_pending_close(&mut self, id: &str) {
        self.pending_close.retain(|item| item != id);
        self.pending_close_requests.retain(|item| item.tab_id != id);
    }

    pub fn clear_pending_close(&mut self) {
        self.pending_close.clear();
        self.pending_close_requests.clear();
    }

    pub fn pending_close_requests(&self) -> &[PendingCloseRequest] {
        &self.pending_close_requests
    }

    pub fn set_pending_close_mode(&mut self, id: &str, mode: CloseMode) -> bool {
        if let Some(req) = self.pending_close_requests.iter_mut().find(|r| r.tab_id == id) {
            req.mode = mode;
            return true;
        }
        false
    }

    pub fn set_report_in_progress(&mut self, id: &str, in_progress: bool) -> bool {
        if let Some(req) = self.pending_close_requests.iter_mut().find(|r| r.tab_id == id) {
            req.report_in_progress = in_progress;
            return true;
        }
        // store as a standalone guard marker by creating a request only when needed
        if in_progress && self.tab(id).is_some() {
            self.pending_close_requests.push(PendingCloseRequest {
                tab_id: id.to_owned(),
                mode: CloseMode::SaveAndClose,
                report_in_progress: true,
            });
            if !self.pending_close.iter().any(|item| item == id) {
                self.pending_close.push(id.to_owned());
            }
            return true;
        }
        false
    }

    pub fn report_in_progress(&self, id: &str) -> bool {
        self.pending_close_requests
            .iter()
            .any(|r| r.tab_id == id && r.report_in_progress)
    }

    /// Reopens the most recently closed tab at its old index and activates it.
    pub fn reopen_closed(&mut self) -> Option<String> {
        while let Some(closed) = self.closed_tabs.pop_back() {
            let id = closed.tab.value.clone();
            if self.tabs.iter().any(|tab| tab.value == id) {
                continue;
            }
            let index = closed.index.min(self.tabs.len());
            self.tabs.insert(index, closed.tab);
            self.active_tab = Some(id.clone());
            return Some(id);
        }
        None
    }

    /// Closes every tab except `keep_id`. Dirty tabs that would need
    /// confirmation are left open and reported unless `force` is true.
    /// The active tab remains `keep_id` when it still exists.
    pub fn close_other_tabs(&mut self, keep_id: &str, force: bool) -> CloseOthersResult {
        let mut result = CloseOthersResult::default();
        let ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|tab| tab.value != keep_id)
            .map(|tab| tab.value.clone())
            .collect();
        for id in ids {
            match self.close_tab(&id, force) {
                CloseResult::Closed => result.closed.push(id),
                CloseResult::ConfirmationRequired => result.confirmation_required.push(id),
                CloseResult::NotFound => {}
            }
        }
        if self.tab(keep_id).is_some() {
            self.active_tab = Some(keep_id.to_owned());
        }
        result
    }

    /// Duplicates a tab (same kind/name/origin, fresh id) and activates it.
    pub fn duplicate_tab(&mut self, id: &str) -> Option<String> {
        let (kind, name, origin) = {
            let tab = self.tab(id)?;
            (tab.kind, tab.name.clone(), tab.game_origin.clone())
        };
        let new_id = self.allocate_id();
        let tab = Tab {
            name,
            value: new_id.clone(),
            kind,
            game_origin: origin,
        };
        let insert_at = self
            .tabs
            .iter()
            .position(|t| t.value == id)
            .map(|i| i + 1)
            .unwrap_or(self.tabs.len());
        self.tabs.insert(insert_at.min(self.tabs.len()), tab);
        self.active_tab = Some(new_id.clone());
        Some(new_id)
    }

    /// Moves a tab from one index to another (drag reorder). Returns false when
    /// indices are out of range.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let tab = self.tabs.remove(from);
        let insert_at = to.min(self.tabs.len());
        self.tabs.insert(insert_at, tab);
        true
    }

    pub fn move_tab_by_id(&mut self, id: &str, to: usize) -> bool {
        let Some(from) = self.tabs.iter().position(|t| t.value == id) else {
            return false;
        };
        self.move_tab(from, to)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.tabs.iter().position(|t| t.value == id)
    }

    pub fn select_tab_by_index(&mut self, index: usize) -> bool {
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        self.active_tab = Some(tab.value.clone());
        true
    }

    /// Selects 1-based tab number; 9 selects the last tab (v0.3.3 Alt/Ctrl+9).
    pub fn select_tab_number(&mut self, one_based: usize) -> bool {
        if one_based == 0 || self.tabs.is_empty() {
            return false;
        }
        let index = if one_based == 9 {
            self.tabs.len() - 1
        } else {
            one_based.saturating_sub(1).min(self.tabs.len() - 1)
        };
        self.select_tab_by_index(index)
    }

    pub fn select_next_tab(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        let current = self
            .active_tab
            .as_deref()
            .and_then(|id| self.index_of(id))
            .unwrap_or(0);
        let next = (current + 1) % self.tabs.len();
        self.select_tab_by_index(next)
    }

    pub fn select_previous_tab(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        let current = self
            .active_tab
            .as_deref()
            .and_then(|id| self.index_of(id))
            .unwrap_or(0);
        let prev = if current == 0 {
            self.tabs.len() - 1
        } else {
            current - 1
        };
        self.select_tab_by_index(prev)
    }

    pub fn set_game_origin(&mut self, id: &str, origin: GameOrigin) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.value == id) else {
            return false;
        };
        tab.game_origin = origin;
        if !tab.is_persistent_origin() || tab.kind != TabType::Analysis {
            self.dirty_tabs.remove(id);
        }
        true
    }

    pub fn update_tab_name(&mut self, id: &str, name: impl Into<String>) -> bool {
        self.rename_tab(id, name)
    }
}

pub fn get_tab_file(tab: Option<&Tab>) -> Option<&FileMetadata> {
    tab.and_then(|tab| tab.game_origin.file())
}

pub fn get_tab_game_number(tab: Option<&Tab>) -> u32 {
    tab.map(|tab| tab.game_origin.game_number()).unwrap_or(0)
}

pub fn is_persistent_game_origin(tab: Option<&Tab>) -> bool {
    tab.is_some_and(Tab::is_persistent_origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_origin() -> GameOrigin {
        GameOrigin::File {
            file: FileMetadata {
                kind: "file".to_owned(),
                name: "game".to_owned(),
                path: "/tmp/game.pgn".to_owned(),
                num_games: 2,
                metadata: FileInfoMetadata {
                    kind: FileType::Game,
                    tags: vec![],
                },
                last_modified: 1,
            },
            game_number: 0,
        }
    }

    #[test]
    fn new_replaces_home_tab_and_manages_active() {
        let mut home = WorkspaceState::restore_session(
            vec![Tab::new("home", "New", TabType::New)],
            None,
        );
        let play_id = home.create_tab(TabType::Play, "Play");
        assert_eq!(home.tabs().len(), 1);
        assert_eq!(home.active_tab_id(), Some(play_id.as_str()));
        assert_eq!(home.tabs()[0].kind, TabType::Play);

        let mut ws = WorkspaceState::new();
        assert_eq!(ws.tabs().len(), 1);
        assert_eq!(ws.active_tab().unwrap().kind, TabType::Analysis);
        let analysis_id = ws.create_tab(TabType::Analysis, "Analysis");
        assert_eq!(ws.tabs().len(), 2);
        assert!(ws.select_tab(&analysis_id));
        assert!(!ws.select_tab("missing"));
        assert_eq!(
            ws.tab(&analysis_id).unwrap().kind.category(),
            TabCategory::Analysis
        );
        assert!(TabType::Play.has_board_features());
        assert!(TabType::Tactics.is_training());
        assert_eq!(TabType::Tactics.category(), TabCategory::Training);
    }

    #[test]
    fn unsaved_analysis_tab_requires_confirmation_and_force_discards() {
        let mut ws = WorkspaceState::new();
        let id = ws.create_tab_with_origin(TabType::Analysis, "Game", file_origin());
        assert!(ws.mark_dirty(&id, true));
        assert!(ws.is_dirty(&id));
        assert_eq!(ws.dirty_tab_count(), 1);

        assert_eq!(
            ws.close_tab(&id, false),
            CloseResult::ConfirmationRequired
        );
        assert_eq!(ws.pending_close().len(), 1);
        assert_eq!(ws.pending_close()[0], id);
        assert!(ws.tab(&id).is_some());

        assert_eq!(ws.close_tab(&id, true), CloseResult::Closed);
        assert!(ws.pending_close().is_empty());
        assert!(!ws.is_dirty(&id));
        assert_eq!(ws.tabs().len(), 1);
        assert_eq!(ws.active_tab().unwrap().kind, TabType::Analysis);
    }

    #[test]
    fn non_persistent_or_non_analysis_tabs_never_warn() {
        let mut ws = WorkspaceState::new();
        let analysis_id = ws
            .active_tab_id()
            .expect("initial tab")
            .to_owned();
        ws.mark_dirty(&analysis_id, true);
        assert!(ws.mark_dirty(&analysis_id, true));
        assert!(!ws.is_dirty(&analysis_id));

        let play_id = ws.create_tab_with_origin(TabType::Play, "Game", file_origin());
        assert!(ws.mark_dirty(&play_id, true));
        assert!(!ws.is_dirty(&play_id));
        assert_eq!(ws.dirty_tab_count(), 0);
    }

    #[test]
    fn close_selects_previous_neighbor_and_reopen_restores() {
        let mut ws = WorkspaceState::new();
        let a = ws.active_tab_id().unwrap().to_owned();
        let b = ws.create_tab(TabType::Play, "Game 2");
        let c = ws.create_tab(TabType::Analysis, "Game 3");
        ws.select_tab(&b);
        assert_eq!(ws.close_tab(&b, true), CloseResult::Closed);
        assert_eq!(ws.active_tab_id(), Some(a.as_str()));
        assert_eq!(ws.closed_tab_count(), 1);
        assert_eq!(ws.reopen_closed(), Some(b.clone()));
        assert_eq!(ws.active_tab_id(), Some(b.as_str()));
        assert_eq!(ws.tabs().len(), 3);
        assert_eq!(ws.tabs()[1].value, b);
        assert_eq!(ws.tabs()[2].value, c);
    }

    #[test]
    fn closing_last_tab_leaves_fresh_analysis_and_closed_stack_is_bounded() {
        let mut ws = WorkspaceState::new();
        for i in 0..(MAX_CLOSED_TABS + 5) {
            let id = ws.create_tab(TabType::Analysis, format!("A{i}"));
            assert_eq!(ws.close_tab(&id, true), CloseResult::Closed);
        }
        assert_eq!(ws.closed_tab_count(), MAX_CLOSED_TABS);
        let last = ws.tabs().last().unwrap().value.clone();
        assert_eq!(ws.close_tab(&last, true), CloseResult::Closed);
        assert_eq!(ws.tabs().len(), 1);
        assert_eq!(ws.tabs()[0].kind, TabType::Analysis);
        assert_eq!(ws.closed_tab_count(), MAX_CLOSED_TABS);
        assert!(ws.reopen_closed().is_some());
    }

    #[test]
    fn restore_session_sanitizes_duplicates_and_active_id() {
        let tabs = vec![
            Tab::new("a", "One", TabType::Analysis),
            Tab::new("a", "Dup", TabType::Play),
            Tab::new("b", "Two", TabType::Play),
        ];
        let mut ws = WorkspaceState::restore_session(tabs, Some("missing".to_owned()));
        assert_eq!(ws.tabs().len(), 2);
        assert_eq!(ws.active_tab_id(), Some("a"));
        assert_eq!(ws.tabs()[0].name, "One");
        let empty = WorkspaceState::restore_session(vec![], None);
        assert_eq!(empty.tabs().len(), 1);
        assert_eq!(empty.tabs()[0].kind, TabType::Analysis);
        ws.close_tab("a", true);
        assert_eq!(ws.tabs()[0].value, "b");
    }

    #[test]
    fn tab_serde_matches_v033_shapes() {
        let tab = Tab {
            name: "Game".to_owned(),
            value: "tab-1".to_owned(),
            kind: TabType::Analysis,
            game_origin: file_origin(),
        };
        let json = serde_json::to_string(&tab).unwrap();
        assert!(json.contains("\"type\":\"analysis\""));
        assert!(json.contains("\"gameOrigin\""));
        assert!(json.contains("\"kind\":\"file\""));
        assert!(json.contains("\"gameNumber\":0"));
        let roundtrip: Tab = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, tab);
        let mate: TabType = serde_json::from_str("\"mateHalf\"").unwrap();
        assert_eq!(mate, TabType::MateHalf);
        for kind in TabType::ALL {
            let encoded = serde_json::to_string(&kind).unwrap();
            assert_eq!(encoded, format!("\"{}\"", kind.as_str()));
        }
    }
}
