//! v0.3.3 parity Board Dock Panels: Clock, EvalBar, EvalChart, GameNotation +
//! MoveControls, Openings Book / DatabasePanel, AnnotationPanel, InfoPanel, and
//! EditingCard.
//!
//! All text uses `ui::i18n::t` with keys verified in `native/crates/ui/locales/en-US.json`.
//! All sizing, colors, and typography flow through `ui::theme`, `ui::typography`,
//! and `ui::metrics`.

use std::rc::Rc;

use chess_core::{Color as ChessColor, GameTree, NodeId, Role, Variant};
use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, relative};
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::board::BoardWorkspaceModel;
use super::{badge, card, label, mono_row, muted, rgba, section_title, t};

/// Callback type for interactive panel actions.
pub type PanelActionHandler = Rc<dyn Fn(BoardPanelAction)>;

/// Basic move-quality glyphs shown in the always-visible annotation row.
pub const BASIC_GLYPHS: &[&str] = &["!!", "!", "!?", "?!", "?", "??"];
/// Positional evaluation glyphs shown in the expandable annotation drawer.
pub const ADVANTAGE_GLYPHS: &[&str] = &["+-", "±", "⩲", "=", "∞", "⩱", "∓", "-+"];
/// Extra symbolic annotation glyphs shown in the expandable annotation drawer.
pub const EXTRA_GLYPHS: &[&str] = &[
    "N", "↑↑", "↑", "→", "⇆", "=∞", "⊕", "∆", "□", "⨀", "⊗",
];

/// Every click, toggle, and input action emitted by the board dock panels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardPanelAction {
    ToggleEvalDisplay,
    JumpToPly(usize),
    JumpToNode(NodeId),
    SetEvalChartMode(EvalChartMode),
    SelectDockTab(NotationDockTab),
    ToggleAutoAnalysis,
    ToggleBlurMoves,
    ToggleTableView,
    ToggleShowComments,
    ToggleShowVariations,
    ToggleExpandVariations(NodeId),
    MoveFirst,
    MovePrev,
    MoveNext,
    MoveLast,
    EngineGo,
    SetBookSource(OpeningsBookSource),
    SetBookSubTab(OpeningsBookSubTab),
    PlayBookMove(String),
    OpenBookGame(u64),
    BookPrevPage,
    BookNextPage,
    ToggleNagGlyph(String),
    ToggleMoreGlyphs,
    ToggleAnnotationEditorMode,
    ClearComment,
    SaveComment,
    SetCommentText(String),
    SetHeaderField { key: &'static str, value: String },
    SetResult(String),
    SetVariant(Variant),
    CopyFen,
    SetFen(String),
    FenStart,
    FenEmpty,
    ToggleSideToMove,
    ToggleCastling { white: bool, kingside: bool },
    TogglePgnOption(PgnExportOption),
    CopyPgn,
    UpdatePgn,
    PasteFen,
    PastePgn,
    SelectEditPiece(Option<EditPiece>),
    CloseEditingCard,
    ToggleEditingMode,
    SnapshotPosition,
    TakeBack,
    Resign(ChessColor),
    NewGame,
    PlayFromHere,
    AnalyzePosition,
    ClearDrawings,
    SavePgn,
    FlipBoard,
    OpenContextMenu(BoardContextMenuKind),
    CloseContextMenu,
    ContextMenuAction(BoardContextAction),
    PromoteVariation(NodeId),
    DeleteVariation(NodeId),
    ForceVariation(NodeId),
    AddCommentToNode(NodeId),
    SetNodeComment { node_id: NodeId, text: String },
}

/// Context menu anchor/kind for board and notation interactions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardContextMenuKind {
    Board,
    Move(NodeId),
    Variation(NodeId),
}

/// Concrete context-menu actions surfaced by board/notation UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardContextAction {
    CopyFen,
    PasteFen,
    CopyPgn,
    PastePgn,
    PlayFromHere,
    AnalyzePosition,
    ClearDrawings,
    ToggleEditingMode,
    SnapshotPosition,
    PromoteVariation(NodeId),
    DeleteVariation(NodeId),
    ForceVariation(NodeId),
    AddComment(NodeId),
}

/// Snapshot of visible board-control toggles/buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardControlsState {
    pub editing_mode: bool,
    pub can_take_back: bool,
    pub can_resign: bool,
    pub can_play_from_here: bool,
    pub analyzing: bool,
    pub has_drawings: bool,
}

/// Context menu model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardContextMenuState {
    pub open: bool,
    pub kind: Option<BoardContextMenuKind>,
}

impl BoardContextMenuState {
    pub fn board() -> Self {
        Self { open: true, kind: Some(BoardContextMenuKind::Board) }
    }
    pub fn for_move(node: NodeId) -> Self {
        Self { open: true, kind: Some(BoardContextMenuKind::Move(node)) }
    }
    pub fn closed() -> Self {
        Self::default()
    }
}

fn wire_click<E>(
    el: E,
    handler: &Option<PanelActionHandler>,
    action: BoardPanelAction,
) -> E
where
    E: InteractiveElement + gpui::StatefulInteractiveElement,
{
    if let Some(h) = handler.clone() {
        el.on_click(move |_ev, _win, _cx| h(action.clone()))
    } else {
        el
    }
}

// ---------------------------------------------------------------------------
// 1. Clock (v0.3.3 `src/components/boards/Clock.tsx`)
// ---------------------------------------------------------------------------

/// Display state for a single player clock matching v0.3.3 `Clock.tsx`.
#[derive(Clone, Debug)]
pub struct ClockDisplayState {
    pub color: ChessColor,
    pub is_active: bool,
    pub remaining_ms: Option<u64>,
    pub initial_ms: u64,
    pub progress: f32,
}

impl ClockDisplayState {
    pub fn from_model(
        model: &BoardWorkspaceModel,
        color: ChessColor,
        initial_ms: u64,
    ) -> Self {
        let remaining_ms = match color {
            ChessColor::White => model.white_clock_ms,
            ChessColor::Black => model.black_clock_ms,
        };
        let progress = if initial_ms == 0 {
            0.0
        } else {
            (remaining_ms as f32 / initial_ms as f32).clamp(0.0, 1.0)
        };
        Self {
            color,
            is_active: model.current_position().turn() == color,
            remaining_ms: Some(remaining_ms),
            initial_ms,
            progress,
        }
    }
}

/// Formats clock milliseconds matching v0.3.3 `formatClock`:
/// omits hours when 0, shows tenths (`ss.s`) under 60 seconds.
pub fn format_clock_v3(remaining_ms: u64) -> String {
    let total_seconds = remaining_ms as f64 / 1000.0;
    let clamped = total_seconds.max(0.0);
    let hours = (clamped / 3600.0).floor() as u64;
    let minutes = ((clamped % 3600.0) / 60.0).floor() as u64;
    let secs = (clamped % 3600.0) % 60.0;

    let mut out = if hours > 0 {
        format!("{hours}:{minutes:02}")
    } else {
        format!("{minutes:02}")
    };

    if total_seconds < 60.0 {
        out.push(':');
        out.push_str(&format!("{secs:04.1}"));
    } else {
        out.push(':');
        out.push_str(&format!("{:02}", secs.floor() as u64));
    }
    out
}

/// Clock visual styles matching v0.3.3 `src/components/workbench/ClockFace.tsx`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClockStyle {
    #[default]
    Digital,
    Minimal,
    DualDigital,
    Vertical,
}

impl ClockStyle {
    pub fn from_setting(raw: Option<&str>) -> Self {
        match raw.unwrap_or("digital") {
            "minimal" => Self::Minimal,
            "dual-digital" | "dual_digital" => Self::DualDigital,
            "vertical" => Self::Vertical,
            _ => Self::Digital,
        }
    }
}

/// Formats milliseconds as `H:MM:SS` matching v0.3.3 `ClockFace.tsx::formatClock`.
pub fn format_clock_hms(ms: u64) -> String {
    let total = ms / 1000;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    format!("{hours}:{minutes:02}:{secs:02}")
}

fn side_dot(color: ChessColor, tokens: &ThemeTokens) -> Div {
    let (fill, border) = match color {
        ChessColor::White => (Color::rgb(248, 250, 252), Color::rgb(148, 163, 184)),
        ChessColor::Black => (Color::rgb(30, 41, 59), tokens.border),
    };
    div()
        .flex_none()
        .size(px(10.0))
        .rounded_full()
        .bg_aero(fill)
        .border_aero(border)
}

/// Renders both clocks using any of the 4 v0.3.3 `ClockFace.tsx` styles.
pub fn render_clocks_pair(
    top: &ClockDisplayState,
    bottom: &ClockDisplayState,
    style: ClockStyle,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let card_colors = |state: &ClockDisplayState| {
        let (bg, fg, border) = match state.color {
            ChessColor::White => (
                Color::rgb(248, 250, 252),
                Color::rgb(15, 23, 42),
                if state.is_active { tokens.accent } else { Color::rgb(203, 213, 225) },
            ),
            ChessColor::Black => (
                Color::rgb(24, 30, 40),
                Color::rgb(241, 245, 249),
                if state.is_active { tokens.accent } else { Color::rgb(51, 65, 85) },
            ),
        };
        (bg, fg, border)
    };

    let lcd_card = |state: &ClockDisplayState, text: String, compact: bool| {
        let (bg, fg, border) = card_colors(state);
        let mut el = gpui_ui::h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(metrics.spacing.xs))
            .px(px(metrics.spacing.sm))
            .py(px(if compact { 4.0 } else { 8.0 }))
            .rounded(px(tokens.radii.sm))
            .bg_aero(bg)
            .border_aero(border)
            .child(side_dot(state.color, tokens))
            .child(
                div()
                    .font_mono()
                    .text_role(if compact { TextRole::Label } else { TextRole::Subhead }, scale)
                    .font_weight(FontWeight::BOLD)
                    .text_aero(fg)
                    .child(text),
            );
        if !state.is_active {
            el = el.opacity(0.65);
        }
        el
    };

    match style {
        ClockStyle::Digital => gpui_ui::h_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .child(lcd_card(
                top,
                format_clock_hms(top.remaining_ms.unwrap_or(0)),
                false,
            ))
            .child(lcd_card(
                bottom,
                format_clock_hms(bottom.remaining_ms.unwrap_or(0)),
                false,
            )),
        ClockStyle::DualDigital => gpui_ui::v_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xxs))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(metrics.spacing.xs))
                    .child(lcd_card(
                        top,
                        format_clock_hms(top.remaining_ms.unwrap_or(0)),
                        false,
                    ))
                    .child(lcd_card(
                        bottom,
                        format_clock_hms(bottom.remaining_ms.unwrap_or(0)),
                        false,
                    )),
            )
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(metrics.spacing.xs))
                    .child(lcd_card(top, "0:00:00".to_owned(), true))
                    .child(lcd_card(bottom, "0:00:00".to_owned(), true)),
            ),
        ClockStyle::Minimal => gpui_ui::h_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .child(render_clock_v3(top, tokens, metrics, scale))
            .child(render_clock_v3(bottom, tokens, metrics, scale)),
        ClockStyle::Vertical => gpui_ui::v_flex()
            .w_full()
            .min_w_0()
            .justify_between()
            .gap(px(metrics.spacing.sm))
            .child(render_clock_v3(top, tokens, metrics, scale))
            .child(render_clock_v3(bottom, tokens, metrics, scale)),
    }
}

/// Renders a single clock matching v0.3.3 polarity (White light / Black dark),
/// dimmed opacity when inactive, `mm:ss` / `ss.s` formatting, and progress bar.
pub fn render_clock_v3(
    state: &ClockDisplayState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let (bg, fg, border, track_bg, fill_bg) = match state.color {
        ChessColor::White => (
            Color::rgb(245, 248, 252),
            Color::rgb(20, 24, 30),
            if state.is_active {
                tokens.accent
            } else {
                Color::rgb(212, 219, 228)
            },
            Color::rgb(222, 228, 236),
            tokens.accent,
        ),
        ChessColor::Black => (
            Color::rgb(22, 26, 32),
            Color::rgb(244, 247, 251),
            if state.is_active {
                tokens.accent
            } else {
                Color::rgb(46, 53, 63)
            },
            Color::rgb(38, 44, 52),
            tokens.accent,
        ),
    };

    let clock_text = state
        .remaining_ms
        .map(format_clock_v3)
        .unwrap_or_else(|| "0:00".to_owned());

    let bar_ratio = state.progress.clamp(0.0, 1.0);
    let side_key = match state.color {
        ChessColor::White => "Common.White",
        ChessColor::Black => "Common.Black",
    };

    let mut root = gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .rounded(px(tokens.radii.sm))
        .bg_aero(bg)
        .border_aero(border)
        .overflow_hidden();

    if !state.is_active {
        root = root.opacity(0.62);
    }

    root.child(
        gpui_ui::h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .px(px(metrics.spacing.sm))
            .py(px((metrics.spacing.sm * 0.6).max(4.0)))
            .child(
                label(t(side_key), TextRole::Caption, scale, fg)
                    .font_weight(FontWeight::MEDIUM)
                    .opacity(0.68),
            )
            .child(
                div()
                    .font_mono()
                    .text_role(TextRole::Title, scale)
                    .font_weight(FontWeight::BOLD)
                    .text_aero(fg)
                    .child(clock_text),
            ),
    )
    .child(
        div()
            .w_full()
            .h(px(3.0))
            .bg_aero(track_bg)
            .child(
                div()
                    .h_full()
                    .w(relative(bar_ratio))
                    .bg_aero(fill_bg),
            ),
    )
}

// ---------------------------------------------------------------------------
// 2. EvalBar (v0.3.3 `src/components/boards/EvalBar.tsx`)
// ---------------------------------------------------------------------------

/// Display mode for the evaluation bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EvalDisplayMode {
    #[default]
    Cp,
    Wdl,
}

/// State for the vertical evaluation bar supporting CP curve and WDL stacked mode.
#[derive(Clone, Debug)]
pub struct EvalBarState {
    pub score_cp: Option<i32>,
    pub score_mate: Option<i32>,
    /// Permille `[white_win, draw, black_win]`, summing to 1000 when present.
    pub wdl: Option<[u16; 3]>,
    pub display: EvalDisplayMode,
    pub flipped: bool,
}

impl Default for EvalBarState {
    fn default() -> Self {
        Self {
            score_cp: Some(0),
            score_mate: None,
            wdl: None,
            display: EvalDisplayMode::Cp,
            flipped: false,
        }
    }
}

impl EvalBarState {
    pub fn from_model(model: &BoardWorkspaceModel, display: EvalDisplayMode) -> Self {
        let wdl = model.pv_lines.first().and_then(|l| {
            l.wdl.map(|w| [w.win as u16, w.draw as u16, w.loss as u16])
        });
        Self {
            score_cp: model.eval_cp,
            score_mate: model.eval_mate,
            wdl,
            display,
            flipped: model.flipped,
        }
    }

    /// Lichess win-chance curve in `[0.0, 100.0]` from White's perspective.
    pub fn win_chance(&self) -> f32 {
        if let Some(mate) = self.score_mate {
            return if mate >= 0 { 100.0 } else { 0.0 };
        }
        let cp = f64::from(self.score_cp.unwrap_or(0));
        let chance = 50.0 + 50.0 * (2.0 / (1.0 + (-0.003_682_08 * cp).exp()) - 1.0);
        (chance as f32).clamp(0.0, 100.0)
    }

    pub fn score_label(&self) -> String {
        if let Some(mate) = self.score_mate {
            return format!("#{mate}");
        }
        let cp = self.score_cp.unwrap_or(0);
        format!("{:+.2}", f64::from(cp) / 100.0)
    }
}

/// Renders the vertical EvalBar with orientation flip, win-chance curve,
/// and click-to-toggle CP vs WDL stacked 3-section bar.
pub fn render_eval_bar_v3(
    state: &EvalBarState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let white_bg = Color::rgb(238, 242, 246);
    let draw_bg = Color::rgb(138, 146, 156);
    let black_bg = Color::rgb(26, 30, 36);
    let dark_ink = Color::rgb(20, 24, 30);
    let light_ink = Color::rgb(238, 242, 246);

    let bar_w = px(metrics.controls.button_height() * 0.76);
    let mut bar = div()
        .id("eval-bar-v3-toggle")
        .flex_1()
        .min_h_0()
        .w(bar_w)
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border)
        .overflow_hidden()
        .flex()
        .flex_col()
        .cursor_pointer();

    if state.display == EvalDisplayMode::Wdl {
        if let Some([w, d, l]) = state.wdl {
            let total = (w as f32 + d as f32 + l as f32).max(1.0);
            let wp = (w as f32 / total).clamp(0.0, 1.0);
            let dp = (d as f32 / total).clamp(0.0, 1.0);
            let bp = (l as f32 / total).clamp(0.0, 1.0);

            let mut sections = vec![
                (bp, black_bg, light_ink, if bp >= 0.2 { format!("{:.0}", bp * 100.0) } else { String::new() }),
                (dp, draw_bg, dark_ink, if dp >= 0.2 { format!("{:.0}", dp * 100.0) } else { String::new() }),
                (wp, white_bg, dark_ink, if wp >= 0.2 { format!("{:.0}", wp * 100.0) } else { String::new() }),
            ];
            if state.flipped {
                sections.reverse();
            }
            for (ratio, bg, fg, lbl) in sections {
                bar = bar.child(
                    div()
                        .h(relative(ratio))
                        .w_full()
                        .bg_aero(bg)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .child(label(lbl, TextRole::Caption, scale, fg).font_weight(FontWeight::MEDIUM)),
                );
            }
        } else {
            let wc = (state.win_chance() / 100.0).clamp(0.03, 0.97);
            let top_ratio = if state.flipped { wc } else { 1.0 - wc };
            let (top_bg, bot_bg) = if state.flipped {
                (white_bg, black_bg)
            } else {
                (black_bg, white_bg)
            };
            bar = bar
                .child(div().h(relative(top_ratio)).w_full().bg_aero(top_bg))
                .child(div().flex_1().w_full().bg_aero(bot_bg));
        }
    } else {
        let wc = (state.win_chance() / 100.0).clamp(0.03, 0.97);
        let top_ratio = if state.flipped { wc } else { 1.0 - wc };
        let (top_bg, bot_bg) = if state.flipped {
            (white_bg, black_bg)
        } else {
            (black_bg, white_bg)
        };
        bar = bar
            .child(div().h(relative(top_ratio)).w_full().bg_aero(top_bg))
            .child(div().flex_1().w_full().bg_aero(bot_bg));
    }

    let bar = wire_click(bar, &on_action, BoardPanelAction::ToggleEvalDisplay);
    let mode_tag = match state.display {
        EvalDisplayMode::Cp => "CP",
        EvalDisplayMode::Wdl => "WDL",
    };

    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .px(px(metrics.spacing.xs))
        .py(px(metrics.spacing.xs))
        .child(
            label(mode_tag, TextRole::Caption, scale, tokens.ink_subtle)
                .font_weight(FontWeight::MEDIUM)
                .opacity(0.75),
        )
        .child(bar)
        .child(
            div()
                .px(px(metrics.spacing.xs))
                .py(px(2.0))
                .rounded(px(tokens.radii.sm))
                .bg_aero(tokens.surface_subtle)
                .border_aero(tokens.border)
                .font_mono()
                .text_role(TextRole::Caption, scale)
                .font_weight(FontWeight::SEMIBOLD)
                .text_aero(tokens.ink)
                .child(state.score_label()),
        )
}

// ---------------------------------------------------------------------------
// 3. EvalChart (v0.3.3 `src/components/common/EvalChart.tsx`)
// ---------------------------------------------------------------------------

/// Segmented mode for the evaluation chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EvalChartMode {
    #[default]
    Cp,
    Wdl,
}

/// Single plotted point along the game mainline.
#[derive(Clone, Debug)]
pub struct EvalChartPoint {
    pub ply: usize,
    pub label: String,
    /// White POV normalized evaluation in `[-1.0, 1.0]`.
    pub cp_norm: f32,
    /// Optional permille `[white, draw, black]`.
    pub wdl: Option<[u16; 3]>,
    pub annotation: Option<String>,
}

/// State for the interactive evaluation chart.
#[derive(Clone, Debug, Default)]
pub struct EvalChartState {
    pub mode: EvalChartMode,
    pub points: Vec<EvalChartPoint>,
    pub current_ply: usize,
    pub middlegame_ply: Option<usize>,
    pub endgame_ply: Option<usize>,
    pub is_analysing: bool,
}

impl EvalChartState {
    pub fn from_model(model: &BoardWorkspaceModel, mode: EvalChartMode) -> Self {
        let mainline = model.tree.mainline();
        let current_id = model.current_node_id();
        let current_ply = model.tree.node(current_id).ply as usize;

        let mut points = Vec::with_capacity(model.eval_history.len());
        for (idx, &cp_norm) in model.eval_history.iter().enumerate() {
            let san_label = mainline
                .get(idx)
                .map(|&id| model.tree.node(id).san.to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{idx}"));
            let annotation = mainline
                .get(idx)
                .and_then(|&id| model.tree.node(id).nags.first().copied())
                .map(nag_to_glyph)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            points.push(EvalChartPoint {
                ply: idx,
                label: san_label,
                cp_norm: cp_norm.clamp(-1.0, 1.0),
                wdl: None,
                annotation,
            });
        }

        let total = points.len();
        let middlegame_ply = if total >= 16 { Some(12) } else { None };
        let endgame_ply = if total >= 32 { Some((total * 2) / 3) } else { None };

        Self {
            mode,
            points,
            current_ply,
            middlegame_ply,
            endgame_ply,
            is_analysing: model.engine_running,
        }
    }
}

fn nag_to_glyph(nag: u8) -> &'static str {
    match nag {
        1 => "!",
        2 => "?",
        3 => "!!",
        4 => "??",
        5 => "!?",
        6 => "?!",
        7 => "□",
        10 => "=",
        13 => "∞",
        14 => "⩲",
        15 => "⩱",
        16 => "±",
        17 => "∓",
        18 => "+-",
        19 => "-+",
        22 => "⨀",
        32 => "↑↑",
        36 => "↑",
        40 => "→",
        44 => "=∞",
        132 => "⇆",
        138 => "⊕",
        140 => "∆",
        146 => "N",
        _ => "",
    }
}

fn annotation_dot_color(glyph: &str) -> gpui::Hsla {
    let c = match glyph {
        "!!" => Color::rgb(27, 172, 166),
        "!" => Color::rgb(64, 192, 87),
        "!?" => Color::rgb(51, 154, 240),
        "?!" => Color::rgb(250, 176, 5),
        "?" => Color::rgb(253, 126, 20),
        "??" => Color::rgb(250, 82, 82),
        _ => Color::rgb(134, 142, 150),
    };
    gpui::Hsla::from(rgba(c))
}

/// Renders the v0.3.3 EvalChart with CP/WDL segmented toggle, split white/black
/// area above/below zero via `gpui::canvas` + `PathBuilder`, dashed phase lines,
/// annotation dots, vertical current-ply cursor, and clickable move jump strip.
pub fn render_eval_chart_v3(
    state: &EvalChartState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let points = state.points.clone();
    let current_ply = state.current_ply;
    let middle_ply = state.middlegame_ply;
    let end_ply = state.endgame_ply;
    let mode = state.mode;

    let white_fill = gpui::Hsla::from(rgba(Color::rgba(235, 240, 246, 0.62)));
    let black_fill = gpui::Hsla::from(rgba(Color::rgba(36, 42, 52, 0.60)));
    let wdl_draw_fill = gpui::Hsla::from(rgba(Color::rgba(134, 142, 150, 0.45)));
    let stroke_color = gpui::Hsla::from(rgba(tokens.accent));
    let mid_color = gpui::Hsla::from(rgba(tokens.border));
    let phase_color = gpui::Hsla::from(rgba(tokens.ink_subtle));
    let cursor_color = gpui::Hsla::from(rgba(tokens.warning));
    let chart_bg = tokens.surface_subtle;

    let canvas = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width).max(1.0);
            let h = f32::from(bounds.size.height).max(1.0);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let mid_y = y0 + h * 0.5;
            let count = points.len();

            let x_for = |idx: usize| -> f32 {
                if count <= 1 {
                    x0 + w * 0.5
                } else {
                    x0 + (idx as f32 / (count - 1) as f32) * w
                }
            };

            // Zero evaluation centerline.
            let mut zero = gpui::PathBuilder::stroke(px(1.0));
            zero.move_to(gpui::point(px(x0), px(mid_y)));
            zero.line_to(gpui::point(px(x0 + w), px(mid_y)));
            if let Ok(path) = zero.build() {
                window.paint_path(path, mid_color);
            }

            // Dashed vertical phase lines (Middlegame / Endgame).
            for phase_ply in [middle_ply, end_ply].into_iter().flatten() {
                if count >= 2 && phase_ply < count {
                    let px_x = x_for(phase_ply);
                    let mut y = y0 + 2.0;
                    while y < y0 + h - 2.0 {
                        let mut dash = gpui::PathBuilder::stroke(px(1.0));
                        dash.move_to(gpui::point(px(px_x), px(y)));
                        dash.line_to(gpui::point(px(px_x), px((y + 5.0).min(y0 + h))));
                        if let Ok(path) = dash.build() {
                            window.paint_path(path, phase_color);
                        }
                        y += 9.0;
                    }
                }
            }

            if count >= 2 {
                if mode == EvalChartMode::Wdl {
                    // Stacked WDL area fill (white bottom, draw middle, black top).
                    let mut w_area = gpui::PathBuilder::fill();
                    w_area.move_to(gpui::point(px(x_for(0)), px(y0 + h)));
                    for (i, pt) in points.iter().enumerate() {
                        let wp = pt
                            .wdl
                            .map(|[ww, dd, bb]| ww as f32 / (ww + dd + bb).max(1) as f32)
                            .unwrap_or_else(|| (pt.cp_norm * 0.5 + 0.5).clamp(0.0, 1.0));
                        let y = y0 + h * (1.0 - wp);
                        w_area.line_to(gpui::point(px(x_for(i)), px(y)));
                    }
                    w_area.line_to(gpui::point(px(x_for(count - 1)), px(y0 + h)));
                    w_area.close();
                    if let Ok(path) = w_area.build() {
                        window.paint_path(path, white_fill);
                    }

                    let mut d_area = gpui::PathBuilder::fill();
                    d_area.move_to(gpui::point(px(x_for(0)), px(y0)));
                    for (i, pt) in points.iter().enumerate() {
                        let bp = pt
                            .wdl
                            .map(|[ww, dd, bb]| bb as f32 / (ww + dd + bb).max(1) as f32)
                            .unwrap_or_else(|| (0.5 - pt.cp_norm * 0.5).clamp(0.0, 1.0));
                        let y = y0 + h * bp;
                        d_area.line_to(gpui::point(px(x_for(i)), px(y)));
                    }
                    d_area.line_to(gpui::point(px(x_for(count - 1)), px(y0)));
                    d_area.close();
                    if let Ok(path) = d_area.build() {
                        window.paint_path(path, black_fill);
                    }

                    let mut mid_band = gpui::PathBuilder::fill();
                    for (i, pt) in points.iter().enumerate() {
                        let bp = pt
                            .wdl
                            .map(|[ww, dd, bb]| bb as f32 / (ww + dd + bb).max(1) as f32)
                            .unwrap_or_else(|| (0.5 - pt.cp_norm * 0.5).clamp(0.0, 1.0));
                        let p = gpui::point(px(x_for(i)), px(y0 + h * bp));
                        if i == 0 {
                            mid_band.move_to(p);
                        } else {
                            mid_band.line_to(p);
                        }
                    }
                    for (i, pt) in points.iter().enumerate().rev() {
                        let wp = pt
                            .wdl
                            .map(|[ww, dd, bb]| ww as f32 / (ww + dd + bb).max(1) as f32)
                            .unwrap_or_else(|| (pt.cp_norm * 0.5 + 0.5).clamp(0.0, 1.0));
                        mid_band.line_to(gpui::point(px(x_for(i)), px(y0 + h * (1.0 - wp))));
                    }
                    mid_band.close();
                    if let Ok(path) = mid_band.build() {
                        window.paint_path(path, wdl_draw_fill);
                    }
                } else {
                    // Split white area above zero line.
                    let mut white_area = gpui::PathBuilder::fill();
                    white_area.move_to(gpui::point(px(x_for(0)), px(mid_y)));
                    for (i, pt) in points.iter().enumerate() {
                        let v = pt.cp_norm.max(0.0);
                        let y = mid_y - v * (h * 0.45);
                        white_area.line_to(gpui::point(px(x_for(i)), px(y)));
                    }
                    white_area.line_to(gpui::point(px(x_for(count - 1)), px(mid_y)));
                    white_area.close();
                    if let Ok(path) = white_area.build() {
                        window.paint_path(path, white_fill);
                    }

                    // Split black area below zero line.
                    let mut black_area = gpui::PathBuilder::fill();
                    black_area.move_to(gpui::point(px(x_for(0)), px(mid_y)));
                    for (i, pt) in points.iter().enumerate() {
                        let v = pt.cp_norm.min(0.0);
                        let y = mid_y - v * (h * 0.45);
                        black_area.line_to(gpui::point(px(x_for(i)), px(y)));
                    }
                    black_area.line_to(gpui::point(px(x_for(count - 1)), px(mid_y)));
                    black_area.close();
                    if let Ok(path) = black_area.build() {
                        window.paint_path(path, black_fill);
                    }

                    // Centerline evaluation stroke.
                    let mut stroke = gpui::PathBuilder::stroke(px(1.5));
                    for (i, pt) in points.iter().enumerate() {
                        let y = mid_y - pt.cp_norm.clamp(-1.0, 1.0) * (h * 0.45);
                        let p = gpui::point(px(x_for(i)), px(y));
                        if i == 0 {
                            stroke.move_to(p);
                        } else {
                            stroke.line_to(p);
                        }
                    }
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, stroke_color);
                    }
                }
            }

            // Annotation dots.
            for (i, pt) in points.iter().enumerate() {
                if let Some(ref glyph) = pt.annotation {
                    let y = mid_y - pt.cp_norm.clamp(-1.0, 1.0) * (h * 0.45);
                    let cx = x_for(i);
                    let r = 3.5;
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::from_corners(
                            gpui::point(px(cx - r), px(y - r)),
                            gpui::point(px(cx + r), px(y + r)),
                        ),
                        annotation_dot_color(glyph),
                    ));
                }
            }

            // Vertical current-ply cursor line.
            if count > 0 {
                let clamped_ply = current_ply.min(count - 1);
                let cx = x_for(clamped_ply);
                let mut cur = gpui::PathBuilder::stroke(px(1.5));
                cur.move_to(gpui::point(px(cx), px(y0)));
                cur.line_to(gpui::point(px(cx), px(y0 + h)));
                if let Ok(path) = cur.build() {
                    window.paint_path(path, cursor_color);
                }
            }
        },
    )
    .size_full();

    // Segmented CP / WDL toggle.
    let seg_hover = rgba(tokens.surface);
    let seg_btn = |id: &'static str, lbl: &'static str, target: EvalChartMode| {
        let active = state.mode == target;
        let el = div()
            .id(id)
            .px(px(metrics.spacing.sm))
            .py(px(2.0))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .bg_aero(if active {
                tokens.accent
            } else {
                tokens.surface_subtle
            })
            .when(!active, |el| el.hover(move |s| s.bg(seg_hover)))
            .child(
                label(
                    lbl,
                    TextRole::Caption,
                    scale,
                    if active {
                        Color::rgb(255, 255, 255)
                    } else {
                        tokens.ink_muted
                    },
                )
                .font_weight(FontWeight::SEMIBOLD),
            );
        wire_click(el, &on_action, BoardPanelAction::SetEvalChartMode(target))
    };

    let header = gpui_ui::h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Workbench.EvaluationChart"), tokens, scale))
        .child(
            gpui_ui::h_flex()
                .p(px(2.0))
                .gap(px(2.0))
                .rounded(px(tokens.radii.sm))
                .bg_aero(tokens.surface_subtle)
                .border_aero(tokens.border)
                .child(seg_btn("eval-chart-cp", "CP", EvalChartMode::Cp))
                .child(seg_btn("eval-chart-wdl", "WDL", EvalChartMode::Wdl)),
        );

    // Phase legend.
    let mut phase_strip = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .gap(px(metrics.spacing.sm));
    if let Some(m) = state.middlegame_ply {
        phase_strip = phase_strip.child(label(
            format!("{} ({m})", t("Board.Analysis.Middlegame")),
            TextRole::Caption,
            scale,
            tokens.ink_subtle,
        ));
    }
    if let Some(e) = state.endgame_ply {
        phase_strip = phase_strip.child(label(
            format!("{} ({e})", t("Board.Analysis.Endgame")),
            TextRole::Caption,
            scale,
            tokens.ink_subtle,
        ));
    }

    // Clickable move-jump buttons (compact window around current ply, up to 12).
    let mut jump_strip = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .overflow_hidden();
    let total = state.points.len();
    let max_btns = 12usize;
    let start = if total <= max_btns {
        0
    } else {
        state
            .current_ply
            .saturating_sub(max_btns / 2)
            .min(total - max_btns)
    };
    let jump_hover = rgba(tokens.surface_subtle);
    for pt in state.points.iter().skip(start).take(max_btns) {
        let active = pt.ply == state.current_ply;
        let btn = div()
            .id(SharedString::from(format!("eval-jump-{}", pt.ply)))
            .px(px(metrics.spacing.xs))
            .py(px(2.0))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .bg_aero(if active {
                tokens.accent_soft
            } else {
                tokens.surface
            })
            .border_1()
            .border_color(if active {
                rgba(tokens.accent)
            } else {
                gpui::rgba(0x0000_0000)
            })
            .when(!active, |el| el.hover(move |s| s.bg(jump_hover)))
            .child(
                label(
                    pt.label.clone(),
                    TextRole::Caption,
                    scale,
                    if active {
                        tokens.accent_ink
                    } else {
                        tokens.ink_muted
                    },
                )
                .truncate(),
            );
        jump_strip = jump_strip.child(wire_click(
            btn,
            &on_action,
            BoardPanelAction::JumpToPly(pt.ply),
        ));
    }

    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .p(px(metrics.spacing.sm))
        .gap(px(metrics.spacing.sm))
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h(px(metrics.controls.button_height() * 2.0))
                .w_full()
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(chart_bg)
                .overflow_hidden()
                .child(canvas),
        )
        .child(phase_strip)
        .child(jump_strip)
}

// ---------------------------------------------------------------------------
// 3b. Board controls & context menu (v0.3.3 BoardControls.tsx / context menu)
// ---------------------------------------------------------------------------

/// Renders board action controls (snapshot, take-back, play-from-here/analyze,
/// clear drawings, edit toggle, save PGN, flip).
pub fn render_board_controls(
    state: &BoardControlsState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let btn = |id: &'static str,
               label_key: &'static str,
               action: BoardPanelAction,
               active: bool,
               enabled: bool| {
        let mut el = div()
            .id(id)
            .px(px(metrics.spacing.sm))
            .py(px(metrics.spacing.xs))
            .rounded(px(tokens.radii.sm))
            .border_aero(tokens.border)
            .bg_aero(if active { tokens.accent_soft } else { tokens.surface_subtle })
            .cursor_pointer()
            .child(label(t(label_key), TextRole::Caption, scale, tokens.ink));
        if !enabled {
            el = el.opacity(0.45);
        } else {
            el = wire_click(el, &on_action, action);
        }
        el
    };

    card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Board.Tabs.Board"), tokens, scale))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .flex_wrap()
                .child(btn("board-ctrl-snapshot", "Board.Action.Snapshot", BoardPanelAction::SnapshotPosition, false, true))
                .child(btn("board-ctrl-takeback", "Board.Action.TakeBack", BoardPanelAction::TakeBack, false, state.can_take_back))
                .child(btn("board-ctrl-play-here", "Board.Action.PlayFromHere", BoardPanelAction::PlayFromHere, false, state.can_play_from_here))
                .child(btn(
                    "board-ctrl-analyze",
                    if state.analyzing { "Board.Analysis.Disable" } else { "Board.Analysis.Enable" },
                    BoardPanelAction::AnalyzePosition,
                    state.analyzing,
                    true,
                ))
                .child(btn("board-ctrl-clear-drawings", "Board.Action.ClearDrawings", BoardPanelAction::ClearDrawings, false, state.has_drawings))
                .child(btn("board-ctrl-edit", "Board.Action.EditPosition", BoardPanelAction::ToggleEditingMode, state.editing_mode, true))
                .child(btn("board-ctrl-save-pgn", "Common.Save", BoardPanelAction::SavePgn, false, true))
                .child(btn("board-ctrl-flip", "Board.Action.FlipBoard", BoardPanelAction::FlipBoard, false, true))
                .child(btn("board-ctrl-resign-white", "Board.Action.ResignWhite", BoardPanelAction::Resign(ChessColor::White), false, state.can_resign))
                .child(btn("board-ctrl-resign-black", "Board.Action.ResignBlack", BoardPanelAction::Resign(ChessColor::Black), false, state.can_resign))
                .child(btn("board-ctrl-new-game", "Board.Action.NewGame", BoardPanelAction::NewGame, false, true)),
        )
}

/// Renders a lightweight context menu for board/notation actions.
pub fn render_board_context_menu(
    state: &BoardContextMenuState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    if !state.open {
        return div();
    }
    let Some(kind) = state.kind else {
        return div();
    };
    let mut items: Vec<(&'static str, BoardContextAction)> = vec![
        ("Board.Action.CopyFen", BoardContextAction::CopyFen),
        ("Board.Action.PasteFen", BoardContextAction::PasteFen),
        ("Board.Action.CopyPgn", BoardContextAction::CopyPgn),
        ("Board.Action.PastePgn", BoardContextAction::PastePgn),
        ("Board.Action.PlayFromHere", BoardContextAction::PlayFromHere),
        ("Board.Action.Analyze", BoardContextAction::AnalyzePosition),
        ("Board.Action.ClearDrawings", BoardContextAction::ClearDrawings),
        ("Board.Action.EditPosition", BoardContextAction::ToggleEditingMode),
        ("Board.Action.Snapshot", BoardContextAction::SnapshotPosition),
    ];
    match kind {
        BoardContextMenuKind::Move(node) | BoardContextMenuKind::Variation(node) => {
            items.push(("Board.Action.PromoteVariation", BoardContextAction::PromoteVariation(node)));
            items.push(("Board.Action.DeleteVariation", BoardContextAction::DeleteVariation(node)));
            items.push(("Board.Action.ForceVariation", BoardContextAction::ForceVariation(node)));
            items.push(("Board.Action.AddComment", BoardContextAction::AddComment(node)));
        }
        BoardContextMenuKind::Board => {}
    }

    let mut menu = card(tokens, metrics)
        .w(px(260.0))
        .gap(px(metrics.spacing.xs))
        .child(section_title(t("Board.ContextMenu"), tokens, scale));
    for (idx, (label_key, action)) in items.into_iter().enumerate() {
        let mut row = div()
            .id(("board-context-item", idx))
            .w_full()
            .px(px(metrics.spacing.sm))
            .py(px(metrics.spacing.xs))
            .rounded(px(tokens.radii.sm))
            .bg_aero(tokens.surface_subtle)
            .border_aero(tokens.border)
            .cursor_pointer()
            .child(label(t(label_key), TextRole::Body, scale, tokens.ink));
        row = wire_click(row, &on_action, BoardPanelAction::ContextMenuAction(action));
        menu = menu.child(row);
    }
    menu = menu.child(wire_click(
        div()
            .id("board-context-close")
            .w_full()
            .px(px(metrics.spacing.sm))
            .py(px(metrics.spacing.xs))
            .rounded(px(tokens.radii.sm))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .cursor_pointer()
            .child(label(t("Common.Close"), TextRole::Body, scale, tokens.ink_muted)),
        &on_action,
        BoardPanelAction::CloseContextMenu,
    ));
    menu
}

// ---------------------------------------------------------------------------
// 4. GameNotation & MoveControls (v0.3.3 `GameNotation.tsx`, `MoveControls.tsx`)
// ---------------------------------------------------------------------------

/// Inner tabs of the right-hand board dock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotationDockTab {
    #[default]
    Notation,
    ScoreSheet,
    OpeningsBook,
    Database,
    Practice,
    Annotate,
    Info,
}

/// View state for the notation dock and toolbar toggles.
#[derive(Clone, Debug)]
pub struct NotationViewState {
    pub active_tab: NotationDockTab,
    pub auto_analysis: bool,
    pub blur_moves: bool,
    pub table_view: bool,
    pub show_comments: bool,
    pub show_variations: bool,
    pub opening_name: Option<String>,
    pub eco: Option<String>,
    pub go_armed: bool,
    pub expanded_variations: Vec<NodeId>,
}

impl Default for NotationViewState {
    fn default() -> Self {
        Self {
            active_tab: NotationDockTab::Notation,
            auto_analysis: false,
            blur_moves: false,
            table_view: false,
            show_comments: true,
            show_variations: true,
            opening_name: None,
            eco: None,
            go_armed: false,
            expanded_variations: Vec::new(),
        }
    }
}

fn toolbar_toggle_btn(
    id: &'static str,
    text: impl Into<gpui::SharedString>,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: &Option<PanelActionHandler>,
    action: BoardPanelAction,
) -> gpui::Stateful<Div> {
    let hover_bg = rgba(tokens.surface_subtle);
    let el = div()
        .id(id)
        .px(px(metrics.spacing.xs))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .bg_aero(if active {
            tokens.accent_soft
        } else {
            tokens.surface
        })
        .border_1()
        .border_color(if active {
            rgba(tokens.accent)
        } else {
            gpui::rgba(0x0000_0000)
        })
        .when(!active, |el| el.hover(move |s| s.bg(hover_bg)))
        .child(
            label(
                text,
                TextRole::Caption,
                scale,
                if active {
                    tokens.accent_ink
                } else {
                    tokens.ink_muted
                },
            )
            .font_weight(FontWeight::MEDIUM),
        );
    wire_click(el, on_action, action)
}

fn move_cell(
    tree: &GameTree,
    node_id: NodeId,
    active_id: NodeId,
    blur: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: &Option<PanelActionHandler>,
) -> gpui::Stateful<Div> {
    let node = tree.node(node_id);
    let is_active = node_id == active_id;
    let glyph = node
        .nags
        .first()
        .copied()
        .map(nag_to_glyph)
        .unwrap_or("");
    let san_text = if blur {
        "•••".to_owned()
    } else if glyph.is_empty() {
        node.san.to_string()
    } else {
        format!("{}{}", node.san, glyph)
    };

    let fg = if is_active {
        Color::rgb(255, 255, 255)
    } else {
        tokens.ink
    };
    let hover_bg = rgba(tokens.surface_subtle);

    let el = div()
        .id(SharedString::from(format!("notation-mv-{node_id}")))
        .flex_1()
        .min_w_0()
        .px(px(metrics.spacing.xs))
        .py(px(3.0))
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .bg_aero(if is_active {
            tokens.accent
        } else {
            tokens.surface
        })
        .when(!is_active, |el| el.hover(move |s| s.bg(hover_bg)))
        .child(
            label(san_text, TextRole::Body, scale, fg)
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .truncate(),
        );

    wire_click(el, on_action, BoardPanelAction::JumpToNode(node_id))
}

/// Renders the full v0.3.3 Notation Dock including inner tab strip (`Notation`,
/// `Score sheet`, `Opening Book`, `Database`, `Annotate`, `Info`), game banner,
/// opening name, toolbar toggles, interactive moves / comments / variations,
/// game result footer, and bottom `« ‹ › »` + two-step `Go` controls.
pub fn render_notation_dock_v3(
    model: &BoardWorkspaceModel,
    state: &NotationViewState,
    book_state: &OpeningsBookState,
    annotation_state: &AnnotationPanelState,
    info_state: &InfoPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    // 1. Inner tab strip.
    let tab_hover_bg = rgba(tokens.surface_subtle);
    let tab_item = |id: &'static str, lbl: String, tab: NotationDockTab| {
        let active = state.active_tab == tab;
        let el = div()
            .id(id)
            .flex_none()
            .px(px(metrics.spacing.xs))
            .pt(px(2.0))
            .pb(px(metrics.spacing.xs))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .border_b_2()
            .border_color(if active {
                rgba(tokens.accent)
            } else {
                gpui::rgba(0x0000_0000)
            })
            .when(!active, |el| el.hover(move |s| s.bg(tab_hover_bg)))
            .child(
                label(
                    lbl,
                    TextRole::Caption,
                    scale,
                    if active {
                        tokens.accent
                    } else {
                        tokens.ink_muted
                    },
                )
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .whitespace_nowrap(),
            );
        wire_click(el, &on_action, BoardPanelAction::SelectDockTab(tab))
    };

    let tab_strip = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_end()
        .gap(px(metrics.spacing.xxs))
        .border_b_1()
        .border_color(rgba(tokens.border))
        .child(tab_item("dock-tab-notation", t("Board.Tabs.Notation"), NotationDockTab::Notation))
        .child(tab_item("dock-tab-scoresheet", t("Board.Tabs.ScoreSheet"), NotationDockTab::ScoreSheet))
        .child(tab_item("dock-tab-book", t("Training.OpeningBook"), NotationDockTab::OpeningsBook))
        .child(tab_item("dock-tab-database", t("Board.Tabs.Database"), NotationDockTab::Database))
        .child(tab_item("dock-tab-practice", t("Board.Tabs.Practice"), NotationDockTab::Practice))
        .child(tab_item("dock-tab-annotate", t("Board.Tabs.Annotate"), NotationDockTab::Annotate))
        .child(tab_item("dock-tab-info", t("Board.Tabs.Info"), NotationDockTab::Info));

    // Dispatch each tab to its own panel renderer.
    let body = match state.active_tab {
        NotationDockTab::ScoreSheet => {
            render_score_sheet_panel(model, state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::OpeningsBook => {
            render_opening_book_panel(model, book_state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::Database => {
            render_openings_book_panel(book_state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::Practice => {
            render_opening_book_panel(model, book_state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::Annotate => {
            render_annotation_panel(annotation_state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::Info => {
            render_info_panel(info_state, tokens, metrics, scale, on_action.clone())
        }
        NotationDockTab::Notation => {
            let tree = &model.tree;
            let event = tree
                .header("Event")
                .filter(|s| !s.is_empty() && *s != "?")
                .map(str::to_owned)
                .unwrap_or_else(|| t("Workbench.NewGame"));
            let white = tree
                .header("White")
                .filter(|s| !s.is_empty())
                .unwrap_or("?");
            let black = tree
                .header("Black")
                .filter(|s| !s.is_empty())
                .unwrap_or("?");
            let result = tree
                .header("Result")
                .filter(|s| !s.is_empty())
                .unwrap_or("*");
            let tc = tree.header("TimeControl").unwrap_or("");

            let mut banner = gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.xxs))
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .bg_aero(tokens.surface_subtle)
                .border_aero(tokens.border)
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .child(section_title(event, tokens, scale))
                        .child(badge(result.to_owned(), tokens.accent, tokens, metrics, scale)),
                )
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .child(
                            label(
                                format!("{white} — {black}"),
                                TextRole::Caption,
                                scale,
                                tokens.ink_muted,
                            )
                            .truncate(),
                        )
                        .child(label(tc.to_owned(), TextRole::Caption, scale, tokens.ink_subtle)),
                );

            if let Some(ref opening) = state.opening_name {
                let opening_lbl = match &state.eco {
                    Some(eco) if !eco.is_empty() => format!("{eco} · {opening}"),
                    _ => opening.clone(),
                };
                banner = banner.child(
                    label(opening_lbl, TextRole::Caption, scale, tokens.accent_ink)
                        .font_weight(FontWeight::MEDIUM)
                        .truncate(),
                );
            }

            // Icon toolbar toggles.
            let toolbar = gpui_ui::h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .flex_wrap()
                .gap(px(metrics.spacing.xxs))
                .py(px(metrics.spacing.xxs))
                .border_b_1()
                .border_color(rgba(tokens.border))
                .child(toolbar_toggle_btn(
                    "not-toggle-auto",
                    t("Settings.Appearance.Theme.Auto"),
                    state.auto_analysis,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleAutoAnalysis,
                ))
                .child(toolbar_toggle_btn(
                    "not-toggle-blur",
                    if state.blur_moves { t("Common.On") } else { t("Common.Off") },
                    state.blur_moves,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleBlurMoves,
                ))
                .child(toolbar_toggle_btn(
                    "not-toggle-table",
                    if state.table_view { t("Common.Table") } else { t("DeepAnalysis.LineScore") },
                    state.table_view,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleTableView,
                ))
                .child(toolbar_toggle_btn(
                    "not-toggle-comments",
                    t("PgnInput.Comments"),
                    state.show_comments,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleShowComments,
                ))
                .child(toolbar_toggle_btn(
                    "not-toggle-vars",
                    t("PgnInput.Variations"),
                    state.show_variations,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleShowVariations,
                ));

            let mainline = tree.mainline();
            let active_id = model.current_node_id();
            let mut list = gpui_ui::v_flex()
                .id("notation-moves-list")
                .w_full()
                .flex_1()
                .min_h_0()
                .gap(px(metrics.spacing.xxs))
                .overflow_y_scroll();

            if mainline.len() <= 1 {
                list = list.child(
                    div().py(px(metrics.spacing.sm)).child(muted(
                        t("Training.NoMovesYet"),
                        tokens,
                        scale,
                    )),
                );
            } else if state.table_view {
                let mut i = 1usize;
                while i < mainline.len() {
                    let w_id = mainline[i];
                    let w_node = tree.node(w_id);
                    let move_num = (w_node.ply + 1) / 2;
                    let b_id_opt = mainline.get(i + 1).copied();

                    let row = gpui_ui::h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_none()
                        .items_center()
                        .gap(px(metrics.spacing.xs))
                        .px(px(metrics.spacing.xxs))
                        .py(px(1.0))
                        .child(
                            div()
                                .flex_none()
                                .w(px(28.0))
                                .font_mono()
                                .text_role(TextRole::Compact, scale)
                                .text_aero(tokens.ink_muted)
                                .opacity(0.65)
                                .child(format!("{move_num}.")),
                        )
                        .child(move_cell(
                            tree,
                            w_id,
                            active_id,
                            state.blur_moves,
                            tokens,
                            metrics,
                            scale,
                            &on_action,
                        ))
                        .child(match b_id_opt {
                            Some(b_id) => move_cell(
                                tree,
                                b_id,
                                active_id,
                                state.blur_moves,
                                tokens,
                                metrics,
                                scale,
                                &on_action,
                            ),
                            None => div().id(SharedString::from(format!("notation-empty-{w_id}"))).flex_1(),
                        });
                    list = list.child(row);

                    // Inline comments & variations for White / Black moves on this row.
                    for id in std::iter::once(w_id).chain(b_id_opt) {
                        let node = tree.node(id);
                        if state.show_comments && !node.comment.is_empty() {
                            list = list.child(
                                div()
                                    .w_full()
                                    .flex_none()
                                    .pl(px(metrics.spacing.lg))
                                    .py(px(2.0))
                                    .child(
                                        label(
                                            node.comment.to_string(),
                                            TextRole::Caption,
                                            scale,
                                            tokens.ink_muted,
                                        ),
                                    ),
                            );
                        }
                        if state.show_variations {
                            if let Some(parent_id) = node.parent {
                                let siblings = &tree.node(parent_id).children;
                                if siblings.len() > 1 && siblings[0] == id {
                                    let expanded = state.expanded_variations.contains(&parent_id);
                                    let toggle = div()
                                        .id(SharedString::from(format!("var-toggle-{parent_id}")))
                                        .flex_none()
                                        .w_full()
                                        .pl(px(metrics.spacing.lg))
                                        .cursor_pointer()
                                        .child(label(
                                            if expanded {
                                                format!("- {}", t("PgnInput.Variations"))
                                            } else {
                                                format!("+ {} ({})", t("Board.Practice.Variations"), siblings.len() - 1)
                                            },
                                            TextRole::Caption,
                                            scale,
                                            tokens.accent,
                                        ));
                                    list = list.child(wire_click(
                                        toggle,
                                        &on_action,
                                        BoardPanelAction::ToggleExpandVariations(parent_id),
                                    ));
                                    if expanded {
                                        for &var_id in siblings.iter().skip(1) {
                                            let var_line = tree.line_from(var_id);
                                            let preview = var_line
                                                .iter()
                                                .take(6)
                                                .map(|&vid| tree.node(vid).san.to_string())
                                                .collect::<Vec<_>>()
                                                .join(" ");
                                            let var_row = gpui_ui::h_flex()
                                                .id(SharedString::from(format!("var-line-{var_id}")))
                                                .w_full()
                                                .flex_none()
                                                .pl(px(metrics.spacing.xl))
                                                .gap(px(metrics.spacing.xs))
                                                .items_center()
                                                .child(
                                                    wire_click(
                                                        div()
                                                            .id(SharedString::from(format!("var-jump-{var_id}")))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .cursor_pointer()
                                                            .child(
                                                                label(
                                                                    preview,
                                                                    TextRole::Caption,
                                                                    scale,
                                                                    tokens.ink_subtle,
                                                                )
                                                                .truncate(),
                                                            ),
                                                        &on_action,
                                                        BoardPanelAction::JumpToNode(var_id),
                                                    ),
                                                )
                                                .child(wire_click(
                                                    div().id(SharedString::from(format!("var-promote-{var_id}"))).cursor_pointer().child(label("↑".to_owned(), TextRole::Caption, scale, tokens.accent)),
                                                    &on_action,
                                                    BoardPanelAction::PromoteVariation(var_id),
                                                ))
                                                .child(wire_click(
                                                    div().id(SharedString::from(format!("var-delete-{var_id}"))).cursor_pointer().child(label("✕".to_owned(), TextRole::Caption, scale, tokens.error)),
                                                    &on_action,
                                                    BoardPanelAction::DeleteVariation(var_id),
                                                ))
                                                .child(wire_click(
                                                    div().id(SharedString::from(format!("var-force-{var_id}"))).cursor_pointer().child(label("!".to_owned(), TextRole::Caption, scale, tokens.warning)),
                                                    &on_action,
                                                    BoardPanelAction::ForceVariation(var_id),
                                                ))
                                                .child(wire_click(
                                                    div().id(SharedString::from(format!("var-comment-{var_id}"))).cursor_pointer().child(label("+C".to_owned(), TextRole::Caption, scale, tokens.ink_muted)),
                                                    &on_action,
                                                    BoardPanelAction::AddCommentToNode(var_id),
                                                ));
                                            list = list.child(var_row);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    i += 2;
                }
            } else {
                // Inline paragraph notation layout.
                let mut inline_row = gpui_ui::h_flex()
                    .w_full()
                    .flex_none()
                    .flex_wrap()
                    .gap(px(metrics.spacing.xxs));
                for &id in mainline.iter().skip(1) {
                    let node = tree.node(id);
                    if node.ply % 2 == 1 {
                        inline_row = inline_row.child(label(
                            format!("{}.", (node.ply + 1) / 2),
                            TextRole::Caption,
                            scale,
                            tokens.ink_subtle,
                        ));
                    }
                    inline_row = inline_row.child(move_cell(
                        tree,
                        id,
                        active_id,
                        state.blur_moves,
                        tokens,
                        metrics,
                        scale,
                        &on_action,
                    ));
                }
                list = list.child(inline_row);
            }

            // Game result footer (only when a result is present).
            let mut notation_body = gpui_ui::v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .child(banner)
                .child(toolbar)
                .child(list);

            if result != "*" {
                notation_body = notation_body.child(
                    gpui_ui::h_flex()
                        .w_full()
                        .flex_none()
                        .justify_center()
                        .py(px(metrics.spacing.xs))
                        .border_t_1()
                        .border_color(rgba(tokens.border))
                        .child(
                            label(result.to_owned(), TextRole::Body, scale, tokens.ink_muted)
                                .font_weight(FontWeight::SEMIBOLD)
                                .opacity(0.85),
                        ),
                );
            }
            notation_body
        }
    };

    // Bottom MoveControls (`« ‹ › »` + two-step `Go` button).
    let nav_hover_bg = rgba(tokens.surface_subtle);
    let nav_hover_border = rgba(tokens.accent);
    let nav_btn = |id: &'static str, glyph: &'static str, action: BoardPanelAction| {
        let el = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(metrics.controls.button_height().max(30.0)))
            .px(px(metrics.spacing.xs))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .border_aero(tokens.border)
            .bg_aero(tokens.surface_subtle)
            .hover(move |s| s.bg(nav_hover_bg).border_color(nav_hover_border))
            .child(
                label(glyph, TextRole::Subhead, scale, tokens.ink)
                    .font_weight(FontWeight::BOLD),
            );
        wire_click(el, &on_action, action)
    };

    let go_btn = gpui_ui::adaptive_button(
        "move-ctrl-go",
        if state.go_armed {
            format!("{} !", t("Appearance.Go"))
        } else {
            t("Appearance.Go")
        },
        if state.go_armed {
            ButtonVariant::Filled
        } else {
            ButtonVariant::Light
        },
        tokens,
        metrics,
    );

    let controls = gpui_ui::h_flex()
        .flex_none()
        .w_full()
        .min_h(px(30.0))
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.xs))
        .pt(px(metrics.spacing.xs))
        .border_t_1()
        .border_color(rgba(tokens.border))
        .child(
            gpui_ui::h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(metrics.spacing.xs))
                .child(nav_btn("move-ctrl-first", "«", BoardPanelAction::MoveFirst))
                .child(nav_btn("move-ctrl-prev", "‹", BoardPanelAction::MovePrev))
                .child(nav_btn("move-ctrl-next", "›", BoardPanelAction::MoveNext))
                .child(nav_btn("move-ctrl-last", "»", BoardPanelAction::MoveLast)),
        )
        .child(
            div()
                .flex_none()
                .child(wire_click(go_btn, &on_action, BoardPanelAction::EngineGo)),
        );

    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .p(px(metrics.spacing.sm))
        .gap(px(metrics.spacing.xs))
        .child(div().flex_none().w_full().child(tab_strip))
        .child(
            div()
                .flex_1()
                .w_full()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(body),
        )
        .child(controls)
}

// ---------------------------------------------------------------------------
// 5. ScoreSheet + Opening Book (v0.3.3 `ScoreSheet.tsx`, `SqliteOpeningBook.tsx`)
// ---------------------------------------------------------------------------

/// Renders the classic score-sheet tab: player/detail header and a scrollable
/// move grid with clickable moves navigating the game tree.
fn render_score_sheet_panel(
    model: &BoardWorkspaceModel,
    state: &NotationViewState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let tree = &model.tree;
    let header_value = |key: &str| {
        tree.header(key)
            .filter(|s| !s.is_empty() && *s != "?")
            .map(str::to_owned)
    };
    let white = header_value("White").unwrap_or_else(|| t("Fen.White"));
    let black = header_value("Black").unwrap_or_else(|| t("Fen.Black"));
    let event = header_value("Event").unwrap_or_else(|| t("ScoreSheet.CasualGame"));
    let round = header_value("Round").unwrap_or_else(|| "–".to_owned());
    let date = header_value("Date").unwrap_or_else(|| "–".to_owned());
    let result = header_value("Result").unwrap_or_else(|| "–".to_owned());
    let eco = match (header_value("ECO"), state.opening_name.clone()) {
        (Some(eco), Some(name)) => format!("{eco}  {name}"),
        (Some(eco), None) => eco,
        (None, Some(name)) => name,
        (None, None) => "–".to_owned(),
    };

    let field = |name: String, value: String| {
        gpui_ui::h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .child(
                label(name, TextRole::Caption, scale, tokens.ink_muted)
                    .flex_none()
                    .whitespace_nowrap(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(metrics.spacing.xs))
                    .py(px(1.0))
                    .border_b_1()
                    .border_color(rgba(tokens.border))
                    .font_mono()
                    .text_role(TextRole::Compact, scale)
                    .text_aero(tokens.ink_muted)
                    .truncate()
                    .child(value),
            )
    };

    let details = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .p(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.md))
                .child(field(t("Fen.White"), white))
                .child(field(t("Fen.Black"), black)),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.md))
                .child(field(t("ScoreSheet.Tournament"), event))
                .child(field(t("ScoreSheet.Round"), round)),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.md))
                .child(field(t("Common.Date"), date))
                .child(field(t("ScoreSheet.Result"), result))
                .child(field(t("ScoreSheet.ECO"), eco)),
        );

    let mainline = tree.mainline();
    let active_id = model.current_node_id();
    let mut rows = gpui_ui::v_flex()
        .w_full()
        .gap(px(1.0))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .px(px(metrics.spacing.xs))
                .child(
                    label(t("Board.Analysis.Move"), TextRole::Caption, scale, tokens.ink_subtle)
                        .w(px(48.0))
                        .flex_none()
                        .whitespace_nowrap(),
                )
                .child(label(t("Common.White"), TextRole::Caption, scale, tokens.ink_subtle).flex_1())
                .child(label(t("Common.Black"), TextRole::Caption, scale, tokens.ink_subtle).flex_1()),
        );

    let mut i = 1usize;
    while i < mainline.len() {
        let w_id = mainline[i];
        let w_node = tree.node(w_id);
        let move_num = (w_node.ply + 1) / 2;
        let b_id_opt = mainline.get(i + 1).copied();
        let row = gpui_ui::h_flex()
            .w_full()
            .min_w_0()
            .flex_none()
            .items_center()
            .gap(px(metrics.spacing.xs))
            .px(px(metrics.spacing.xxs))
            .py(px(1.0))
            .child(
                div()
                    .flex_none()
                    .w(px(48.0))
                    .whitespace_nowrap()
                    .font_mono()
                    .text_role(TextRole::Compact, scale)
                    .text_aero(tokens.ink_muted)
                    .opacity(0.65)
                    .child(format!("{move_num}.")),
            )
            .child(move_cell(tree, w_id, active_id, false, tokens, metrics, scale, &on_action))
            .child(match b_id_opt {
                Some(b_id) => move_cell(tree, b_id, active_id, false, tokens, metrics, scale, &on_action)
                    .into_any_element(),
                None => div()
                    .id(SharedString::from(format!("score-sheet-empty-{w_id}")))
                    .flex_1()
                    .into_any_element(),
            });
        rows = rows.child(row);
        i += 2;
    }

    if mainline.len() <= 1 {
        rows = rows.child(
            div()
                .py(px(metrics.spacing.sm))
                .child(muted(t("Training.NoMovesYet"), tokens, scale)),
        );
    }

    gpui_ui::v_flex()
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .child(
            div()
                .id("score-sheet-scroll")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(metrics.spacing.sm))
                .child(details)
                .child(rows),
        )
}

/// Renders the bundled Opening Book tab: position book moves and matching
/// lines, each clickable to play on the board.
fn render_opening_book_panel(
    model: &BoardWorkspaceModel,
    state: &OpeningsBookState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let played_sans: Vec<String> = model
        .tree
        .path_to(model.current_node_id())
        .iter()
        .map(|&id| model.tree.node(id).san.to_string())
        .filter(|san| !san.is_empty())
        .collect();
    let book_entries = trainer::opening_training::default_opening_book_entries();
    let bundled_moves = if state.openings.is_empty() {
        trainer::opening_training::book_candidates(&book_entries, &played_sans, None)
    } else {
        Vec::new()
    };
    let total_moves: u64 = if state.openings.is_empty() {
        bundled_moves.iter().map(|c| c.weight as u64).sum()
    } else {
        state.openings.iter().map(|r| r.total).sum()
    };
    let mut scroll = gpui_ui::v_flex()
        .id("opening-book-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll()
        .px(px(metrics.spacing.xs));

    scroll = scroll.child(
        gpui_ui::h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(metrics.spacing.xs))
            .child(section_title(t("Training.OpeningBook"), tokens, scale))
            .child(badge(
                format_compact_count(total_moves),
                tokens.ink_muted,
                tokens,
                metrics,
                scale,
            )),
    );

    scroll = scroll.child(label(
        t("Openings.BookMoves"),
        TextRole::Caption,
        scale,
        tokens.ink_muted,
    ));
    if state.openings.is_empty() {
        if bundled_moves.is_empty() {
            scroll = scroll.child(muted(t("Openings.NoBookMove"), tokens, scale));
        } else {
            let mut moves = gpui_ui::v_flex()
                .w_full()
                .flex_none()
                .gap(px(2.0));
            for (idx, candidate) in bundled_moves.iter().enumerate() {
                let pct = if total_moves > 0 {
                    (candidate.weight as f32 / total_moves as f32) * 100.0
                } else {
                    0.0
                };
                let item = gpui_ui::h_flex()
                    .id(SharedString::from(format!("book-bundled-{idx}-{}", candidate.san)))
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .items_center()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.xs))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .border_aero(tokens.border_subtle)
                    .bg_aero(tokens.surface)
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(tokens.hover)))
                    .child(
                        label(candidate.san.clone(), TextRole::Compact, scale, tokens.ink)
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_none()
                            .w(px(52.0)),
                    )
                    .child(
                        label(format!("{pct:.1}%"), TextRole::Caption, scale, tokens.accent)
                            .flex_none()
                            .w(px(46.0)),
                    )
                    .child(
                        label(
                            format_compact_count(candidate.weight as u64),
                            TextRole::Caption,
                            scale,
                            tokens.ink_muted,
                        )
                        .flex_1()
                        .truncate(),
                    );
                moves = moves.child(wire_click(
                    item,
                    &on_action,
                    BoardPanelAction::PlayBookMove(candidate.san.clone()),
                ));
            }
            scroll = scroll.child(moves);
        }
    } else {
        let mut moves = gpui_ui::v_flex()
            .w_full()
            .flex_none()
            .gap(px(2.0));
        for (idx, row) in state.openings.iter().enumerate() {
            let pct = if total_moves > 0 {
                (row.total as f32 / total_moves as f32) * 100.0
            } else {
                0.0
            };
            let item = gpui_ui::h_flex()
                .id(SharedString::from(format!("book-move-{idx}-{}", row.san)))
                .w_full()
                .min_w_0()
                .flex_none()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .px(px(metrics.spacing.xs))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface)
                .cursor_pointer()
                .hover(|s| s.bg(rgba(tokens.hover)))
                .child(
                    label(row.san.clone(), TextRole::Compact, scale, tokens.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_none()
                        .w(px(52.0)),
                )
                .child(
                    label(format!("{pct:.1}%"), TextRole::Caption, scale, tokens.accent)
                        .flex_none()
                        .w(px(46.0)),
                )
                .child(
                    label(
                        format_compact_count(row.total),
                        TextRole::Caption,
                        scale,
                        tokens.ink_muted,
                    )
                    .flex_1()
                    .truncate(),
                )
                .child(
                    label(
                        format!("{} / {} / {}", row.white, row.draw, row.black),
                        TextRole::Caption,
                        scale,
                        tokens.ink_subtle,
                    )
                    .flex_none(),
                );
            moves = moves.child(wire_click(
                item,
                &on_action,
                BoardPanelAction::PlayBookMove(row.san.clone()),
            ));
        }
        scroll = scroll.child(moves);
    }

    scroll = scroll.child(
        gpui_ui::h_flex()
            .w_full()
            .justify_between()
            .child(label(
                t("Openings.MatchingLines"),
                TextRole::Caption,
                scale,
                tokens.ink_muted,
            ))
            .child(label(
                state.games.len().to_string(),
                TextRole::Caption,
                scale,
                tokens.ink_subtle,
            )),
    );
    let matching_lines = if state.games.is_empty() {
        let entries = trainer::opening_training::default_opening_training_entries();
        entries
            .into_iter()
            .filter(|entry| {
                let tokens = trainer::opening_training::tokenize_pgn_tokens(&entry.pgn);
                tokens.len() > played_sans.len()
                    && played_sans
                        .iter()
                        .enumerate()
                        .all(|(i, san)| tokens.get(i) == Some(san))
            })
            .take(40)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if state.games.is_empty() && matching_lines.is_empty() {
        scroll = scroll.child(muted(t("Openings.NoBookLines"), tokens, scale));
    } else if state.games.is_empty() {
        for (idx, entry) in matching_lines.iter().enumerate() {
            let pgn_tokens = trainer::opening_training::tokenize_pgn_tokens(&entry.pgn);
            let next_san = pgn_tokens.get(played_sans.len()).cloned().unwrap_or_default();
            let item = gpui_ui::h_flex()
                .id(SharedString::from(format!("book-line-{idx}-{}", entry.id)))
                .w_full()
                .min_w_0()
                .flex_none()
                .justify_between()
                .gap(px(metrics.spacing.sm))
                .px(px(metrics.spacing.xs))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface)
                .cursor_pointer()
                .hover(|s| s.bg(rgba(tokens.hover)))
                .child(
                    label(
                        format!("{} — {}", entry.eco, entry.display_name),
                        TextRole::Compact,
                        scale,
                        tokens.ink,
                    )
                    .flex_1()
                    .min_w_0()
                    .truncate(),
                )
                .child(
                    label(next_san.clone(), TextRole::Caption, scale, tokens.accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_none(),
                );
            scroll = scroll.child(wire_click(
                item,
                &on_action,
                BoardPanelAction::PlayBookMove(next_san),
            ));
        }
    } else {
        for game in &state.games {
            let item = gpui_ui::h_flex()
                .id(SharedString::from(format!("book-line-{}", game.id)))
                .w_full()
                .min_w_0()
                .flex_none()
                .justify_between()
                .gap(px(metrics.spacing.sm))
                .px(px(metrics.spacing.xs))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface)
                .cursor_pointer()
                .hover(|s| s.bg(rgba(tokens.hover)))
                .child(
                    label(
                        format!("{} — {}", game.white, game.black),
                        TextRole::Compact,
                        scale,
                        tokens.ink,
                    )
                    .flex_1()
                    .min_w_0()
                    .truncate(),
                )
                .child(
                    label(
                        format!("{} · {}", game.result, game.date),
                        TextRole::Caption,
                        scale,
                        tokens.ink_muted,
                    )
                    .flex_none(),
                );
            scroll = scroll.child(wire_click(
                item,
                &on_action,
                BoardPanelAction::OpenBookGame(game.id),
            ));
        }
    }

    gpui_ui::v_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(scroll)
}

// ---------------------------------------------------------------------------
// 5b. Openings Book / DatabasePanel (v0.3.3 `DatabasePanel.tsx`, `OpeningsTable.tsx`, `GamesTable.tsx`)
// ---------------------------------------------------------------------------

/// Source selector for the openings book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpeningsBookSource {
    #[default]
    Local,
    LichessAll,
    LichessMasters,
}

/// Sub-tab inside the openings book panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpeningsBookSubTab {
    #[default]
    Stats,
    Games,
    Options,
}

/// Aggregated opening move row for `OpeningsTable`.
#[derive(Clone, Debug)]
pub struct OpeningMoveRow {
    pub san: String,
    pub total: u64,
    pub white: u64,
    pub draw: u64,
    pub black: u64,
}

/// Database game row for `GamesTable`.
#[derive(Clone, Debug)]
pub struct BookGameRow {
    pub id: u64,
    pub white: String,
    pub white_elo: Option<u32>,
    pub black: String,
    pub black_elo: Option<u32>,
    pub date: String,
    pub result: String,
    pub ply_count: u32,
}

/// State for the Openings Book / Database dock panel.
#[derive(Clone, Debug)]
pub struct OpeningsBookState {
    pub source: OpeningsBookSource,
    pub sub_tab: OpeningsBookSubTab,
    pub openings: Vec<OpeningMoveRow>,
    pub games: Vec<BookGameRow>,
    pub page: usize,
    pub page_size: usize,
    pub total_games: usize,
    pub loading: bool,
    pub reference_db_name: Option<String>,
}

impl Default for OpeningsBookState {
    fn default() -> Self {
        Self {
            source: OpeningsBookSource::Local,
            sub_tab: OpeningsBookSubTab::Stats,
            openings: Vec::new(),
            games: Vec::new(),
            page: 1,
            page_size: 20,
            total_games: 0,
            loading: false,
            reference_db_name: None,
        }
    }
}

fn format_compact_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Renders the Openings Book / Database panel with source selector, sub-tabs,
/// `OpeningsTable` (with sticky Total row + W/D/L bar), and paginated `GamesTable`.
pub fn render_openings_book_panel(
    state: &OpeningsBookState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    // Source selector pills.
    let src_btn = |id: &'static str, lbl: String, src: OpeningsBookSource| {
        let active = state.source == src;
        let el = div()
            .id(id)
            .px(px(metrics.spacing.sm))
            .py(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .bg_aero(if active {
                tokens.accent
            } else {
                tokens.surface_subtle
            })
            .border_aero(if active {
                tokens.accent
            } else {
                tokens.border
            })
            .child(
                label(
                    lbl,
                    TextRole::Caption,
                    scale,
                    if active {
                        Color::rgb(255, 255, 255)
                    } else {
                        tokens.ink_muted
                    },
                )
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap(),
            );
        wire_click(el, &on_action, BoardPanelAction::SetBookSource(src))
    };

    let source_bar = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .gap(px(metrics.spacing.xxs))
        .child(src_btn("book-src-local", t("Board.Database.Local"), OpeningsBookSource::Local))
        .child(src_btn("book-src-all", t("Board.Database.LichessAll"), OpeningsBookSource::LichessAll))
        .child(src_btn("book-src-masters", t("Board.Database.LichessMaster"), OpeningsBookSource::LichessMasters));

    // Sub-tabs: Stats / Games / Options.
    let sub_btn = |id: &'static str, lbl: String, tab: OpeningsBookSubTab| {
        let active = state.sub_tab == tab;
        let el = div()
            .id(id)
            .pb(px(metrics.spacing.xxs))
            .cursor_pointer()
            .border_b_2()
            .border_color(if active {
                rgba(tokens.accent)
            } else {
                gpui::rgba(0x0000_0000)
            })
            .child(
                label(
                    lbl,
                    TextRole::Caption,
                    scale,
                    if active {
                        tokens.accent
                    } else {
                        tokens.ink_muted
                    },
                )
                .font_weight(FontWeight::MEDIUM),
            );
        wire_click(el, &on_action, BoardPanelAction::SetBookSubTab(tab))
    };

    let sub_tabs = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.md))
        .border_b_1()
        .border_color(rgba(tokens.border))
        .child(sub_btn("book-tab-stats", t("Board.Database.Stats"), OpeningsBookSubTab::Stats))
        .child(sub_btn("book-tab-games", t("Board.Database.Games"), OpeningsBookSubTab::Games))
        .child(sub_btn("book-tab-options", t("Board.Database.Options"), OpeningsBookSubTab::Options));

    let content = match state.sub_tab {
        OpeningsBookSubTab::Stats => {
            if state.openings.is_empty() {
                gpui_ui::v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .child(muted(
                        t(if state.source == OpeningsBookSource::Local
                            && state.reference_db_name.is_none()
                        {
                            "Board.Database.NoReference1"
                        } else {
                            "Common.NoResults"
                        }),
                        tokens,
                        scale,
                    ))
            } else {
                let grand_total: u64 = state.openings.iter().map(|r| r.total).sum();
                let grand_white: u64 = state.openings.iter().map(|r| r.white).sum();
                let grand_draw: u64 = state.openings.iter().map(|r| r.draw).sum();
                let grand_black: u64 = state.openings.iter().map(|r| r.black).sum();

                let render_wdl_bar = |white: u64, draw: u64, black: u64| {
                    let sum = (white + draw + black).max(1) as f32;
                    let wp = (white as f32 / sum).clamp(0.0, 1.0);
                    let dp = (draw as f32 / sum).clamp(0.0, 1.0);
                    let bp = (black as f32 / sum).clamp(0.0, 1.0);
                    gpui_ui::h_flex()
                        .flex_1()
                        .h(px(14.0))
                        .rounded(px(tokens.radii.sm))
                        .overflow_hidden()
                        .border_aero(tokens.border)
                        .child(div().h_full().w(relative(wp)).bg_aero(Color::rgb(238, 242, 246)))
                        .child(div().h_full().w(relative(dp)).bg_aero(Color::rgb(138, 146, 156)))
                        .child(div().h_full().w(relative(bp)).bg_aero(Color::rgb(26, 30, 36)))
                };

                let mut rows = gpui_ui::v_flex()
                    .id("book-openings-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap(px(2.0))
                    .overflow_y_scroll();

                for (idx, row) in state.openings.iter().enumerate() {
                    let pct = if grand_total > 0 {
                        (row.total as f32 / grand_total as f32) * 100.0
                    } else {
                        0.0
                    };
                    let item = gpui_ui::h_flex()
                        .id(SharedString::from(format!("book-mv-{idx}-{}", row.san)))
                        .w_full()
                        .flex_none()
                        .gap(px(metrics.spacing.sm))
                        .px(px(metrics.spacing.xs))
                        .py(px(metrics.spacing.xxs))
                        .rounded(px(tokens.radii.sm))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(tokens.hover)))
                        .child(
                            label(row.san.clone(), TextRole::Body, scale, tokens.ink)
                                .font_weight(FontWeight::SEMIBOLD)
                                .w(px(48.0))
                                .flex_none(),
                        )
                        .child(
                            label(format!("{pct:.0}%"), TextRole::Caption, scale, tokens.ink_muted)
                                .w(px(34.0))
                                .flex_none(),
                        )
                        .child(
                            label(
                                format_compact_count(row.total),
                                TextRole::Caption,
                                scale,
                                tokens.ink_subtle,
                            )
                            .w(px(44.0))
                            .flex_none(),
                        )
                        .child(render_wdl_bar(row.white, row.draw, row.black));
                    rows = rows.child(wire_click(
                        item,
                        &on_action,
                        BoardPanelAction::PlayBookMove(row.san.clone()),
                    ));
                }

                // Sticky Total summary row.
                let total_row = gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.xs))
                    .py(px(metrics.spacing.xs))
                    .border_t_1()
                    .border_color(rgba(tokens.border))
                    .bg_aero(tokens.surface_subtle)
                    .child(
                        label("Total", TextRole::Caption, scale, tokens.ink)
                            .font_weight(FontWeight::BOLD)
                            .w(px(48.0))
                            .flex_none(),
                    )
                    .child(div().w(px(34.0)).flex_none())
                    .child(
                        label(
                            format_compact_count(grand_total),
                            TextRole::Caption,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::SEMIBOLD)
                        .w(px(44.0))
                        .flex_none(),
                    )
                    .child(render_wdl_bar(grand_white, grand_draw, grand_black));

                gpui_ui::v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(rows)
                    .child(total_row)
            }
        }
        OpeningsBookSubTab::Games => {
            if state.games.is_empty() {
                gpui_ui::v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .child(muted(t("Common.NoResults"), tokens, scale))
            } else {
                let mut rows = gpui_ui::v_flex()
                    .id("book-games-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap(px(2.0))
                    .overflow_y_scroll();
                for game in &state.games {
                    let w_elo = game
                        .white_elo
                        .map(|e| if e == 0 { t("Appearance.Unrated") } else { e.to_string() })
                        .unwrap_or_default();
                    let b_elo = game
                        .black_elo
                        .map(|e| if e == 0 { t("Appearance.Unrated") } else { e.to_string() })
                        .unwrap_or_default();
                    let item = gpui_ui::h_flex()
                        .id(SharedString::from(format!("book-game-{}", game.id)))
                        .w_full()
                        .flex_none()
                        .justify_between()
                        .gap(px(metrics.spacing.sm))
                        .px(px(metrics.spacing.xs))
                        .py(px(metrics.spacing.xxs))
                        .border_b_1()
                        .border_color(rgba(tokens.border))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(tokens.hover)))
                        .child(
                            gpui_ui::v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(label(format!("{} ({w_elo})", game.white), TextRole::Caption, scale, tokens.ink).truncate())
                                .child(label(format!("{} ({b_elo})", game.black), TextRole::Caption, scale, tokens.ink_muted).truncate()),
                        )
                        .child(
                            gpui_ui::v_flex()
                                .items_end()
                                .flex_none()
                                .child(label(game.result.clone(), TextRole::Caption, scale, tokens.accent).font_weight(FontWeight::SEMIBOLD))
                                .child(label(game.date.clone(), TextRole::Caption, scale, tokens.ink_subtle)),
                        );
                    rows = rows.child(wire_click(
                        item,
                        &on_action,
                        BoardPanelAction::OpenBookGame(game.id),
                    ));
                }

                let total_pages = (state.total_games.max(1) + state.page_size.max(1) - 1)
                    / state.page_size.max(1);
                let can_prev = state.page > 1;
                let can_next = state.page < total_pages;
                let prev_el = div()
                    .id("book-page-prev")
                    .px(px(metrics.spacing.xs))
                    .py(px(2.0))
                    .child(label(
                        "‹",
                        TextRole::Body,
                        scale,
                        if can_prev { tokens.ink } else { tokens.ink_subtle },
                    ));
                let prev_btn = if can_prev {
                    wire_click(prev_el.cursor_pointer(), &on_action, BoardPanelAction::BookPrevPage)
                } else {
                    prev_el.opacity(0.45)
                };
                let next_el = div()
                    .id("book-page-next")
                    .px(px(metrics.spacing.xs))
                    .py(px(2.0))
                    .child(label(
                        "›",
                        TextRole::Body,
                        scale,
                        if can_next { tokens.ink } else { tokens.ink_subtle },
                    ));
                let next_btn = if can_next {
                    wire_click(next_el.cursor_pointer(), &on_action, BoardPanelAction::BookNextPage)
                } else {
                    next_el.opacity(0.45)
                };
                let pager = gpui_ui::h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .pt(px(metrics.spacing.xxs))
                    .border_t_1()
                    .border_color(rgba(tokens.border_subtle))
                    .child(prev_btn)
                    .child(label(
                        format!("{} / {total_pages}", state.page.min(total_pages)),
                        TextRole::Caption,
                        scale,
                        tokens.ink_muted,
                    ))
                    .child(next_btn);

                gpui_ui::v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(rows)
                    .child(pager)
            }
        }
        OpeningsBookSubTab::Options => gpui_ui::v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(mono_row(
                tokens,
                metrics,
                t("Board.Database.Local"),
                state
                    .reference_db_name
                    .clone()
                    .unwrap_or_else(|| t("Common.Unknown")),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Board.Database.Games"),
                state.total_games.to_string(),
                scale,
            )),
    };

    gpui_ui::v_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(source_bar)
        .child(sub_tabs)
        .child(content)
}

// ---------------------------------------------------------------------------
// 6. AnnotationPanel (v0.3.3 `AnnotationPanel.tsx`, `AnnotationEditor.tsx`)
// ---------------------------------------------------------------------------

/// Editor mode for the annotation comment box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnnotationEditorMode {
    #[default]
    Rich,
    Source,
}

/// State for the move annotation panel.
#[derive(Clone, Debug, Default)]
pub struct AnnotationPanelState {
    pub active_glyphs: Vec<String>,
    pub show_more_symbols: bool,
    pub comment: String,
    pub editor_mode: AnnotationEditorMode,
}

fn glyph_color(glyph: &str, tokens: &ThemeTokens) -> Color {
    match glyph {
        "!!" => Color::rgb(27, 172, 166),
        "!" => Color::rgb(64, 192, 87),
        "!?" => Color::rgb(51, 154, 240),
        "?!" => Color::rgb(250, 176, 5),
        "?" => Color::rgb(253, 126, 20),
        "??" => Color::rgb(250, 82, 82),
        _ => tokens.accent,
    }
}

/// Renders the AnnotationPanel with BASIC glyph row, expandable ADVANTAGE &
/// EXTRA glyph rows, and comment editor area with formatting toggle & clear/save.
pub fn render_annotation_panel(
    state: &AnnotationPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let glyph_row = |prefix: &'static str, glyphs: &[&'static str]| {
        let mut row = gpui_ui::h_flex()
            .w_full()
            .flex_none()
            .flex_wrap()
            .gap(px(metrics.spacing.xxs));
        for &g in glyphs {
            let active = state.active_glyphs.iter().any(|a| a == g);
            let accent = glyph_color(g, tokens);
            let el = div()
                .id(SharedString::from(format!("ann-glyph-{prefix}-{g}")))
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xxs))
                .rounded(px(tokens.radii.sm))
                .cursor_pointer()
                .border_aero(if active { accent } else { tokens.border })
                .bg_aero(if active { accent } else { tokens.surface })
                .child(
                    label(
                        g,
                        TextRole::Body,
                        scale,
                        if active {
                            Color::rgb(255, 255, 255)
                        } else {
                            tokens.ink
                        },
                    )
                    .font_weight(FontWeight::SEMIBOLD),
                );
            row = row.child(wire_click(
                el,
                &on_action,
                BoardPanelAction::ToggleNagGlyph(g.to_owned()),
            ));
        }
        row
    };

    let expand_btn = wire_click(
        div()
            .id("ann-toggle-more")
            .w_full()
            .flex_none()
            .flex()
            .justify_center()
            .py(px(2.0))
            .cursor_pointer()
            .border_t_1()
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(label(
                if state.show_more_symbols { "▲" } else { "▼" },
                TextRole::Caption,
                scale,
                tokens.ink_muted,
            )),
        &on_action,
        BoardPanelAction::ToggleMoreGlyphs,
    );

    let mut root = gpui_ui::v_flex()
        .id("annotation-panel-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll()
        .child(glyph_row("basic", BASIC_GLYPHS))
        .child(expand_btn);

    if state.show_more_symbols {
        root = root
            .child(glyph_row("adv", ADVANTAGE_GLYPHS))
            .child(glyph_row("ext", EXTRA_GLYPHS));
    }

    let mode_label = match state.editor_mode {
        AnnotationEditorMode::Rich => t("Common.View"),
        AnnotationEditorMode::Source => t("Common.Edit"),
    };
    let editor_toolbar = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .child(wire_click(
            gpui_ui::adaptive_button("ann-mode-toggle", mode_label, ButtonVariant::Subtle, tokens, metrics),
            &on_action,
            BoardPanelAction::ToggleAnnotationEditorMode,
        ))
        .child(
            gpui_ui::h_flex()
                .gap(px(metrics.spacing.xxs))
                .child(wire_click(
                    gpui_ui::adaptive_button("ann-clear", t("Common.Reset"), ButtonVariant::Default, tokens, metrics),
                    &on_action,
                    BoardPanelAction::ClearComment,
                ))
                .child(wire_click(
                    gpui_ui::adaptive_button("ann-save", t("Common.Save"), ButtonVariant::Filled, tokens, metrics),
                    &on_action,
                    BoardPanelAction::SaveComment,
                )),
        );

    let mut comment_body = div()
        .flex_1()
        .min_h(px(metrics.controls.button_height() * 3.0))
        .w_full()
        .p(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border)
        .bg_aero(tokens.input)
        .child(if state.comment.is_empty() {
            label(t("Board.Annotate.WriteHere"), TextRole::Body, scale, tokens.ink_subtle)
        } else {
            label(state.comment.clone(), TextRole::Body, scale, tokens.ink)
        });
    if state.editor_mode == AnnotationEditorMode::Source {
        comment_body = comment_body.font_mono();
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(root.child(editor_toolbar).child(comment_body))
}

// ---------------------------------------------------------------------------
// 7. InfoPanel (v0.3.3 `InfoPanel.tsx`, `GameInfo.tsx`, `FenInput.tsx`, `PgnInput.tsx`)
// ---------------------------------------------------------------------------

/// Checkboxes controlling which PGN features are included on export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PgnExportOption {
    Comments,
    Glyphs,
    Variations,
    ExtraMarkups,
}

/// State for the InfoPanel displaying headers, FEN, PGN export controls, and tree stats.
#[derive(Clone, Debug)]
pub struct InfoPanelState {
    pub white: String,
    pub black: String,
    pub white_elo: Option<u32>,
    pub black_elo: Option<u32>,
    pub result: String,
    pub event: String,
    pub round: String,
    pub site: String,
    pub date: String,
    pub variant: Variant,
    pub fen: String,
    pub pgn_text: String,
    pub include_comments: bool,
    pub include_glyphs: bool,
    pub include_variations: bool,
    pub include_extra_markups: bool,
    pub fen_copied: bool,
    pub pgn_copied: bool,
    pub pgn_dirty: bool,
    pub variation_count: usize,
    pub max_depth: usize,
    pub total_moves: usize,
}

impl Default for InfoPanelState {
    fn default() -> Self {
        Self {
            white: String::new(),
            black: String::new(),
            white_elo: None,
            black_elo: None,
            result: "*".to_owned(),
            event: String::new(),
            round: String::new(),
            site: String::new(),
            date: String::new(),
            variant: Variant::Standard,
            fen: Variant::Standard.start_fen(),
            pgn_text: String::new(),
            include_comments: true,
            include_glyphs: true,
            include_variations: true,
            include_extra_markups: true,
            fen_copied: false,
            pgn_copied: false,
            pgn_dirty: false,
            variation_count: 0,
            max_depth: 0,
            total_moves: 0,
        }
    }
}

fn tree_stats(tree: &GameTree) -> (usize, usize, usize) {
    let mut stack = vec![(GameTree::ROOT, 0usize)];
    let mut variations = 0usize;
    let mut max_depth = 0usize;
    let mut total_moves = 0usize;
    while let Some((id, depth)) = stack.pop() {
        let node = tree.node(id);
        if node.children.len() > 1 {
            variations += node.children.len() - 1;
        }
        if depth > max_depth {
            max_depth = depth;
        }
        for &child in &node.children {
            total_moves += 1;
            stack.push((child, depth + 1));
        }
    }
    (variations, max_depth, total_moves)
}

impl InfoPanelState {
    /// Apply a board-panel action to info state. Returns true when handled.
    pub fn apply_action(&mut self, action: &BoardPanelAction) -> bool {
        match action {
            BoardPanelAction::SetHeaderField { key, value } => {
                match *key {
                    "White" => self.white = value.clone(),
                    "Black" => self.black = value.clone(),
                    "Event" => self.event = value.clone(),
                    "Site" => self.site = value.clone(),
                    "Date" => self.date = value.clone(),
                    "Round" => self.round = value.clone(),
                    "Result" => self.result = value.clone(),
                    _ => {}
                }
                true
            }
            BoardPanelAction::SetResult(r) => { self.result = r.clone(); true }
            BoardPanelAction::SetVariant(v) => { self.variant = *v; true }
            BoardPanelAction::SetFen(fen) => { self.fen = fen.clone(); self.pgn_dirty = true; true }
            BoardPanelAction::TogglePgnOption(opt) => {
                match opt {
                    PgnExportOption::Comments => self.include_comments = !self.include_comments,
                    PgnExportOption::Glyphs => self.include_glyphs = !self.include_glyphs,
                    PgnExportOption::Variations => self.include_variations = !self.include_variations,
                    PgnExportOption::ExtraMarkups => self.include_extra_markups = !self.include_extra_markups,
                }
                true
            }
            BoardPanelAction::CopyFen => { self.fen_copied = true; true }
            BoardPanelAction::CopyPgn => { self.pgn_copied = true; true }
            BoardPanelAction::UpdatePgn => { self.pgn_dirty = false; true }
            _ => false,
        }
    }

    pub fn from_model(model: &BoardWorkspaceModel) -> Self {
        let tree = &model.tree;
        let (variation_count, max_depth, total_moves) = tree_stats(tree);
        let parse_elo = |key: &str| {
            tree.header(key)
                .and_then(|s| s.parse::<u32>().ok())
        };
        Self {
            white: tree.header("White").unwrap_or_default().to_owned(),
            black: tree.header("Black").unwrap_or_default().to_owned(),
            white_elo: parse_elo("WhiteElo"),
            black_elo: parse_elo("BlackElo"),
            result: tree.header("Result").unwrap_or("*").to_owned(),
            event: tree.header("Event").unwrap_or_default().to_owned(),
            round: tree.header("Round").unwrap_or_default().to_owned(),
            site: tree.header("Site").unwrap_or_default().to_owned(),
            date: tree.header("Date").unwrap_or_default().to_owned(),
            variant: tree.variant,
            fen: model.current_fen(),
            pgn_text: String::new(),
            include_comments: true,
            include_glyphs: true,
            include_variations: true,
            include_extra_markups: true,
            fen_copied: false,
            pgn_copied: false,
            pgn_dirty: false,
            variation_count,
            max_depth,
            total_moves,
        }
    }
}

fn checkbox_pill(
    id: &'static str,
    text: String,
    checked: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: &Option<PanelActionHandler>,
    action: BoardPanelAction,
) -> gpui::Stateful<Div> {
    let el = gpui_ui::h_flex()
        .id(id)
        .gap(px(metrics.spacing.xxs))
        .px(px(metrics.spacing.xs))
        .py(px(2.0))
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .border_aero(if checked { tokens.accent } else { tokens.border })
        .bg_aero(if checked {
            tokens.accent_soft
        } else {
            tokens.surface
        })
        .child(label(
            if checked { "☑" } else { "☐" },
            TextRole::Caption,
            scale,
            if checked { tokens.accent } else { tokens.ink_subtle },
        ))
        .child(label(text, TextRole::Caption, scale, tokens.ink));
    wire_click(el, on_action, action)
}

/// Renders the InfoPanel with `GameInfo` header fields, variant selector,
/// `FenInput` Copy/Set controls, `PgnInput` checkboxes & Copy/Update, and tree stats.
pub fn render_info_panel(
    state: &InfoPanelState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let header_value = |val: &str, fallback_key: &'static str| {
        if val.is_empty() {
            t(fallback_key)
        } else {
            val.to_owned()
        }
    };
    let elo_str = |elo: Option<u32>| match elo {
        Some(0) => t("Appearance.Unrated"),
        Some(v) => v.to_string(),
        None => t("Appearance.UnknownElo"),
    };

    let game_info = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .p(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border)
        .bg_aero(tokens.surface_subtle)
        .child(mono_row(
            tokens,
            metrics,
            t("Fen.White"),
            format!("{} ({})", header_value(&state.white, "Common.Unknown"), elo_str(state.white_elo)),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Fen.Black"),
            format!("{} ({})", header_value(&state.black, "Common.Unknown"), elo_str(state.black_elo)),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Appearance.UnknownEvent"),
            header_value(&state.event, "Common.Unknown"),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Appearance.Round"),
            header_value(&state.round, "Common.Unknown"),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Appearance.UnknownSite"),
            header_value(&state.site, "Common.Unknown"),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Common.Date"),
            header_value(&state.date, "Common.Unknown"),
            scale,
        ));

    // Result selector strip.
    let mut result_strip = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xxs))
        .child(label(t("Board.Analysis.Result"), TextRole::Caption, scale, tokens.ink_muted));
    for r in ["1-0", "0-1", "1/2-1/2", "*"] {
        let active = state.result == r;
        let btn = div()
            .id(SharedString::from(format!("info-res-{r}")))
            .px(px(metrics.spacing.xs))
            .py(px(2.0))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .border_aero(if active { tokens.accent } else { tokens.border })
            .bg_aero(if active { tokens.accent_soft } else { tokens.surface })
            .child(label(r, TextRole::Caption, scale, if active { tokens.accent_ink } else { tokens.ink }));
        result_strip = result_strip.child(wire_click(
            btn,
            &on_action,
            BoardPanelAction::SetResult(r.to_owned()),
        ));
    }

    // Variant selector strip.
    let mut variant_strip = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xxs))
        .child(label(t("Board.Variant"), TextRole::Caption, scale, tokens.ink_muted));
    for &v in &Variant::ALL {
        let active = state.variant == v;
        let btn = div()
            .id(SharedString::from(format!("info-var-{}", v.key())))
            .px(px(metrics.spacing.xs))
            .py(px(2.0))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .border_aero(if active { tokens.accent } else { tokens.border })
            .bg_aero(if active { tokens.accent_soft } else { tokens.surface })
            .child(label(v.label(), TextRole::Caption, scale, if active { tokens.accent_ink } else { tokens.ink_muted }));
        variant_strip = variant_strip.child(wire_click(
            btn,
            &on_action,
            BoardPanelAction::SetVariant(v),
        ));
    }

    // FEN section with Copy / Set buttons.
    let fen_section = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(section_title(t("Board.EnterFen"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xxs))
                        .child(wire_click(
                            gpui_ui::adaptive_button(
                                "info-fen-copy",
                                if state.fen_copied { t("Common.Copied") } else { t("Menu.Edit.Copy") },
                                ButtonVariant::Light,
                                tokens,
                                metrics,
                            ),
                            &on_action,
                            BoardPanelAction::CopyFen,
                        ))
                        .child(wire_click(
                            gpui_ui::adaptive_button(
                                "info-fen-set",
                                t("Common.Save"),
                                ButtonVariant::Default,
                                tokens,
                                metrics,
                            ),
                            &on_action,
                            BoardPanelAction::SetFen(state.fen.clone()),
                        )),
                ),
        )
        .child(
            div()
                .w_full()
                .px(px(metrics.spacing.xs))
                .py(px(metrics.spacing.xxs))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(tokens.input)
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .text_aero(tokens.ink)
                .truncate()
                .child(state.fen.clone()),
        );

    // PGN section with checkboxes & Copy / Update.
    let pgn_checks = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xxs))
        .child(checkbox_pill(
            "pgn-opt-comments",
            t("PgnInput.Comments"),
            state.include_comments,
            tokens,
            metrics,
            scale,
            &on_action,
            BoardPanelAction::TogglePgnOption(PgnExportOption::Comments),
        ))
        .child(checkbox_pill(
            "pgn-opt-glyphs",
            t("PgnInput.Glyphs"),
            state.include_glyphs,
            tokens,
            metrics,
            scale,
            &on_action,
            BoardPanelAction::TogglePgnOption(PgnExportOption::Glyphs),
        ))
        .child(checkbox_pill(
            "pgn-opt-vars",
            t("PgnInput.Variations"),
            state.include_variations,
            tokens,
            metrics,
            scale,
            &on_action,
            BoardPanelAction::TogglePgnOption(PgnExportOption::Variations),
        ))
        .child(checkbox_pill(
            "pgn-opt-extra",
            t("PgnInput.ExtraMarkups"),
            state.include_extra_markups,
            tokens,
            metrics,
            scale,
            &on_action,
            BoardPanelAction::TogglePgnOption(PgnExportOption::ExtraMarkups),
        ));

    let pgn_section = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(section_title(t("Common.PGNFile"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xxs))
                        .child(wire_click(
                            gpui_ui::adaptive_button(
                                "info-pgn-copy",
                                if state.pgn_copied {
                                    t("Common.Copied")
                                } else {
                                    t("PgnInput.CopyPGN")
                                },
                                ButtonVariant::Light,
                                tokens,
                                metrics,
                            ),
                            &on_action,
                            BoardPanelAction::CopyPgn,
                        ))
                        .child(wire_click(
                            gpui_ui::adaptive_button(
                                "info-pgn-update",
                                t("PgnInput.Update"),
                                if state.pgn_dirty {
                                    ButtonVariant::Filled
                                } else {
                                    ButtonVariant::Default
                                },
                                tokens,
                                metrics,
                            ),
                            &on_action,
                            BoardPanelAction::UpdatePgn,
                        )),
                ),
        )
        .child(pgn_checks);

    // Tree stats row.
    let stats_row = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .gap(px(metrics.spacing.xs))
        .pt(px(metrics.spacing.xs))
        .border_t_1()
        .border_color(rgba(tokens.border))
        .child(mono_row(
            tokens,
            metrics,
            t("Board.Practice.Variations"),
            state.variation_count.to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("PgnInput.MaxDepth"),
            state.max_depth.to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("PgnInput.TotalMoves"),
            state.total_moves.to_string(),
            scale,
        ));

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(
            gpui_ui::v_flex()
                .id("info-panel-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .overflow_y_scroll()
                .child(game_info)
                .child(result_strip)
                .child(variant_strip)
                .child(fen_section)
                .child(pgn_section)
                .child(stats_row),
        )
}

// ---------------------------------------------------------------------------
// 8. EditingCard & PiecesGrid (v0.3.3 `EditingCard.tsx`, `PiecesGrid.tsx`)
// ---------------------------------------------------------------------------

/// A piece selected for placement in the 6×2 `PiecesGrid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditPiece {
    pub color: ChessColor,
    pub role: Role,
}

/// State for the position editor card.
#[derive(Clone, Debug)]
pub struct EditingCardState {
    pub fen: String,
    pub variant: Variant,
    pub side_to_move: ChessColor,
    pub white_oo: bool,
    pub white_ooo: bool,
    pub black_oo: bool,
    pub black_ooo: bool,
    pub selected_piece: Option<EditPiece>,
}

impl Default for EditingCardState {
    fn default() -> Self {
        Self {
            fen: Variant::Standard.start_fen(),
            variant: Variant::Standard,
            side_to_move: ChessColor::White,
            white_oo: true,
            white_ooo: true,
            black_oo: true,
            black_ooo: true,
            selected_piece: None,
        }
    }
}

impl EditingCardState {
    /// Apply a board-panel action to editing state. Returns true when the action was handled.
    pub fn apply_action(&mut self, action: &BoardPanelAction) -> bool {
        match action {
            BoardPanelAction::SetFen(fen) => {
                self.fen = fen.clone();
                self.sync_from_fen();
                true
            }
            BoardPanelAction::FenStart => {
                self.fen = self.variant.start_fen();
                self.sync_from_fen();
                true
            }
            BoardPanelAction::FenEmpty => {
                self.fen = "8/8/8/8/8/8/8/8 w - - 0 1".to_owned();
                self.sync_from_fen();
                true
            }
            BoardPanelAction::ToggleSideToMove => {
                self.side_to_move = self.side_to_move.other();
                let mut parts: Vec<String> = self.fen.split_whitespace().map(str::to_owned).collect();
                if parts.len() >= 2 {
                    parts[1] = if parts[1] == "w" { "b".to_owned() } else { "w".to_owned() };
                    self.fen = parts.join(" ");
                }
                true
            }
            BoardPanelAction::ToggleCastling { white, kingside } => {
                let mut parts: Vec<String> = self.fen.split_whitespace().map(str::to_owned).collect();
                if parts.len() < 3 { return false; }
                let ch = match (white, kingside) { (true,true)=>'K',(true,false)=>'Q',(false,true)=>'k',(false,false)=>'q' };
                let mut rights: Vec<char> = if parts[2] == "-" { vec![] } else { parts[2].chars().collect() };
                let now_on = if let Some(pos) = rights.iter().position(|c| *c == ch) { rights.remove(pos); false } else { rights.push(ch); true };
                let order = ['K','Q','k','q'];
                rights.sort_by_key(|c| order.iter().position(|o| o == c).unwrap_or(9));
                parts[2] = if rights.is_empty() { "-".to_owned() } else { rights.into_iter().collect() };
                self.fen = parts.join(" ");
                match (white, kingside) {
                    (true, true) => self.white_oo = now_on,
                    (true, false) => self.white_ooo = now_on,
                    (false, true) => self.black_oo = now_on,
                    (false, false) => self.black_ooo = now_on,
                }
                true
            }
            BoardPanelAction::SetVariant(v) => {
                self.variant = *v;
                self.fen = v.start_fen();
                self.sync_from_fen();
                true
            }
            BoardPanelAction::SelectEditPiece(piece) => { self.selected_piece = *piece; true }
            BoardPanelAction::CloseEditingCard => { self.selected_piece = None; true }
            _ => false,
        }
    }

    fn sync_from_fen(&mut self) {
        let parts: Vec<&str> = self.fen.split_whitespace().collect();
        self.side_to_move = if parts.get(1) == Some(&"b") {
            ChessColor::Black
        } else {
            ChessColor::White
        };
        let castling = parts.get(2).copied().unwrap_or("-");
        self.white_oo = castling.contains('K');
        self.white_ooo = castling.contains('Q');
        self.black_oo = castling.contains('k');
        self.black_ooo = castling.contains('q');
    }

    pub fn from_model(model: &BoardWorkspaceModel) -> Self {
        let fen = model.current_fen();
        let parts: Vec<&str> = fen.split_whitespace().collect();
        let side_to_move = if parts.get(1) == Some(&"b") {
            ChessColor::Black
        } else {
            ChessColor::White
        };
        let castling = parts.get(2).copied().unwrap_or("-");
        let white_oo = castling.contains('K');
        let white_ooo = castling.contains('Q');
        let black_oo = castling.contains('k');
        let black_ooo = castling.contains('q');
        Self {
            fen,
            variant: model.tree.variant,
            side_to_move,
            white_oo,
            white_ooo,
            black_oo,
            black_ooo,
            selected_piece: None,
        }
    }
}

fn piece_unicode(color: ChessColor, role: Role) -> &'static str {
    match (color, role) {
        (ChessColor::White, Role::Pawn) => "♙",
        (ChessColor::White, Role::Knight) => "♘",
        (ChessColor::White, Role::Bishop) => "♗",
        (ChessColor::White, Role::Rook) => "♖",
        (ChessColor::White, Role::Queen) => "♕",
        (ChessColor::White, Role::King) => "♔",
        (ChessColor::Black, Role::Pawn) => "♟",
        (ChessColor::Black, Role::Knight) => "♞",
        (ChessColor::Black, Role::Bishop) => "♝",
        (ChessColor::Black, Role::Rook) => "♜",
        (ChessColor::Black, Role::Queen) => "♛",
        (ChessColor::Black, Role::King) => "♚",
    }
}

/// Renders the position EditingCard with FEN bar, `Start`/`Empty` buttons,
/// side-to-move toggle, castling checkboxes (`O-O`, `O-O-O`), variant selector,
/// and 6×2 interactive `PiecesGrid`.
pub fn render_editing_card(
    state: &EditingCardState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: Option<PanelActionHandler>,
) -> Div {
    let header = gpui_ui::h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .pb(px(metrics.spacing.xs))
        .border_b_1()
        .border_color(rgba(tokens.border))
        .child(section_title(t("Board.EnterFen"), tokens, scale))
        .child(wire_click(
            gpui_ui::adaptive_button(
                "edit-card-close",
                "×",
                ButtonVariant::Subtle,
                tokens,
                metrics,
            ),
            &on_action,
            BoardPanelAction::CloseEditingCard,
        ));

    let fen_bar = div()
        .w_full()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border)
        .bg_aero(tokens.input)
        .font_mono()
        .text_role(TextRole::Compact, scale)
        .text_aero(tokens.ink)
        .truncate()
        .child(state.fen.clone());

    let stm_label = match state.side_to_move {
        ChessColor::White => t("Fen.WhiteToMove"),
        ChessColor::Black => t("Fen.BlackToMove"),
    };

    let quick_btns = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(wire_click(
            gpui_ui::adaptive_button(
                "edit-fen-start",
                t("Fen.Start"),
                ButtonVariant::Default,
                tokens,
                metrics,
            ),
            &on_action,
            BoardPanelAction::FenStart,
        ))
        .child(wire_click(
            gpui_ui::adaptive_button(
                "edit-fen-empty",
                t("Fen.Empty"),
                ButtonVariant::Default,
                tokens,
                metrics,
            ),
            &on_action,
            BoardPanelAction::FenEmpty,
        ))
        .child(wire_click(
            gpui_ui::adaptive_button(
                "edit-stm-toggle",
                stm_label,
                ButtonVariant::Light,
                tokens,
                metrics,
            ),
            &on_action,
            BoardPanelAction::ToggleSideToMove,
        ));

    let castling = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .gap(px(metrics.spacing.sm))
        .child(
            gpui_ui::h_flex()
                .gap(px(metrics.spacing.xxs))
                .child(label(t("Fen.White"), TextRole::Caption, scale, tokens.ink_muted))
                .child(checkbox_pill(
                    "edit-castle-wk",
                    "O-O".to_owned(),
                    state.white_oo,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleCastling { white: true, kingside: true },
                ))
                .child(checkbox_pill(
                    "edit-castle-wq",
                    "O-O-O".to_owned(),
                    state.white_ooo,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleCastling { white: true, kingside: false },
                )),
        )
        .child(
            gpui_ui::h_flex()
                .gap(px(metrics.spacing.xxs))
                .child(label(t("Fen.Black"), TextRole::Caption, scale, tokens.ink_muted))
                .child(checkbox_pill(
                    "edit-castle-bk",
                    "O-O".to_owned(),
                    state.black_oo,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleCastling { white: false, kingside: true },
                ))
                .child(checkbox_pill(
                    "edit-castle-bq",
                    "O-O-O".to_owned(),
                    state.black_ooo,
                    tokens,
                    metrics,
                    scale,
                    &on_action,
                    BoardPanelAction::ToggleCastling { white: false, kingside: false },
                )),
        );

    // Variant selector strip.
    let mut variant_strip = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xxs))
        .child(label(t("Board.Variant"), TextRole::Caption, scale, tokens.ink_muted));
    for &v in &Variant::ALL {
        let active = state.variant == v;
        let btn = div()
            .id(SharedString::from(format!("edit-var-{}", v.key())))
            .px(px(metrics.spacing.xs))
            .py(px(2.0))
            .rounded(px(tokens.radii.sm))
            .cursor_pointer()
            .border_aero(if active { tokens.accent } else { tokens.border })
            .bg_aero(if active { tokens.accent_soft } else { tokens.surface })
            .child(label(
                v.label(),
                TextRole::Caption,
                scale,
                if active { tokens.accent_ink } else { tokens.ink_muted },
            ));
        variant_strip = variant_strip.child(wire_click(
            btn,
            &on_action,
            BoardPanelAction::SetVariant(v),
        ));
    }

    // Variant helper note matching v0.3.3 `EditingCard.tsx` for Crazyhouse & Three-check.
    let variant_note = match state.variant {
        Variant::Crazyhouse => Some(t("Variant.Crazyhouse.Summary")),
        Variant::ThreeCheck => Some(t("Variant.ThreeCheck.Summary")),
        _ => None,
    };

    // 6×2 interactive PiecesGrid.
    let roles = [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ];
    let mut grid = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .pt(px(metrics.spacing.sm))
        .border_t_1()
        .border_color(rgba(tokens.border));

    let piece_hover_bg = rgba(tokens.accent_soft);
    let piece_hover_border = rgba(tokens.accent);
    for color in [ChessColor::White, ChessColor::Black] {
        let mut row = gpui_ui::h_flex()
            .w_full()
            .justify_between()
            .gap(px(metrics.spacing.xs));
        for role in roles {
            let piece = EditPiece { color, role };
            let is_selected = state.selected_piece == Some(piece);
            let next_selection = if is_selected { None } else { Some(piece) };
            let cell = div()
                .id(SharedString::from(format!(
                    "edit-piece-{}-{role:?}",
                    if color == ChessColor::White { "w" } else { "b" }
                )))
                .flex_1()
                .h(px(metrics.controls.button_height() * 1.15))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(tokens.radii.sm))
                .cursor_pointer()
                .border_aero(if is_selected {
                    tokens.accent
                } else {
                    tokens.border
                })
                .bg_aero(if is_selected {
                    tokens.accent_soft
                } else {
                    tokens.surface_subtle
                })
                .when(!is_selected, |el| {
                    el.hover(move |s| s.bg(piece_hover_bg).border_color(piece_hover_border))
                })
                .child(
                    label(
                        piece_unicode(color, role),
                        TextRole::Title,
                        scale,
                        tokens.ink,
                    ),
                );
            row = row.child(wire_click(
                cell,
                &on_action,
                BoardPanelAction::SelectEditPiece(next_selection),
            ));
        }
        grid = grid.child(row);
    }

    let mut card_div = card(tokens, metrics)
        .w_full()
        .min_w_0()
        .p(px(metrics.spacing.sm))
        .gap(px(metrics.spacing.sm))
        .child(header)
        .child(fen_bar)
        .child(quick_btns)
        .child(castling)
        .child(variant_strip);

    if let Some(note) = variant_note {
        card_div = card_div.child(muted(note, tokens, scale));
    }

    card_div.child(grid)
}
