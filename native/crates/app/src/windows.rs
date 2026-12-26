//! Multi-window state types and their localStorage persistence keys, observed
//! in v0.3.3 `Workbench.tsx`, `DetachedEval.tsx`, `GameReportHost.tsx`,
//! `ExplainMovesModal.tsx`, `DatasetAnalysisModal.tsx` and training windows.

use std::collections::BTreeMap;

use platform::settings::LegacySettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine_state::ExplainOwner;
use crate::persistence::{read_json_setting, write_json_setting};

pub const DETACHED_EVAL_KEY: &str = "detached-engine";
pub const EXPLAIN_MOVES_ENGINE_KEY: &str = "wb-explain-moves-engine";
pub const EXPLAIN_MOVES_LIMIT_KEY: &str = "explain-moves-limit";
pub const REPORT_GEOMETRY_KEY: &str = "wb-game-report-window";
pub const ELO_FLAVOUR_SELECTED_KEY: &str = "elo-flavour-selected";
pub const PATH_BOARD_KEY_PREFIX: &str = "path2000-board-v1-";
pub const GM_RECORD_KEY: &str = "gm-training-record-v1";

pub const ANALYSIS_BOARD_OPEN_KEY: &str = "wb-analysis-board-open";
pub const REPORT_DOCK_SIDE_KEY: &str = "wb-report-dock-side";


pub const EXPLAIN_MOVES_DEFAULT_LIMIT: u8 = 20;
pub const EXPLAIN_MOVES_MAX_LIMIT: u8 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EloFlavour {
    #[default]
    Lichess,
    Fide,
    Fics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReportDockSide {
    Left,
    #[default]
    Right,
}

impl ReportDockSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

impl EloFlavour {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lichess => "lichess",
            Self::Fide => "fide",
            Self::Fics => "fics",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "lichess" => Some(Self::Lichess),
            "fide" => Some(Self::Fide),
            "fics" => Some(Self::Fics),
            _ => None,
        }
    }
}

fn read_optional_string(settings: &LegacySettings, key: &str) -> Option<String> {
    settings
        .get_string(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn write_optional_string(settings: &mut LegacySettings, key: &str, value: Option<&str>) {
    match value.filter(|value| !value.is_empty()) {
        Some(value) => settings.set(key, Value::String(value.to_owned())),
        None => settings.set(key, Value::Null),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetachedEvalWindowState {
    pub engine_id: Option<String>,
    /// Play/pause toggle in the detached eval row; session-only, defaults off.
    pub enabled: bool,
}

impl Default for DetachedEvalWindowState {
    fn default() -> Self {
        Self {
            engine_id: None,
            enabled: false,
        }
    }
}

impl DetachedEvalWindowState {
    pub fn restore(settings: &LegacySettings) -> Self {
        Self {
            engine_id: read_optional_string(settings, DETACHED_EVAL_KEY),
            enabled: false,
        }
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        write_optional_string(settings, DETACHED_EVAL_KEY, self.engine_id.as_deref());
    }

    pub fn select(&mut self, engine_id: Option<String>) {
        let next = engine_id.filter(|id| !id.is_empty());
        if self.engine_id != next {
            self.enabled = false;
        }
        self.engine_id = next;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainMovesWindowState {
    /// Session-only; restored open at launch must not auto-start an engine.
    pub open: bool,
    pub owner: Option<ExplainOwner>,
    /// Persisted `wb-explain-moves-engine`; null falls back to the first active.
    pub engine_id: Option<String>,
    pub limit: u8,
}

impl Default for ExplainMovesWindowState {
    fn default() -> Self {
        Self {
            open: false,
            owner: None,
            engine_id: None,
            limit: EXPLAIN_MOVES_DEFAULT_LIMIT,
        }
    }
}

pub fn clamp_explain_limit(value: f64) -> u8 {
    if !value.is_finite() {
        return EXPLAIN_MOVES_DEFAULT_LIMIT;
    }
    let rounded = value.round();
    let base = if rounded == 0.0 {
        f64::from(EXPLAIN_MOVES_DEFAULT_LIMIT)
    } else {
        rounded
    };
    base.clamp(1.0, f64::from(EXPLAIN_MOVES_MAX_LIMIT)) as u8
}

impl ExplainMovesWindowState {
    pub fn restore(settings: &LegacySettings) -> Self {
        let limit = match settings.get_f64(EXPLAIN_MOVES_LIMIT_KEY) {
            Some(value) if value.is_finite() && value >= 1.0 => {
                value.min(f64::from(EXPLAIN_MOVES_MAX_LIMIT)).round() as u8
            }
            _ => EXPLAIN_MOVES_DEFAULT_LIMIT,
        };
        Self {
            open: false,
            owner: None,
            engine_id: read_optional_string(settings, EXPLAIN_MOVES_ENGINE_KEY),
            limit,
        }
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        write_optional_string(
            settings,
            EXPLAIN_MOVES_ENGINE_KEY,
            self.engine_id.as_deref(),
        );
        settings.set(
            EXPLAIN_MOVES_LIMIT_KEY,
            Value::String(self.limit.max(1).min(EXPLAIN_MOVES_MAX_LIMIT).to_string()),
        );
    }

    pub fn set_engine_id(&mut self, engine_id: Option<String>) {
        self.engine_id = engine_id.filter(|id| !id.is_empty());
    }

    pub fn set_limit(&mut self, value: f64) -> u8 {
        self.limit = clamp_explain_limit(value);
        self.limit
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl ReportGeometry {
    pub fn default_for_viewport(viewport_width: f32, viewport_height: f32) -> Self {
        let width = 920.0_f32.min(600.0_f32.max(viewport_width - 120.0));
        let height = 720.0_f32.min(480.0_f32.max(viewport_height - 120.0));
        Self {
            x: 24.0_f32.max(viewport_width - width - 36.0),
            y: 72.0,
            width,
            height,
        }
        .clamp(viewport_width, viewport_height)
    }

    /// Matches `GameReportHost.tsx::clampGeometry`.
    pub fn clamp(self, viewport_width: f32, viewport_height: f32) -> Self {
        let viewport_width = if viewport_width.is_finite() && viewport_width > 0.0 {
            viewport_width
        } else {
            1280.0
        };
        let viewport_height = if viewport_height.is_finite() && viewport_height > 0.0 {
            viewport_height
        } else {
            800.0
        };
        let width = 520.0_f32.max(
            self.width
                .min((viewport_width - 24.0).max(520.0)),
        );
        let height = 420.0_f32.max(
            self.height
                .min((viewport_height - 48.0).max(420.0)),
        );
        let x = 0.0_f32.max(self.x.min((viewport_width - width).max(0.0)));
        let y = 0.0_f32.max(self.y.min((viewport_height - 48.0).max(0.0)));
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn restore(
        settings: &LegacySettings,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Self {
        let geometry = read_json_setting::<Self>(settings, REPORT_GEOMETRY_KEY)
            .filter(|geometry| {
                [geometry.x, geometry.y, geometry.width, geometry.height]
                    .into_iter()
                    .all(f32::is_finite)
            })
            .unwrap_or_else(|| Self::default_for_viewport(viewport_width, viewport_height));
        geometry.clamp(viewport_width, viewport_height)
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        write_json_setting(settings, REPORT_GEOMETRY_KEY, self);
    }
}

pub fn report_id(tab: &str) -> String {
    format!("report_{tab}")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportTabState {
    pub open: bool,
    pub minimized: bool,
    pub running: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RatedGameWindowState {
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EloPlayWindowState {
    pub open: bool,
    pub flavour: EloFlavour,
}

impl Default for EloPlayWindowState {
    fn default() -> Self {
        Self {
            open: false,
            flavour: EloFlavour::Lichess,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GmTrainingWindowState {
    pub open: bool,
    pub tab_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalculationContext {
    pub fen: String,
    pub variant: Option<String>,
}

impl Default for CalculationContext {
    fn default() -> Self {
        Self {
            fen: engine::START_FEN.to_owned(),
            variant: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalculationTrainingWindowState {
    pub open: bool,
    pub collapsed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssistedCalculationWindowState {
    pub open: bool,
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathTo2000WindowState {
    pub open: bool,
    pub tab_id: Option<String>,
    pub selected_level: u32,
    pub selected_task: Option<String>,
}

impl Default for PathTo2000WindowState {
    fn default() -> Self {
        Self::new()
    }
}

impl PathTo2000WindowState {
    pub fn new() -> Self {
        Self {
            open: false,
            tab_id: None,
            selected_level: 1,
            selected_task: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathTransport {
    pub credits: i64,
    pub active: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathBoardState {
    pub active_cell: u32,
    pub transport: PathTransport,
}

impl Default for PathBoardState {
    fn default() -> Self {
        Self {
            active_cell: 3,
            transport: PathTransport {
                credits: 10,
                active: "horse".to_owned(),
            },
        }
    }
}

pub fn path_board_storage_key(level: u32) -> String {
    format!("{PATH_BOARD_KEY_PREFIX}{level}")
}

pub fn path_board_from_settings(settings: &LegacySettings, level: u32) -> PathBoardState {
    read_json_setting(settings, &path_board_storage_key(level)).unwrap_or_default()
}

pub fn write_path_board(
    settings: &mut LegacySettings,
    level: u32,
    state: &PathBoardState,
) {
    write_json_setting(settings, &path_board_storage_key(level), state);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatasetAnalysisState {
    pub open: bool,
    pub running: bool,
    pub minimized: bool,
    /// Incremented by the close guard while a running analysis waits for its
    /// own cancel confirmation (`datasetAnalysisQuitRequestAtom`).
    pub quit_request: u64,
}

impl DatasetAnalysisState {
    pub fn request_quit(&mut self) -> u64 {
        self.quit_request = self.quit_request.saturating_add(1);
        self.quit_request
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuxWindowKind {
    Main,
    DetachedTab,
    Report,
    AnalysisBoard,
    EngineLogs,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuxWindowRecord {
    pub id: String,
    pub kind: AuxWindowKind,
    /// For detached tab windows, the tab id being hosted.
    pub tab_id: Option<String>,
    pub title: String,
    pub open: bool,
}

impl AuxWindowRecord {
    pub fn detached_tab(tab_id: impl Into<String>, title: impl Into<String>) -> Self {
        let tab_id = tab_id.into();
        Self {
            id: format!("tab-window-{tab_id}"),
            kind: AuxWindowKind::DetachedTab,
            tab_id: Some(tab_id),
            title: title.into(),
            open: true,
        }
    }
}

/// All multi-window state. Only the fields with observed localStorage keys are
/// restored/persisted; open flags and running state are session-only.
#[derive(Clone, Debug, PartialEq)]
pub struct MultiWindowState {
    pub detached_eval: DetachedEvalWindowState,
    pub explain_moves: ExplainMovesWindowState,
    pub report_geometry: ReportGeometry,
    pub report_dock_side: ReportDockSide,
    pub reports: BTreeMap<String, ReportTabState>,
    pub rated_game: RatedGameWindowState,
    pub elo_play: EloPlayWindowState,
    pub gm_training: GmTrainingWindowState,
    pub calculation_context: CalculationContext,
    pub calculation_training: CalculationTrainingWindowState,
    pub assisted_calculation: AssistedCalculationWindowState,
    pub path_to_2000: PathTo2000WindowState,
    pub dataset_analysis: DatasetAnalysisState,
    pub analysis_board_open: bool,
    /// Detached/open aux windows (session-only). Used for tab detach and
    /// open-in-new-window wiring.
    pub aux_windows: Vec<AuxWindowRecord>,
}

impl Default for MultiWindowState {
    fn default() -> Self {
        Self::restore(&LegacySettings::new(), 1280.0, 800.0)
    }
}

impl MultiWindowState {
    pub fn restore(
        settings: &LegacySettings,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Self {
        let flavour = settings
            .get_string(ELO_FLAVOUR_SELECTED_KEY)
            .and_then(|value| EloFlavour::parse(&value))
            .unwrap_or_default();
        let report_dock_side = settings
            .get_string(REPORT_DOCK_SIDE_KEY)
            .and_then(|value| ReportDockSide::parse(&value))
            .unwrap_or_default();
        let analysis_board_open = settings
            .get_bool(ANALYSIS_BOARD_OPEN_KEY)
            .unwrap_or(false);
        Self {
            detached_eval: DetachedEvalWindowState::restore(settings),
            explain_moves: ExplainMovesWindowState::restore(settings),
            report_geometry: ReportGeometry::restore(settings, viewport_width, viewport_height),
            report_dock_side,
            reports: BTreeMap::new(),
            rated_game: RatedGameWindowState::default(),
            elo_play: EloPlayWindowState {
                open: false,
                flavour,
            },
            gm_training: GmTrainingWindowState::default(),
            calculation_context: CalculationContext::default(),
            calculation_training: CalculationTrainingWindowState::default(),
            assisted_calculation: AssistedCalculationWindowState::default(),
            path_to_2000: PathTo2000WindowState::new(),
            dataset_analysis: DatasetAnalysisState::default(),
            analysis_board_open,
            aux_windows: Vec::new(),
        }
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        self.detached_eval.persist(settings);
        self.explain_moves.persist(settings);
        self.report_geometry.persist(settings);
        settings.set(
            REPORT_DOCK_SIDE_KEY,
            Value::String(self.report_dock_side.as_str().to_owned()),
        );
        settings.set(
            ELO_FLAVOUR_SELECTED_KEY,
            Value::String(self.elo_play.flavour.as_str().to_owned()),
        );
        settings.set(
            ANALYSIS_BOARD_OPEN_KEY,
            Value::Bool(self.analysis_board_open),
        );
    }

    pub fn report(&self, tab: &str) -> Option<&ReportTabState> {
        self.reports.get(tab)
    }

    pub fn report_mut(&mut self, tab: &str) -> &mut ReportTabState {
        self.reports.entry(tab.to_owned()).or_default()
    }

    pub fn set_report_open(&mut self, tab: &str, open: bool) {
        let report = self.report_mut(tab);
        report.open = open;
        if !open {
            report.minimized = false;
        }
    }

    pub fn set_report_minimized(&mut self, tab: &str, minimized: bool) {
        self.report_mut(tab).minimized = minimized;
    }

    pub fn start_report(&mut self, tab: &str) {
        self.report_mut(tab).running = true;
    }

    pub fn finish_report(&mut self, tab: &str) {
        if let Some(report) = self.reports.get_mut(tab) {
            report.running = false;
        }
    }

    pub fn is_report_running(&self, tab: &str) -> bool {
        self.reports
            .get(tab)
            .is_some_and(|report| report.running)
    }

    pub fn set_elo_flavour(&mut self, flavour: EloFlavour) {
        self.elo_play.flavour = flavour;
    }

    /// Clears per-tab windows/ownership when a tab closes. Report close guards
    /// (force/cancel) are handled by the caller before this runs.
    pub fn on_tab_closed(&mut self, tab: &str) {
        self.reports.remove(tab);
        if self
            .explain_moves
            .owner
            .as_ref()
            .is_some_and(|owner| owner.tab == tab)
        {
            self.explain_moves.owner = None;
        }
        if self.gm_training.tab_id.as_deref() == Some(tab) {
            self.gm_training.open = false;
            self.gm_training.tab_id = None;
        }
        if self.path_to_2000.tab_id.as_deref() == Some(tab) {
            self.path_to_2000.open = false;
            self.path_to_2000.tab_id = None;
        }
        self.close_detached_tab_window(tab);
    }

    pub fn recalc_report_geometry(&mut self, viewport_width: f32, viewport_height: f32) {
        self.report_geometry = self.report_geometry.clamp(viewport_width, viewport_height);
    }

    // --- Aux window / tab detach helpers ---

    pub fn aux_windows(&self) -> &[AuxWindowRecord] {
        &self.aux_windows
    }

    pub fn open_aux_window(&mut self, record: AuxWindowRecord) {
        if let Some(existing) = self.aux_windows.iter_mut().find(|w| w.id == record.id) {
            *existing = record;
            existing.open = true;
        } else {
            self.aux_windows.push(record);
        }
    }

    pub fn close_aux_window(&mut self, id: &str) -> bool {
        let before = self.aux_windows.len();
        self.aux_windows.retain(|w| w.id != id);
        before != self.aux_windows.len()
    }

    pub fn detach_tab_to_window(&mut self, tab_id: &str, title: &str) -> AuxWindowRecord {
        let record = AuxWindowRecord::detached_tab(tab_id, title);
        self.open_aux_window(record.clone());
        record
    }

    pub fn is_tab_detached(&self, tab_id: &str) -> bool {
        self.aux_windows.iter().any(|w| {
            w.open && w.kind == AuxWindowKind::DetachedTab && w.tab_id.as_deref() == Some(tab_id)
        })
    }

    pub fn close_detached_tab_window(&mut self, tab_id: &str) -> bool {
        let before = self.aux_windows.len();
        self.aux_windows.retain(|w| !(w.kind == AuxWindowKind::DetachedTab && w.tab_id.as_deref() == Some(tab_id)));
        before != self.aux_windows.len()
    }

    pub fn detached_tab_ids(&self) -> Vec<String> {
        self.aux_windows
            .iter()
            .filter(|w| w.open && w.kind == AuxWindowKind::DetachedTab)
            .filter_map(|w| w.tab_id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::settings::LegacySettings;

    #[test]
    fn restore_defaults_and_session_only_windows() {
        let windows = MultiWindowState::default();
        assert!(windows.detached_eval.engine_id.is_none());
        assert!(!windows.detached_eval.enabled);
        assert!(!windows.explain_moves.open);
        assert_eq!(windows.explain_moves.limit, 20);
        assert_eq!(windows.elo_play.flavour, EloFlavour::Lichess);
        assert!(!windows.rated_game.open);
        assert!(!windows.gm_training.open);
        assert!(!windows.calculation_training.open);
        assert!(!windows.assisted_calculation.open);
        assert_eq!(windows.path_to_2000.selected_level, 1);
        assert!(!windows.dataset_analysis.open);
        assert!(!windows.dataset_analysis.running);
        assert_eq!(
            windows.calculation_context.fen,
            engine::START_FEN.to_owned()
        );
        assert_eq!(
            windows.report_geometry,
            ReportGeometry {
                x: 324.0,
                y: 72.0,
                width: 920.0,
                height: 680.0
            }
        );
    }

    #[test]
    fn persisted_window_fields_round_trip_without_opening_windows() {
        let mut settings = LegacySettings::new();
        settings.set("future-window", serde_json::json!({"keep": true}));
        let mut windows = MultiWindowState::default();
        windows.detached_eval.select(Some("sf".to_owned()));
        windows.detached_eval.enabled = true;
        windows.explain_moves.open = true;
        windows.explain_moves.owner = Some(ExplainOwner {
            tab: "tab-1".to_owned(),
            engines: vec!["sf".to_owned()],
        });
        windows.explain_moves.set_engine_id(Some("sf".to_owned()));
        assert_eq!(windows.explain_moves.set_limit(999.0), 64);
        windows.set_elo_flavour(EloFlavour::Fide);
        windows.report_geometry = ReportGeometry {
            x: -20.0,
            y: 10.0,
            width: 500.0,
            height: 300.0,
        };
        windows.persist(&mut settings);

        let restored = MultiWindowState::restore(&settings, 1280.0, 800.0);
        assert_eq!(restored.detached_eval.engine_id.as_deref(), Some("sf"));
        assert!(!restored.detached_eval.enabled);
        assert!(!restored.explain_moves.open);
        assert!(restored.explain_moves.owner.is_none());
        assert_eq!(restored.explain_moves.engine_id.as_deref(), Some("sf"));
        assert_eq!(restored.explain_moves.limit, 64);
        assert_eq!(restored.elo_play.flavour, EloFlavour::Fide);
        assert!(!restored.elo_play.open);
        // Clamped to minimum width/height and non-negative x/y.
        assert_eq!(restored.report_geometry.width, 520.0);
        assert_eq!(restored.report_geometry.height, 420.0);
        assert_eq!(restored.report_geometry.x, 0.0);
        assert_eq!(restored.report_geometry.y, 10.0);
        assert_eq!(
            settings.get_raw("future-window"),
            Some(&serde_json::json!({"keep": true}))
        );
        assert_eq!(
            settings.get_raw(DETACHED_EVAL_KEY),
            Some(&serde_json::json!("sf"))
        );
    }

    #[test]
    fn explain_limit_clamps_like_v033() {
        assert_eq!(clamp_explain_limit(0.0), 20);
        assert_eq!(clamp_explain_limit(0.4), 20);
        assert_eq!(clamp_explain_limit(12.6), 13);
        assert_eq!(clamp_explain_limit(100.0), 64);
        assert_eq!(clamp_explain_limit(-3.0), 1);
        assert_eq!(clamp_explain_limit(f64::NAN), 20);

        let mut settings = LegacySettings::new();
        settings.set(EXPLAIN_MOVES_LIMIT_KEY, serde_json::json!("99"));
        let restored = ExplainMovesWindowState::restore(&settings);
        assert_eq!(restored.limit, 64);
        let mut bad = LegacySettings::new();
        bad.set(EXPLAIN_MOVES_LIMIT_KEY, serde_json::json!("0"));
        assert_eq!(ExplainMovesWindowState::restore(&bad).limit, 20);
    }

    #[test]
    fn report_geometry_clamps_to_viewport() {
        let geometry = ReportGeometry {
            x: 2000.0,
            y: 2000.0,
            width: 2000.0,
            height: 2000.0,
        }
        .clamp(1280.0, 800.0);
        assert_eq!(geometry.width, 1256.0);
        assert_eq!(geometry.height, 752.0);
        assert_eq!(geometry.x, 24.0);
        assert_eq!(geometry.y, 752.0);

        let tiny = ReportGeometry {
            x: 5.0,
            y: 5.0,
            width: 10.0,
            height: 10.0,
        }
        .clamp(400.0, 300.0);
        assert_eq!(tiny.width, 520.0);
        assert_eq!(tiny.height, 420.0);
        assert_eq!(tiny.x, 0.0);
        assert_eq!(tiny.y, 0.0);
        assert_eq!(report_id("tab-1"), "report_tab-1");
    }

    #[test]
    fn report_lifecycle_and_tab_close_cleanup() {
        let mut windows = MultiWindowState::default();
        windows.set_report_open("tab-1", true);
        windows.set_report_minimized("tab-1", true);
        windows.start_report("tab-1");
        assert!(windows.is_report_running("tab-1"));
        assert_eq!(windows.report("tab-1").unwrap().minimized, true);
        windows.finish_report("tab-1");
        assert!(!windows.is_report_running("tab-1"));
        windows.set_report_open("tab-1", false);
        assert!(!windows.report("tab-1").unwrap().minimized);

        windows.explain_moves.owner = Some(ExplainOwner {
            tab: "tab-1".to_owned(),
            engines: vec!["sf".to_owned()],
        });
        windows.gm_training.open = true;
        windows.gm_training.tab_id = Some("tab-1".to_owned());
        windows.path_to_2000.open = true;
        windows.path_to_2000.tab_id = Some("tab-1".to_owned());
        windows.on_tab_closed("tab-1");
        assert!(windows.report("tab-1").is_none());
        assert!(windows.explain_moves.owner.is_none());
        assert!(!windows.gm_training.open);
        assert!(!windows.path_to_2000.open);
    }

    #[test]
    fn path_board_state_persists_per_level_and_dataset_quit_is_bounded() {
        let mut settings = LegacySettings::new();
        assert_eq!(path_board_from_settings(&settings, 1), PathBoardState::default());
        let state = PathBoardState {
            active_cell: 7,
            transport: PathTransport {
                credits: 4,
                active: "car".to_owned(),
            },
        };
        write_path_board(&mut settings, 2, &state);
        assert_eq!(
            path_board_storage_key(2),
            "path2000-board-v1-2"
        );
        assert_eq!(path_board_from_settings(&settings, 2), state);
        assert_eq!(path_board_from_settings(&settings, 3), PathBoardState::default());

        let mut dataset = DatasetAnalysisState::default();
        assert_eq!(dataset.request_quit(), 1);
        assert_eq!(dataset.request_quit(), 2);
        dataset.quit_request = u64::MAX;
        assert_eq!(dataset.request_quit(), u64::MAX);
    }

    #[test]
    fn invalid_elo_flavour_falls_back_to_lichess() {
        let mut settings = LegacySettings::new();
        settings.set(
            ELO_FLAVOUR_SELECTED_KEY,
            serde_json::json!("unknown"),
        );
        assert_eq!(
            MultiWindowState::restore(&settings, 1280.0, 800.0)
                .elo_play
                .flavour,
            EloFlavour::Lichess
        );
        settings.set(ELO_FLAVOUR_SELECTED_KEY, serde_json::json!("fics"));
        assert_eq!(
            MultiWindowState::restore(&settings, 1280.0, 800.0)
                .elo_play
                .flavour,
            EloFlavour::Fics
        );
    }
}
