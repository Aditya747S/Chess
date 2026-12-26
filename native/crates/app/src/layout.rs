//! Per-page split state and per-board mosaic layouts, with the persistence keys
//! observed in v0.3.3 `BoardsPage.tsx`, `ResizableSplit.tsx` and
//! `TrainingTabLayout.tsx` (all localStorage).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use platform::settings::LegacySettings;

use crate::persistence::{read_json_setting, write_json_setting};

pub const WB_WINDOWS_STATE_KEY: &str = "wb-windows-state-v5";
pub const WB_COMPACT_WINDOWS_STATE_KEY: &str = "wb-compact-windows-state-v4";
pub const WB_FULLSCREEN_WINDOWS_STATE_KEY: &str = "wb-fullscreen-windows-state-v1";
pub const AG_SPLIT_PREFIX: &str = "ag-split:";
pub const TRAINING_RAIL_WIDTH_KEY: &str = "training-rail-width";

pub const DEFAULT_SPLIT_PERCENT: f32 = 50.0;
pub const MIN_SPLIT_PERCENT: f32 = 15.0;
pub const MAX_SPLIT_PERCENT: f32 = 85.0;

pub const TRAINING_RAIL_MIN: f32 = 280.0;
pub const TRAINING_RAIL_MAX: f32 = 560.0;
pub const TRAINING_RAIL_DEFAULT: f32 = 340.0;

pub const COMPACT_WIDTH_THRESHOLD: f32 = 850.0;

/// Board dock tabs (v0.3.3 board right-panel tabs). Keybind actions switch these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardDockTab {
    Notation,
    Database,
    Annotate,
    Info,
    Practice,
}

impl BoardDockTab {
    pub const ALL: [Self; 5] = [
        Self::Notation,
        Self::Database,
        Self::Annotate,
        Self::Info,
        Self::Practice,
    ];

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Notation => "SideBar.Notation",
            Self::Database => "SideBar.Databases",
            Self::Annotate => "Workbench.Annotations",
            Self::Info => "Workbench.GameInfo",
            Self::Practice => "Workbench.Practice",
        }
    }

    pub const fn key_action(self) -> crate::keybinds::KeyAction {
        match self {
            Self::Notation => crate::keybinds::KeyAction::AnalysisTab,
            Self::Database => crate::keybinds::KeyAction::DatabaseTab,
            Self::Annotate => crate::keybinds::KeyAction::AnnotateTab,
            Self::Info => crate::keybinds::KeyAction::InfoTab,
            Self::Practice => crate::keybinds::KeyAction::PracticeTab,
        }
    }

    pub fn from_key_action(action: crate::keybinds::KeyAction) -> Option<Self> {
        match action {
            crate::keybinds::KeyAction::AnalysisTab => Some(Self::Notation),
            crate::keybinds::KeyAction::DatabaseTab => Some(Self::Database),
            crate::keybinds::KeyAction::AnnotateTab => Some(Self::Annotate),
            crate::keybinds::KeyAction::InfoTab => Some(Self::Info),
            crate::keybinds::KeyAction::PracticeTab => Some(Self::Practice),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardDockState {
    pub active: BoardDockTab,
    pub show_status_bar: bool,
    pub show_ribbon: bool,
}

impl Default for BoardDockState {
    fn default() -> Self {
        Self {
            active: BoardDockTab::Notation,
            show_status_bar: true,
            show_ribbon: true,
        }
    }
}

impl BoardDockState {
    pub fn apply_key_action(&mut self, action: crate::keybinds::KeyAction) -> bool {
        if let Some(tab) = BoardDockTab::from_key_action(action) {
            self.active = tab;
            return true;
        }
        match action {
            crate::keybinds::KeyAction::ToggleStatusBar => {
                self.show_status_bar = !self.show_status_bar;
                true
            }
            crate::keybinds::KeyAction::ToggleRibbon => {
                self.show_ribbon = !self.show_ribbon;
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PaneId {
    #[serde(rename = "left")]
    Left,
    #[serde(rename = "explainMoves")]
    ExplainMoves,
    #[serde(rename = "positionSetup")]
    PositionSetup,
    #[serde(rename = "analysisBoard")]
    AnalysisBoard,
    #[serde(rename = "clocks")]
    Clocks,
    #[serde(rename = "topRight")]
    TopRight,
    #[serde(rename = "bottomRight")]
    BottomRight,
    #[serde(rename = "material")]
    Material,
    #[serde(rename = "evalChart")]
    EvalChart,
    #[serde(rename = "evalBarWhite")]
    EvalBarWhite,
    #[serde(rename = "evalBarBlack")]
    EvalBarBlack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitDirection {
    Row,
    Column,
}

/// `react-mosaic-component` node shape: a leaf pane id or a binary split.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MosaicNode {
    Leaf(PaneId),
    Split {
        direction: SplitDirection,
        first: Box<MosaicNode>,
        second: Box<MosaicNode>,
        #[serde(
            rename = "splitPercentage",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        split_percentage: Option<f32>,
    },
}

impl MosaicNode {
    pub fn row(first: MosaicNode, second: MosaicNode, split_percentage: f32) -> Self {
        Self::split(SplitDirection::Row, first, second, Some(split_percentage))
    }

    pub fn column(first: MosaicNode, second: MosaicNode, split_percentage: f32) -> Self {
        Self::split(
            SplitDirection::Column,
            first,
            second,
            Some(split_percentage),
        )
    }

    pub fn split(
        direction: SplitDirection,
        first: MosaicNode,
        second: MosaicNode,
        split_percentage: Option<f32>,
    ) -> Self {
        Self::Split {
            direction,
            first: Box::new(first),
            second: Box::new(second),
            split_percentage,
        }
    }

    pub fn has_view(&self, id: PaneId) -> bool {
        match self {
            Self::Leaf(pane) => *pane == id,
            Self::Split { first, second, .. } => first.has_view(id) || second.has_view(id),
        }
    }

    /// Returns all leaf pane ids in visual left-to-right / top-to-bottom order.
    pub fn leaves(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            Self::Leaf(pane) => out.push(*pane),
            Self::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    /// Swaps two leaf panes in place. Returns `true` when both leaves exist
    /// and were swapped, or `false` when `a == b` or either leaf is missing.
    pub fn swap_leaves(&mut self, a: PaneId, b: PaneId) -> bool {
        if a == b || !self.has_view(a) || !self.has_view(b) {
            return false;
        }
        self.swap_leaves_unchecked(a, b);
        true
    }

    fn swap_leaves_unchecked(&mut self, a: PaneId, b: PaneId) {
        match self {
            Self::Leaf(pane) => {
                if *pane == a {
                    *pane = b;
                } else if *pane == b {
                    *pane = a;
                }
            }
            Self::Split { first, second, .. } => {
                first.swap_leaves_unchecked(a, b);
                second.swap_leaves_unchecked(a, b);
            }
        }
    }

    /// Drops panes not in `visible`; a split with one side left collapses to
    /// that side (`filterViews` in `BoardsPage.tsx`).
    pub fn filter_views(&self, visible: &BTreeSet<PaneId>) -> Option<Self> {
        match self {
            Self::Leaf(pane) => visible.contains(pane).then_some(Self::Leaf(*pane)),
            Self::Split {
                direction,
                first,
                second,
                split_percentage,
            } => {
                let first = first.filter_views(visible);
                let second = second.filter_views(visible);
                match (first, second) {
                    (Some(first), Some(second)) => Some(Self::Split {
                        direction: *direction,
                        first: Box::new(first),
                        second: Box::new(second),
                        split_percentage: *split_percentage,
                    }),
                    (Some(only), None) | (None, Some(only)) => Some(only),
                    (None, None) => None,
                }
            }
        }
    }

    /// Sets the persisted split percentage of the split node addressed by
    /// `path` (`false` = first child, `true` = second child). Matching
    /// `react-mosaic`, panes may be dragged anywhere in 0..=100. Returns false
    /// when the path does not land on a split node.
    pub fn set_split_percentage_at(&mut self, path: &[bool], percent: f32) -> bool {
        let Some((&head, rest)) = path.split_first() else {
            if let Self::Split {
                split_percentage, ..
            } = self
            {
                let value = if percent.is_finite() {
                    percent.clamp(0.0, 100.0)
                } else {
                    50.0
                };
                *split_percentage = Some(value);
                return true;
            }
            return false;
        };
        let Self::Split { first, second, .. } = self else {
            return false;
        };
        let branch = if head { second } else { first };
        branch.set_split_percentage_at(rest, percent)
    }
}

fn wide_default() -> MosaicNode {
    MosaicNode::row(
        MosaicNode::Leaf(PaneId::Left),
        MosaicNode::column(
            MosaicNode::Leaf(PaneId::Clocks),
            MosaicNode::column(
                MosaicNode::Leaf(PaneId::TopRight),
                MosaicNode::Leaf(PaneId::BottomRight),
                55.0,
            ),
            20.0,
        ),
        68.0,
    )
}

fn compact_default() -> MosaicNode {
    MosaicNode::column(
        MosaicNode::Leaf(PaneId::Left),
        MosaicNode::column(
            MosaicNode::Leaf(PaneId::Clocks),
            MosaicNode::column(
                MosaicNode::Leaf(PaneId::TopRight),
                MosaicNode::Leaf(PaneId::BottomRight),
                55.0,
            ),
            22.0,
        ),
        54.0,
    )
}

fn fullscreen_default() -> MosaicNode {
    MosaicNode::row(
        MosaicNode::Leaf(PaneId::Left),
        MosaicNode::Leaf(PaneId::Clocks),
        84.0,
    )
}

fn default_node(mode: LayoutMode) -> &'static MosaicNode {
    static WIDE: OnceLock<MosaicNode> = OnceLock::new();
    static COMPACT: OnceLock<MosaicNode> = OnceLock::new();
    static FULLSCREEN: OnceLock<MosaicNode> = OnceLock::new();
    match mode {
        LayoutMode::Wide => WIDE.get_or_init(wide_default),
        LayoutMode::Compact => COMPACT.get_or_init(compact_default),
        LayoutMode::Fullscreen => FULLSCREEN.get_or_init(fullscreen_default),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowsState {
    #[serde(rename = "currentNode", default)]
    pub current_node: Option<MosaicNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    Wide,
    Compact,
    Fullscreen,
}

impl LayoutMode {
    /// Matches `BoardsPage.TabSwitch`: fullscreen wins; compact when
    /// `0 < width < 850`.
    pub fn for_viewport(width: f32, fullscreen_board: bool) -> Self {
        if fullscreen_board {
            Self::Fullscreen
        } else if width > 0.0 && width < COMPACT_WIDTH_THRESHOLD {
            Self::Compact
        } else {
            Self::Wide
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoardLayouts {
    pub wide: WindowsState,
    pub compact: WindowsState,
    pub fullscreen: WindowsState,
}

impl Default for BoardLayouts {
    fn default() -> Self {
        Self {
            wide: WindowsState {
                current_node: Some(wide_default()),
            },
            compact: WindowsState {
                current_node: Some(compact_default()),
            },
            fullscreen: WindowsState {
                current_node: Some(fullscreen_default()),
            },
        }
    }
}

impl BoardLayouts {
    pub fn node_for(&self, mode: LayoutMode) -> &MosaicNode {
        match mode {
            LayoutMode::Wide => self.wide.current_node.as_ref(),
            LayoutMode::Compact => self.compact.current_node.as_ref(),
            LayoutMode::Fullscreen => self.fullscreen.current_node.as_ref(),
        }
        .unwrap_or_else(|| default_node(mode))
    }

    pub fn set_node(&mut self, mode: LayoutMode, node: Option<MosaicNode>) {
        match mode {
            LayoutMode::Wide => self.wide.current_node = node,
            LayoutMode::Compact => self.compact.current_node = node,
            LayoutMode::Fullscreen => self.fullscreen.current_node = node,
        }
    }

    pub fn restore_from_settings(settings: &LegacySettings) -> Self {
        let fallback = Self::default();
        Self {
            wide: read_layout(settings, WB_WINDOWS_STATE_KEY)
                .unwrap_or(fallback.wide),
            compact: read_layout(settings, WB_COMPACT_WINDOWS_STATE_KEY)
                .unwrap_or(fallback.compact),
            fullscreen: read_layout(settings, WB_FULLSCREEN_WINDOWS_STATE_KEY)
                .unwrap_or(fallback.fullscreen),
        }
    }

    pub fn write_to_settings(&self, settings: &mut LegacySettings) {
        write_json_setting(settings, WB_WINDOWS_STATE_KEY, &self.wide);
        write_json_setting(settings, WB_COMPACT_WINDOWS_STATE_KEY, &self.compact);
        write_json_setting(
            settings,
            WB_FULLSCREEN_WINDOWS_STATE_KEY,
            &self.fullscreen,
        );
    }
}

fn read_layout(settings: &LegacySettings, key: &str) -> Option<WindowsState> {
    let state: WindowsState = read_json_setting(settings, key)?;
    // `null` in `currentNode` has the same meaning as absent: use the default.
    if state.current_node.is_none() {
        return None;
    }
    Some(state)
}

impl Default for MosaicNode {
    fn default() -> Self {
        wide_default()
    }
}

/// Keys used with `ResizableSplit` in v0.3.3. The map is bounded to these
/// known panes; unknown `ag-split:*` settings remain preserved untouched by
/// `LegacySettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SplitPane {
    Accounts,
    Engines,
    Databases,
    DatabaseGames,
    DatabasePlayers,
    DatabaseEvents,
    Files,
    AssistedCalculation,
}

impl SplitPane {
    pub const ALL: [Self; 8] = [
        Self::Accounts,
        Self::Engines,
        Self::Databases,
        Self::DatabaseGames,
        Self::DatabasePlayers,
        Self::DatabaseEvents,
        Self::Files,
        Self::AssistedCalculation,
    ];

    pub fn storage_key(self) -> &'static str {
        match self {
            Self::Accounts => "accounts",
            Self::Engines => "engines",
            Self::Databases => "databases",
            Self::DatabaseGames => "database-games",
            Self::DatabasePlayers => "database-players",
            Self::DatabaseEvents => "database-events",
            Self::Files => "files",
            Self::AssistedCalculation => "assisted-calculation",
        }
    }

    pub fn parse(storage_key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|pane| pane.storage_key() == storage_key)
    }

    pub fn settings_key(self) -> String {
        format!("{AG_SPLIT_PREFIX}{}", self.storage_key())
    }
}

pub fn normalize_split_percent(value: f32) -> f32 {
    if !value.is_finite() {
        return DEFAULT_SPLIT_PERCENT;
    }
    value
        .clamp(MIN_SPLIT_PERCENT, MAX_SPLIT_PERCENT)
        .round()
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplitState {
    values: BTreeMap<SplitPane, f32>,
}

impl Default for SplitState {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
}

impl SplitState {
    pub fn get(&self, pane: SplitPane) -> f32 {
        self.values
            .get(&pane)
            .copied()
            .unwrap_or(DEFAULT_SPLIT_PERCENT)
    }

    /// Stores the committed ratio, clamped to 15..=85 and rounded like the
    /// v0.3.3 `ResizableSplit` commit.
    pub fn set(&mut self, pane: SplitPane, percent: f32) -> f32 {
        let normalized = normalize_split_percent(percent);
        self.values.insert(pane, normalized);
        normalized
    }

    pub fn restore_from_settings(settings: &LegacySettings) -> Self {
        let mut state = Self::default();
        for pane in SplitPane::ALL {
            if let Some(value) = settings.get_f64(&pane.settings_key()) {
                if value.is_finite() && value > 0.0 {
                    state.set(pane, value as f32);
                }
            }
        }
        state
    }

    pub fn write_to_settings(&self, settings: &mut LegacySettings) {
        for pane in SplitPane::ALL {
            let percent = self.get(pane);
            settings.set(
                pane.settings_key(),
                serde_json::Value::String(format!("{}", percent.round() as i64)),
            );
        }
    }
}

pub fn normalize_training_rail_width(value: f32) -> f32 {
    if !value.is_finite() || value <= 0.0 {
        return TRAINING_RAIL_DEFAULT;
    }
    value
        .clamp(TRAINING_RAIL_MIN, TRAINING_RAIL_MAX)
        .round()
}

pub fn training_rail_width_from_settings(settings: &LegacySettings) -> f32 {
    settings
        .get_f64(TRAINING_RAIL_WIDTH_KEY)
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| normalize_training_rail_width(value as f32))
        .unwrap_or(TRAINING_RAIL_DEFAULT)
}

pub fn write_training_rail_width(settings: &mut LegacySettings, width: f32) {
    let normalized = normalize_training_rail_width(width);
    settings.set(
        TRAINING_RAIL_WIDTH_KEY,
        serde_json::Value::String(format!("{normalized}")),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::settings::LegacySettings;

    #[test]
    fn default_mosaic_nodes_match_v033_shapes() {
        let layouts = BoardLayouts::default();
        assert_eq!(LayoutMode::for_viewport(0.0, false), LayoutMode::Wide);
        assert_eq!(LayoutMode::for_viewport(700.0, false), LayoutMode::Compact);
        assert_eq!(LayoutMode::for_viewport(850.0, false), LayoutMode::Wide);
        assert_eq!(LayoutMode::for_viewport(700.0, true), LayoutMode::Fullscreen);

        let wide_json = serde_json::to_value(layouts.node_for(LayoutMode::Wide)).unwrap();
        assert_eq!(wide_json["direction"], "row");
        assert_eq!(wide_json["splitPercentage"], 68.0);
        assert_eq!(wide_json["first"], "left");
        assert_eq!(wide_json["second"]["splitPercentage"], 20.0);

        let compact = layouts.node_for(LayoutMode::Compact);
        assert!(matches!(
            compact,
            MosaicNode::Split {
                direction: SplitDirection::Column,
                ..
            }
        ));
        let fullscreen = layouts.node_for(LayoutMode::Fullscreen);
        assert_eq!(
            serde_json::to_value(fullscreen).unwrap(),
            serde_json::json!({
                "direction": "row",
                "first": "left",
                "second": "clocks",
                "splitPercentage": 84.0
            })
        );
    }

    #[test]
    fn mosaic_layouts_round_trip_through_settings_preserving_unknown_keys() {
        let mut settings = LegacySettings::new();
        settings.set(
            "future-layout-note",
            serde_json::json!({"keep": true}),
        );
        let mut layouts = BoardLayouts::default();
        let custom = MosaicNode::row(
            MosaicNode::Leaf(PaneId::Left),
            MosaicNode::Leaf(PaneId::TopRight),
            61.5,
        );
        layouts.set_node(LayoutMode::Wide, Some(custom.clone()));
        layouts.set_node(LayoutMode::Compact, None);
        layouts.write_to_settings(&mut settings);

        let restored = BoardLayouts::restore_from_settings(&settings);
        assert_eq!(restored.node_for(LayoutMode::Wide), &custom);
        // Compact was saved as currentNode: null -> falls back to default.
        assert_eq!(
            restored.node_for(LayoutMode::Compact),
            &layouts_default_compact()
        );
        assert_eq!(
            settings.get_raw("future-layout-note"),
            Some(&serde_json::json!({"keep": true}))
        );
        let raw = settings.get_raw(WB_WINDOWS_STATE_KEY).unwrap();
        assert!(raw.is_string(), "saved as a raw localStorage JSON string");

        let mut broken = LegacySettings::new();
        broken.set(WB_WINDOWS_STATE_KEY, serde_json::json!("not json"));
        let fallback = BoardLayouts::restore_from_settings(&broken);
        assert_eq!(fallback.node_for(LayoutMode::Wide), &wide_default());
    }

    fn layouts_default_compact() -> MosaicNode {
        BoardLayouts::default().compact.current_node.unwrap()
    }

    #[test]
    fn mosaic_filter_collapses_empty_sides() {
        let node = MosaicNode::row(
            MosaicNode::Leaf(PaneId::Left),
            MosaicNode::column(
                MosaicNode::Leaf(PaneId::Clocks),
                MosaicNode::Leaf(PaneId::TopRight),
                50.0,
            ),
            70.0,
        );
        let mut visible = BTreeSet::new();
        visible.insert(PaneId::Left);
        visible.insert(PaneId::TopRight);
        let filtered = node.filter_views(&visible).unwrap();
        assert_eq!(
            filtered,
            MosaicNode::row(
                MosaicNode::Leaf(PaneId::Left),
                MosaicNode::Leaf(PaneId::TopRight),
                70.0
            )
        );
        assert!(MosaicNode::Leaf(PaneId::Left).has_view(PaneId::Left));
        assert!(!node.has_view(PaneId::Material));
    }

    #[test]
    fn mosaic_leaves_order_and_swap() {
        let mut node = MosaicNode::row(
            MosaicNode::Leaf(PaneId::Left),
            MosaicNode::column(
                MosaicNode::Leaf(PaneId::Clocks),
                MosaicNode::column(
                    MosaicNode::Leaf(PaneId::TopRight),
                    MosaicNode::Leaf(PaneId::BottomRight),
                    55.0,
                ),
                20.0,
            ),
            68.0,
        );
        assert_eq!(
            node.leaves(),
            vec![
                PaneId::Left,
                PaneId::Clocks,
                PaneId::TopRight,
                PaneId::BottomRight
            ]
        );
        assert!(node.swap_leaves(PaneId::Left, PaneId::BottomRight));
        assert_eq!(
            node.leaves(),
            vec![
                PaneId::BottomRight,
                PaneId::Clocks,
                PaneId::TopRight,
                PaneId::Left
            ]
        );
        assert!(!node.swap_leaves(PaneId::Left, PaneId::Left));
        assert!(!node.swap_leaves(PaneId::Left, PaneId::Material));
    }

    #[test]
    fn mosaic_split_percentages_update_by_path_and_clamp() {
        let mut node = MosaicNode::row(
            MosaicNode::Leaf(PaneId::Left),
            MosaicNode::column(
                MosaicNode::row(
                    MosaicNode::Leaf(PaneId::Clocks),
                    MosaicNode::Leaf(PaneId::Material),
                    50.0,
                ),
                MosaicNode::Leaf(PaneId::TopRight),
                50.0,
            ),
            68.0,
        );
        assert!(node.set_split_percentage_at(&[], 72.4));
        assert!(node.set_split_percentage_at(&[true], 150.0));
        assert!(node.set_split_percentage_at(&[true, false], -5.0));
        assert!(!node.set_split_percentage_at(&[false], 10.0));
        match node {
            MosaicNode::Split {
                split_percentage: Some(root),
                second,
                ..
            } => {
                assert_eq!(root, 72.4);
                match *second {
                    MosaicNode::Split {
                        split_percentage: Some(second_pct),
                        first,
                        ..
                    } => {
                        assert_eq!(second_pct, 100.0);
                        match *first {
                            MosaicNode::Split {
                                split_percentage: Some(child),
                                ..
                            } => assert_eq!(child, 0.0),
                            _ => panic!("expected nested split"),
                        }
                    }
                    _ => panic!("expected second split"),
                }
            }
            _ => panic!("expected root split"),
        }
    }

    #[test]
    fn split_state_clamps_rounds_and_persists_ag_split_keys() {
        let mut splits = SplitState::default();
        assert_eq!(splits.get(SplitPane::Accounts), 50.0);
        assert_eq!(splits.set(SplitPane::Accounts, 30.4), 30.0);
        assert_eq!(splits.set(SplitPane::Engines, 5.0), 15.0);
        assert_eq!(splits.set(SplitPane::Files, 99.0), 85.0);
        assert_eq!(splits.set(SplitPane::Databases, f32::NAN), 50.0);

        let mut settings = LegacySettings::new();
        settings.set("ag-split:future", serde_json::json!("42"));
        splits.write_to_settings(&mut settings);
        assert_eq!(
            settings.get_raw("ag-split:accounts"),
            Some(&serde_json::json!("30"))
        );
        assert_eq!(
            settings.get_raw("ag-split:future"),
            Some(&serde_json::json!("42"))
        );

        let restored = SplitState::restore_from_settings(&settings);
        assert_eq!(restored.get(SplitPane::Accounts), 30.0);
        assert_eq!(restored.get(SplitPane::Engines), 15.0);
        assert_eq!(restored.get(SplitPane::Files), 85.0);
        assert_eq!(restored.get(SplitPane::AssistedCalculation), 50.0);
        assert_eq!(SplitPane::parse("database-games"), Some(SplitPane::DatabaseGames));
        assert_eq!(SplitPane::parse("unknown"), None);

        // Invalid/zero stored values fall back to the default ratio.
        let mut bad = LegacySettings::new();
        bad.set("ag-split:accounts", serde_json::json!("0"));
        bad.set("ag-split:engines", serde_json::json!("nan"));
        let fallback = SplitState::restore_from_settings(&bad);
        assert_eq!(fallback.get(SplitPane::Accounts), 50.0);
        assert_eq!(fallback.get(SplitPane::Engines), 50.0);
    }

    #[test]
    fn training_rail_width_persists_clamped() {
        let mut settings = LegacySettings::new();
        assert_eq!(training_rail_width_from_settings(&settings), 340.0);
        write_training_rail_width(&mut settings, 1000.0);
        assert_eq!(training_rail_width_from_settings(&settings), 560.0);
        write_training_rail_width(&mut settings, 300.6);
        assert_eq!(training_rail_width_from_settings(&settings), 301.0);
        let mut bad = LegacySettings::new();
        bad.set("training-rail-width", serde_json::json!("-2"));
        assert_eq!(training_rail_width_from_settings(&bad), 340.0);
    }
}
