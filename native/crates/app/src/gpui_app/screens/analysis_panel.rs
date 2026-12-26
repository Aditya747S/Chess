//! Interactive Engine & Analysis panel mirroring v0.3.3 parity:
//! toolbar, `EngineSummary` with polarity-colored `ScoreBubble` (CP/WDL toggle),
//! per-engine `BestMoves` cards, `EngineSettingsForm` (GoMode, MultiPV, Threads,
//! Hash, Sync, Kill, Engines link), `LogsPanel`, `ReportPanel` + `ReportModal`
//! + `GameReport`, `MonteCarloPanel`, `TablebaseInfo`, and `ExplainMovesPanel`.

use std::collections::BTreeMap;

use chess_core::Variant;
use coach::{GoMode, MoveQuality};
use engine::{AnalysisInfo, Score};
use gpui::{App, Div, FontWeight, Window, div, prelude::*, px, relative};
use tools::{PiecePath, SimulationFirstMove};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::{card, empty_state, label, mono_row, muted, rgba, row, section_title, t};

/// Active tab inside the Analysis panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnalysisTab {
    #[default]
    Engines,
    Report,
    MonteCarlo,
    Logs,
}

/// Evaluation bubble display mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EvalDisplay {
    #[default]
    Cp,
    Wdl,
}

/// Report move phase filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportPhaseFilter {
    #[default]
    All,
    Opening,
    Middlegame,
    Endgame,
}

/// Report move side filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportSideFilter {
    #[default]
    Both,
    White,
    Black,
}

/// Tablebase outcome category matching v0.3.3 `TablebaseCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablebaseCategory {
    Win,
    Loss,
    Draw,
    BlessedLoss,
    CursedWin,
    MaybeWin,
    MaybeLoss,
    Unknown,
}

impl TablebaseCategory {
    fn is_fifty_move(self) -> bool {
        matches!(
            self,
            Self::BlessedLoss | Self::CursedWin | Self::MaybeWin | Self::MaybeLoss
        )
    }
}

/// One tablebase candidate move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TablebaseMoveEntry {
    pub san: String,
    pub uci: String,
    pub category: TablebaseCategory,
    pub dtz: Option<i32>,
    pub dtm: Option<i32>,
}

/// State for the collapsible `TablebaseInfo` card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TablebaseState {
    pub expanded: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub category: Option<TablebaseCategory>,
    pub turn_white: bool,
    pub moves: Vec<TablebaseMoveEntry>,
}

impl TablebaseState {
    /// Returns `true` when at least one local Gaviota tablebase file exists in
    /// `gaviota_dir`.
    pub fn is_local_available(gaviota_dir: &std::path::Path) -> bool {
        crate::gpui_app::tools_bridge::tablebase_status(gaviota_dir).0
    }

    /// Returns `(available, file_count)` for local Gaviota files in
    /// `gaviota_dir`.
    pub fn local_tablebase_status(gaviota_dir: &std::path::Path) -> (bool, usize) {
        crate::gpui_app::tools_bridge::tablebase_status(gaviota_dir)
    }

    /// Returns `true` when `fen` is eligible for local Gaviota probing.
    pub fn can_probe_fen(fen: &str) -> bool {
        crate::gpui_app::tools_bridge::is_tablebase_candidate(fen)
    }
}

/// State for a single engine instance shown in the analysis panel.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineInstanceState {
    pub id: String,
    pub name: String,
    pub is_local: bool,
    pub enabled: bool,
    pub running: bool,
    pub progress: f32,
    pub threat: bool,
    pub expanded: bool,
    pub settings_open: bool,
    pub go_mode: GoMode,
    pub multipv: u16,
    pub threads: u32,
    pub hash_mb: u32,
    pub synced: bool,
    pub depth: u32,
    pub nodes: u64,
    pub nps: u64,
    pub pv_lines: Vec<AnalysisInfo>,
    pub wdl: Option<[i32; 3]>,
    pub is_detached: bool,
}

impl EngineInstanceState {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            is_local: true,
            enabled: false,
            running: false,
            progress: 0.0,
            threat: false,
            expanded: true,
            settings_open: false,
            go_mode: GoMode::Infinite,
            multipv: 1,
            threads: 1,
            hash_mb: 64,
            synced: true,
            depth: 0,
            nodes: 0,
            nps: 0,
            pv_lines: Vec::new(),
            wdl: None,
            is_detached: false,
        }
    }

    /// Best score from MultiPV line 1, if available.
    pub fn best_score(&self) -> Option<Score> {
        self.pv_lines.first().and_then(|l| l.score)
    }
}

/// One row in the Game Report moves table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportMoveRow {
    pub move_number: u32,
    pub is_white: bool,
    pub san: String,
    pub best_san: Option<String>,
    pub eval_text: String,
    pub diff_text: String,
    pub quality_label: String,
    pub phase: ReportPhaseFilter,
    pub critical: bool,
}

/// One row in the Game Report classification summary table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportSummaryRow {
    pub label: String,
    pub white_count: u32,
    pub black_count: u32,
}

/// State for `ReportPanel`, `ReportModal`, and `GameReport`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportPanelState {
    pub modal_open: bool,
    pub in_progress: bool,
    pub reversed: bool,
    pub show_variations: bool,
    pub annotate_novelties: bool,
    pub go_mode: GoMode,
    pub selected_engine_id: Option<String>,
    pub total_moves: u32,
    pub evaluated_moves: u32,
    pub white_accuracy: f64,
    pub black_accuracy: f64,
    pub white_acpl: f64,
    pub black_acpl: f64,
    pub critical_count: u32,
    pub phase_filter: ReportPhaseFilter,
    pub side_filter: ReportSideFilter,
    /// Normalized White-POV evaluations in `[-1.0, 1.0]` for the curve chart.
    pub eval_history: Vec<f32>,
    pub moves: Vec<ReportMoveRow>,
    pub summary: Vec<ReportSummaryRow>,
}

/// State for `MonteCarloPanel`.
#[derive(Clone, Debug, PartialEq)]
pub struct MonteCarloState {
    pub active_variant: Variant,
    pub selected_engine_id: Option<String>,
    pub games: u32,
    pub movetime_ms: u32,
    pub multipv: u16,
    pub temperature: u32,
    pub in_progress: bool,
    pub games_done: u32,
    pub white_wins: u32,
    pub draws: u32,
    pub black_wins: u32,
    pub avg_length: f64,
    pub first_moves: Vec<SimulationFirstMove>,
    pub piece_paths: Vec<PiecePath>,
}

impl Default for MonteCarloState {
    fn default() -> Self {
        Self {
            active_variant: Variant::Standard,
            selected_engine_id: None,
            games: 40,
            movetime_ms: 100,
            multipv: 4,
            temperature: 60,
            in_progress: false,
            games_done: 0,
            white_wins: 0,
            draws: 0,
            black_wins: 0,
            avg_length: 0.0,
            first_moves: Vec::new(),
            piece_paths: Vec::new(),
        }
    }
}

impl MonteCarloState {
    /// Builds a `tools::SimulationConfig` using `self` and
    /// `self.active_variant`.
    pub fn to_simulation_config(&self) -> tools::SimulationConfig {
        crate::gpui_app::tools_bridge::build_simulation_config(self, self.active_variant)
    }

    /// Applies a completed `tools::SimulationResult` to this state.
    pub fn apply_simulation_result(&mut self, result: tools::SimulationResult) {
        crate::gpui_app::tools_bridge::apply_simulation_result(self, result);
    }

    /// Applies an incremental `tools::SimulationUpdateEvent` to this state.
    pub fn apply_simulation_update(&mut self, event: &tools::SimulationUpdateEvent) {
        crate::gpui_app::tools_bridge::apply_simulation_update(self, event);
    }

    /// Returns the leading simulated first moves, truncated to `limit`.
    pub fn top_first_moves(&self, limit: usize) -> &[SimulationFirstMove] {
        &self.first_moves[..self.first_moves.len().min(limit)]
    }

    /// Returns the most frequent simulated piece paths, truncated to `limit`.
    pub fn top_piece_paths(&self, limit: usize) -> &[PiecePath] {
        &self.piece_paths[..self.piece_paths.len().min(limit)]
    }
}

/// One candidate move row in `ExplainMovesPanel`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainMoveItem {
    pub san: String,
    pub uci: String,
    pub quality: MoveQuality,
    pub score_text: String,
    pub depth: u32,
    pub pv: Vec<String>,
    pub reason: String,
}

/// State for `ExplainMovesPanel`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainMovesState {
    pub selected_engine_id: Option<String>,
    pub selected_move_uci: Option<String>,
    pub quality_filter: Option<MoveQuality>,
    pub limit: usize,
    pub engine_running: bool,
    pub moves: Vec<ExplainMoveItem>,
}

impl Default for ExplainMovesState {
    fn default() -> Self {
        Self {
            selected_engine_id: None,
            selected_move_uci: None,
            quality_filter: None,
            limit: coach::DEFAULT_EXPLAIN_LIMIT as usize,
            engine_running: false,
            moves: Vec::new(),
        }
    }
}

/// Top-level state for the Engine & Analysis panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnalysisPanelState {
    pub active_variant: Variant,
    pub active_tab: AnalysisTab,
    pub eval_display: EvalDisplay,
    pub engines: Vec<EngineInstanceState>,
    pub selected_engine_id: Option<String>,
    pub logs: Vec<String>,
    pub logs_filter: String,
    pub report_state: ReportPanelState,
    pub montecarlo_state: MonteCarloState,
    pub tablebase_state: TablebaseState,
    pub explain_state: ExplainMovesState,
}

/// Every interactive action emitted by the Analysis panel so `view.rs` can wire
/// callbacks cleanly without tight coupling.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisPanelAction {
    SelectTab(AnalysisTab),
    ToggleAllEngines,
    SelectEngine(String),
    OpenEnginesManager,
    ToggleEvalDisplay,
    ToggleEngineEnabled(String),
    ToggleEngineThreat(String),
    ToggleEngineExpanded(String),
    ToggleEngineSettings(String),
    ToggleEngineDetach(String),
    SetEngineGoMode(String, GoMode),
    SetEngineMultipv(String, u16),
    SetEngineThreads(String, u32),
    SetEngineHashMb(String, u32),
    ToggleEngineSynced(String),
    KillEngine(String),
    PlayPvMove { engine_id: String, uci: String },
    RefreshLogs(Option<String>),
    OpenReportModal,
    CloseReportModal,
    GenerateReport,
    CancelReport,
    OpenFullReport,
    ToggleReportReversed,
    ToggleReportShowVariations,
    ToggleReportAnnotateNovelties,
    SetReportGoMode(GoMode),
    SetReportEngine(String),
    SetReportPhaseFilter(ReportPhaseFilter),
    SetReportSideFilter(ReportSideFilter),
    StartMonteCarlo,
    CancelMonteCarlo,
    SetMonteCarloEngine(String),
    SetMonteCarloGames(u32),
    SetMonteCarloMovetimeMs(u32),
    SetMonteCarloMultipv(u16),
    SetMonteCarloTemperature(u32),
    ToggleTablebaseExpanded,
    PlayTablebaseMove(String),
    SetExplainEngine(String),
    SelectExplainMove(String),
    SetExplainQualityFilter(Option<MoveQuality>),
    SetExplainLimit(usize),
}

const MAX_THREADS_OPTION: u32 = 32;
const HASH_STEPS_MB: [u32; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];
const MC_GAMES_STEPS: [u32; 4] = [20, 40, 80, 160];
const MC_TIME_STEPS: [u32; 4] = [50, 100, 250, 500];
const MC_TEMP_STEPS: [u32; 4] = [20, 60, 100, 150];

fn format_nodes(nodes: u64) -> String {
    if nodes >= 1_000_000 {
        format!("{:.2}M", nodes as f64 / 1_000_000.0)
    } else if nodes >= 1_000 {
        format!("{:.1}k", nodes as f64 / 1_000.0)
    } else {
        nodes.to_string()
    }
}

fn score_is_non_negative(score: Score) -> bool {
    match score {
        Score::Cp(cp) => cp >= 0,
        Score::Mate(m) => m >= 0,
    }
}

fn format_go_mode(mode: GoMode) -> String {
    match mode {
        GoMode::Depth(d) => format!("{} {d}", t("GoMode.Depth")),
        GoMode::Time(ms) => format!("{} {ms}ms", t("GoMode.Time")),
        GoMode::Nodes(n) => format!("{} {}", t("GoMode.Nodes"), format_nodes(u64::from(n))),
        GoMode::Infinite => t("GoMode.Infinite"),
        GoMode::PlayersTime(_) => t("GoMode.Infinite"),
    }
}

fn engine_initials(name: &str) -> String {
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(3)
        .collect();
    if initials.is_empty() {
        name.chars().take(3).collect()
    } else {
        format!("{initials}.")
    }
}

fn action_button<F>(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    active: bool,
    disabled: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    action: AnalysisPanelAction,
    on_action: F,
) -> impl IntoElement
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let bg = if disabled {
        tokens.surface_subtle
    } else if active {
        tokens.accent
    } else {
        tokens.surface
    };
    let fg = if disabled {
        tokens.ink_subtle
    } else if active {
        Color::rgb(255, 255, 255)
    } else {
        tokens.ink
    };
    let border = if disabled {
        tokens.border_subtle
    } else if active {
        tokens.accent
    } else {
        tokens.border_subtle
    };
    let hover_bg = if active {
        rgba(tokens.accent_hover)
    } else {
        rgba(tokens.hover)
    };
    let hover_border = if active {
        rgba(tokens.accent_hover)
    } else {
        rgba(tokens.border)
    };
    let base = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_aero(fg)
        .whitespace_nowrap()
        .child(text.into());
    if disabled {
        base
    } else {
        base.cursor_pointer()
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .on_click(move |_, window, cx| {
                on_action(action.clone(), window, cx);
            })
    }
}

fn ghost_action_button<F>(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    action: AnalysisPanelAction,
    on_action: F,
) -> impl IntoElement
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let bg = if active {
        tokens.accent_soft
    } else {
        Color::rgba(0, 0, 0, 0.0)
    };
    let fg = if active {
        tokens.accent_ink
    } else {
        tokens.ink_muted
    };
    let border = if active {
        tokens.accent_border
    } else {
        Color::rgba(0, 0, 0, 0.0)
    };
    let hover_bg = if active {
        rgba(tokens.accent_soft)
    } else {
        rgba(tokens.hover)
    };
    let hover_border = if active {
        rgba(tokens.accent_border)
    } else {
        rgba(tokens.border_subtle)
    };
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .px(px(metrics.spacing.xs))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_aero(fg)
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, window, cx| {
            on_action(action.clone(), window, cx);
        })
        .child(text.into())
}

fn soft_pill(
    text: impl Into<gpui::SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(color.with_alpha(0.32))
        .bg_aero(color.with_alpha(0.08))
        .text_role(TextRole::Caption, scale)
        .text_aero(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn status_pill(
    text: impl Into<gpui::SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .gap(px(metrics.spacing.xs))
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(999.0))
                .bg_aero(color),
        )
        .child(
            div()
                .text_role(TextRole::Caption, scale)
                .text_aero(tokens.ink)
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .child(text.into()),
        )
}

fn quality_color(quality: MoveQuality, tokens: &ThemeTokens) -> Color {
    match quality {
        MoveQuality::Best => tokens.success,
        MoveQuality::Sacrifice => tokens.accent,
        MoveQuality::Good => tokens.ink,
        MoveQuality::Inaccuracy => tokens.warning,
        MoveQuality::Mistake => Color::rgb(230, 126, 34),
        MoveQuality::Blunder => tokens.danger,
    }
}

fn quality_label(quality: MoveQuality) -> String {
    match quality {
        MoveQuality::Best => t("ExplainMoves.Quality.Best"),
        MoveQuality::Sacrifice => t("ExplainMoves.Quality.Sacrifice"),
        MoveQuality::Good => t("ExplainMoves.Quality.Good"),
        MoveQuality::Inaccuracy => t("ExplainMoves.Quality.Inaccuracy"),
        MoveQuality::Mistake => t("ExplainMoves.Quality.Mistake"),
        MoveQuality::Blunder => t("ExplainMoves.Quality.Blunder"),
    }
}

/// Renders the full Analysis panel: toolbar, engine summary strip, active tab
/// content, and collapsible `TablebaseInfo`.
pub fn render_analysis_panel<F>(
    state: &AnalysisPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let any_enabled = state.engines.iter().any(|e| e.enabled);
    let has_engines = !state.engines.is_empty();
    let active_engine_name = state
        .engines
        .first()
        .map(|e| e.name.clone())
        .unwrap_or_else(|| t("Board.Analysis.Engines"));
    let next_engine_id = if has_engines {
        let selected = state.selected_engine_id.as_deref();
        let current_idx = state
            .engines
            .iter()
            .position(|e| Some(e.id.as_str()) == selected)
            .unwrap_or(0);
        let next_idx = (current_idx + 1) % state.engines.len();
        Some(state.engines[next_idx].id.clone())
    } else {
        None
    };

    let mut toolbar = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_none()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xs))
        .bg_aero(tokens.surface_subtle)
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(action_button(
            "ap-tab-engines",
            active_engine_name,
            state.active_tab == AnalysisTab::Engines,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SelectTab(AnalysisTab::Engines),
            on_action.clone(),
        ))
        .child(action_button(
            "ap-go-stop",
            if any_enabled {
                t("Common.Stop")
            } else {
                t("Appearance.Go")
            },
            any_enabled,
            !has_engines,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleAllEngines,
            on_action.clone(),
        ))
        .child(action_button(
            "ap-tab-report",
            t("Board.Analysis.Report"),
            state.active_tab == AnalysisTab::Report,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SelectTab(AnalysisTab::Report),
            on_action.clone(),
        ))
        .child(action_button(
            "ap-tab-mc",
            t("Board.Analysis.MonteCarlo"),
            state.active_tab == AnalysisTab::MonteCarlo,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SelectTab(AnalysisTab::MonteCarlo),
            on_action.clone(),
        ))
        .child(action_button(
            "ap-tab-logs",
            t("Board.Analysis.Logs"),
            state.active_tab == AnalysisTab::Logs,
            !has_engines,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SelectTab(AnalysisTab::Logs),
            on_action.clone(),
        ))
        .child(div().flex_1());

    if state.active_variant != Variant::Standard {
        let variant_tag = if state.active_variant.is_chess960() {
            format!("{} · UCI_Chess960", state.active_variant.label())
        } else {
            format!(
                "{} · UCI_Variant={}",
                state.active_variant.short_label(),
                state.active_variant.uci_variant()
            )
        };
        let badge_color = if state.active_variant.requires_variant_engine() {
            tokens.warning
        } else {
            tokens.accent
        };
        toolbar = toolbar.child(soft_pill(variant_tag, badge_color, tokens, metrics, scale));
    }

    toolbar = toolbar.child(action_button(
        "ap-open-engines",
        t("Engines.Title"),
        false,
        false,
        tokens,
        metrics,
        scale,
        AnalysisPanelAction::OpenEnginesManager,
        on_action.clone(),
    ));
    toolbar = toolbar.child(action_button(
        "ap-engine-select",
        t("Appearance.SelectEngine"),
        false,
        !has_engines,
        tokens,
        metrics,
        scale,
        AnalysisPanelAction::SelectEngine(
            next_engine_id.unwrap_or_else(String::new),
        ),
        on_action.clone(),
    ));

    let panel = gpui_ui::v_flex()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(toolbar);
    let mut content = gpui_ui::v_flex()
        .id("analysis-panel-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.sm))
        .overflow_y_scroll();

    match state.active_tab {
        AnalysisTab::Engines => {
            if state.engines.len() > 1 {
                let palette = [tokens.accent, tokens.success, tokens.danger, tokens.warning];
                let mut summary_cards = gpui_ui::h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(metrics.spacing.xs));
                let shorten = state.engines.len() > 3;
                for (idx, eng) in state.engines.iter().enumerate() {
                    let short_name = if (shorten && eng.name.len() > 3) || eng.name.len() > 10 {
                        engine_initials(&eng.name)
                    } else {
                        eng.name.clone()
                    };
                    let mut chip = gpui_ui::h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .justify_center()
                        .gap(px(metrics.spacing.xs))
                        .px(px(metrics.spacing.xs))
                        .py(px(metrics.spacing.xs))
                        .rounded(px(tokens.radii.sm))
                        .border_aero(tokens.border_subtle)
                        .bg_aero(tokens.surface)
                        .child(
                            label(short_name, TextRole::Caption, scale, palette[idx % palette.len()])
                                .font_weight(FontWeight::BOLD)
                                .truncate(),
                        );
                    if let Some(score) = eng.best_score() {
                        chip = chip.child(render_score_bubble(
                            format!("summary-sb-{idx}"),
                            score,
                            eng.wdl,
                            state.eval_display,
                            true,
                            tokens,
                            metrics,
                            scale,
                            on_action.clone(),
                        ));
                    } else {
                        chip = chip.child(
                            div()
                                .font_mono()
                                .text_role(TextRole::Caption, scale)
                                .text_aero(tokens.ink_muted)
                                .child("???"),
                        );
                    }
                    summary_cards = summary_cards.child(chip);
                }
                content = content.child(
                    gpui_ui::h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap(px(metrics.spacing.sm))
                        .p(px(metrics.spacing.xs))
                        .rounded(px(tokens.radii.md))
                        .border_aero(tokens.border_subtle)
                        .bg_aero(tokens.surface)
                        .child(action_button(
                            "ap-summary-toggle",
                            if any_enabled { "⏸" } else { "▶" },
                            any_enabled,
                            false,
                            tokens,
                            metrics,
                            scale,
                            AnalysisPanelAction::ToggleAllEngines,
                            on_action.clone(),
                        ))
                        .child(summary_cards),
                );
            }

            if state.tablebase_state.expanded
                || state.tablebase_state.category.is_some()
                || state.tablebase_state.loading
                || state.tablebase_state.error.is_some()
            {
                content = content.child(render_tablebase_info(
                    &state.tablebase_state,
                    tokens,
                    metrics,
                    scale,
                    on_action.clone(),
                ));
            }

            if state.engines.is_empty() {
                content = content.child(empty_state(
                    "Board.Analysis.Engines",
                    "Appearance.NoEngineLoaded",
                    tokens,
                    metrics,
                    scale,
                ));
            } else {
                for (idx, eng) in state.engines.iter().enumerate() {
                    content = content.child(render_best_moves_card(
                        idx,
                        eng,
                        state.eval_display,
                        tokens,
                        metrics,
                        scale,
                        on_action.clone(),
                    ));
                }
            }
        }
        AnalysisTab::Report => {
            if state.report_state.modal_open {
                content = content.child(render_report_modal(
                    &state.report_state,
                    &state.engines,
                    tokens,
                    metrics,
                    scale,
                    on_action.clone(),
                ));
            } else {
                content = content.child(render_report_panel(
                    &state.report_state,
                    tokens,
                    metrics,
                    scale,
                    on_action.clone(),
                ));
            }
        }
        AnalysisTab::MonteCarlo => {
            content = content.child(render_montecarlo_panel(
                &state.montecarlo_state,
                &state.engines,
                tokens,
                metrics,
                scale,
                on_action.clone(),
            ));
        }
        AnalysisTab::Logs => {
            content = content.child(render_logs_panel(state, tokens, metrics, scale, on_action));
        }
    }

    panel.child(content)
}

/// Renders a polarity-colored `ScoreBubble` with click-to-toggle CP/WDL and a
/// proportional W/D/L bar when `EvalDisplay::Wdl` is active and `wdl` is present.
pub fn render_score_bubble<F>(
    id: impl Into<gpui::ElementId>,
    score: Score,
    wdl: Option<[i32; 3]>,
    eval_display: EvalDisplay,
    compact: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> gpui::Stateful<Div>
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let bubble_w = if compact {
        px(metrics.controls.button_height() * 1.9)
    } else {
        px(metrics.controls.button_height() * 2.2)
    };
    if eval_display == EvalDisplay::Wdl {
        if let Some([w, d, l]) = wdl {
            let total = (w + d + l).max(1) as f32;
            let wr = (w.max(0) as f32 / total).clamp(0.0, 1.0);
            let dr = (d.max(0) as f32 / total).clamp(0.0, 1.0);
            let hover_border = rgba(tokens.accent_border);
            return div()
                .id(id.into())
                .cursor_pointer()
                .w(bubble_w)
                .h(px(metrics.controls.button_height() * 0.72))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border_subtle)
                .overflow_hidden()
                .flex()
                .flex_row()
                .hover(move |s| s.border_color(hover_border))
                .on_click(move |_, window, cx| {
                    on_action(AnalysisPanelAction::ToggleEvalDisplay, window, cx);
                })
                .child(div().w(relative(wr)).h_full().bg_aero(Color::rgb(242, 245, 249)))
                .child(div().w(relative(dr)).h_full().bg_aero(Color::rgb(148, 156, 166)))
                .child(div().flex_1().h_full().bg_aero(Color::rgb(28, 33, 41)));
        }
    }

    let positive = score_is_non_negative(score);
    let bg = if positive {
        Color::rgb(244, 247, 251)
    } else {
        Color::rgb(22, 27, 35)
    };
    let fg = if positive {
        Color::rgb(22, 27, 35)
    } else {
        Color::rgb(244, 247, 251)
    };
    let hover_border = rgba(tokens.accent_border);
    div()
        .id(id.into())
        .cursor_pointer()
        .w(bubble_w)
        .px(px(metrics.spacing.xs))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border_subtle)
        .bg_aero(bg)
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| s.border_color(hover_border))
        .on_click(move |_, window, cx| {
            on_action(AnalysisPanelAction::ToggleEvalDisplay, window, cx);
        })
        .child(
            div()
                .font_mono()
                .text_role(TextRole::Caption, scale)
                .font_weight(FontWeight::BOLD)
                .text_aero(fg)
                .child(score.display()),
        )
}

/// Renders a per-engine `BestMoves` card with play/pause, threat toggle,
/// pin/detach, settings toggle, progress bar, running stats, and MultiPV lines.
pub fn render_best_moves_card<F>(
    idx: usize,
    engine: &EngineInstanceState,
    eval_display: EvalDisplay,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut engine_title_row = gpui_ui::h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(ghost_action_button(
            format!("bm-expand-{idx}"),
            if engine.expanded { "▾" } else { "▸" },
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleEngineExpanded(engine.id.clone()),
            on_action.clone(),
        ))
        .child(
            section_title(engine.name.clone(), tokens, scale)
                .flex_1()
                .min_w_0(),
        );
    if let Some(score) = engine.best_score() {
        engine_title_row = engine_title_row.child(render_score_bubble(
            format!("bm-score-{idx}"),
            score,
            engine.wdl,
            eval_display,
            true,
            tokens,
            metrics,
            scale,
            on_action.clone(),
        ));
    }

    let header = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .child(engine_title_row)
        .child(
            gpui_ui::h_flex()
                .flex_none()
                .items_center()
                .gap(px(metrics.spacing.xxs))
                .child(action_button(
                    format!("bm-toggle-{idx}"),
                    if engine.enabled { "⏸" } else { "▶" },
                    engine.enabled,
                    false,
                    tokens,
                    metrics,
                    scale,
                    AnalysisPanelAction::ToggleEngineEnabled(engine.id.clone()),
                    on_action.clone(),
                ))
                .child(ghost_action_button(
                    format!("bm-threat-{idx}"),
                    "◎",
                    engine.threat,
                    tokens,
                    metrics,
                    scale,
                    AnalysisPanelAction::ToggleEngineThreat(engine.id.clone()),
                    on_action.clone(),
                ))
                .child(ghost_action_button(
                    format!("bm-detach-{idx}"),
                    if engine.is_detached { "⇲" } else { "⇱" },
                    engine.is_detached,
                    tokens,
                    metrics,
                    scale,
                    AnalysisPanelAction::ToggleEngineDetach(engine.id.clone()),
                    on_action.clone(),
                ))
                .child(ghost_action_button(
                    format!("bm-settings-{idx}"),
                    "⚙",
                    engine.settings_open,
                    tokens,
                    metrics,
                    scale,
                    AnalysisPanelAction::ToggleEngineSettings(engine.id.clone()),
                    on_action.clone(),
                )),
        );

    let progress_ratio = (engine.progress / 100.0).clamp(0.0, 1.0);
    let progress_bar = div()
        .w_full()
        .h(px(3.0))
        .rounded(px(999.0))
        .bg_aero(tokens.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .w(relative(progress_ratio))
                .h_full()
                .rounded(px(999.0))
                .bg_aero(if engine.running {
                    tokens.accent
                } else {
                    tokens.ink_subtle
                }),
        );

    let mut body = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface)
        .child(header)
        .child(progress_bar);

    if engine.running {
        body = body.child(
            div()
                .font_mono()
                .text_role(TextRole::Caption, scale)
                .text_aero(tokens.ink_muted)
                .truncate()
                .child(format!(
                    "{} {}  ·  {} {}  ·  {} n/s",
                    t("GoMode.Depth"),
                    engine.depth,
                    t("GoMode.Nodes"),
                    format_nodes(engine.nodes),
                    format_nodes(engine.nps),
                )),
        );
    }

    if engine.settings_open {
        body = body.child(render_engine_settings_form(
            engine,
            tokens,
            metrics,
            scale,
            on_action.clone(),
        ));
    }

    if engine.expanded {
        if engine.pv_lines.is_empty() {
            body = body.child(muted(
                if engine.enabled {
                    t("Appearance.NoAnalysis")
                } else {
                    t("Board.Analysis.InactiveEngine")
                },
                tokens,
                scale,
            ));
        } else {
            let mut lines_wrap = gpui_ui::v_flex()
                .w_full()
                .min_w_0()
                .gap(px(metrics.spacing.xxs));
            let line_count = engine.pv_lines.len();
            for (line_idx, line) in engine.pv_lines.iter().enumerate() {
                let score = line.score.unwrap_or(Score::Cp(0));
                let mut moves_row = gpui_ui::h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(metrics.spacing.xxs))
                    .overflow_hidden();
                for (mv_idx, mv_text) in line.pv.iter().take(8).enumerate() {
                    let mv_uci = mv_text.clone();
                    let engine_id = engine.id.clone();
                    let on_mv = on_action.clone();
                    let chip_hover = rgba(tokens.accent_soft);
                    moves_row = moves_row.child(
                        div()
                            .id(format!("pv-{idx}-{line_idx}-{mv_idx}"))
                            .cursor_pointer()
                            .px(px(metrics.spacing.xs))
                            .py(px(1.5))
                            .rounded(px(tokens.radii.xs))
                            .hover(move |s| s.bg(chip_hover))
                            .font_mono()
                            .text_role(TextRole::Compact, scale)
                            .font_weight(if mv_idx == 0 {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_aero(if mv_idx == 0 {
                                tokens.ink
                            } else {
                                tokens.ink_muted
                            })
                            .on_click(move |_, window, cx| {
                                on_mv(
                                    AnalysisPanelAction::PlayPvMove {
                                        engine_id: engine_id.clone(),
                                        uci: mv_uci.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            })
                            .child(mv_text.clone()),
                    );
                }
                let row_hover = rgba(tokens.hover.with_alpha(0.55));
                let mut pv_row = gpui_ui::h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.xs))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .hover(move |s| s.bg(row_hover))
                    .child(render_score_bubble(
                        format!("bm-sb-{idx}-{line_idx}"),
                        score,
                        engine.wdl,
                        eval_display,
                        true,
                        tokens,
                        metrics,
                        scale,
                        on_action.clone(),
                    ))
                    .child(moves_row);
                if line_idx + 1 < line_count {
                    pv_row = pv_row
                        .border_b_1()
                        .border_color(rgba(tokens.border_subtle));
                }
                lines_wrap = lines_wrap.child(pv_row);
            }
            body = body.child(lines_wrap);
        }
    }

    body
}

/// Renders `EngineSettingsForm` with GoMode (Depth/Time/Nodes/Infinite),
/// MultiPV slider buttons (1..=5), power-of-2 Threads selector, log2 Hash MB
/// selector, SyncGlobally toggle, KillEngine button, and link to `/engines`.
pub fn render_engine_settings_form<F>(
    engine: &EngineInstanceState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let go_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("DeepAnalysis.SearchLimit"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1())
        .child(action_button(
            format!("es-go-depth-{}", engine.id),
            t("GoMode.Depth"),
            matches!(engine.go_mode, GoMode::Depth(_)),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineGoMode(engine.id.clone(), GoMode::Depth(20)),
            on_action.clone(),
        ))
        .child(action_button(
            format!("es-go-time-{}", engine.id),
            t("GoMode.Time"),
            matches!(engine.go_mode, GoMode::Time(_)),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineGoMode(engine.id.clone(), GoMode::Time(1500)),
            on_action.clone(),
        ))
        .child(action_button(
            format!("es-go-nodes-{}", engine.id),
            t("GoMode.Nodes"),
            matches!(engine.go_mode, GoMode::Nodes(_)),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineGoMode(engine.id.clone(), GoMode::Nodes(500_000)),
            on_action.clone(),
        ))
        .child(action_button(
            format!("es-go-inf-{}", engine.id),
            t("GoMode.Infinite"),
            matches!(engine.go_mode, GoMode::Infinite),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineGoMode(engine.id.clone(), GoMode::Infinite),
            on_action.clone(),
        ));

    let mut lines_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Engines.Settings.NumOfLines"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for n in 1u16..=5u16 {
        lines_row = lines_row.child(action_button(
            format!("es-pv-{}-{n}", engine.id),
            n.to_string(),
            engine.multipv == n,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineMultipv(engine.id.clone(), n),
            on_action.clone(),
        ));
    }

    let mut cores_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Engines.Settings.NumOfThreads"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    let mut c = 1u32;
    while c <= MAX_THREADS_OPTION {
        cores_row = cores_row.child(action_button(
            format!("es-th-{}-{c}", engine.id),
            c.to_string(),
            engine.threads == c,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineThreads(engine.id.clone(), c),
            on_action.clone(),
        ));
        c *= 2;
    }

    let mut hash_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Engines.Settings.SizeOfHash"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for mb in HASH_STEPS_MB {
        let lbl = if mb >= 1024 {
            format!("{}G", mb / 1024)
        } else {
            format!("{mb}M")
        };
        hash_row = hash_row.child(action_button(
            format!("es-hash-{}-{mb}", engine.id),
            lbl,
            engine.hash_mb == mb,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetEngineHashMb(engine.id.clone(), mb),
            on_action.clone(),
        ));
    }

    let footer = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .pt(px(metrics.spacing.xs))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            format!("es-sync-{}", engine.id),
            t("Board.Analysis.SyncGlobally"),
            engine.synced,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleEngineSynced(engine.id.clone()),
            on_action.clone(),
        ))
        .child(div().flex_1())
        .child(action_button(
            format!("es-kill-{}", engine.id),
            t("EngineSettings.KillEngine"),
            false,
            !engine.is_local,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::KillEngine(engine.id.clone()),
            on_action.clone(),
        ))
        .child(action_button(
            format!("es-adv-{}", engine.id),
            t("Engines.Settings.AdvancedSettings"),
            false,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::OpenEnginesManager,
            on_action,
        ));

    gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(mono_row(
            tokens,
            metrics,
            t("DeepAnalysis.SearchLimit"),
            format_go_mode(engine.go_mode),
            scale,
        ))
        .child(go_row)
        .child(lines_row)
        .child(cores_row)
        .child(hash_row)
        .child(footer)
}

/// Renders the `LogsPanel` with engine selector, refresh button, and log lines.
pub fn render_logs_panel<F>(
    state: &AnalysisPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut header = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Workbench.EngineLogs"), tokens, scale));
    for eng in &state.engines {
        let selected = state.selected_engine_id.as_deref() == Some(eng.id.as_str());
        header = header.child(action_button(
            format!("log-eng-{}", eng.id),
            eng.name.clone(),
            selected,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SelectEngine(eng.id.clone()),
            on_action.clone(),
        ));
    }
    header = header.child(div().flex_1()).child(action_button(
        "log-refresh",
        t("EngineLogs.Refresh"),
        false,
        false,
        tokens,
        metrics,
        scale,
        AnalysisPanelAction::RefreshLogs(state.selected_engine_id.clone()),
        on_action,
    ));

    let mut panel = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(header);

    let filter_lc = state.logs_filter.to_lowercase();
    let visible: Vec<&String> = state
        .logs
        .iter()
        .filter(|line| filter_lc.is_empty() || line.to_lowercase().contains(&filter_lc))
        .collect();

    if visible.is_empty() {
        panel = panel.child(muted(t("EngineLogs.Filter"), tokens, scale));
    } else {
        let mut list = gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xxs))
            .p(px(metrics.spacing.md))
            .rounded(px(tokens.radii.md))
            .border_aero(tokens.border_subtle)
            .bg_aero(tokens.surface_subtle);
        let line_hover = rgba(tokens.hover.with_alpha(0.5));
        for line in visible.iter().rev().take(40).rev() {
            list = list.child(
                div()
                    .w_full()
                    .px(px(metrics.spacing.xs))
                    .py(px(1.5))
                    .rounded(px(tokens.radii.xs))
                    .hover(move |s| s.bg(line_hover))
                    .font_mono()
                    .text_role(TextRole::Compact, scale)
                    .text_aero(tokens.ink_muted)
                    .truncate()
                    .child((*line).clone()),
            );
        }
        panel = panel.child(list);
    }

    panel
}

/// Renders the `ReportPanel` summary card with generate/cancel controls,
/// White/Black accuracy & ACPL cards, and Open Report button.
pub fn render_report_panel<F>(
    report: &ReportPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let has_moves = report.total_moves > 0;
    let has_scores = report.evaluated_moves > 0;
    let coverage = ui::i18n::t_with(
        "Board.Analysis.Coverage",
        &[
            ("evaluated", &report.evaluated_moves.to_string()),
            ("total", &report.total_moves.to_string()),
        ],
    )
    .into_owned();

    let header = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Board.Analysis.GameReport"), tokens, scale))
        .child(muted(coverage, tokens, scale))
        .child(div().flex_1())
        .child(if report.in_progress {
            action_button(
                "rp-cancel",
                t("Common.Cancel"),
                false,
                false,
                tokens,
                metrics,
                scale,
                AnalysisPanelAction::CancelReport,
                on_action.clone(),
            )
        } else {
            action_button(
                "rp-generate",
                if has_scores {
                    t("Board.Analysis.Regenerate")
                } else {
                    t("Board.Analysis.GenerateReport")
                },
                true,
                !has_moves,
                tokens,
                metrics,
                scale,
                AnalysisPanelAction::OpenReportModal,
                on_action.clone(),
            )
        });

    let mut body = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.sm))
        .child(header);

    if has_scores {
        body = body
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(accuracy_card(
                        t("Common.White"),
                        report.white_accuracy,
                        report.white_acpl,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(accuracy_card(
                        t("Common.Black"),
                        report.black_accuracy,
                        report.black_acpl,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(action_button(
                        "rp-open-full",
                        t("Board.Analysis.OpenReport"),
                        false,
                        false,
                        tokens,
                        metrics,
                        scale,
                        AnalysisPanelAction::OpenFullReport,
                        on_action.clone(),
                    ))
                    .child(soft_pill(
                        format!("≥150 × {}", report.critical_count),
                        tokens.warning,
                        tokens,
                        metrics,
                        scale,
                    )),
            )
            .child(render_game_report(report, tokens, metrics, scale, on_action));
    } else {
        body = body.child(empty_state(
            "Board.Analysis.GameReport",
            "Board.Analysis.ReportHint",
            tokens,
            metrics,
            scale,
        ));
    }

    body
}

fn accuracy_card(
    side_label: String,
    accuracy: f64,
    acpl: f64,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let acc_text = if accuracy.is_finite() {
        format!("{accuracy:.1}%")
    } else {
        "—".to_owned()
    };
    let cpl_text = if acpl.is_finite() {
        format!("{acpl:.0} ACPL")
    } else {
        "—".to_owned()
    };
    gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface)
        .child(muted(side_label, tokens, scale))
        .child(
            div()
                .font_mono()
                .text_role(TextRole::BodyLarge, scale)
                .font_weight(FontWeight::BOLD)
                .text_aero(tokens.ink)
                .truncate()
                .child(acc_text),
        )
        .child(muted(cpl_text, tokens, scale))
}

/// Renders the `ReportModal` configuration form (engine, GoMode, reversed,
/// show variations, annotate novelties, generate/cancel).
pub fn render_report_modal<F>(
    report: &ReportPanelState,
    engines: &[EngineInstanceState],
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut engine_row = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Workbench.Engine"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for eng in engines {
        let selected = report.selected_engine_id.as_deref() == Some(eng.id.as_str());
        engine_row = engine_row.child(action_button(
            format!("rm-eng-{}", eng.id),
            eng.name.clone(),
            selected,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportEngine(eng.id.clone()),
            on_action.clone(),
        ));
    }

    let go_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("DeepAnalysis.SearchLimit"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1())
        .child(action_button(
            "rm-go-d16",
            format!("{} 16", t("GoMode.Depth")),
            report.go_mode == GoMode::Depth(16),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportGoMode(GoMode::Depth(16)),
            on_action.clone(),
        ))
        .child(action_button(
            "rm-go-t250",
            format!("{} 250ms", t("GoMode.Time")),
            report.go_mode == GoMode::Time(250),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportGoMode(GoMode::Time(250)),
            on_action.clone(),
        ))
        .child(action_button(
            "rm-go-t500",
            format!("{} 500ms", t("GoMode.Time")),
            report.go_mode == GoMode::Time(500),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportGoMode(GoMode::Time(500)),
            on_action.clone(),
        ));

    let toggles = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "rm-reversed",
            t("Board.Analysis.Reversed"),
            report.reversed,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleReportReversed,
            on_action.clone(),
        ))
        .child(action_button(
            "rm-variations",
            t("Board.Analysis.ShowVariations"),
            report.show_variations,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleReportShowVariations,
            on_action.clone(),
        ))
        .child(action_button(
            "rm-novelties",
            t("Board.Analysis.AnnotateNovelties"),
            report.annotate_novelties,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleReportAnnotateNovelties,
            on_action.clone(),
        ));

    let footer = gpui_ui::h_flex()
        .w_full()
        .justify_end()
        .gap(px(metrics.spacing.sm))
        .child(action_button(
            "rm-cancel",
            t("Common.Cancel"),
            false,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::CloseReportModal,
            on_action.clone(),
        ))
        .child(action_button(
            "rm-start",
            t("Board.Analysis.GenerateReport"),
            true,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::GenerateReport,
            on_action,
        ));

    card(tokens, metrics)
        .w_full()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(section_title(t("Board.Analysis.GenerateReport"), tokens, scale))
        .child(engine_row)
        .child(go_row)
        .child(toggles)
        .child(footer)
}

/// Renders the `GameReport` view: phase/side filters, eval curve, summary
/// counts table, and filtered moves table.
pub fn render_game_report<F>(
    report: &ReportPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let phase_bar = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "gr-ph-all",
            t("Common.All"),
            report.phase_filter == ReportPhaseFilter::All,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportPhaseFilter(ReportPhaseFilter::All),
            on_action.clone(),
        ))
        .child(action_button(
            "gr-ph-op",
            t("Insights.Deep.Skill.Opening"),
            report.phase_filter == ReportPhaseFilter::Opening,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportPhaseFilter(ReportPhaseFilter::Opening),
            on_action.clone(),
        ))
        .child(action_button(
            "gr-ph-mid",
            t("Board.Analysis.Middlegame"),
            report.phase_filter == ReportPhaseFilter::Middlegame,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportPhaseFilter(ReportPhaseFilter::Middlegame),
            on_action.clone(),
        ))
        .child(action_button(
            "gr-ph-end",
            t("Board.Analysis.Endgame"),
            report.phase_filter == ReportPhaseFilter::Endgame,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportPhaseFilter(ReportPhaseFilter::Endgame),
            on_action.clone(),
        ))
        .child(div().flex_1())
        .child(action_button(
            "gr-sd-both",
            t("DeepAnalysis.Both"),
            report.side_filter == ReportSideFilter::Both,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportSideFilter(ReportSideFilter::Both),
            on_action.clone(),
        ))
        .child(action_button(
            "gr-sd-w",
            t("Common.White"),
            report.side_filter == ReportSideFilter::White,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportSideFilter(ReportSideFilter::White),
            on_action.clone(),
        ))
        .child(action_button(
            "gr-sd-b",
            t("Common.Black"),
            report.side_filter == ReportSideFilter::Black,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetReportSideFilter(ReportSideFilter::Black),
            on_action,
        ));

    let history = report.eval_history.clone();
    let line_color = gpui::Hsla::from(rgba(tokens.accent));
    let mid_color = gpui::Hsla::from(rgba(tokens.border));
    let chart = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width).max(1.0);
            let h = f32::from(bounds.size.height).max(1.0);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let mid_y = y0 + h * 0.5;
            let mut mid = gpui::PathBuilder::stroke(px(1.0));
            mid.move_to(gpui::point(px(x0), px(mid_y)));
            mid.line_to(gpui::point(px(x0 + w), px(mid_y)));
            if let Ok(path) = mid.build() {
                window.paint_path(path, mid_color);
            }
            if history.len() >= 2 {
                let mut stroke = gpui::PathBuilder::stroke(px(2.0));
                let n = history.len() - 1;
                for (i, &val) in history.iter().enumerate() {
                    let pt = gpui::point(
                        px(x0 + (i as f32 / n as f32) * w),
                        px(mid_y - val.clamp(-1.0, 1.0) * (h * 0.42)),
                    );
                    if i == 0 {
                        stroke.move_to(pt);
                    } else {
                        stroke.line_to(pt);
                    }
                }
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, line_color);
                }
            }
        },
    )
    .size_full();

    let mut container = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(phase_bar)
        .child(
            div()
                .w_full()
                .h(px(metrics.controls.button_height() * 2.2))
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .overflow_hidden()
                .child(chart),
        );

    if !report.summary.is_empty() {
        let mut summary_tbl = gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xxs))
            .p(px(metrics.spacing.xs))
            .rounded(px(tokens.radii.md))
            .border_aero(tokens.border_subtle)
            .bg_aero(tokens.surface);
        for s in &report.summary {
            summary_tbl = summary_tbl.child(mono_row(
                tokens,
                metrics,
                s.label.clone(),
                format!("{} / {}", s.white_count, s.black_count),
                scale,
            ));
        }
        container = container.child(summary_tbl);
    }

    let filtered: Vec<&ReportMoveRow> = report
        .moves
        .iter()
        .filter(|m| report.phase_filter == ReportPhaseFilter::All || m.phase == report.phase_filter)
        .filter(|m| match report.side_filter {
            ReportSideFilter::Both => true,
            ReportSideFilter::White => m.is_white,
            ReportSideFilter::Black => !m.is_white,
        })
        .collect();

    if filtered.is_empty() {
        container = container.child(muted(t("Board.Analysis.NoAnnotatedMoves"), tokens, scale));
    } else {
        let mut moves_tbl = gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xxs));
        for mv in filtered.iter().take(24) {
            let prefix = if mv.is_white {
                format!("{}.", mv.move_number)
            } else {
                format!("{}...", mv.move_number)
            };
            moves_tbl = moves_tbl.child(row(
                tokens,
                metrics,
                format!("{prefix} {} ({})", mv.san, mv.quality_label),
                format!("{} ({})", mv.eval_text, mv.diff_text),
                scale,
            ));
        }
        container = container.child(moves_tbl);
    }

    container
}

fn wdl_bar(white: u32, draw: u32, black: u32, tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let total = (white + draw + black).max(1) as f32;
    let wr = white as f32 / total;
    let dr = draw as f32 / total;
    div()
        .w_full()
        .h(px(metrics.controls.button_height() * 0.45))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border_subtle)
        .overflow_hidden()
        .flex()
        .flex_row()
        .child(div().w(relative(wr)).h_full().bg_aero(Color::rgb(242, 245, 249)))
        .child(div().w(relative(dr)).h_full().bg_aero(Color::rgb(148, 156, 166)))
        .child(div().flex_1().h_full().bg_aero(Color::rgb(28, 33, 41)))
}

/// Renders the `MonteCarloPanel` with controls, simulate/cancel button,
/// W/D/L bar, first moves table, and common piece paths table.
pub fn render_montecarlo_panel<F>(
    mc: &MonteCarloState,
    engines: &[EngineInstanceState],
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut eng_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Workbench.Engine"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for eng in engines.iter().filter(|e| e.is_local) {
        let selected = mc.selected_engine_id.as_deref() == Some(eng.id.as_str());
        eng_row = eng_row.child(action_button(
            format!("mc-eng-{}", eng.id),
            eng.name.clone(),
            selected,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetMonteCarloEngine(eng.id.clone()),
            on_action.clone(),
        ));
    }

    let mut games_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(t("Common.Games"), TextRole::Caption, scale, tokens.ink_muted))
        .child(div().flex_1());
    for g in MC_GAMES_STEPS {
        games_row = games_row.child(action_button(
            format!("mc-g-{g}"),
            g.to_string(),
            mc.games == g,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetMonteCarloGames(g),
            on_action.clone(),
        ));
    }

    let mut time_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Board.Analysis.MovetimeMs"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for ms in MC_TIME_STEPS {
        time_row = time_row.child(action_button(
            format!("mc-t-{ms}"),
            format!("{ms}ms"),
            mc.movetime_ms == ms,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetMonteCarloMovetimeMs(ms),
            on_action.clone(),
        ));
    }

    let mut pv_temp_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("Board.Analysis.Multipv"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ));
    for pv in [2u16, 4, 6] {
        pv_temp_row = pv_temp_row.child(action_button(
            format!("mc-pv-{pv}"),
            pv.to_string(),
            mc.multipv == pv,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetMonteCarloMultipv(pv),
            on_action.clone(),
        ));
    }
    pv_temp_row = pv_temp_row.child(div().flex_1()).child(label(
        t("Board.Analysis.Temperature"),
        TextRole::Caption,
        scale,
        tokens.ink_muted,
    ));
    for temp in MC_TEMP_STEPS {
        pv_temp_row = pv_temp_row.child(action_button(
            format!("mc-temp-{temp}"),
            temp.to_string(),
            mc.temperature == temp,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetMonteCarloTemperature(temp),
            on_action.clone(),
        ));
    }

    let has_local = engines.iter().any(|e| e.is_local);
    let action_bar = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .child(if mc.in_progress {
            action_button(
                "mc-cancel",
                t("Common.Cancel"),
                false,
                false,
                tokens,
                metrics,
                scale,
                AnalysisPanelAction::CancelMonteCarlo,
                on_action,
            )
        } else {
            action_button(
                "mc-start",
                t("Board.Analysis.Simulate"),
                true,
                !has_local,
                tokens,
                metrics,
                scale,
                AnalysisPanelAction::StartMonteCarlo,
                on_action,
            )
        })
        .child(muted(
            format!("{} / {}", mc.games_done, mc.games),
            tokens,
            scale,
        ));

    let mut panel = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Board.Analysis.MonteCarlo"), tokens, scale))
        .child(eng_row)
        .child(games_row)
        .child(time_row)
        .child(pv_temp_row)
        .child(action_bar);

    if !has_local {
        panel = panel.child(muted(t("Board.Analysis.NoEngineHint"), tokens, scale));
    }

    if mc.active_variant != Variant::Standard {
        let warning_text = if mc.active_variant.requires_variant_engine() {
            format!(
                "{} ({}): {}",
                mc.active_variant.label(),
                mc.active_variant.uci_variant(),
                t("Board.Analysis.VariantEngineHint")
            )
        } else {
            format!(
                "{} · UCI_Chess960",
                mc.active_variant.label()
            )
        };
        panel = panel.child(soft_pill(
            warning_text,
            tokens.warning,
            tokens,
            metrics,
            scale,
        ));
    }

    let total = mc.white_wins + mc.draws + mc.black_wins;
    if total > 0 {
        panel = panel
            .child(wdl_bar(mc.white_wins, mc.draws, mc.black_wins, tokens, metrics))
            .child(mono_row(
                tokens,
                metrics,
                t("Board.Analysis.AvgGameLength"),
                format!("{:.1}", mc.avg_length),
                scale,
            ));
    }

    if !mc.first_moves.is_empty() {
        panel = panel.child(section_title(t("Board.Analysis.FirstMoves"), tokens, scale));
        for m in mc.first_moves.iter().take(8) {
            panel = panel.child(mono_row(
                tokens,
                metrics,
                format!("{} ({})", m.san, m.total),
                format!("{} / {} / {}  ({:.1})", m.white, m.draw, m.black, m.avg_length),
                scale,
            ));
        }
    }

    if !mc.piece_paths.is_empty() {
        panel = panel.child(section_title(t("Board.Analysis.PiecePaths"), tokens, scale));
        let paths_summary = mc
            .piece_paths
            .iter()
            .take(10)
            .map(|p| format!("{}→{} ×{}", p.from, p.to, p.count))
            .collect::<Vec<_>>()
            .join("  ");
        panel = panel.child(muted(paths_summary, tokens, scale));
    }

    panel
}

/// Renders the collapsible `TablebaseInfo` card with outcome badge, 50-move
/// rule hint, and DTM/DTZ move grid with click-to-play.
pub fn render_tablebase_info<F>(
    tb: &TablebaseState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let outcome_text = |cat: TablebaseCategory, turn_white: bool| match cat {
        TablebaseCategory::Win => {
            if turn_white {
                t("Board.Analysis.Tablebase.WhiteWins")
            } else {
                t("Board.Analysis.Tablebase.BlackWins")
            }
        }
        TablebaseCategory::Loss => {
            if turn_white {
                t("Board.Analysis.Tablebase.BlackWins")
            } else {
                t("Board.Analysis.Tablebase.WhiteWins")
            }
        }
        TablebaseCategory::Draw
        | TablebaseCategory::BlessedLoss
        | TablebaseCategory::CursedWin => t("Board.Analysis.Tablebase.Draw"),
        TablebaseCategory::MaybeWin | TablebaseCategory::MaybeLoss | TablebaseCategory::Unknown => {
            t("Common.Unknown")
        }
    };

    let mut header = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(ghost_action_button(
            "tb-toggle",
            if tb.expanded { "▾" } else { "▸" },
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::ToggleTablebaseExpanded,
            on_action.clone(),
        ))
        .child(section_title(t("Board.Analysis.Tablebase"), tokens, scale));

    if tb.loading {
        header = header.child(soft_pill(
            t("Common.Loading"),
            tokens.ink_muted,
            tokens,
            metrics,
            scale,
        ));
    } else if let Some(err) = &tb.error {
        header = header.child(soft_pill(err.clone(), tokens.danger, tokens, metrics, scale));
    } else if let Some(cat) = tb.category {
        let color = match cat {
            TablebaseCategory::Win => tokens.success,
            TablebaseCategory::Loss => tokens.danger,
            _ => tokens.ink_muted,
        };
        header = header.child(soft_pill(
            outcome_text(cat, tb.turn_white),
            color,
            tokens,
            metrics,
            scale,
        ));
        if cat.is_fifty_move() {
            header = header.child(muted(
                t("Board.Analysis.Tablebase.FiftyMoveRule"),
                tokens,
                scale,
            ));
        }
    }

    let mut box_div = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface)
        .child(header);

    if tb.expanded && !tb.moves.is_empty() {
        let mut grid = gpui_ui::h_flex()
            .w_full()
            .pt(px(metrics.spacing.xs))
            .border_t_1()
            .border_color(rgba(tokens.border_subtle))
            .flex_wrap()
            .gap(px(metrics.spacing.xs));
        for (i, mv) in tb.moves.iter().enumerate() {
            let metric_label = match mv.category {
                TablebaseCategory::Draw => t("Board.Analysis.Tablebase.Draw"),
                TablebaseCategory::Unknown => t("Common.Unknown"),
                _ => {
                    if let Some(dtm) = mv.dtm {
                        format!("DTM {}", dtm.abs())
                    } else if let Some(dtz) = mv.dtz {
                        format!("DTZ {}", dtz.abs())
                    } else {
                        t("Common.Unknown")
                    }
                }
            };
            grid = grid.child(action_button(
                format!("tb-mv-{i}"),
                format!("{} · {metric_label}", mv.san),
                false,
                false,
                tokens,
                metrics,
                scale,
                AnalysisPanelAction::PlayTablebaseMove(mv.uci.clone()),
                on_action.clone(),
            ));
        }
        box_div = box_div.child(grid);
    }

    box_div
}

/// Renders the `ExplainMovesPanel`: engine selector, quality filter pills,
/// move selector, and quality-grouped moves with score, depth, PV, and reason.
pub fn render_explain_moves_panel<F>(
    explain: &ExplainMovesState,
    engines: &[EngineInstanceState],
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: F,
) -> Div
where
    F: Fn(AnalysisPanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut eng_row = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(label(
            t("ExplainMoves.Engine"),
            TextRole::Caption,
            scale,
            tokens.ink_muted,
        ))
        .child(div().flex_1());
    for eng in engines {
        let selected = explain.selected_engine_id.as_deref() == Some(eng.id.as_str());
        eng_row = eng_row.child(action_button(
            format!("ex-eng-{}", eng.id),
            eng.name.clone(),
            selected,
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetExplainEngine(eng.id.clone()),
            on_action.clone(),
        ));
    }

    let order = [
        MoveQuality::Best,
        MoveQuality::Sacrifice,
        MoveQuality::Good,
        MoveQuality::Inaccuracy,
        MoveQuality::Mistake,
        MoveQuality::Blunder,
    ];
    let mut filter_row = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "ex-f-all",
            t("ExplainMoves.All"),
            explain.quality_filter.is_none(),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetExplainQualityFilter(None),
            on_action.clone(),
        ));
    for (qi, q) in order.iter().enumerate() {
        filter_row = filter_row.child(action_button(
            format!("ex-f-{qi}"),
            quality_label(*q),
            explain.quality_filter == Some(*q),
            false,
            tokens,
            metrics,
            scale,
            AnalysisPanelAction::SetExplainQualityFilter(Some(*q)),
            on_action.clone(),
        ));
    }

    let mut panel = gpui_ui::v_flex()
        .id("explain-moves-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(section_title(t("ExplainMoves.Title"), tokens, scale))
                .child(status_pill(
                    if explain.engine_running {
                        t("ExplainMoves.LiveLines")
                    } else {
                        t("ExplainMoves.EngineStopped")
                    },
                    if explain.engine_running {
                        tokens.success
                    } else {
                        tokens.ink_muted
                    },
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(eng_row)
        .child(filter_row);

    let mut grouped: BTreeMap<usize, Vec<&ExplainMoveItem>> = BTreeMap::new();
    for item in explain.moves.iter().take(explain.limit) {
        if explain.quality_filter.is_some() && explain.quality_filter != Some(item.quality) {
            continue;
        }
        let rank = order.iter().position(|q| *q == item.quality).unwrap_or(order.len());
        grouped.entry(rank).or_default().push(item);
    }

    if grouped.is_empty() {
        panel = panel.child(muted(
            if explain.engine_running {
                t("ExplainMoves.NoCandidates")
            } else {
                t("ExplainMoves.FallbackNotice")
            },
            tokens,
            scale,
        ));
    } else {
        for (rank, items) in grouped {
            let quality = order[rank];
            let qcolor = quality_color(quality, tokens);
            panel = panel.child(soft_pill(
                quality_label(quality),
                qcolor,
                tokens,
                metrics,
                scale,
            ));
            for (mi, item) in items.iter().enumerate() {
                let selected = explain.selected_move_uci.as_deref() == Some(item.uci.as_str());
                let pv_text = item.pv.iter().take(6).cloned().collect::<Vec<_>>().join(" ");
                let on_click = on_action.clone();
                let uci = item.uci.clone();
                let hover = rgba(tokens.hover.with_alpha(0.65));
                panel = panel.child(
                    div()
                        .id(format!("ex-mv-{rank}-{mi}"))
                        .cursor_pointer()
                        .w_full()
                        .p(px(metrics.spacing.sm))
                        .rounded(px(tokens.radii.md))
                        .border_aero(if selected {
                            tokens.accent_border
                        } else {
                            tokens.border_subtle
                        })
                        .bg_aero(if selected {
                            tokens.accent_soft.with_alpha(0.35)
                        } else {
                            tokens.surface
                        })
                        .hover(move |s| s.bg(hover))
                        .on_click(move |_, window, cx| {
                            on_click(
                                AnalysisPanelAction::SelectExplainMove(uci.clone()),
                                window,
                                cx,
                            );
                        })
                        .child(
                            gpui_ui::v_flex()
                                .w_full()
                                .gap(px(metrics.spacing.xxs))
                                .child(
                                    gpui_ui::h_flex()
                                        .w_full()
                                        .justify_between()
                                        .child(
                                            label(item.san.clone(), TextRole::Body, scale, tokens.ink)
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(muted(
                                            format!("{} · {} {}", item.score_text, t("GoMode.Depth"), item.depth),
                                            tokens,
                                            scale,
                                        )),
                                )
                                .child(
                                    div()
                                        .font_mono()
                                        .text_role(TextRole::Compact, scale)
                                        .text_aero(tokens.ink_muted)
                                        .truncate()
                                        .child(pv_text),
                                )
                                .child(muted(item.reason.clone(), tokens, scale)),
                        ),
                );
            }
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(panel.child(muted(
            if explain.engine_running {
                t("ExplainMoves.FooterHint")
            } else {
                t("ExplainMoves.FooterStopped")
            },
            tokens,
            scale,
        )))
}
