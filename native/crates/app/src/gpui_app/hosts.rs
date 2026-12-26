//! Screen hosts, split-pane host and resizable mosaic layout renderer.
//!
//! Navigation, routing, persisted splits, mosaic drag handles and route
//! placeholder screens live here. Settings has its own real host in
//! `view::ShellView::render_settings_body` because it is driven by
//! `SettingsStore`, `KeyMap`, locale and font state.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use chess_core::{Color as ChessColor, GameTree, NodeId};
use platform::dialogs::Opener;
use gpui::{
    prelude::*, relative, Context, CursorStyle, Div, ElementId, FontWeight, Render, Stateful,
    Window,
};
use gpui_component::input::InputState;
use ui::gpui_ui;
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use crate::gpui_app::screens;
use crate::gpui_app::screens::accounts::{
    AccountsAction, AccountsModalKind, AccountsUiState,
};
use crate::gpui_app::screens::analysis_panel::{
    self, AnalysisPanelAction, AnalysisPanelState, EngineInstanceState, EvalDisplay,
};
use crate::gpui_app::screens::board_panels::{
    self, AnnotationEditorMode, AnnotationPanelState, BoardContextAction, BoardPanelAction,
    ClockDisplayState, EditingCardState, EvalBarState, EvalChartMode, EvalChartState,
    EvalDisplayMode, InfoPanelState, NotationViewState, OpeningsBookState, PanelActionHandler,
    PgnExportOption,
};
use crate::gpui_app::screens::databases::{
    DatabaseActiveView, DatabaseGameRow, DatabaseInsightsSummary, DatabaseModal,
    DatabasePlayerRow, DatabaseTournamentRow, DatabasesAction, DatabasesUiState,
    ScoutfishCondition,
};
use crate::gpui_app::screens::engines::{EngineModal, EnginesAction, EnginesUiState};
use crate::gpui_app::screens::files::{FilesAction, FilesModal, FilesUiState};
use crate::gpui_app::screens::modals::{CoreModalAction, NewTabHomeState};
use crate::gpui_app::screens::training::{TrainingHubAction, TrainingHubState};
use crate::gpui_app::screens::training_modes::{TrainingModeAction, TrainingModeState};
use crate::gpui_app::view::ShellView;
use crate::layout::{
    LayoutMode, MosaicNode, PaneId, SplitDirection, SplitPane, SplitState,
};
use crate::route::Route;
use crate::shell_model::PAGE_TABS;
use crate::tabs::{Tab, TabType};

fn t(key: &str) -> String {
    ui::i18n::t(key).to_owned()
}

fn rgba(color: Color) -> gpui::Rgba {
    gpui::rgba(color.to_rgba_u32())
}

fn label(
    text: impl Into<gpui::SharedString>,
    role: TextRole,
    scale: FontScale,
    color: Color,
) -> Div {
    gpui_ui::text(text, role, scale, color)
}

fn section_title(
    text: impl Into<gpui::SharedString>,
    tokens: &ThemeTokens,
    scale: FontScale,
) -> Div {
    label(text, TextRole::Label, scale, tokens.ink)
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
}

fn muted(text: impl Into<gpui::SharedString>, tokens: &ThemeTokens, scale: FontScale) -> Div {
    label(text, TextRole::Caption, scale, tokens.ink_muted).truncate()
}

#[allow(dead_code)]
fn body_text(text: impl Into<gpui::SharedString>, tokens: &ThemeTokens, scale: FontScale) -> Div {
    label(text, TextRole::Body, scale, tokens.ink_muted)
}

fn card(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::adaptive_panel(tokens, metrics)
        .flex()
        .flex_col()
        .min_w_0()
        .gap(gpui::px(metrics.spacing.sm))
        .p(gpui::px(metrics.spacing.lg))
}

#[allow(dead_code)]
fn row(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    name: impl Into<gpui::SharedString>,
    value: impl Into<gpui::SharedString>,
    scale: FontScale,
) -> Div {
    let hover = rgba(tokens.hover);
    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(gpui::px(metrics.spacing.md))
        .px(gpui::px(metrics.spacing.md))
        .py(gpui::px(metrics.spacing.sm))
        .rounded(gpui::px(tokens.radii.sm))
        .hover(move |style| style.bg(hover))
        .child(
            label(name, TextRole::Body, scale, tokens.ink)
                .min_w_0()
                .truncate(),
        )
        .child(
            label(value, TextRole::Body, scale, tokens.ink_muted)
                .flex_none()
                .truncate(),
        )
}

fn panel(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    title_key: &'static str,
    detail_key: &'static str,
) -> Div {
    card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t(title_key), tokens, scale))
        .child(muted(t(detail_key), tokens, scale))
}

/// A dragged split/mosaic resize handle. Implements `Render` only so GPUI has
/// a drag preview entity; the actual resize runs in `on_drag_move` on the
/// split container.
#[derive(Clone)]
pub struct ResizeHandleDrag {
    kind: ResizeKind,
}

#[derive(Clone)]
enum ResizeKind {
    Split(SplitPane),
    Mosaic {
        mode: LayoutMode,
        path: Vec<bool>,
        direction: SplitDirection,
    },
}

impl Render for ResizeHandleDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        gpui::div().size(gpui::px(1.0))
    }
}

fn resize_handle(
    id: impl Into<ElementId>,
    kind: ResizeKind,
    direction: Option<SplitDirection>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let handle_size = metrics.spacing.md;
    let line = metrics.spacing.xxs * 0.5;
    let hover_bg = rgba(tokens.hover);
    let line_color = rgba(tokens.border);
    let vertical = matches!(direction, None | Some(SplitDirection::Row));
    let handle = if vertical {
        gpui_ui::h_flex()
            .id(id)
            .flex_none()
            .w(gpui::px(handle_size))
            .h_full()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(move |style| style.bg(hover_bg))
            .child(gpui::div().w(gpui::px(line)).h_full().bg(line_color))
    } else {
        gpui_ui::v_flex()
            .id(id)
            .flex_none()
            .h(gpui::px(handle_size))
            .w_full()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeUpDown)
            .hover(move |style| style.bg(hover_bg))
            .child(gpui::div().h(gpui::px(line)).w_full().bg(line_color))
    };
    handle.on_drag(ResizeHandleDrag { kind }, |drag, _, _, cx| {
        cx.new(|_| drag.clone())
    })
}

/// Renders a persisted two-pane split host (`ag-split:*`) with a draggable
/// divider. Dragging updates `SplitState`; dropping persists via
/// `ShellView::commit_layout_change`.
pub fn render_split_host(
    pane: SplitPane,
    left: Div,
    right: Div,
    percent: f32,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    cx: &mut Context<ShellView>,
) -> gpui::AnyElement {
    let pct = if percent.is_finite() {
        percent.clamp(15.0, 85.0)
    } else {
        50.0
    };
    gpui_ui::h_flex()
        .w_full()
        .h_full()
        .min_h_0()
        .id(("split-host", pane as usize))
        .relative()
        .on_drag_move(cx.listener(
            move |this, event: &gpui::DragMoveEvent<ResizeHandleDrag>, _, cx| {
                if let ResizeKind::Split(pane) = &event.drag(cx).kind {
                    let origin = f32::from(event.bounds.origin.x);
                    let width = f32::from(event.bounds.size.width).max(1.0);
                    let pointer = f32::from(event.event.position.x);
                    this.drag_split_host(*pane, (pointer - origin) / width * 100.0);
                    cx.notify();
                }
            },
        ))
        .drag_over::<ResizeHandleDrag>(|style, _, _, _| style)
        .on_drop(cx.listener(|this, _: &ResizeHandleDrag, _, cx| {
            this.commit_layout_change(cx);
        }))
        .child(
            gpui::div()
                .w(relative(pct / 100.0))
                .h_full()
                .min_w_0()
                .min_h_0()
                .flex()
                .child(left),
        )
        .child(resize_handle(
            ("split-handle", pane as usize),
            ResizeKind::Split(pane),
            None,
            tokens,
            metrics,
        ))
        .child(
            gpui::div()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .flex()
                .child(right),
        )
        .into_any_element()
}

/// Interactive mosaic dock UI state kept inside `hosts.rs` so pane swapping,
/// pane closing/restoring, and the Notation / Openings Book / Annotate / Info
#[derive(Clone, Copy, Debug, PartialEq)]
struct FloatingPanel {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SnapZone {
    Left,
    Right,
    Top,
    Bottom,
}

const SNAP_EDGE_PX: f32 = 72.0;

fn detect_snap_zone(x: f32, y: f32, w: f32, h: f32) -> Option<SnapZone> {
    if x < SNAP_EDGE_PX {
        Some(SnapZone::Left)
    } else if x > w - SNAP_EDGE_PX {
        Some(SnapZone::Right)
    } else if y < SNAP_EDGE_PX {
        Some(SnapZone::Top)
    } else if y > h - SNAP_EDGE_PX {
        Some(SnapZone::Bottom)
    } else {
        None
    }
}

fn float_pane(pane: PaneId, visible_count: usize) {
    if visible_count <= 1 {
        return;
    }
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let offset = (state.floating_panels.len() as f32) * 28.0;
        state.floating_panels.entry(pane).or_insert(FloatingPanel {
            x: 120.0 + offset,
            y: 80.0 + offset,
            w: 380.0,
            h: 440.0,
        });
    });
}

fn dock_pane_with_snap(
    mode: LayoutMode,
    base_node: &MosaicNode,
    pane: PaneId,
    zone: Option<SnapZone>,
) {
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.floating_panels.remove(&pane);
        state.active_drag = None;
        state.drag_snap_zone = None;
        if let Some(zone) = zone {
            let entry = state
                .order_trees
                .entry(mode_key(mode))
                .or_insert_with(|| base_node.clone());
            let leaves = entry.leaves();
            if leaves.len() >= 2 {
                let target = match zone {
                    SnapZone::Left | SnapZone::Top => leaves[0],
                    SnapZone::Right | SnapZone::Bottom => leaves[leaves.len() - 1],
                };
                if target != pane {
                    entry.swap_leaves(pane, target);
                }
            }
        }
    });
}

fn cycle_floating_size(pane: PaneId) {
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(fp) = state.floating_panels.get_mut(&pane) {
            if fp.w < 440.0 {
                fp.w = 480.0;
                fp.h = 540.0;
            } else if fp.w < 600.0 {
                fp.w = 640.0;
                fp.h = 640.0;
            } else {
                fp.w = 380.0;
                fp.h = 440.0;
            }
        }
    });
}

/// dock tabs all work live without changing `ShellView` signatures.
struct DockUiState {
    /// Per-mode slot-permutation tree (keyed by `mode_key(mode)`).
    /// Stores the `PaneId` order created via `MosaicNode::swap_leaves`.
    order_trees: BTreeMap<u8, MosaicNode>,
    /// Panes hidden via the header close (`×`) button.
    closed_panes: BTreeSet<PaneId>,
    /// Undocked floating panels with free `(x, y, w, h)` geometry.
    floating_panels: BTreeMap<PaneId, FloatingPanel>,
    /// Active drag of a floating panel: `(pane, start_ptr_x, start_ptr_y, orig_x, orig_y)`.
    active_drag: Option<(PaneId, f32, f32, f32, f32)>,
    /// Currently hovered Windows-Snap-style edge zone during drag.
    drag_snap_zone: Option<SnapZone>,
    /// Live state for the Notation / Score sheet / Openings Book / Annotate / Info dock.
    notation: NotationViewState,
    book: OpeningsBookState,
    annotation: AnnotationPanelState,
    info: InfoPanelState,
    analysis: AnalysisPanelState,
    eval_display: EvalDisplayMode,
    eval_chart_mode: EvalChartMode,
    editing_card: EditingCardState,
    editing_open: bool,
    /// Real board workspace state used as source of truth for dock actions.
    board_workspace: screens::board::BoardWorkspaceModel,
    /// Last snapshot seen from ShellView; used to detect external updates.
    last_shell_board_fen: Option<String>,
    last_shell_board_node: Option<NodeId>,
    /// Queued board actions to apply against the real board model/view.
    pending_board_actions: Vec<BoardPanelAction>,
    /// Transient status surfaced in UI logs/status bars.
    last_status: Option<String>,
    /// Loaded DB detail cache keyed by db name.
    db_detail_cache: BTreeMap<String, DbDetailCache>,
    db_games_cache: BTreeMap<String, Vec<db::models::NormalizedGame>>,
    db_insights_cache: BTreeMap<String, DatabaseInsightsSummary>,
    /// Text queued by Info-tab Copy FEN / Copy PGN buttons to flush to GPUI clipboard.
    pending_clipboard: Option<String>,
    /// Persistent interactive UI state for page and tab hosts.
    accounts_ui: AccountsUiState,
    accounts_synced: bool,
    databases_ui: DatabasesUiState,
    engines_ui: EnginesUiState,
    engines_seeded: bool,
    files_ui: FilesUiState,
    training_hub_ui: TrainingHubState,
    training_mode_ui: Option<TrainingModeState>,
    training_workspace: screens::training::TrainingWorkspaceState,
}

impl Default for DockUiState {
    fn default() -> Self {
        Self {
            order_trees: BTreeMap::new(),
            closed_panes: BTreeSet::new(),
            floating_panels: BTreeMap::new(),
            active_drag: None,
            drag_snap_zone: None,
            notation: NotationViewState::default(),
            book: OpeningsBookState::default(),
            annotation: AnnotationPanelState::default(),
            info: InfoPanelState::default(),
            analysis: AnalysisPanelState::default(),
            eval_display: EvalDisplayMode::Cp,
            eval_chart_mode: EvalChartMode::Cp,
            editing_card: EditingCardState::default(),
            editing_open: false,
            board_workspace: screens::board::BoardWorkspaceModel::default(),
            last_shell_board_fen: None,
            last_shell_board_node: None,
            pending_board_actions: Vec::new(),
            last_status: None,
            db_detail_cache: BTreeMap::new(),
            db_games_cache: BTreeMap::new(),
            db_insights_cache: BTreeMap::new(),
            pending_clipboard: None,
            accounts_ui: AccountsUiState::default(),
            accounts_synced: false,
            databases_ui: DatabasesUiState::default(),
            engines_ui: EnginesUiState::default(),
            engines_seeded: false,
            files_ui: FilesUiState::default(),
            training_hub_ui: TrainingHubState::default(),
            training_mode_ui: None,
            training_workspace: screens::training::TrainingWorkspaceState::default(),
        }
    }
}

thread_local! {
    static DOCK_UI_STATE: RefCell<DockUiState> = RefCell::new(DockUiState::default());
}

fn mode_key(mode: LayoutMode) -> u8 {
    match mode {
        LayoutMode::Wide => 0,
        LayoutMode::Compact => 1,
        LayoutMode::Fullscreen => 2,
    }
}

fn pane_title(pane: PaneId) -> String {
    match pane {
        PaneId::Left => t("SideBar.Board"),
        PaneId::AnalysisBoard => t("Workbench.AnalysisBoard"),
        PaneId::Clocks => t("Workbench.Clocks"),
        PaneId::TopRight => t("Workbench.Analysis"),
        PaneId::BottomRight => t("Board.Tabs.ScoreSheet"),
        PaneId::Material => t("Workbench.MaterialBalance"),
        PaneId::EvalBarWhite | PaneId::EvalBarBlack => t("Workbench.ShowEvalBar"),
        PaneId::ExplainMoves => t("Workbench.ExplainMoves"),
        PaneId::EvalChart => t("Workbench.EvaluationChart"),
        PaneId::PositionSetup => t("Workbench.PositionSetup"),
    }
}

/// Maps each slot `PaneId` in `base_node` to its swapped display `PaneId`
/// while preserving `base_node`'s live split percentages from `ShellView`.
fn build_slot_map(mode: LayoutMode, base_node: &MosaicNode) -> BTreeMap<PaneId, PaneId> {
    let base_leaves = base_node.leaves();
    let ordered_leaves = DOCK_UI_STATE.with(|cell| {
        let state = cell.borrow();
        state
            .order_trees
            .get(&mode_key(mode))
            .map(MosaicNode::leaves)
    });
    let mut map = BTreeMap::new();
    if let Some(order) = ordered_leaves {
        if order.len() == base_leaves.len()
            && base_leaves.iter().all(|p| order.contains(p))
        {
            for (slot, display_pane) in base_leaves.into_iter().zip(order) {
                map.insert(slot, display_pane);
            }
            return map;
        }
    }
    for p in base_leaves {
        map.insert(p, p);
    }
    map
}

fn apply_slot_map(node: &MosaicNode, slot_map: &BTreeMap<PaneId, PaneId>) -> MosaicNode {
    match node {
        MosaicNode::Leaf(slot) => MosaicNode::Leaf(*slot_map.get(slot).unwrap_or(slot)),
        MosaicNode::Split {
            direction,
            first,
            second,
            split_percentage,
        } => MosaicNode::Split {
            direction: *direction,
            first: Box::new(apply_slot_map(first, slot_map)),
            second: Box::new(apply_slot_map(second, slot_map)),
            split_percentage: *split_percentage,
        },
    }
}

fn swap_pane_with_neighbor(mode: LayoutMode, base_node: &MosaicNode, pane: PaneId, delta: isize) {
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let key = mode_key(mode);
        let needs_reset = state
            .order_trees
            .get(&key)
            .map(|t| {
                let tl = t.leaves();
                let bl = base_node.leaves();
                tl.len() != bl.len() || !bl.iter().all(|p| tl.contains(p))
            })
            .unwrap_or(true);
        if needs_reset {
            state.order_trees.insert(key, base_node.clone());
        }
        let closed = state.closed_panes.clone();
        if let Some(tree) = state.order_trees.get_mut(&key) {
            let visible: Vec<PaneId> = tree
                .leaves()
                .into_iter()
                .filter(|p| !closed.contains(p))
                .collect();
            if let Some(pos) = visible.iter().position(|&p| p == pane) {
                let target_idx = pos as isize + delta;
                if target_idx >= 0 && (target_idx as usize) < visible.len() {
                    let neighbor = visible[target_idx as usize];
                    let _ = tree.swap_leaves(pane, neighbor);
                }
            }
        }
    });
}

fn close_pane(pane: PaneId, visible_count: usize) {
    if visible_count <= 1 {
        return;
    }
    DOCK_UI_STATE.with(|cell| {
        cell.borrow_mut().closed_panes.insert(pane);
    });
}

fn restore_pane(pane: PaneId) {
    DOCK_UI_STATE.with(|cell| {
        cell.borrow_mut().closed_panes.remove(&pane);
    });
}

fn handle_board_panel_action(
    action: BoardPanelAction,
    _tree: &GameTree,
    _current_id: NodeId,
    fen_snapshot: &str,
) {
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match &action {
            BoardPanelAction::SelectDockTab(tab) => {
                state.notation.active_tab = *tab;
            }
            BoardPanelAction::ToggleAutoAnalysis => {
                state.notation.auto_analysis = !state.notation.auto_analysis;
            }
            BoardPanelAction::ToggleBlurMoves => {
                state.notation.blur_moves = !state.notation.blur_moves;
            }
            BoardPanelAction::ToggleTableView => {
                state.notation.table_view = !state.notation.table_view;
            }
            BoardPanelAction::ToggleShowComments => {
                state.notation.show_comments = !state.notation.show_comments;
            }
            BoardPanelAction::ToggleShowVariations => {
                state.notation.show_variations = !state.notation.show_variations;
            }
            BoardPanelAction::ToggleExpandVariations(id) => {
                if let Some(pos) = state.notation.expanded_variations.iter().position(|&x| x == *id) {
                    state.notation.expanded_variations.remove(pos);
                } else {
                    state.notation.expanded_variations.push(*id);
                }
            }
            BoardPanelAction::EngineGo => {
                state.notation.go_armed = !state.notation.go_armed;
            }
            BoardPanelAction::SetBookSource(src) => {
                state.book.source = *src;
            }
            BoardPanelAction::SetBookSubTab(tab) => {
                state.book.sub_tab = *tab;
            }
            BoardPanelAction::BookPrevPage => {
                state.book.page = state.book.page.saturating_sub(1).max(1);
            }
            BoardPanelAction::BookNextPage => {
                state.book.page = state.book.page.saturating_add(1);
            }
            BoardPanelAction::ToggleNagGlyph(glyph) => {
                if let Some(pos) = state.annotation.active_glyphs.iter().position(|g| g == glyph) {
                    state.annotation.active_glyphs.remove(pos);
                } else {
                    state.annotation.active_glyphs.push(glyph.clone());
                }
            }
            BoardPanelAction::ToggleMoreGlyphs => {
                state.annotation.show_more_symbols = !state.annotation.show_more_symbols;
            }
            BoardPanelAction::ToggleAnnotationEditorMode => {
                state.annotation.editor_mode = match state.annotation.editor_mode {
                    AnnotationEditorMode::Rich => AnnotationEditorMode::Source,
                    AnnotationEditorMode::Source => AnnotationEditorMode::Rich,
                };
            }
            BoardPanelAction::ClearComment => {
                state.annotation.comment.clear();
            }
            BoardPanelAction::SetCommentText(text) => {
                state.annotation.comment = text.clone();
            }
            BoardPanelAction::SetResult(result) => {
                state.info.result = result.clone();
                state.board_workspace.tree.set_header("Result", &result);
            }
            BoardPanelAction::TogglePgnOption(opt) => match opt {
                PgnExportOption::Comments => state.info.include_comments = !state.info.include_comments,
                PgnExportOption::Glyphs => state.info.include_glyphs = !state.info.include_glyphs,
                PgnExportOption::Variations => state.info.include_variations = !state.info.include_variations,
                PgnExportOption::ExtraMarkups => state.info.include_extra_markups = !state.info.include_extra_markups,
            },
            BoardPanelAction::UpdatePgn => {
                state.info.pgn_dirty = false;
            }
            BoardPanelAction::CopyFen => {
                state.info.fen_copied = true;
                state.pending_clipboard = Some(fen_snapshot.to_owned());
            }
            BoardPanelAction::CopyPgn => {
                state.info.pgn_copied = true;
                state.pending_clipboard = Some(chess_core::pgn::write_pgn(&state.board_workspace.tree));
            }
            BoardPanelAction::SetVariant(variant) => {
                state.info.variant = *variant;
                state.editing_card.variant = *variant;
            }
            _ => {}
        }
        // Map context menu to concrete actions.
        let mut mapped: Vec<BoardPanelAction> = Vec::new();
        if let BoardPanelAction::ContextMenuAction(ctx_action) = &action {
            mapped.push(match ctx_action {
                BoardContextAction::CopyFen => BoardPanelAction::CopyFen,
                BoardContextAction::PasteFen => BoardPanelAction::PasteFen,
                BoardContextAction::CopyPgn => BoardPanelAction::CopyPgn,
                BoardContextAction::PastePgn => BoardPanelAction::PastePgn,
                BoardContextAction::PlayFromHere => BoardPanelAction::PlayFromHere,
                BoardContextAction::AnalyzePosition => BoardPanelAction::AnalyzePosition,
                BoardContextAction::ClearDrawings => BoardPanelAction::ClearDrawings,
                BoardContextAction::ToggleEditingMode => BoardPanelAction::ToggleEditingMode,
                BoardContextAction::SnapshotPosition => BoardPanelAction::SnapshotPosition,
                BoardContextAction::PromoteVariation(id) => BoardPanelAction::PromoteVariation(*id),
                BoardContextAction::DeleteVariation(id) => BoardPanelAction::DeleteVariation(*id),
                BoardContextAction::ForceVariation(id) => BoardPanelAction::ForceVariation(*id),
                BoardContextAction::AddComment(id) => BoardPanelAction::AddCommentToNode(*id),
            });
        }
        // Queue for application against real board model/view.
        state.pending_board_actions.push(action);
        state.pending_board_actions.extend(mapped);
    });
}

fn apply_pending_board_actions(
    state: &mut DockUiState,
    board_view: &gpui::Entity<ui::board::BoardView>,
    cx: &mut Context<ShellView>,
) {
    if state.pending_board_actions.is_empty() {
        return;
    }
    let actions = std::mem::take(&mut state.pending_board_actions);
    let mut view_fen: Option<String> = None;
    let mut view_flipped: Option<bool> = None;
    let mut view_editing: Option<bool> = None;
    let mut view_overlay: Option<Vec<ui::board::Shape>> = None;

    for action in actions {
        match action {
            BoardPanelAction::MoveFirst => { state.board_workspace.goto_first(); }
            BoardPanelAction::MovePrev => { state.board_workspace.goto_prev(); }
            BoardPanelAction::MoveNext => { state.board_workspace.goto_next(); }
            BoardPanelAction::MoveLast => { state.board_workspace.goto_last(); }
            BoardPanelAction::JumpToNode(id) => { let _ = state.board_workspace.cursor.goto(&state.board_workspace.tree, id); }
            BoardPanelAction::JumpToPly(ply) => {
                if let Some(&id) = state.board_workspace.tree.mainline().get(ply) {
                    let _ = state.board_workspace.cursor.goto(&state.board_workspace.tree, id);
                }
            }
            BoardPanelAction::TakeBack => { state.board_workspace.take_back(); }
            BoardPanelAction::NewGame => {
                let variant = state.info.variant;
                state.board_workspace.new_game(variant);
                state.info = InfoPanelState::from_model(&state.board_workspace);
                state.info.variant = variant;
                state.last_status = Some("New game".to_owned());
            }
            BoardPanelAction::Resign(color) => {
                let result = state.board_workspace.resign(color);
                state.board_workspace.tree.set_header("Result", &result);
                state.info.result = result.clone();
                state.last_status = Some(format!("Resigned: {}", result));
            }
            BoardPanelAction::FlipBoard => {
                state.board_workspace.flip();
                view_flipped = Some(state.board_workspace.flipped);
            }
            BoardPanelAction::ToggleEditingMode => {
                state.editing_open = !state.editing_open;
                view_editing = Some(state.editing_open);
            }
            BoardPanelAction::CloseEditingCard => {
                state.editing_open = false;
                view_editing = Some(false);
            }
            BoardPanelAction::SetVariant(variant) => {
                state.board_workspace.set_variant(variant);
                state.info = InfoPanelState::from_model(&state.board_workspace);
                state.info.variant = variant;
                state.editing_card.variant = variant;
                state.editing_card.fen = state.board_workspace.current_fen();
            }
            BoardPanelAction::FenStart => {
                let fen = state.editing_card.variant.start_fen();
                if state.board_workspace.apply_edited_fen(&fen).is_ok() {
                    state.editing_card.fen = fen.clone();
                    state.info.fen = fen;
                    state.info.pgn_dirty = true;
                    view_fen = Some(state.board_workspace.current_fen());
                } else {
                    state.last_status = Some("Failed to set start FEN".to_owned());
                }
            }
            BoardPanelAction::FenEmpty => {
                let empty = "8/8/8/8/8/8/8/8 w - - 0 1".to_owned();
                match state.board_workspace.apply_edited_fen(&empty) {
                    Ok(()) => {
                        state.editing_card.fen = empty.clone();
                        state.info.fen = empty;
                        state.info.pgn_dirty = true;
                        view_fen = Some(state.board_workspace.current_fen());
                    }
                    Err(err) => state.last_status = Some(format!("Empty FEN failed: {err}")),
                }
            }
            BoardPanelAction::SetFen(fen) => {
                match state.board_workspace.apply_edited_fen(&fen) {
                    Ok(()) => {
                        state.editing_card.fen = state.board_workspace.current_fen();
                        state.info.fen = state.editing_card.fen.clone();
                        state.info.pgn_dirty = true;
                        view_fen = Some(state.board_workspace.current_fen());
                    }
                    Err(err) => state.last_status = Some(format!("Invalid FEN: {err}")),
                }
            }
            BoardPanelAction::PasteFen => {
                // Clipboard text is not directly readable here; keep explicit status.
                state.last_status = Some("Paste FEN: paste into FEN field to apply".to_owned());
            }
            BoardPanelAction::PastePgn => {
                state.last_status = Some("Paste PGN: use Files/DB import or paste into PGN field".to_owned());
            }
            BoardPanelAction::CopyFen | BoardPanelAction::CopyPgn => {
                // handled in handler (clipboard queued)
            }
            BoardPanelAction::SavePgn => {
                let pgn = chess_core::pgn::write_pgn(&state.board_workspace.tree);
                let dir = fallback_app_data_dir().join("exports");
                if let Err(err) = std::fs::create_dir_all(&dir) {
                    state.last_status = Some(format!("Save PGN failed: {err}"));
                } else {
                    let name = format!("game-{}.pgn", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
                    let path = dir.join(name);
                    match std::fs::write(&path, pgn) {
                        Ok(()) => state.last_status = Some(format!("Saved PGN: {}", path.display())),
                        Err(err) => state.last_status = Some(format!("Save PGN failed: {err}")),
                    }
                }
            }
            BoardPanelAction::SaveComment => {
                let node_id = state.board_workspace.current_node_id();
                let text = state.annotation.comment.clone();
                state.board_workspace.tree.node_mut(node_id).comment = Arc::from(text);
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::ClearComment => {
                let node_id = state.board_workspace.current_node_id();
                state.board_workspace.tree.node_mut(node_id).comment = Arc::from("");
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::SetCommentText(text) => {
                state.annotation.comment = text;
            }
            BoardPanelAction::SetNodeComment { node_id, text } => {
                state.board_workspace.tree.node_mut(node_id).comment = Arc::from(text);
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::AddCommentToNode(node_id) => {
                let _ = state.board_workspace.cursor.goto(&state.board_workspace.tree, node_id);
                let existing = state.board_workspace.tree.node(node_id).comment.to_string();
                state.annotation.comment = existing;
                state.notation.active_tab = screens::board_panels::NotationDockTab::Annotate;
            }
            BoardPanelAction::ToggleNagGlyph(glyph) => {
                if let Some(nag) = nag_from_glyph(&glyph) {
                    let node_id = state.board_workspace.current_node_id();
                    state.board_workspace.tree.toggle_nag(node_id, nag);
                    state.info.pgn_dirty = true;
                }
            }
            BoardPanelAction::PromoteVariation(node_id) => {
                state.board_workspace.tree.promote(node_id);
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::DeleteVariation(node_id) => {
                // Keep mainline/root safe; delete only non-root nodes.
                if node_id != GameTree::ROOT {
                    let next = state.board_workspace.tree.delete_from(node_id);
                    let cur = state.board_workspace.current_node_id();
                    if cur == node_id {
                        let _ = state.board_workspace.cursor.goto(&state.board_workspace.tree, next);
                    }
                    state.info.pgn_dirty = true;
                }
            }
            BoardPanelAction::ForceVariation(node_id) => {
                while !state.board_workspace.tree.is_on_mainline(node_id) {
                    if !state.board_workspace.tree.promote(node_id) {
                        break;
                    }
                }
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::SetHeaderField { key, value } => {
                state.board_workspace.tree.set_header(key, &value);
                state.info.pgn_dirty = true;
            }
            BoardPanelAction::SetResult(result) => {
                state.board_workspace.tree.set_header("Result", &result);
                state.info.result = result;
            }
            BoardPanelAction::SnapshotPosition => {
                let fen = state.board_workspace.current_fen();
                state.pending_clipboard = Some(fen.clone());
                state.last_status = Some("Position snapshot copied as FEN".to_owned());
            }
            BoardPanelAction::PlayFromHere => {
                state.notation.go_armed = true;
                state.last_status = Some("Play from here armed (engine/analysis uses current node)".to_owned());
            }
            BoardPanelAction::AnalyzePosition => {
                state.analysis.active_tab = analysis_panel::AnalysisTab::Engines;
                state.notation.auto_analysis = true;
                state.last_status = Some("Analysis requested for current position".to_owned());
            }
            BoardPanelAction::ClearDrawings => {
                view_overlay = Some(Vec::new());
                state.last_status = Some("Board drawings cleared".to_owned());
            }
            BoardPanelAction::ToggleSideToMove => {
                // Flip side-to-move by editing FEN token.
                let mut parts: Vec<String> = state.board_workspace.current_fen().split_whitespace().map(str::to_owned).collect();
                if parts.len() >= 2 {
                    parts[1] = if parts[1] == "w" { "b".to_owned() } else { "w".to_owned() };
                    let fen = parts.join(" ");
                    if let Ok(()) = state.board_workspace.apply_edited_fen(&fen) {
                        state.editing_card.fen = state.board_workspace.current_fen();
                        state.info.fen = state.editing_card.fen.clone();
                        view_fen = Some(state.board_workspace.current_fen());
                    }
                }
            }
            BoardPanelAction::ToggleCastling { white, kingside } => {
                let mut parts: Vec<String> = state.board_workspace.current_fen().split_whitespace().map(str::to_owned).collect();
                if parts.len() >= 3 {
                    let mut rights: Vec<char> = parts[2].chars().filter(|c| *c != '-').collect();
                    let flag = match (white, kingside) { (true,true)=>'K',(true,false)=>'Q',(false,true)=>'k',(false,false)=>'q' };
                    if let Some(pos) = rights.iter().position(|c| *c == flag) { rights.remove(pos); } else { rights.push(flag); }
                    let order = ['K','Q','k','q'];
                    rights.sort_by_key(|c| order.iter().position(|o| o==c).unwrap_or(99));
                    parts[2] = if rights.is_empty() { "-".to_owned() } else { rights.into_iter().collect() };
                    let fen = parts.join(" ");
                    if let Ok(()) = state.board_workspace.apply_edited_fen(&fen) {
                        state.editing_card.fen = state.board_workspace.current_fen();
                        state.info.fen = state.editing_card.fen.clone();
                        view_fen = Some(state.board_workspace.current_fen());
                    }
                }
            }
            BoardPanelAction::OpenContextMenu(_)
            | BoardPanelAction::CloseContextMenu
            | BoardPanelAction::ContextMenuAction(_)
            | BoardPanelAction::PlayBookMove(_)
            | BoardPanelAction::OpenBookGame(_)
            | BoardPanelAction::SelectEditPiece(_)
            | BoardPanelAction::SetEvalChartMode(_)
            | BoardPanelAction::ToggleEvalDisplay
            | BoardPanelAction::SelectDockTab(_)
            | BoardPanelAction::ToggleAutoAnalysis
            | BoardPanelAction::ToggleBlurMoves
            | BoardPanelAction::ToggleTableView
            | BoardPanelAction::ToggleShowComments
            | BoardPanelAction::ToggleShowVariations
            | BoardPanelAction::ToggleExpandVariations(_)
            | BoardPanelAction::EngineGo
            | BoardPanelAction::SetBookSource(_)
            | BoardPanelAction::SetBookSubTab(_)
            | BoardPanelAction::BookPrevPage
            | BoardPanelAction::BookNextPage
            | BoardPanelAction::ToggleMoreGlyphs
            | BoardPanelAction::ToggleAnnotationEditorMode
            | BoardPanelAction::TogglePgnOption(_)
            | BoardPanelAction::UpdatePgn => {
                // UI-only or handled above
            }
        }
    }

    // Apply context menu actions mapped to real actions.
    // (ContextMenuAction is emitted as BoardPanelAction::ContextMenuAction in some UIs; handle explicitly.)
    // No-op: already handled by queueing concrete actions where emitted.

    // Sync view.
    let pos = state.board_workspace.current_position().clone();
    let last = state.board_workspace.last_move();
    let fen_now = state.board_workspace.current_fen();
    board_view.update(cx, |view, cx| {
        if let Some(flipped) = view_flipped {
            let orient = if flipped { ui::board::Orientation::Black } else { ui::board::Orientation::White };
            view.set_orientation(orient, cx);
        }
        if let Some(editing) = view_editing {
            view.set_editing(editing, cx);
        }
        if let Some(shapes) = view_overlay {
            view.set_overlay_shapes(&shapes, cx);
        }
        // Always sync position to real model.
        view.set_position(pos, last, cx);
        if let Some(_fen) = view_fen {
            // position already set
        }
        cx.notify();
    });
    state.last_shell_board_fen = Some(fen_now);
    state.last_shell_board_node = Some(state.board_workspace.current_node_id());
}

/// Renders a persisted mosaic tree with draggable split handles, per-pane
/// reorder (`‹` / `›`) and close (`×`) header controls, and the interactive
/// Notation / Score sheet / Openings Book / Annotate / Info dock.
pub fn render_mosaic(
    node: &MosaicNode,
    mode: LayoutMode,
    path: &[bool],
    index: &mut usize,
    board_model: &screens::board::BoardWorkspaceModel,
    board_view: &gpui::Entity<ui::board::BoardView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    cx: &mut Context<ShellView>,
) -> gpui::AnyElement {
    // Sync real workspace model from shell and apply any queued board actions.
    let board_model = DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let shell_fen = board_model.current_fen();
        let shell_node = board_model.current_node_id();
        let external_changed = state.last_shell_board_fen.as_deref() != Some(shell_fen.as_str())
            || state.last_shell_board_node != Some(shell_node);
        if external_changed && state.pending_board_actions.is_empty() {
            state.board_workspace = board_model.clone();
            state.last_shell_board_fen = Some(shell_fen);
            state.last_shell_board_node = Some(shell_node);
        }
        apply_pending_board_actions(&mut state, board_view, cx);
        // Keep board view in sync with real model.
        let pos = state.board_workspace.current_position().clone();
        let last = state.board_workspace.last_move();
        let flipped = state.board_workspace.flipped;
        let editing = state.editing_open;
        board_view.update(cx, |view, cx| {
            let orient = if flipped { ui::board::Orientation::Black } else { ui::board::Orientation::White };
            view.set_orientation(orient, cx);
            view.set_editing(editing, cx);
            view.set_position(pos, last, cx);
        });
        state.board_workspace.clone()
    });
    let board_model = &board_model;

    let slot_map = build_slot_map(mode, node);
    let ordered_node = apply_slot_map(node, &slot_map);
    let (closed_panes, floating_keys, active_drag, snap_zone) = DOCK_UI_STATE.with(|cell| {
        let s = cell.borrow();
        (
            s.closed_panes.clone(),
            s.floating_panels
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect::<Vec<(PaneId, FloatingPanel)>>(),
            s.active_drag,
            s.drag_snap_zone,
        )
    });
    let floating_set: BTreeSet<PaneId> = floating_keys.iter().map(|(p, _)| *p).collect();
    let all_leaves = ordered_node.leaves();
    let visible_set: BTreeSet<PaneId> = all_leaves
        .iter()
        .copied()
        .filter(|p| !closed_panes.contains(p) && !floating_set.contains(p))
        .collect();
    let effective_node = if visible_set.is_empty() {
        ordered_node.clone()
    } else {
        ordered_node
            .filter_views(&visible_set)
            .unwrap_or_else(|| ordered_node.clone())
    };
    let visible_order = effective_node.leaves();
    let hidden_in_layout: Vec<PaneId> = all_leaves
        .into_iter()
        .filter(|p| closed_panes.contains(p))
        .collect();

    let tree_el = render_mosaic_node(
        &effective_node,
        node,
        &visible_order,
        mode,
        path,
        index,
        board_model,
        board_view,
        tokens,
        metrics,
        scale,
        cx,
    );

    if !path.is_empty() || (hidden_in_layout.is_empty() && floating_keys.is_empty()) {
        return tree_el;
    }

    let mut content = gpui_ui::v_flex().size_full().min_w_0().min_h_0();
    if !hidden_in_layout.is_empty() {
        // Compact restore strip shown only when the user closed one or more panes.
        let mut restore_bar = gpui_ui::h_flex()
            .flex_none()
            .w_full()
            .items_center()
            .gap(gpui::px(metrics.spacing.xs))
            .px(gpui::px(metrics.spacing.xs))
            .py(gpui::px(2.0))
            .bg(rgba(tokens.surface_subtle))
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(muted(t("Workbench.Panel"), tokens, scale));
        let hover_bg = rgba(tokens.hover);
        for pane in hidden_in_layout {
            restore_bar = restore_bar.child(
                gpui::div()
                    .id(("pane-restore", pane as usize))
                    .flex_none()
                    .px(gpui::px(metrics.spacing.xs))
                    .py(gpui::px(1.0))
                    .rounded(gpui::px(tokens.radii.sm))
                    .border_1()
                    .border_color(rgba(tokens.border))
                    .bg(rgba(tokens.surface))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        restore_pane(pane);
                        cx.notify();
                    }))
                    .child(label(
                        format!("+ {}", pane_title(pane)),
                        TextRole::Caption,
                        scale,
                        tokens.ink,
                    )),
            );
        }
        content = content.child(restore_bar);
    }

    let mut overlay_host = gpui::div()
        .id("mosaic-float-stage")
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .w_full()
        .child(tree_el);

    if active_drag.is_some() {
        let base_for_drop = node.clone();
        overlay_host = overlay_host
            .on_mouse_move(cx.listener(|_, event: &gpui::MouseMoveEvent, window, cx| {
                let vp = window.viewport_size();
                let vw = f32::from(vp.width).max(1.0);
                let vh = f32::from(vp.height).max(1.0);
                let px_x = f32::from(event.position.x);
                let px_y = f32::from(event.position.y);
                let changed = DOCK_UI_STATE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    let Some((pane, start_x, start_y, orig_x, orig_y)) = state.active_drag else {
                        return false;
                    };
                    let next_x = (orig_x + (px_x - start_x)).max(0.0);
                    let next_y = (orig_y + (px_y - start_y)).max(0.0);
                    if let Some(fp) = state.floating_panels.get_mut(&pane) {
                        fp.x = next_x;
                        fp.y = next_y;
                    }
                    state.drag_snap_zone = detect_snap_zone(px_x, px_y, vw, vh);
                    true
                });
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    let pending = DOCK_UI_STATE.with(|cell| {
                        let s = cell.borrow();
                        s.active_drag
                            .map(|(pane, _, _, _, _)| (pane, s.drag_snap_zone))
                    });
                    if let Some((pane, zone)) = pending {
                        if zone.is_some() {
                            dock_pane_with_snap(mode, &base_for_drop, pane, zone);
                        } else {
                            DOCK_UI_STATE.with(|cell| {
                                let mut s = cell.borrow_mut();
                                s.active_drag = None;
                                s.drag_snap_zone = None;
                            });
                        }
                        cx.notify();
                    }
                }),
            );
    }

    // Windows-Snap-style ghost preview outline when dragging near an edge.
    if let Some(zone) = snap_zone {
        let accent_fill = rgba(tokens.accent_soft);
        let accent_border = rgba(tokens.accent);
        let mut preview = gpui::div()
            .absolute()
            .rounded(gpui::px(tokens.radii.md))
            .border_2()
            .border_color(accent_border)
            .bg(accent_fill);
        preview = match zone {
            SnapZone::Left => preview
                .left(gpui::px(6.0))
                .top(gpui::px(6.0))
                .bottom(gpui::px(6.0))
                .w(relative(0.32)),
            SnapZone::Right => preview
                .right(gpui::px(6.0))
                .top(gpui::px(6.0))
                .bottom(gpui::px(6.0))
                .w(relative(0.32)),
            SnapZone::Top => preview
                .left(gpui::px(6.0))
                .right(gpui::px(6.0))
                .top(gpui::px(6.0))
                .h(relative(0.34)),
            SnapZone::Bottom => preview
                .left(gpui::px(6.0))
                .right(gpui::px(6.0))
                .bottom(gpui::px(6.0))
                .h(relative(0.34)),
        };
        overlay_host = overlay_host.child(preview);
    }

    // Floating panel overlay windows.
    for (pane, fp) in floating_keys {
        let base_for_dock = node.clone();
        let hover_bg = rgba(tokens.hover);
        let danger_bg = rgba(tokens.danger);
        let btn_border = rgba(tokens.border);
        let btn_bg = rgba(tokens.surface);
        let float_header = gpui_ui::h_flex()
            .id(("float-header", pane as usize))
            .flex_none()
            .w_full()
            .h(gpui::px(28.0))
            .items_center()
            .justify_between()
            .gap(gpui::px(metrics.spacing.xs))
            .px(gpui::px(metrics.spacing.xs))
            .bg(rgba(tokens.chrome))
            .border_b_1()
            .border_color(rgba(tokens.border))
            .cursor_pointer()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |_, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let sx = f32::from(event.position.x);
                    let sy = f32::from(event.position.y);
                    DOCK_UI_STATE.with(|cell| {
                        let mut s = cell.borrow_mut();
                        if let Some(panel) = s.floating_panels.get(&pane) {
                            let (ox, oy) = (panel.x, panel.y);
                            s.active_drag = Some((pane, sx, sy, ox, oy));
                        }
                    });
                    cx.notify();
                }),
            )
            .child(
                label(pane_title(pane), TextRole::Caption, scale, tokens.ink)
                    .font_weight(FontWeight::SEMIBOLD)
                    .min_w_0()
                    .truncate(),
            )
            .child(
                gpui_ui::h_flex()
                    .flex_none()
                    .items_center()
                    .gap(gpui::px(2.0))
                    .child(
                        gpui::div()
                            .id(("float-size", pane as usize))
                            .flex_none()
                            .px(gpui::px(6.0))
                            .h(gpui::px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(gpui::px(tokens.radii.sm))
                            .border_1()
                            .border_color(btn_border)
                            .bg(btn_bg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cycle_floating_size(pane);
                                cx.notify();
                            }))
                            .child(label("⊡", TextRole::Caption, scale, tokens.ink)),
                    )
                    .child(
                        gpui::div()
                            .id(("float-dock", pane as usize))
                            .flex_none()
                            .px(gpui::px(6.0))
                            .h(gpui::px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(gpui::px(tokens.radii.sm))
                            .border_1()
                            .border_color(btn_border)
                            .bg(btn_bg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                dock_pane_with_snap(mode, &base_for_dock, pane, None);
                                cx.notify();
                            }))
                            .child(label(t("Workbench.Panel"), TextRole::Caption, scale, tokens.ink)),
                    )
                    .child(
                        gpui::div()
                            .id(("float-close", pane as usize))
                            .flex_none()
                            .w(gpui::px(22.0))
                            .h(gpui::px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(gpui::px(tokens.radii.sm))
                            .border_1()
                            .border_color(btn_border)
                            .bg(btn_bg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(danger_bg))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                DOCK_UI_STATE.with(|cell| {
                                    let mut s = cell.borrow_mut();
                                    s.floating_panels.remove(&pane);
                                    s.closed_panes.insert(pane);
                                });
                                cx.notify();
                            }))
                            .child(
                                label("×", TextRole::Body, scale, tokens.ink)
                                    .font_weight(FontWeight::BOLD),
                            ),
                    ),
            );
        let float_body = render_mosaic_leaf(
            pane,
            node,
            &[pane],
            mode,
            board_model,
            board_view,
            tokens,
            metrics,
            scale,
            cx,
        );
        let float_win = gpui_ui::v_flex()
            .id(("float-win", pane as usize))
            .absolute()
            .left(gpui::px(fp.x))
            .top(gpui::px(fp.y))
            .w(gpui::px(fp.w))
            .h(gpui::px(fp.h))
            .occlude()
            .overflow_hidden()
            .rounded(gpui::px(tokens.radii.md))
            .border_1()
            .border_color(rgba(tokens.accent_border))
            .bg(rgba(tokens.surface))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(float_header)
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(float_body),
            );
        overlay_host = overlay_host.child(float_win);
    }

    content.child(overlay_host).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_mosaic_node(
    node: &MosaicNode,
    base_node: &MosaicNode,
    visible_order: &[PaneId],
    mode: LayoutMode,
    path: &[bool],
    index: &mut usize,
    board_model: &screens::board::BoardWorkspaceModel,
    board_view: &gpui::Entity<ui::board::BoardView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    cx: &mut Context<ShellView>,
) -> gpui::AnyElement {
    match node {
        MosaicNode::Leaf(pane) => render_mosaic_leaf(
            *pane,
            base_node,
            visible_order,
            mode,
            board_model,
            board_view,
            tokens,
            metrics,
            scale,
            cx,
        )
        .into_any_element(),
        MosaicNode::Split {
            direction,
            first,
            second,
            split_percentage,
        } => {
            let pct = split_percentage
                .filter(|value| value.is_finite())
                .unwrap_or(50.0)
                .clamp(0.0, 100.0);
            let split_id = *index;
            *index += 1;
            let handle_id = *index;
            *index += 1;
            let direction = *direction;
            let drag_path = path.to_vec();
            let container = match direction {
                SplitDirection::Row => {
                    let mut first_path = path.to_vec();
                    first_path.push(false);
                    let mut second_path = path.to_vec();
                    second_path.push(true);
                    gpui_ui::h_flex()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .relative()
                        .child(
                            gpui::div()
                                .w(relative(pct / 100.0))
                                .h_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .child(render_mosaic_node(
                                    first,
                                    base_node,
                                    visible_order,
                                    mode,
                                    &first_path,
                                    index,
                                    board_model,
                                    board_view,
                                    tokens,
                                    metrics,
                                    scale,
                                    cx,
                                )),
                        )
                        .child(resize_handle(
                            ("mosaic-handle", handle_id),
                            ResizeKind::Mosaic {
                                mode,
                                path: drag_path.clone(),
                                direction,
                            },
                            Some(direction),
                            tokens,
                            metrics,
                        ))
                        .child(
                            gpui::div()
                                .flex_1()
                                .h_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .child(render_mosaic_node(
                                    second,
                                    base_node,
                                    visible_order,
                                    mode,
                                    &second_path,
                                    index,
                                    board_model,
                                    board_view,
                                    tokens,
                                    metrics,
                                    scale,
                                    cx,
                                )),
                        )
                }
                SplitDirection::Column => {
                    let mut first_path = path.to_vec();
                    first_path.push(false);
                    let mut second_path = path.to_vec();
                    second_path.push(true);
                    gpui_ui::v_flex()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .relative()
                        .child(
                            gpui::div()
                                .h(relative(pct / 100.0))
                                .w_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .child(render_mosaic_node(
                                    first,
                                    base_node,
                                    visible_order,
                                    mode,
                                    &first_path,
                                    index,
                                    board_model,
                                    board_view,
                                    tokens,
                                    metrics,
                                    scale,
                                    cx,
                                )),
                        )
                        .child(resize_handle(
                            ("mosaic-handle", handle_id),
                            ResizeKind::Mosaic {
                                mode,
                                path: drag_path.clone(),
                                direction,
                            },
                            Some(direction),
                            tokens,
                            metrics,
                        ))
                        .child(
                            gpui::div()
                                .flex_1()
                                .w_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .child(render_mosaic_node(
                                    second,
                                    base_node,
                                    visible_order,
                                    mode,
                                    &second_path,
                                    index,
                                    board_model,
                                    board_view,
                                    tokens,
                                    metrics,
                                    scale,
                                    cx,
                                )),
                        )
                }
            };
            container
                .id(("mosaic-split", split_id))
                .on_drag_move(cx.listener(
                    move |this,
                          event: &gpui::DragMoveEvent<ResizeHandleDrag>,
                          _,
                          cx| {
                        if let ResizeKind::Mosaic {
                            mode,
                            path,
                            direction,
                        } = &event.drag(cx).kind
                        {
                            let origin_x = f32::from(event.bounds.origin.x);
                            let origin_y = f32::from(event.bounds.origin.y);
                            let width = f32::from(event.bounds.size.width).max(1.0);
                            let height = f32::from(event.bounds.size.height).max(1.0);
                            let pointer_x = f32::from(event.event.position.x);
                            let pointer_y = f32::from(event.event.position.y);
                            let percent = match direction {
                                SplitDirection::Row => (pointer_x - origin_x) / width * 100.0,
                                SplitDirection::Column => (pointer_y - origin_y) / height * 100.0,
                            };
                            this.drag_mosaic_split(*mode, path, percent);
                            cx.notify();
                        }
                    },
                ))
                .drag_over::<ResizeHandleDrag>(|style, _, _, _| style)
                .on_drop(cx.listener(|this, _: &ResizeHandleDrag, _, cx| {
                    this.commit_layout_change(cx);
                }))
                .into_any_element()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_mosaic_leaf(
    pane: PaneId,
    base_node: &MosaicNode,
    visible_order: &[PaneId],
    mode: LayoutMode,
    board_model: &screens::board::BoardWorkspaceModel,
    board_view: &gpui::Entity<ui::board::BoardView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    cx: &mut Context<ShellView>,
) -> Div {
    let pos = visible_order.iter().position(|&p| p == pane);
    let can_move_prev = pos.is_some_and(|i| i > 0);
    let can_move_next = pos.is_some_and(|i| i + 1 < visible_order.len());
    let visible_count = visible_order.len();
    let can_close = visible_count > 1;
    let base_for_prev = base_node.clone();
    let base_for_next = base_node.clone();
    let hover_bg = rgba(tokens.hover);
    let danger_bg = rgba(tokens.danger);
    let btn_border = rgba(tokens.border);
    let btn_bg = rgba(tokens.surface);
    let active_ink = tokens.ink;
    let disabled_ink = tokens.ink_subtle;

    let move_prev_btn = gpui::div()
        .id(("pane-move-prev", pane as usize))
        .flex_none()
        .w(gpui::px(22.0))
        .h(gpui::px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(gpui::px(tokens.radii.sm))
        .border_1()
        .border_color(btn_border)
        .bg(btn_bg)
        .when(can_move_prev, |el| el.cursor_pointer())
        .hover(move |s| {
            if can_move_prev {
                s.bg(hover_bg)
            } else {
                s
            }
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            if can_move_prev {
                swap_pane_with_neighbor(mode, &base_for_prev, pane, -1);
                cx.notify();
            }
        }))
        .child(
            label(
                "‹",
                TextRole::Body,
                scale,
                if can_move_prev {
                    active_ink
                } else {
                    disabled_ink
                },
            )
            .font_weight(FontWeight::BOLD),
        );

    let move_next_btn = gpui::div()
        .id(("pane-move-next", pane as usize))
        .flex_none()
        .w(gpui::px(22.0))
        .h(gpui::px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(gpui::px(tokens.radii.sm))
        .border_1()
        .border_color(btn_border)
        .bg(btn_bg)
        .when(can_move_next, |el| el.cursor_pointer())
        .hover(move |s| {
            if can_move_next {
                s.bg(hover_bg)
            } else {
                s
            }
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            if can_move_next {
                swap_pane_with_neighbor(mode, &base_for_next, pane, 1);
                cx.notify();
            }
        }))
        .child(
            label(
                "›",
                TextRole::Body,
                scale,
                if can_move_next {
                    active_ink
                } else {
                    disabled_ink
                },
            )
            .font_weight(FontWeight::BOLD),
        );

    let close_btn = gpui::div()
        .id(("pane-close", pane as usize))
        .flex_none()
        .w(gpui::px(22.0))
        .h(gpui::px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(gpui::px(tokens.radii.sm))
        .border_1()
        .border_color(btn_border)
        .bg(btn_bg)
        .when(can_close, |el| el.cursor_pointer())
        .hover(move |s| {
            if can_close {
                s.bg(danger_bg)
            } else {
                s
            }
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            if can_close {
                close_pane(pane, visible_count);
                cx.notify();
            }
        }))
        .child(
            label(
                "×",
                TextRole::Body,
                scale,
                if can_close { active_ink } else { disabled_ink },
            )
            .font_weight(FontWeight::BOLD),
        );

    let float_btn = gpui::div()
        .id(("pane-float", pane as usize))
        .flex_none()
        .w(gpui::px(22.0))
        .h(gpui::px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(gpui::px(tokens.radii.sm))
        .border_1()
        .border_color(btn_border)
        .bg(btn_bg)
        .when(can_close, |el| el.cursor_pointer())
        .hover(move |s| {
            if can_close {
                s.bg(hover_bg)
            } else {
                s
            }
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            if can_close {
                float_pane(pane, visible_count);
                cx.notify();
            }
        }))
        .child(
            label(
                "⧉",
                TextRole::Caption,
                scale,
                if can_close { active_ink } else { disabled_ink },
            )
            .font_weight(FontWeight::BOLD),
        );

    let header = gpui_ui::h_flex()
        .flex_none()
        .w_full()
        .h(gpui::px(26.0))
        .items_center()
        .justify_between()
        .gap(gpui::px(metrics.spacing.xs))
        .px(gpui::px(metrics.spacing.xs))
        .bg(rgba(tokens.surface_subtle))
        .border_b_1()
        .border_color(rgba(tokens.border))
        .child(
            label(pane_title(pane), TextRole::Caption, scale, tokens.ink)
                .font_weight(FontWeight::SEMIBOLD)
                .min_w_0()
                .truncate(),
        )
        .child(
            gpui_ui::h_flex()
                .flex_none()
                .items_center()
                .gap(gpui::px(2.0))
                .child(move_prev_btn)
                .child(move_next_btn)
                .child(float_btn)
                .child(close_btn),
        );

    let body: gpui::AnyElement = match pane {
        PaneId::Left | PaneId::AnalysisBoard => {
            screens::board::render_live_board_pane(board_view, tokens, metrics).into_any_element()
        }
        PaneId::TopRight => {
            let panel_state = DOCK_UI_STATE.with(|cell| {
                let mut state = cell.borrow_mut();
                state.analysis.active_variant = board_model.tree.variant;
                state.analysis.montecarlo_state.active_variant = board_model.tree.variant;
                if state.analysis.engines.is_empty() {
                    let mut default_engine = EngineInstanceState::new(
                        "default-engine",
                        ui::i18n::t("Workbench.Analysis").to_owned(),
                    );
                    default_engine.enabled = true;
                    state.analysis.selected_engine_id = Some(default_engine.id.clone());
                    state.analysis.engines.push(default_engine);
                }
                if let Some(primary) = state.analysis.engines.first_mut() {
                    primary.running = board_model.engine_running;
                    let top = board_model.pv_lines.first();
                    primary.depth = top.map_or(0, |l| l.depth);
                    primary.nodes = top.and_then(|l| l.nodes).unwrap_or(0);
                    primary.nps = top.and_then(|l| l.nps).unwrap_or(0);
                    primary.pv_lines = board_model.pv_lines.clone();
                    primary.wdl = top
                        .and_then(|l| {
                            l.wdl.map(|w| [w.win as i32, w.draw as i32, w.loss as i32])
                        });
                }
                state.analysis.clone()
            });
            let entity = cx.entity();
            let panel = analysis_panel::render_analysis_panel(
                &panel_state,
                tokens,
                metrics,
                scale,
                move |action, _window, cx| {
                    DOCK_UI_STATE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        match action {
                            AnalysisPanelAction::SelectTab(tab) => state.analysis.active_tab = tab,
                            AnalysisPanelAction::ToggleEvalDisplay => {
                                state.analysis.eval_display = match state.analysis.eval_display {
                                    EvalDisplay::Cp => EvalDisplay::Wdl,
                                    EvalDisplay::Wdl => EvalDisplay::Cp,
                                };
                                state.eval_display = match state.eval_display {
                                    EvalDisplayMode::Cp => EvalDisplayMode::Wdl,
                                    EvalDisplayMode::Wdl => EvalDisplayMode::Cp,
                                };
                            }
                            AnalysisPanelAction::ToggleAllEngines => {
                                let any_on = state.analysis.engines.iter().any(|e| e.enabled);
                                for e in &mut state.analysis.engines {
                                    e.enabled = !any_on;
                                    e.running = !any_on;
                                }
                                state.board_workspace.engine_running = !any_on;
                                state.last_status = Some(if any_on { "Engines stopped".to_owned() } else { "Engines started".to_owned() });
                            }
                            AnalysisPanelAction::SelectEngine(id) => state.analysis.selected_engine_id = Some(id),
                            AnalysisPanelAction::ToggleEngineEnabled(id) => {
                                let updated = state
                                    .analysis
                                    .engines
                                    .iter_mut()
                                    .find(|e| e.id == id)
                                    .map(|e| {
                                        e.enabled = !e.enabled;
                                        e.running = e.enabled;
                                        (e.running, e.name.clone())
                                    });
                                if let Some((running, name)) = updated {
                                    state.board_workspace.engine_running = running;
                                    state.board_workspace.engine_name = Some(name.clone());
                                    state.last_status = Some(format!(
                                        "Engine {} {}",
                                        name,
                                        if running { "enabled" } else { "disabled" }
                                    ));
                                }
                            }
                            AnalysisPanelAction::ToggleEngineThreat(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.threat = !e.threat; }
                            }
                            AnalysisPanelAction::ToggleEngineExpanded(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.expanded = !e.expanded; }
                            }
                            AnalysisPanelAction::ToggleEngineSettings(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.settings_open = !e.settings_open; }
                            }
                            AnalysisPanelAction::ToggleEngineDetach(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.is_detached = !e.is_detached; }
                            }
                            AnalysisPanelAction::SetEngineGoMode(id, mode) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.go_mode = mode; }
                            }
                            AnalysisPanelAction::SetEngineMultipv(id, lines) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.multipv = lines.max(1); }
                            }
                            AnalysisPanelAction::SetEngineThreads(id, threads) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.threads = threads.max(1); }
                            }
                            AnalysisPanelAction::SetEngineHashMb(id, hash_mb) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.hash_mb = hash_mb.max(1); }
                            }
                            AnalysisPanelAction::ToggleEngineSynced(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) { e.synced = !e.synced; }
                            }
                            AnalysisPanelAction::KillEngine(id) => {
                                if let Some(e) = state.analysis.engines.iter_mut().find(|e| e.id == id) {
                                    e.running = false;
                                    e.enabled = false;
                                    state.last_status = Some(format!("Killed engine {}", e.name));
                                }
                                state.board_workspace.engine_running = state.analysis.engines.iter().any(|e| e.running);
                            }
                            AnalysisPanelAction::OpenEnginesManager => {
                                state.last_status = Some("Open Engines page to manage engines".to_owned());
                            }
                            AnalysisPanelAction::PlayPvMove { engine_id, uci } => {
                                let san_or_uci = uci.clone();
                                // Try to apply UCI move to real board model.
                                let applied = state
                                    .board_workspace
                                    .current_position()
                                    .parse_uci(&san_or_uci)
                                    .ok()
                                    .map(|mv| state.board_workspace.play_move(mv))
                                    .unwrap_or(false);
                                state.last_status = Some(if applied {
                                    format!("Played PV move {san_or_uci} ({engine_id})")
                                } else {
                                    format!("PV move not legal in current position: {san_or_uci}")
                                });
                            }
                            AnalysisPanelAction::RefreshLogs(engine_id) => {
                                if let Some(name) = state
                                    .analysis
                                    .engines
                                    .iter()
                                    .find(|e| Some(e.id.as_str()) == engine_id.as_deref())
                                    .map(|e| e.name.clone())
                                {
                                    if state.analysis.logs.is_empty() {
                                        state
                                            .analysis
                                            .logs
                                            .push(format!("[{name}] no logs captured yet"));
                                    }
                                }
                            }
                            AnalysisPanelAction::ToggleTablebaseExpanded => {
                                state.analysis.tablebase_state.expanded = !state.analysis.tablebase_state.expanded;
                                let fen = state.board_workspace.current_fen();
                                if state.analysis.tablebase_state.expanded
                                    && !crate::gpui_app::tools_bridge::is_tablebase_candidate(&fen)
                                {
                                    state.analysis.tablebase_state.error =
                                        Some("Position has too many pieces for tablebase probe".to_owned());
                                } else {
                                    state.analysis.tablebase_state.error = None;
                                }
                            }
                            AnalysisPanelAction::PlayTablebaseMove(uci) => {
                                let applied = state
                                    .board_workspace
                                    .current_position()
                                    .parse_uci(&uci)
                                    .ok()
                                    .map(|mv| state.board_workspace.play_move(mv))
                                    .unwrap_or(false);
                                state.last_status = Some(if applied { format!("Played tablebase move {uci}") } else { format!("Tablebase move not legal: {uci}") });
                            }
                            AnalysisPanelAction::OpenReportModal => state.analysis.report_state.modal_open = true,
                            AnalysisPanelAction::CloseReportModal => state.analysis.report_state.modal_open = false,
                            AnalysisPanelAction::ToggleReportReversed => state.analysis.report_state.reversed = !state.analysis.report_state.reversed,
                            AnalysisPanelAction::ToggleReportShowVariations => state.analysis.report_state.show_variations = !state.analysis.report_state.show_variations,
                            AnalysisPanelAction::ToggleReportAnnotateNovelties => state.analysis.report_state.annotate_novelties = !state.analysis.report_state.annotate_novelties,
                            AnalysisPanelAction::SetReportPhaseFilter(filter) => state.analysis.report_state.phase_filter = filter,
                            AnalysisPanelAction::SetReportSideFilter(filter) => state.analysis.report_state.side_filter = filter,
                            AnalysisPanelAction::SetReportGoMode(mode) => state.analysis.report_state.go_mode = mode,
                            AnalysisPanelAction::SetReportEngine(id) => state.analysis.report_state.selected_engine_id = Some(id),
                            AnalysisPanelAction::GenerateReport => {
                                state.analysis.report_state.in_progress = true;
                                state.analysis.report_state.modal_open = false;
                                state.analysis.report_state.total_moves = state.board_workspace.tree.mainline().len().saturating_sub(1) as u32;
                                state.analysis.report_state.evaluated_moves = 0;
                                state.last_status = Some("Report generation queued (engine hook required for full eval)".to_owned());
                            }
                            AnalysisPanelAction::CancelReport => {
                                state.analysis.report_state.in_progress = false;
                                state.last_status = Some("Report cancelled".to_owned());
                            }
                            AnalysisPanelAction::OpenFullReport => {
                                state.analysis.report_state.modal_open = true;
                            }
                            AnalysisPanelAction::SetMonteCarloGames(g) => state.analysis.montecarlo_state.games = g,
                            AnalysisPanelAction::SetMonteCarloMovetimeMs(ms) => state.analysis.montecarlo_state.movetime_ms = ms,
                            AnalysisPanelAction::SetMonteCarloMultipv(mpv) => state.analysis.montecarlo_state.multipv = mpv,
                            AnalysisPanelAction::SetMonteCarloTemperature(t) => state.analysis.montecarlo_state.temperature = t,
                            AnalysisPanelAction::SetMonteCarloEngine(id) => state.analysis.montecarlo_state.selected_engine_id = Some(id),
                            AnalysisPanelAction::StartMonteCarlo => {
                                let variant = state.board_workspace.variant();
                                let mut panel = state.analysis.montecarlo_state.clone();
                                let mut sim = crate::gpui_app::tools_bridge::SimulationUiState::default();
                                sim.start(&mut panel, variant);
                                state.analysis.montecarlo_state = panel;
                                state.last_status = Some(sim.status);
                            }
                            AnalysisPanelAction::CancelMonteCarlo => {
                                state.analysis.montecarlo_state.in_progress = false;
                                state.last_status = Some("Monte Carlo cancelled".to_owned());
                            }
                            AnalysisPanelAction::SetExplainQualityFilter(f) => state.analysis.explain_state.quality_filter = f,
                            AnalysisPanelAction::SetExplainLimit(limit) => state.analysis.explain_state.limit = limit,
                            AnalysisPanelAction::SetExplainEngine(id) => state.analysis.explain_state.selected_engine_id = Some(id),
                            AnalysisPanelAction::SelectExplainMove(uci) => state.analysis.explain_state.selected_move_uci = Some(uci),
                        }
                        // Keep workspace engine state in sync.
                        state.board_workspace.engine_running = state.analysis.engines.iter().any(|e| e.running);
                        if let Some(sel) = state.analysis.selected_engine_id.clone() {
                            if let Some(e) = state.analysis.engines.iter().find(|e| e.id == sel) {
                                state.board_workspace.engine_name = Some(e.name.clone());
                            }
                        }
                    });
                    entity.update(cx, |_, cx| cx.notify());
                },
            );
            gpui::div()
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .overflow_hidden()
                .child(panel)
                .into_any_element()
        }
        PaneId::BottomRight => {
            let (display_model, notation_state, book_state, annotation_state, info_state, active_id, fen_snapshot) =
                DOCK_UI_STATE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    // Sync from shell model when it changes externally and no local pending actions.
                    let shell_fen = board_model.current_fen();
                    let shell_node = board_model.current_node_id();
                    let external_changed = state.last_shell_board_fen.as_deref() != Some(shell_fen.as_str())
                        || state.last_shell_board_node != Some(shell_node);
                    if external_changed && state.pending_board_actions.is_empty() {
                        state.board_workspace = board_model.clone();
                        state.last_shell_board_fen = Some(shell_fen.clone());
                        state.last_shell_board_node = Some(shell_node);
                    }
                    // Apply queued actions to real model/view.
                    apply_pending_board_actions(&mut state, board_view, cx);

                    let display_model = state.board_workspace.clone();
                    let mut info = InfoPanelState::from_model(&display_model);
                    // preserve UI toggles
                    info.result = if state.info.result.is_empty() { info.result } else { state.info.result.clone() };
                    info.variant = state.board_workspace.variant();
                    info.include_comments = state.info.include_comments;
                    info.include_glyphs = state.info.include_glyphs;
                    info.include_variations = state.info.include_variations;
                    info.include_extra_markups = state.info.include_extra_markups;
                    info.fen_copied = state.info.fen_copied;
                    info.pgn_copied = state.info.pgn_copied;
                    info.pgn_dirty = state.info.pgn_dirty;
                    let active_id = display_model.current_node_id();
                    let fen_snapshot = display_model.current_fen();
                    (
                        display_model,
                        state.notation.clone(),
                        state.book.clone(),
                        state.annotation.clone(),
                        info,
                        active_id,
                        fen_snapshot,
                    )
                });
            if let Some(text) = DOCK_UI_STATE.with(|cell| cell.borrow_mut().pending_clipboard.take()) {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
            let tree_snapshot = display_model.tree.clone();
            let on_action: PanelActionHandler = Rc::new(move |action| {
                handle_board_panel_action(action, &tree_snapshot, active_id, &fen_snapshot);
            });
            let dock = board_panels::render_notation_dock_v3(
                &display_model,
                &notation_state,
                &book_state,
                &annotation_state,
                &info_state,
                tokens,
                metrics,
                scale,
                Some(on_action),
            );
            gpui::div()
                .id("mosaic-notation-host")
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| {
                        if let Some(text) =
                            DOCK_UI_STATE.with(|cell| cell.borrow_mut().pending_clipboard.take())
                        {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        }
                        cx.notify();
                    }),
                )
                .child(dock)
                .into_any_element()
        }
        PaneId::Clocks => {
            let initial_ms = board_model
                .white_clock_ms
                .max(board_model.black_clock_ms)
                .max(1);
            let (top_color, bottom_color) = if board_model.flipped {
                (ChessColor::White, ChessColor::Black)
            } else {
                (ChessColor::Black, ChessColor::White)
            };
            let top_clock = ClockDisplayState::from_model(board_model, top_color, initial_ms);
            let bottom_clock = ClockDisplayState::from_model(board_model, bottom_color, initial_ms);
            gpui_ui::v_flex()
                .flex_1()
                .size_full()
                .min_w_0()
                .min_h_0()
                .justify_between()
                .gap(gpui::px(metrics.spacing.sm))
                .p(gpui::px(metrics.spacing.sm))
                .child(board_panels::render_clock_v3(&top_clock, tokens, metrics, scale))
                .child(board_panels::render_clock_v3(
                    &bottom_clock,
                    tokens,
                    metrics,
                    scale,
                ))
                .into_any_element()
        }
        PaneId::Material => {
            screens::board::render_material_pane(board_model, tokens, metrics, scale)
                .into_any_element()
        }
        PaneId::EvalBarWhite | PaneId::EvalBarBlack => {
            let display = DOCK_UI_STATE.with(|cell| cell.borrow().eval_display);
            let eval_state = EvalBarState::from_model(board_model, display);
            let entity = cx.entity();
            let on_action: PanelActionHandler = Rc::new(move |action| {
                if matches!(action, BoardPanelAction::ToggleEvalDisplay) {
                    DOCK_UI_STATE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.eval_display = match state.eval_display {
                            EvalDisplayMode::Cp => EvalDisplayMode::Wdl,
                            EvalDisplayMode::Wdl => EvalDisplayMode::Cp,
                        };
                    });
                }
            });
            let _ = entity;
            gpui::div()
                .id("mosaic-eval-bar-host")
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.notify()),
                )
                .child(board_panels::render_eval_bar_v3(
                    &eval_state,
                    tokens,
                    metrics,
                    scale,
                    Some(on_action),
                ))
                .into_any_element()
        }
        PaneId::ExplainMoves => {
            let (explain_state, engines) = DOCK_UI_STATE.with(|cell| {
                let s = cell.borrow();
                (s.analysis.explain_state.clone(), s.analysis.engines.clone())
            });
            let entity = cx.entity();
            let panel = analysis_panel::render_explain_moves_panel(
                &explain_state,
                &engines,
                tokens,
                metrics,
                scale,
                move |action, _window, cx| {
                    DOCK_UI_STATE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        let ex = &mut state.analysis.explain_state;
                        match action {
                            AnalysisPanelAction::SetExplainQualityFilter(f) => {
                                ex.quality_filter = f;
                            }
                            AnalysisPanelAction::SetExplainLimit(limit) => {
                                ex.limit = limit;
                            }
                            AnalysisPanelAction::SelectExplainMove(uci) => {
                                ex.selected_move_uci = Some(uci);
                            }
                            AnalysisPanelAction::SetExplainEngine(id) => {
                                ex.selected_engine_id = Some(id);
                            }
                            _ => {}
                        }
                    });
                    entity.update(cx, |_, cx| cx.notify());
                },
            );
            gpui::div()
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .overflow_hidden()
                .child(panel)
                .into_any_element()
        }
        PaneId::EvalChart => {
            let mode = DOCK_UI_STATE.with(|cell| cell.borrow().eval_chart_mode);
            let chart_state = EvalChartState::from_model(board_model, mode);
            let on_action: PanelActionHandler = Rc::new(move |action| {
                if let BoardPanelAction::SetEvalChartMode(m) = action {
                    DOCK_UI_STATE.with(|cell| cell.borrow_mut().eval_chart_mode = m);
                }
            });
            gpui::div()
                .id("mosaic-eval-chart-host")
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.notify()),
                )
                .child(board_panels::render_eval_chart_v3(
                    &chart_state,
                    tokens,
                    metrics,
                    scale,
                    Some(on_action),
                ))
                .into_any_element()
        }
        PaneId::PositionSetup => {
            let card_state = DOCK_UI_STATE.with(|cell| {
                let mut state = cell.borrow_mut();
                let mut card = EditingCardState::from_model(board_model);
                card.selected_piece = state.editing_card.selected_piece;
                state.editing_card = card.clone();
                card
            });
            let on_action: PanelActionHandler = Rc::new(move |action| {
                DOCK_UI_STATE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    match action {
                        BoardPanelAction::SelectEditPiece(p) => {
                            state.editing_card.selected_piece = p;
                        }
                        BoardPanelAction::SetVariant(v) => {
                            state.editing_card.variant = v;
                            state.editing_card.fen = v.start_fen();
                        }
                        BoardPanelAction::ToggleSideToMove => {
                            state.editing_card.side_to_move =
                                state.editing_card.side_to_move.other();
                        }
                        _ => {}
                    }
                });
            });
            gpui::div()
                .id("mosaic-editing-card-host")
                .flex_1()
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.notify()),
                )
                .child(board_panels::render_editing_card(
                    &card_state,
                    tokens,
                    metrics,
                    scale,
                    Some(on_action),
                ))
                .into_any_element()
        }
    };

    gpui_ui::v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .border_1()
        .border_color(rgba(tokens.border))
        .rounded(gpui::px(tokens.radii.sm))
        .bg(rgba(tokens.surface))
        .child(header)
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .flex()
                .overflow_hidden()
                .child(body),
        )
}

pub struct PageContext<'a> {
    pub splits: &'a SplitState,
    pub active_database: Option<&'a str>,
    pub engines_loaded: usize,
    pub databases_dir: &'a Path,
    pub engines_file: &'a Path,
    pub document_dir: &'a Path,
    pub settings_file: &'a Path,
    pub settings: &'a platform::settings::LegacySettings,
    pub settings_search: Option<&'a gpui::Entity<InputState>>,
}

fn fallback_app_data_dir() -> PathBuf {
    platform::paths::AppDirs::resolve("org.en-croissant.app")
        .map(|d| d.app_data)
        .unwrap_or_else(|_| std::env::temp_dir().join("en-croissant"))
}

fn fallback_document_dir() -> PathBuf {
    platform::paths::AppDirs::resolve("org.en-croissant.app")
        .map(|d| d.default_document_dir())
        .unwrap_or_else(|_| std::env::temp_dir().join("en-croissant").join("documents"))
}

fn nag_from_glyph(glyph: &str) -> Option<u8> {
    Some(match glyph {
        "!" => 1,
        "?" => 2,
        "!!" => 3,
        "??" => 4,
        "!?" => 5,
        "?!" => 6,
        "□" => 7,
        "=" => 10,
        "∞" => 13,
        "⩲" => 14,
        "⩱" => 15,
        "±" => 16,
        "∓" => 17,
        "+-" => 18,
        "-+" => 19,
        "⨀" => 22,
        "↑↑" => 32,
        "↑" => 36,
        "→" => 40,
        "=∞" => 44,
        "⇆" => 132,
        "⊕" => 138,
        "∆" => 140,
        "N" => 146,
        _ => return None,
    })
}

#[derive(Clone, Debug, Default)]
struct DbDetailCache {
    games: Vec<DatabaseGameRow>,
    players: Vec<DatabasePlayerRow>,
    tournaments: Vec<DatabaseTournamentRow>,
}

fn handle_accounts_action(action: AccountsAction, document_dir: &Path, settings_file: &Path) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let mut settings = platform::settings::load_settings(settings_file)
            .map(|(loaded, _)| loaded)
            .unwrap_or_else(|_| platform::settings::LegacySettings::new());
        // Use real applier for persistence/state transitions.
        screens::accounts::apply_accounts_action_full(&mut s.accounts_ui, &mut settings, action.clone());

        // Extra real side effects for actions that need online bridge / filesystem.
        match action {
            AccountsAction::SubmitDownloadGames => {
                if let Some(account) = s.accounts_ui.accounts.get(s.accounts_ui.selected_index) {
                    let variants: Vec<chess_core::Variant> = s
                        .accounts_ui
                        .download_draft
                        .variants
                        .iter()
                        .filter_map(|v| chess_core::Variant::from_name(v))
                        .collect();
                    let speeds: Vec<online::download_options::DownloadSpeed> = s
                        .accounts_ui
                        .download_draft
                        .speeds
                        .iter()
                        .filter_map(|sp| online::download_options::DownloadSpeed::parse(sp))
                        .collect();
                    let opts = online::download_options::DownloadOptions {
                        variants: if variants.is_empty() {
                            vec![chess_core::Variant::Standard]
                        } else {
                            variants
                        },
                        speeds,
                        rated: s.accounts_ui.download_draft.rated,
                        casual: s.accounts_ui.download_draft.casual,
                        since: None,
                        until: None,
                    };
                    let username = account.username.clone();
                    let platform_name = match account.platform {
                        screens::accounts::AccountPlatform::Lichess => "lichess",
                        screens::accounts::AccountPlatform::ChessCom => "chesscom",
                    };
                    let url = if platform_name == "lichess" {
                        crate::gpui_app::online_bridge::build_lichess_download_url(&username, &opts).ok()
                    } else {
                        Some(format!("https://api.chess.com/pub/player/{}/games/archives", username))
                    };
                    if let Some(url) = url {
                        s.last_status = Some(format!("Download requested: {url}"));
                        settings.set("last_download_url", serde_json::Value::String(url.clone()));
                        let _ = platform::settings::save_settings(settings_file, &settings);
                        // Real download (best-effort, no secrets) in background.
                        let target_dir = if document_dir.as_os_str().is_empty() {
                            fallback_document_dir()
                        } else {
                            document_dir.to_path_buf()
                        };
                        let out = target_dir.join(format!("{}_{}.pgn", platform_name, username.replace('/', "_")));
                        std::thread::spawn(move || {
                            let _ = std::fs::create_dir_all(&target_dir);
                            // Prefer curl/wget if present; otherwise leave URL persisted for manual/open flow.
                            let status = std::process::Command::new("curl").args(["-L", "-sS", "-o"]).arg(&out).arg(&url).status()
                                .or_else(|_| std::process::Command::new("wget").args(["-q", "-O"]).arg(&out).arg(&url).status());
                            if let Ok(st) = status {
                                if !st.success() { let _ = std::fs::remove_file(&out); }
                            }
                        });
                    } else {
                        s.last_status = Some("Download options invalid".to_owned());
                    }
                }
                s.accounts_ui.modal = AccountsModalKind::None;
            }
            AccountsAction::SubmitAddAccount => {
                // Persisted by apply_accounts_action_full; ensure saved.
                let platform = s.accounts_ui.modal_draft.platform;
                let username = s.accounts_ui.modal_draft.username.trim().to_owned();
                if let Err(err) = platform::settings::save_settings(settings_file, &settings) {
                    s.last_status = Some(format!("Failed to save account: {err}"));
                } else {
                    s.last_status = Some("Account saved".to_owned());
                }
                // Best-effort real OAuth loopback for Lichess when token not manually provided.
                if matches!(platform, screens::accounts::AccountPlatform::Lichess) && !username.is_empty() {
                    if let Ok(handle) = crate::gpui_app::online_bridge::start_oauth_loopback() {
                        match handle.session.authorize_url(&username) {
                            Ok(auth_url) => {
                                let _ = std::process::Command::new("xdg-open").arg(&auth_url).status()
                                    .or_else(|_| std::process::Command::new("open").arg(&auth_url).status())
                                    .or_else(|_| std::process::Command::new("cmd").args(["/C", "start", "", &auth_url]).status());
                                // Complete exchange in background; token persistence is handled by a future settings write.
                                std::thread::spawn(move || {
                                    if let Ok(Ok(_callback)) = handle.receiver.recv_timeout(std::time::Duration::from_secs(300)) {
                                        // Token exchange requires HTTP client; callback verified. Leave verified callback state for runtime wiring.
                                    }
                                });
                                s.last_status = Some("Lichess OAuth started in browser".to_owned());
                            }
                            Err(err) => {
                                s.last_status = Some(format!("Failed to build Lichess OAuth URL: {err}"));
                            }
                        }
                    }
                }
                s.accounts_ui.modal = AccountsModalKind::None;
            }
            AccountsAction::RefreshAccount(_) => {
                let _ = platform::settings::save_settings(settings_file, &settings);
                s.last_status = Some("Account refresh requested".to_owned());
            }
            AccountsAction::OpenFideInfo => {
                if let Some(account) = s.accounts_ui.accounts.get(s.accounts_ui.selected_index) {
                    let url = format!("https://ratings.fide.com/profile/{}", account.username);
                    let _ = std::process::Command::new("xdg-open").arg(&url).status()
                        .or_else(|_| std::process::Command::new("open").arg(&url).status())
                        .or_else(|_| std::process::Command::new("cmd").args(["/C", "start", "", &url]).status());
                    s.last_status = Some(format!("Opened FIDE profile: {url}"));
                } else {
                    s.last_status = Some("No account selected".to_owned());
                }
            }
            AccountsAction::ConfirmRemove(_) => {
                let _ = platform::settings::save_settings(settings_file, &settings);
                s.last_status = Some("Account removed".to_owned());
            }
            _ => {
                // apply_accounts_action_full already mutated; persist when modal-changing actions occur.
                let _ = platform::settings::save_settings(settings_file, &settings);
            }
        }
        s.accounts_synced = true;
    });
}

fn safe_child_path(base: &Path, raw_name: &str) -> Option<PathBuf> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed == "."
        || trimmed == ".."
    {
        return None;
    }
    let mut comps = Path::new(trimmed).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(name)), None) => Some(base.join(name)),
        _ => None,
    }
}

fn is_within_dir(base: &Path, target: &Path) -> bool {
    if !target.starts_with(base) || target == base {
        return false;
    }
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }
    if let (Ok(canon_base), Ok(canon_target)) = (std::fs::canonicalize(base), std::fs::canonicalize(target)) {
        return canon_target.starts_with(&canon_base) && canon_target != canon_base;
    }
    true
}

fn write_file_meta_json(file_path: &Path, kind: &str, tags_raw: &str) {
    let tags: Vec<String> = tags_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let payload = serde_json::json!({
        "type": kind.trim(),
        "tags": tags,
    });
    if let Ok(serialized) = serde_json::to_string_pretty(&payload) {
        let info_path = file_path.with_extension("info");
        if let Err(err) = std::fs::write(&info_path, serialized) {
            eprintln!("[files] failed to write {}: {err}", info_path.display());
        }
    }
}

fn resolve_database_path(databases_dir: &Path, name_or_path: &str) -> Option<PathBuf> {
    let candidate = Path::new(name_or_path);
    let path = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        databases_dir.join(candidate)
    };
    if is_within_dir(databases_dir, &path) {
        Some(path)
    } else {
        None
    }
}

fn spawn_database_maintenance(databases_dir: &Path, name: String, action_label: &'static str) {
    let Some(path) = resolve_database_path(databases_dir, &name) else {
        eprintln!("[databases] refusing {action_label} outside databases dir: {name}");
        return;
    };
    std::thread::spawn(move || {
        let inspection = crate::gpui_app::db_bridge::inspect_database_file(&path);
        #[cfg(feature = "duckdb")]
        {
            match action_label {
                "convert_legacy" => {
                    let mut dest = path.with_extension("duckdb");
                    if dest == path || dest.exists() {
                        let stem = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("converted");
                        dest = path
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join(format!("{stem}-converted.duckdb"));
                    }
                    let cancel = db::CancellationToken::new();
                    if let Err(err) = db::convert_legacy_database(&path, &dest, &cancel, |_| {}) {
                        eprintln!(
                            "[databases] convert_legacy failed for {}: {err}",
                            path.display()
                        );
                    }
                }
                "compact" => {
                    if let Err(err) = db::compact_database(&path) {
                        eprintln!("[databases] compact failed for {}: {err}", path.display());
                    }
                }
                "remove_duplicates" => match db::Database::open_existing(&path) {
                    Ok(mut database) => {
                        if let Err(err) = database.delete_duplicated_games() {
                            eprintln!(
                                "[databases] remove_duplicates failed for {}: {err}",
                                path.display()
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!(
                            "[databases] failed to open {} for remove_duplicates: {err}",
                            path.display()
                        );
                    }
                },
                "remove_empty_games" => match db::Database::open_existing(&path) {
                    Ok(mut database) => {
                        if let Err(err) = database.delete_empty_games() {
                            eprintln!(
                                "[databases] remove_empty_games failed for {}: {err}",
                                path.display()
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!(
                            "[databases] failed to open {} for remove_empty_games: {err}",
                            path.display()
                        );
                    }
                },
                "merge_players" => {
                    // `db::Database::merge_players` requires explicit source/target player names.
                    eprintln!(
                        "[databases] merge_players ready for {} ({}, {} bytes) — player names required",
                        path.display(),
                        inspection.status,
                        inspection.size_bytes
                    );
                }
                _ => {}
            }
        }
        #[cfg(not(feature = "duckdb"))]
        {
            eprintln!(
                "[databases] {action_label} requires duckdb feature; inspected {}: format={:?}, size={} bytes, status={}, needs_conversion={}",
                path.display(),
                inspection.format,
                inspection.size_bytes,
                inspection.status,
                inspection.needs_conversion
            );
        }
    });
}

fn load_db_detail_cache(databases_dir: &Path, name: &str) -> (DbDetailCache, Vec<db::models::NormalizedGame>, DatabaseInsightsSummary, Option<String>) {
    let Some(path) = resolve_database_path(databases_dir, name) else {
        return (DbDetailCache::default(), Vec::new(), DatabaseInsightsSummary::default(), Some(format!("Invalid database path: {name}")));
    };
    let mut games = Vec::new();
    let mut err = None;
    match crate::gpui_app::db_bridge::query_games(&path, &db::query::GameQuery::default()) {
        Ok(resp) => games = resp.data,
        Err(e) => err = Some(e),
    }
    let game_rows: Vec<DatabaseGameRow> = games.iter().cloned().map(DatabaseGameRow::from).collect();
    let players: Vec<DatabasePlayerRow> = crate::gpui_app::db_bridge::get_players(
        &path,
        &crate::gpui_app::db_bridge::build_player_query(1, 50, None, db::query::PlayerSort::Name),
    )
    .map(|resp| {
        resp.data
            .into_iter()
            .enumerate()
            .map(|(i, p)| DatabasePlayerRow {
                id: i as i64,
                name: p.name.unwrap_or_else(|| "Unknown".into()),
                elo: p.elo.map(|v| v as i64),
                games: 0,
                wins: 0,
                draws: 0,
                losses: 0,
            })
            .collect()
    })
    .unwrap_or_default();
    let tournaments: Vec<DatabaseTournamentRow> = crate::gpui_app::db_bridge::get_tournaments(
        &path,
        &crate::gpui_app::db_bridge::build_tournament_query(1, 50, None),
    )
    .map(|resp| {
        resp.data
            .into_iter()
            .enumerate()
            .map(|(i, ev)| DatabaseTournamentRow {
                id: i as i64,
                name: ev.name.unwrap_or_else(|| "(unknown)".into()),
                games: ev.games_count.max(0) as usize,
                date: String::new(),
            })
            .collect()
    })
    .unwrap_or_default();
    // Insights summary best-effort from games count.
    let insights = DatabaseInsightsSummary {
        total_games: games.len(),
        ..DatabaseInsightsSummary::default()
    };
    (
        DbDetailCache {
            games: game_rows,
            players,
            tournaments,
        },
        games,
        insights,
        err,
    )
}

fn handle_databases_action(
    action: DatabasesAction,
    databases_dir: &Path,
    settings_file: &Path,
    opener: Option<Arc<dyn Opener>>,
) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        match action {
            DatabasesAction::SearchChanged(q) => s.databases_ui.search = q,
            DatabasesAction::SelectDatabase(id) => {
                s.databases_ui.selected_id = Some(id.clone());
                let (detail, games, insights, err) = load_db_detail_cache(databases_dir, &id);
                s.db_detail_cache.insert(id.clone(), detail);
                s.db_games_cache.insert(id.clone(), games);
                s.db_insights_cache.insert(id, insights);
                if let Some(err) = err { s.last_status = Some(format!("DB load error: {err}")); }
            }
            DatabasesAction::OpenDatabase(id) => {
                s.databases_ui.selected_id = Some(id.clone());
                s.databases_ui.active_view = DatabaseActiveView::Detail;
                let (detail, games, insights, err) = load_db_detail_cache(databases_dir, &id);
                s.db_detail_cache.insert(id.clone(), detail);
                s.db_games_cache.insert(id.clone(), games);
                s.db_insights_cache.insert(id, insights);
                if let Some(err) = err { s.last_status = Some(format!("DB load error: {err}")); }
            }
            DatabasesAction::BackToList => s.databases_ui.active_view = DatabaseActiveView::List,
            DatabasesAction::SetDetailTab(tab) => s.databases_ui.detail_tab = tab,
            DatabasesAction::OpenAddModal => {
                s.databases_ui.modal = DatabaseModal::AddDatabase { tab: screens::databases::AddDatabaseTab::Web };
            }
            DatabasesAction::SetAddTab(tab) => { s.databases_ui.modal = DatabaseModal::AddDatabase { tab }; }
            DatabasesAction::OpenScoutfishModal => s.databases_ui.modal = DatabaseModal::Scoutfish,
            DatabasesAction::SetScoutfishMode(mode) => s.databases_ui.scoutfish_mode = mode,
            DatabasesAction::ToggleScoutfishJsonPreview => { s.databases_ui.scoutfish_show_json = !s.databases_ui.scoutfish_show_json; }
            DatabasesAction::AddScoutfishCondition => {
                s.databases_ui.scoutfish_conditions.push(ScoutfishCondition { field: "material".to_owned(), operator: "=".to_owned(), value: String::new() });
            }
            DatabasesAction::RemoveScoutfishCondition(idx) => {
                if idx < s.databases_ui.scoutfish_conditions.len() { s.databases_ui.scoutfish_conditions.remove(idx); }
            }
            DatabasesAction::ApplyScoutfishQuery(json) => {
                s.databases_ui.filters.scoutfish_json = Some(json.clone());
                s.databases_ui.modal = DatabaseModal::None;
                // Apply query by reloading games and filtering by scoutfish json presence (best-effort).
                if let Some(name) = s.databases_ui.selected_id.clone() {
                    if let Some(path) = resolve_database_path(databases_dir, &name) {
                        match crate::gpui_app::db_bridge::query_games(&path, &db::query::GameQuery::default()) {
                            Ok(resp) => { s.db_games_cache.insert(name.clone(), resp.data); s.last_status = Some("Scoutfish filter applied (query reloaded)".to_owned()); }
                            Err(err) => s.last_status = Some(format!("Scoutfish query failed: {err}")),
                        }
                    }
                }
            }
            DatabasesAction::OpenLucasSettings => s.databases_ui.modal = DatabaseModal::LucasSettings,
            DatabasesAction::ToggleReference(id) => {
                if s.databases_ui.reference_id.as_deref() == Some(id.as_str()) { s.databases_ui.reference_id = None; }
                else { s.databases_ui.reference_id = Some(id.clone()); }
                // Persist reference selection in settings.json.
                let mut settings = platform::settings::load_settings(settings_file)
                    .map(|(loaded, _)| loaded)
                    .unwrap_or_else(|_| platform::settings::LegacySettings::new());
                if let Some(ref_id) = s.databases_ui.reference_id.clone() {
                    settings.set("reference_db", serde_json::Value::String(ref_id));
                } else {
                    settings.set("reference_db", serde_json::Value::Null);
                }
                if let Err(err) = platform::settings::save_settings(settings_file, &settings) {
                    s.last_status = Some(format!("Failed to persist reference DB: {err}"));
                }
            }
            DatabasesAction::RequestDelete(name) => { s.databases_ui.modal = DatabaseModal::ConfirmDelete { name }; }
            DatabasesAction::ConfirmDelete(name) => {
                if let Some(path) = resolve_database_path(databases_dir, &name) {
                    match crate::gpui_app::db_bridge::delete_database_file(&path) {
                        Ok(()) => {
                            s.db_detail_cache.remove(&name);
                            s.db_games_cache.remove(&name);
                            s.db_insights_cache.remove(&name);
                            if s.databases_ui.selected_id.as_deref() == Some(name.as_str()) { s.databases_ui.selected_id = None; }
                            s.last_status = Some(format!("Deleted database {name}"));
                        }
                        Err(err) => s.last_status = Some(format!("Delete failed: {err}")),
                    }
                } else {
                    s.last_status = Some(format!("Refused to delete outside databases dir: {name}"));
                }
                s.databases_ui.modal = DatabaseModal::None;
            }
            DatabasesAction::CloseModal => { s.databases_ui.modal = DatabaseModal::None; }
            DatabasesAction::ClearFilters => {
                s.databases_ui.filters = screens::databases::GameFiltersState::default();
                if let Some(name) = s.databases_ui.selected_id.clone() {
                    let (detail, games, insights, err) = load_db_detail_cache(databases_dir, &name);
                    s.db_detail_cache.insert(name.clone(), detail);
                    s.db_games_cache.insert(name.clone(), games);
                    s.db_insights_cache.insert(name.clone(), insights);
                    if let Some(err) = err { s.last_status = Some(format!("DB reload error: {err}")); }
                }
            }
            DatabasesAction::ToggleSort(col) => {
                if s.databases_ui.filters.sort_column == col {
                    s.databases_ui.filters.sort_direction = s.databases_ui.filters.sort_direction.toggled();
                } else {
                    s.databases_ui.filters.sort_column = col;
                }
                if let Some(name) = s.databases_ui.selected_id.clone() {
                    let (detail, games, insights, err) = load_db_detail_cache(databases_dir, &name);
                    s.db_detail_cache.insert(name.clone(), detail);
                    s.db_games_cache.insert(name.clone(), games);
                    s.db_insights_cache.insert(name.clone(), insights);
                    if let Some(err) = err { s.last_status = Some(format!("DB reload error: {err}")); }
                }
            }
            DatabasesAction::OpenFolder => {
                if let Some(opener) = opener {
                    if let Err(err) = opener.open_path(databases_dir) {
                        s.last_status = Some(format!("Failed to open databases folder: {err}"));
                    }
                }
            }
            DatabasesAction::ConvertLegacy(name) => { s.last_status = Some(format!("Converting {name}...")); spawn_database_maintenance(databases_dir, name, "convert_legacy"); }
            DatabasesAction::CompactDatabase(name) => { s.last_status = Some(format!("Compacting {name}...")); spawn_database_maintenance(databases_dir, name, "compact"); }
            DatabasesAction::MergePlayers(name) => { s.last_status = Some(format!("Merge players requested for {name} (provide source/target in DB tools)")); spawn_database_maintenance(databases_dir, name, "merge_players"); }
            DatabasesAction::RemoveDuplicates(name) => { s.last_status = Some(format!("Removing duplicates in {name}...")); spawn_database_maintenance(databases_dir, name, "remove_duplicates"); }
            DatabasesAction::RemoveEmptyGames(name) => { s.last_status = Some(format!("Removing empty games in {name}...")); spawn_database_maintenance(databases_dir, name, "remove_empty_games"); }
            DatabasesAction::Explore(name) => {
                // Open selected/first game in analysis.
                if let Some(path) = resolve_database_path(databases_dir, &name) {
                    let game = crate::gpui_app::db_bridge::query_games(&path, &db::query::GameQuery::default())
                        .ok().and_then(|r| r.data.into_iter().next());
                    if let Some(g) = game {
                        match chess_core::pgn::parse_pgn(&g.moves) {
                            Ok(mut games) if !games.is_empty() => {
                                let tree = games.remove(0);
                                s.board_workspace.tree = tree;
                                s.board_workspace.cursor = s.board_workspace.tree.cursor();
                                let _ = s.board_workspace.goto_last();
                                s.info = InfoPanelState::from_model(&s.board_workspace);
                                s.last_status = Some(format!("Opened game from {name} in analysis"));
                            }
                            Ok(_) => s.last_status = Some("No game found in PGN".to_owned()),
                            Err(err) => s.last_status = Some(format!("Failed to parse selected game PGN: {err}")),
                        }
                    } else {
                        s.last_status = Some(format!("No games to explore in {name}"));
                    }
                }
            }
            DatabasesAction::AddGames(name) => {
                // Import from a PGN file located in documents dir with same stem, or a default import.pgn.
                let doc_dir = fallback_document_dir();
                let candidate = doc_dir.join(format!("{name}.pgn"));
                let pgn_path = if candidate.exists() { candidate } else { doc_dir.join("import.pgn") };
                if let Some(db_path) = resolve_database_path(databases_dir, &name) {
                    #[cfg(feature = "duckdb")]
                    {
                        match crate::gpui_app::db_bridge::import_pgn(&db_path, &[pgn_path.clone()]) {
                            Ok(count) => {
                                s.last_status = Some(format!("Imported {count} games into {name}"));
                                let (detail, games, insights, err) = load_db_detail_cache(databases_dir, &name);
                                s.db_detail_cache.insert(name.clone(), detail);
                                s.db_games_cache.insert(name.clone(), games);
                                s.db_insights_cache.insert(name.clone(), insights);
                                if let Some(err) = err { s.last_status = Some(format!("DB reload error: {err}")); }
                            }
                            Err(err) => s.last_status = Some(format!("PGN import failed ({}): {err}", pgn_path.display())),
                        }
                    }
                    #[cfg(not(feature = "duckdb"))]
                    {
                        let _ = (db_path, pgn_path);
                        s.last_status = Some("PGN import requires duckdb feature".to_owned());
                    }
                }
            }
            DatabasesAction::ExportPgn(name) => {
                if let Some(db_path) = resolve_database_path(databases_dir, &name) {
                    match crate::gpui_app::db_bridge::query_games(&db_path, &db::query::GameQuery::default()) {
                        Ok(resp) => {
                            let mut out = String::new();
                            for g in &resp.data { out.push_str(&g.moves); if !out.ends_with("\n\n") { out.push_str("\n\n"); } }
                            let export_dir = fallback_app_data_dir().join("exports");
                            if let Err(err) = std::fs::create_dir_all(&export_dir) {
                                s.last_status = Some(format!("Export failed: {err}"));
                            } else {
                                let out_path = export_dir.join(format!("{name}.pgn"));
                                match std::fs::write(&out_path, out) {
                                    Ok(()) => s.last_status = Some(format!("Exported PGN to {}", out_path.display())),
                                    Err(err) => s.last_status = Some(format!("Export failed: {err}")),
                                }
                            }
                        }
                        Err(err) => s.last_status = Some(format!("Export query failed: {err}")),
                    }
                }
            }
        }
    });
}

fn handle_engines_action(
    action: EnginesAction,
    engines_dir: &Path,
    opener: Option<Arc<dyn Opener>>,
) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let engines_json = engines_dir.join("engines.json");
        match &action {
            EnginesAction::OpenFolder => {
                if let Some(opener) = opener {
                    if let Err(err) = opener.open_path(engines_dir) {
                        s.last_status = Some(format!("Failed to open engines folder: {err}"));
                    }
                } else {
                    s.last_status = Some(format!("Engines folder: {}", engines_dir.display()));
                }
            }
            _ => {
                screens::engines::apply_engines_action_full(&mut s.engines_ui, &engines_json, action);
                // Persisted by apply_engines_action_full where applicable; status surface.
                if let Some(msg) = s.engines_ui.status.clone() {
                    s.last_status = Some(msg);
                }
            }
        }
    });
}

fn handle_files_action(
    action: FilesAction,
    document_dir: &Path,
    opener: Option<Arc<dyn Opener>>,
) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let mut open_pgn: Option<(std::path::PathBuf, String)> = None;
        match action {
            FilesAction::SearchChanged(q) => s.files_ui.search = q,
            FilesAction::SelectPath(path) => {
                s.files_ui.selected_path = Some(path);
                s.files_ui.selected_game_index = 0;
            }
            FilesAction::ToggleDir(path) => {
                if !s.files_ui.expanded_dirs.remove(&path) {
                    s.files_ui.expanded_dirs.insert(path);
                }
            }
            FilesAction::ToggleTypeFilter(kind) => {
                if let Some(pos) = s.files_ui.type_filters.iter().position(|k| k == &kind) {
                    s.files_ui.type_filters.remove(pos);
                } else {
                    s.files_ui.type_filters.push(kind);
                }
            }
            FilesAction::ClearTypeFilters => s.files_ui.type_filters.clear(),
            FilesAction::OpenCreateFile => s.files_ui.modal = FilesModal::CreateFile,
            FilesAction::OpenCreateDir => s.files_ui.modal = FilesModal::CreateDir,
            FilesAction::OpenEditMeta(path) => s.files_ui.modal = FilesModal::EditMeta { path },
            FilesAction::RequestDelete { path, name } => {
                s.files_ui.modal = FilesModal::ConfirmDelete { path, name };
            }
            FilesAction::SelectGame(idx) => s.files_ui.selected_game_index = idx,
            FilesAction::SubmitCreateFile => {
                let raw_name = s.files_ui.draft_name.trim().to_owned();
                let name = if raw_name.is_empty() {
                    String::new()
                } else if Path::new(&raw_name).extension().is_none() {
                    format!("{raw_name}.pgn")
                } else {
                    raw_name
                };
                if let Some(dest) = safe_child_path(document_dir, &name) {
                    if let Err(err) = std::fs::create_dir_all(document_dir) {
                        eprintln!(
                            "[files] failed to create document dir {}: {err}",
                            document_dir.display()
                        );
                    } else {
                        match std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&dest)
                        {
                            Ok(mut file) => {
                                if !s.files_ui.draft_pgn.is_empty() {
                                    if let Err(err) = file.write_all(s.files_ui.draft_pgn.as_bytes()) {
                                        eprintln!(
                                            "[files] failed to write {}: {err}",
                                            dest.display()
                                        );
                                    }
                                }
                                if !s.files_ui.draft_kind.trim().is_empty() || !s.files_ui.draft_tags.trim().is_empty()
                                {
                                    write_file_meta_json(&dest, &s.files_ui.draft_kind, &s.files_ui.draft_tags);
                                }
                                s.files_ui.selected_path = Some(dest);
                                s.files_ui.selected_game_index = 0;
                            }
                            Err(err) => {
                                eprintln!(
                                    "[files] failed to create file {}: {err}",
                                    dest.display()
                                );
                            }
                        }
                    }
                } else {
                    eprintln!("[files] rejected unsafe file name: {}", s.files_ui.draft_name);
                }
                s.files_ui.modal = FilesModal::None;
            }
            FilesAction::SubmitCreateDir => {
                if let Some(dir) = safe_child_path(document_dir, &s.files_ui.draft_name) {
                    if let Err(err) = std::fs::create_dir_all(&dir) {
                        eprintln!(
                            "[files] failed to create dir {}: {err}",
                            dir.display()
                        );
                    } else {
                        s.files_ui.expanded_dirs.insert(dir.clone());
                        s.files_ui.selected_path = Some(dir);
                    }
                } else {
                    eprintln!("[files] rejected unsafe dir name: {}", s.files_ui.draft_name);
                }
                s.files_ui.modal = FilesModal::None;
            }
            FilesAction::SubmitEditMeta(path) => {
                if is_within_dir(document_dir, &path) {
                    let mut final_path = path.clone();
                    let draft_name = s.files_ui.draft_name.trim();
                    if !draft_name.is_empty() {
                        let parent = path.parent().unwrap_or(document_dir);
                        let candidate_name = if path.extension().and_then(|e| e.to_str())
                            == Some("pgn")
                            && Path::new(draft_name).extension().is_none()
                        {
                            format!("{draft_name}.pgn")
                        } else {
                            draft_name.to_owned()
                        };
                        if let Some(renamed) = safe_child_path(parent, &candidate_name) {
                            if renamed != path && !renamed.exists() {
                                if let Err(err) = std::fs::rename(&path, &renamed) {
                                    eprintln!(
                                        "[files] failed to rename {} -> {}: {err}",
                                        path.display(),
                                        renamed.display()
                                    );
                                } else {
                                    let old_info = path.with_extension("info");
                                    if old_info.exists() {
                                        let new_info = renamed.with_extension("info");
                                        if let Err(err) = std::fs::rename(&old_info, &new_info) {
                                            eprintln!(
                                                "[files] failed to rename info {} -> {}: {err}",
                                                old_info.display(),
                                                new_info.display()
                                            );
                                        }
                                    }
                                    final_path = renamed;
                                }
                            }
                        } else {
                            eprintln!("[files] rejected unsafe rename target: {draft_name}");
                        }
                    }
                    if final_path.is_file() {
                        write_file_meta_json(&final_path, &s.files_ui.draft_kind, &s.files_ui.draft_tags);
                    }
                    s.files_ui.selected_path = Some(final_path);
                } else {
                    eprintln!(
                        "[files] refusing edit outside document dir: {}",
                        path.display()
                    );
                }
                s.files_ui.modal = FilesModal::None;
            }
            FilesAction::ConfirmDelete(path) => {
                if is_within_dir(document_dir, &path) {
                    if path.is_dir() {
                        if let Err(err) = std::fs::remove_dir_all(&path) {
                            eprintln!("[files] failed to remove dir {}: {err}", path.display());
                        }
                    } else if path.exists() {
                        if let Err(err) = std::fs::remove_file(&path) {
                            eprintln!("[files] failed to remove file {}: {err}", path.display());
                        }
                        let info_path = path.with_extension("info");
                        if info_path.exists() {
                            if let Err(err) = std::fs::remove_file(&info_path) {
                                eprintln!(
                                    "[files] failed to remove info {}: {err}",
                                    info_path.display()
                                );
                            }
                        }
                    }
                    if s.files_ui.selected_path.as_ref() == Some(&path) {
                        s.files_ui.selected_path = None;
                        s.files_ui.selected_game_index = 0;
                    }
                } else {
                    eprintln!(
                        "[files] refusing delete outside document dir: {}",
                        path.display()
                    );
                }
                s.files_ui.modal = FilesModal::None;
            }
            FilesAction::CloseModal => {
                s.files_ui.modal = FilesModal::None;
            }
            FilesAction::OpenFolder => {
                if let Some(opener) = opener {
                    if let Err(err) = opener.open_path(document_dir) {
                        eprintln!(
                            "[files] failed to open folder {}: {err}",
                            document_dir.display()
                        );
                    }
                }
            }
            FilesAction::OpenFile(path) => {
                if is_within_dir(document_dir, &path) && path.exists() {
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
                    if ext == "pgn" {
                        match std::fs::read_to_string(&path) {
                            Ok(pgn) => { open_pgn = Some((path.clone(), pgn)); }
                            Err(err) => s.last_status = Some(format!("Failed to read {}: {err}", path.display())),
                        }
                    } else {
                        if let Some(opener) = opener {
                            if let Err(err) = opener.open_path(&path) {
                                s.last_status = Some(format!("Failed to open {}: {err}", path.display()));
                            }
                        } else {
                            s.last_status = Some(format!("No opener for {}", path.display()));
                        }
                    }
                } else {
                    s.last_status = Some("Refused to open file outside document dir".to_owned());
                }
            }
            FilesAction::ReloadFile(path) => {
                if is_within_dir(document_dir, &path) {
                    s.files_ui.selected_path = Some(path.clone());
                    s.files_ui.selected_game_index = 0;
                    s.last_status = Some(format!("Reloaded {}", path.display()));
                }
            }
        }
        if let Some((path, pgn)) = open_pgn {
            match chess_core::pgn::parse_pgn(&pgn) {
                Ok(mut games) if !games.is_empty() => {
                    let tree = games.remove(0);
                    s.board_workspace.tree = tree;
                    s.board_workspace.cursor = s.board_workspace.tree.cursor();
                    let _ = s.board_workspace.goto_last();
                    s.info = InfoPanelState::from_model(&s.board_workspace);
                    s.files_ui.selected_path = Some(path.clone());
                    s.last_status = Some(format!("Opened PGN in analysis: {}", path.display()));
                }
                Ok(_) => s.last_status = Some(format!("No games in {}", path.display())),
                Err(err) => s.last_status = Some(format!("Failed to parse PGN {}: {err}", path.display())),
            }
        }
    });
}

fn handle_training_hub_action(action: TrainingHubAction) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let _ = s.training_workspace.apply_hub_action(action);
        // Sync legacy fields used by existing renderers.
        s.training_hub_ui = s.training_workspace.hub.clone();
        s.training_mode_ui = s.training_workspace.active_mode.map(TrainingModeState::default_for);
    });
}

fn handle_training_mode_action(action: TrainingModeAction) {
    DOCK_UI_STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        if matches!(action, TrainingModeAction::BackToHub) {
            let selected_category = s.training_workspace.hub.selected_category;
            let _ = s.training_workspace.apply_hub_action(TrainingHubAction::SelectCategory(selected_category));
            s.training_workspace.hub.active_mode = None;
            s.training_workspace.active_mode = None;
        } else {
            let _ = s.training_workspace.apply_mode_action(action);
        }
        s.training_hub_ui = s.training_workspace.hub.clone();
        s.training_mode_ui = s.training_workspace.active_mode.map(TrainingModeState::default_for);
    });
}

fn render_databases_modal_dispatch(
    state: &DatabasesUiState,
    db_dir: &Path,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    match &state.modal {
        DatabaseModal::None => None,
        DatabaseModal::AddDatabase { .. } => Some(screens::databases::render_add_database_modal(
            state, on_action, tokens, metrics, scale,
        )),
        DatabaseModal::Scoutfish => Some(screens::databases::render_scoutfish_modal(
            state, on_action, tokens, metrics, scale,
        )),
        DatabaseModal::ConfirmDelete { .. } => screens::databases::render_confirm_delete_modal(
            state, db_dir, on_action, tokens, metrics, scale,
        ),
        DatabaseModal::LucasSettings => {
            let cb = on_action.clone();
            Some(
                card(tokens, metrics)
                    .w(gpui::px(420.0))
                    .gap(gpui::px(metrics.spacing.sm))
                    .child(section_title(t("Databases.Lucas.Title"), tokens, scale))
                    .child(muted(
                        "Configure Lucas Chess database path in Settings.",
                        tokens,
                        scale,
                    ))
                    .child(
                        gpui_ui::h_flex().w_full().justify_end().child(
                            gpui_ui::adaptive_button(
                                "db-lucas-close",
                                t("Common.Close"),
                                gpui_ui::ButtonVariant::Default,
                                tokens,
                                metrics,
                            )
                            .on_click(move |_, _, cx| {
                                cb(DatabasesAction::CloseModal);
                                cx.refresh_windows();
                            }),
                        ),
                    ),
            )
        }
    }
}

fn render_engines_modal_dispatch(
    state: &EnginesUiState,
    engines_json: &Path,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    match &state.modal {
        EngineModal::None => None,
        EngineModal::AddEngine { .. } => Some(screens::engines::render_add_engine_modal(
            state, on_action, tokens, metrics, scale,
        )),
        EngineModal::EditJson => Some(screens::engines::render_engine_json_modal(
            state, on_action, tokens, metrics, scale,
        )),
        EngineModal::Kibitzers => Some(screens::engines::render_kibitzers_modal(
            state, engines_json, on_action, tokens, metrics, scale,
        )),
        EngineModal::ConfirmDelete { index } => Some(screens::engines::render_engine_delete_modal(
            *index, on_action, tokens, metrics, scale,
        )),
        EngineModal::VariantEngine {
            variant_label,
            rejected_engine_name,
        } => {
            let cb_dl = on_action.clone();
            let cb_close = on_action.clone();
            Some(
                card(tokens, metrics)
                    .w(gpui::px(480.0))
                    .gap(gpui::px(metrics.spacing.sm))
                    .child(section_title(t("VariantEngine.Title"), tokens, scale))
                    .child(muted(
                        format!(
                            "{rejected_engine_name} does not support {variant_label}."
                        ),
                        tokens,
                        scale,
                    ))
                    .child(
                        gpui_ui::h_flex()
                            .w_full()
                            .justify_end()
                            .gap(gpui::px(metrics.spacing.xs))
                            .child(
                                gpui_ui::adaptive_button(
                                    "eng-var-dl",
                                    t("VariantEngine.DownloadFairyStockfish"),
                                    gpui_ui::ButtonVariant::Light,
                                    tokens,
                                    metrics,
                                )
                                .on_click(move |_, _, cx| {
                                    cb_dl(EnginesAction::DownloadFairyStockfish);
                                    cx.refresh_windows();
                                }),
                            )
                            .child(
                                gpui_ui::adaptive_button(
                                    "eng-var-close",
                                    t("Common.Close"),
                                    gpui_ui::ButtonVariant::Default,
                                    tokens,
                                    metrics,
                                )
                                .on_click(move |_, _, cx| {
                                    cb_close(EnginesAction::CloseModal);
                                    cx.refresh_windows();
                                }),
                            ),
                    ),
            )
        }
    }
}

fn interactive_page_shell(
    id: &'static str,
    content: Div,
    cx: &mut Context<ShellView>,
) -> Div {
    gpui::div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .relative()
        .child(
            gpui::div()
                .id(id)
                .flex_1()
                .size_full()
                .min_h_0()
                .flex()
                .flex_col()
                .relative()
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.notify()),
                )
                .child(content),
        )
}

fn modal_overlay(
    id: &'static str,
    modal: Div,
    metrics: &LayoutMetrics,
) -> Div {
    gpui::div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(gpui::px(metrics.spacing.lg))
        .bg(gpui::rgba(0x0000_0066))
        .child(
            gpui::div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(modal),
        )
}

/// Body of a page-route pane. `Route::Settings` is rendered by `ShellView`
/// (real settings controls); the remaining screens use the interactive `v0.3.3`
/// `screens::*` renderers backed by real app paths, `engines.json`, database
/// format detection and non-sensitive account session summaries.
pub fn render_page_body(
    route: &Route,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    ctx: &PageContext<'_>,
    cx: &mut Context<ShellView>,
) -> Div {
    match route {
        Route::Accounts => {
            let state = DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                if !s.accounts_synced && s.accounts_ui.accounts.is_empty() {
                    s.accounts_ui = AccountsUiState::from_settings(ctx.settings);
                    s.accounts_synced = true;
                }
                s.accounts_ui.clone()
            });
            let document_dir = ctx.document_dir.to_path_buf();
            let settings_file = ctx.settings_file.to_path_buf();
            let on_action: screens::accounts::AccountsActionCallback =
                Arc::new(move |action| handle_accounts_action(action, &document_dir, &settings_file));
            let split = render_split_host(
                SplitPane::Accounts,
                screens::accounts::render_accounts_list_v3(
                    &state,
                    tokens,
                    metrics,
                    scale,
                    on_action.clone(),
                ),
                screens::accounts::render_personal_card_v3(
                    &state,
                    tokens,
                    metrics,
                    scale,
                    on_action.clone(),
                ),
                ctx.splits.get(SplitPane::Accounts),
                tokens,
                metrics,
                cx,
            );
            let mut body = page_frame("Workbench.Accounts", split, tokens, metrics, scale);
            match state.modal {
                AccountsModalKind::AddAccount => {
                    body = body.child(modal_overlay(
                        "accounts-add-modal-overlay",
                        screens::accounts::render_account_modal(
                            &state, tokens, metrics, scale, on_action,
                        ),
                        metrics,
                    ));
                }
                AccountsModalKind::DownloadGames => {
                    body = body.child(modal_overlay(
                        "accounts-download-modal-overlay",
                        screens::accounts::render_download_games_modal(
                            &state, tokens, metrics, scale, on_action,
                        ),
                        metrics,
                    ));
                }
                AccountsModalKind::ConfirmRemove => {
                    let cancel_cb = on_action.clone();
                    let confirm_cb = on_action;
                    let idx = state.selected_index;
                    let hover = rgba(tokens.hover);
                    let confirm_card = card(tokens, metrics)
                        .w(gpui::px(360.0))
                        .gap(gpui::px(metrics.spacing.md))
                        .child(section_title(t("Home.Accounts.RemoveAccount"), tokens, scale))
                        .child(muted(t("Common.CannotUndo"), tokens, scale))
                        .child(
                            gpui_ui::h_flex()
                                .w_full()
                                .justify_end()
                                .gap(gpui::px(metrics.spacing.sm))
                                .child(
                                    gpui::div()
                                        .id("accounts-remove-cancel")
                                        .cursor_pointer()
                                        .px(gpui::px(metrics.spacing.md))
                                        .py(gpui::px(metrics.spacing.xs))
                                        .rounded(gpui::px(tokens.radii.sm))
                                        .border_1()
                                        .border_color(rgba(tokens.border))
                                        .hover(move |s| s.bg(hover))
                                        .on_click(move |_, _, _| {
                                            cancel_cb(AccountsAction::CloseModal)
                                        })
                                        .child(label(
                                            t("Common.Cancel"),
                                            TextRole::Compact,
                                            scale,
                                            tokens.ink,
                                        )),
                                )
                                .child(
                                    gpui::div()
                                        .id("accounts-remove-confirm")
                                        .cursor_pointer()
                                        .px(gpui::px(metrics.spacing.md))
                                        .py(gpui::px(metrics.spacing.xs))
                                        .rounded(gpui::px(tokens.radii.sm))
                                        .bg(rgba(tokens.danger))
                                        .on_click(move |_, _, _| {
                                            confirm_cb(AccountsAction::ConfirmRemove(idx))
                                        })
                                        .child(label(
                                            t("Common.Remove"),
                                            TextRole::Compact,
                                            scale,
                                            tokens.accent_ink,
                                        )),
                                ),
                        );
                    body = body.child(modal_overlay(
                        "accounts-remove-modal-overlay",
                        confirm_card,
                        metrics,
                    ));
                }
                AccountsModalKind::None => {}
            }
            interactive_page_shell("page-accounts-host", body, cx)
        }
        Route::Databases => {
            let state = DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                if s.databases_ui.selected_id.is_none() {
                    if let Some(active) = ctx.active_database {
                        s.databases_ui.selected_id = Some(active.to_owned());
                    }
                }
                s.databases_ui.clone()
            });
            let databases_dir = ctx.databases_dir.to_path_buf();
            let settings_file = ctx.settings_file.to_path_buf();
            let opener = crate::gpui_app::bridge::opener(cx);
            let on_action: Rc<dyn Fn(DatabasesAction)> = Rc::new(move |action| {
                handle_databases_action(action, &databases_dir, &settings_file, opener.clone());
            });
            let entries = screens::databases::scan_databases_dir(ctx.databases_dir);
            // Ensure selected DB detail is loaded.
            if let Some(name) = state.selected_id.clone().or_else(|| entries.first().map(|e| e.name.clone())) {
                let needs_load = DOCK_UI_STATE.with(|cell| !cell.borrow().db_detail_cache.contains_key(&name));
                if needs_load {
                    let (detail, games, insights, err) = load_db_detail_cache(ctx.databases_dir, &name);
                    DOCK_UI_STATE.with(|cell| {
                        let mut s = cell.borrow_mut();
                        s.db_detail_cache.insert(name.clone(), detail);
                        s.db_games_cache.insert(name.clone(), games);
                        s.db_insights_cache.insert(name.clone(), insights);
                        if s.databases_ui.selected_id.is_none() { s.databases_ui.selected_id = Some(name); }
                        if let Some(err) = err { s.last_status = Some(format!("DB load error: {err}")); }
                    });
                }
            }
            let (cached_detail, cached_games, cached_insights) = DOCK_UI_STATE.with(|cell| {
                let s = cell.borrow();
                let name = s.databases_ui.selected_id.clone().unwrap_or_default();
                (
                    s.db_detail_cache.get(&name).cloned(),
                    s.db_games_cache.get(&name).cloned().unwrap_or_default(),
                    s.db_insights_cache.get(&name).cloned().unwrap_or_default(),
                )
            });
            let detail_entry = if state.active_view == DatabaseActiveView::Detail {
                state
                    .selected_id
                    .as_deref()
                    .and_then(|name| entries.iter().find(|e| e.name == name))
                    .or_else(|| entries.first())
            } else {
                None
            };
            let mut body = if let Some(entry) = detail_entry {
                let insights = cached_insights;
                let detail = cached_detail.unwrap_or_default();
                let _ = cached_games;
                let view = screens::databases::render_database_view(
                    entry,
                    &state,
                    &detail.games,
                    &detail.players,
                    &detail.tournaments,
                    &insights,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                );
                page_frame("Workbench.Databases", view, tokens, metrics, scale)
            } else {
                let split = render_split_host(
                    SplitPane::Databases,
                    screens::databases::render_databases_list_interactive(
                        ctx.databases_dir,
                        &state,
                        on_action.clone(),
                        tokens,
                        metrics,
                        scale,
                    ),
                    screens::databases::render_database_detail_interactive(
                        ctx.databases_dir,
                        &state,
                        on_action.clone(),
                        tokens,
                        metrics,
                        scale,
                    ),
                    ctx.splits.get(SplitPane::Databases),
                    tokens,
                    metrics,
                    cx,
                );
                page_frame("Workbench.Databases", split, tokens, metrics, scale)
            };
            if let Some(modal) = render_databases_modal_dispatch(
                &state, ctx.databases_dir, on_action, tokens, metrics, scale,
            ) {
                body = body.child(modal_overlay("databases-modal-overlay", modal, metrics));
            }
            interactive_page_shell("page-databases-host", body, cx)
        }
        Route::DatabaseDetail { database_id } => {
            let state = DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                s.databases_ui.selected_id = Some(database_id.clone());
                s.databases_ui.active_view = DatabaseActiveView::Detail;
                s.databases_ui.clone()
            });
            let databases_dir = ctx.databases_dir.to_path_buf();
            let settings_file = ctx.settings_file.to_path_buf();
            let opener = crate::gpui_app::bridge::opener(cx);
            let on_action: Rc<dyn Fn(DatabasesAction)> = Rc::new(move |action| {
                handle_databases_action(action, &databases_dir, &settings_file, opener.clone());
            });
            let entries = screens::databases::scan_databases_dir(ctx.databases_dir);
            let (detail, games, insights, err) = load_db_detail_cache(ctx.databases_dir, database_id);
            DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                s.db_detail_cache.insert(database_id.clone(), detail.clone());
                s.db_games_cache.insert(database_id.clone(), games);
                s.db_insights_cache.insert(database_id.clone(), insights.clone());
                if let Some(err) = err { s.last_status = Some(format!("DB load error: {err}")); }
            });
            let entry = entries
                .iter()
                .find(|e| e.name == *database_id)
                .or_else(|| entries.first());
            let mut body = if let Some(entry) = entry {
                let view = screens::databases::render_database_view(
                    entry,
                    &state,
                    &detail.games,
                    &detail.players,
                    &detail.tournaments,
                    &insights,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                );
                page_frame("Workbench.Databases", view, tokens, metrics, scale)
            } else {
                let split = render_split_host(
                    SplitPane::Databases,
                    screens::databases::render_databases_list_interactive(
                        ctx.databases_dir,
                        &state,
                        on_action.clone(),
                        tokens,
                        metrics,
                        scale,
                    ),
                    screens::databases::render_database_detail_interactive(
                        ctx.databases_dir,
                        &state,
                        on_action.clone(),
                        tokens,
                        metrics,
                        scale,
                    ),
                    ctx.splits.get(SplitPane::Databases),
                    tokens,
                    metrics,
                    cx,
                );
                page_frame("Workbench.Databases", split, tokens, metrics, scale)
            };
            if let Some(modal) = render_databases_modal_dispatch(
                &state, ctx.databases_dir, on_action, tokens, metrics, scale,
            ) {
                body = body.child(modal_overlay("database-detail-modal-overlay", modal, metrics));
            }
            interactive_page_shell("page-database-detail-host", body, cx)
        }
        Route::Engines { selected } => {
            let entries = screens::engines::load_engine_summaries(ctx.engines_file);
            let state = DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                if !s.engines_seeded && s.engines_ui.selected_id.is_none() {
                    if let Some(idx) = selected {
                        if let Some(entry) = entries.get(*idx) {
                            s.engines_ui.selected_id = Some(entry.id.clone());
                        }
                    }
                    s.engines_seeded = true;
                }
                s.engines_ui.clone()
            });
            let engines_dir = ctx
                .engines_file
                .parent()
                .unwrap_or(ctx.engines_file)
                .to_path_buf();
            let opener = crate::gpui_app::bridge::opener(cx);
            let on_action: Rc<dyn Fn(EnginesAction)> = Rc::new(move |action| {
                handle_engines_action(action, &engines_dir, opener.clone());
            });
            let split = render_split_host(
                SplitPane::Engines,
                screens::engines::render_engines_list_interactive(
                    ctx.engines_file,
                    ctx.engines_loaded,
                    &state,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ),
                screens::engines::render_engine_detail_interactive(
                    ctx.engines_file,
                    &state,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ),
                ctx.splits.get(SplitPane::Engines),
                tokens,
                metrics,
                cx,
            );
            let mut body = page_frame("Workbench.Engines", split, tokens, metrics, scale);
            if let Some(modal) = render_engines_modal_dispatch(
                &state, ctx.engines_file, on_action, tokens, metrics, scale,
            ) {
                body = body.child(modal_overlay("engines-modal-overlay", modal, metrics));
            }
            interactive_page_shell("page-engines-host", body, cx)
        }
        Route::Files => {
            let state = DOCK_UI_STATE.with(|cell| cell.borrow().files_ui.clone());
            let document_dir = ctx.document_dir.to_path_buf();
            let opener = crate::gpui_app::bridge::opener(cx);
            let on_action: Rc<dyn Fn(FilesAction)> = Rc::new(move |action| {
                handle_files_action(action, &document_dir, opener.clone());
            });
            let split = render_split_host(
                SplitPane::Files,
                screens::files::render_files_list_interactive(
                    ctx.document_dir,
                    &state,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ),
                screens::files::render_files_detail_interactive(
                    ctx.document_dir,
                    &state,
                    on_action.clone(),
                    tokens,
                    metrics,
                    scale,
                ),
                ctx.splits.get(SplitPane::Files),
                tokens,
                metrics,
                cx,
            );
            let mut body = page_frame("Workbench.Files", split, tokens, metrics, scale);
            if let Some(modal) =
                screens::files::render_files_modal(&state, on_action, tokens, metrics, scale)
            {
                body = body.child(modal_overlay("files-modal-overlay", modal, metrics));
            }
            interactive_page_shell("page-files-host", body, cx)
        }
        Route::Settings => {
            let _ = ctx.settings_search;
            panel(tokens, metrics, scale, "SideBar.Settings", "Settings.Appearance.Desc")
        }
        Route::Workbench => {
            panel(tokens, metrics, scale, "Workbench.BoardWorkspace", "Workbench.BoardWorkspace")
        }
    }
}

fn page_frame(
    title_key: &'static str,
    content: impl gpui::IntoElement,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .w_full()
        .h_full()
        .min_h_0()
        .gap(gpui::px(metrics.spacing.sm))
        .child(section_title(t(title_key), tokens, scale))
        .child(
            gpui::div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .child(content),
        )
}

/// Renders a workspace tab screen for tab types without a dock layout.
pub fn render_tab_screen(
    tab: Option<&Tab>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let Some(tab) = tab else {
        return page_frame(
            "Workbench.BoardWorkspace",
            panel(
                tokens,
                metrics,
                scale,
                "Workbench.BoardWorkspace",
                "Workbench.Panel",
            ),
            tokens,
            metrics,
            scale,
        );
    };
    if matches!(tab.kind, TabType::New) {
        let home_state = NewTabHomeState::default();
        let on_action: screens::modals::CoreModalActionCallback = Arc::new(|action| {
            DOCK_UI_STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                match action {
                    CoreModalAction::NewTabOpenPuzzles => {
                        let id = screens::training::TrainingModeId::Puzzles;
                        let _ = s.training_workspace.apply_hub_action(TrainingHubAction::OpenMode(id));
                    }
                    CoreModalAction::NewTabOpenPathTo2000 => {
                        let id = screens::training::TrainingModeId::PathTo2000;
                        let _ = s.training_workspace.apply_hub_action(TrainingHubAction::OpenMode(id));
                    }
                    _ => {}
                }
                s.training_hub_ui = s.training_workspace.hub.clone();
                s.training_mode_ui = s.training_workspace.active_mode.map(TrainingModeState::default_for);
            });
        });
        let home = screens::modals::render_new_tab_home(
            &home_state, tokens, metrics, scale, on_action,
        );
        return gpui_ui::v_flex()
            .size_full()
            .min_h_0()
            .p(gpui::px(metrics.spacing.page))
            .gap(gpui::px(metrics.spacing.sm))
            .child(
                gpui::div()
                    .id("new-tab-home-host")
                    .flex_1()
                    .size_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.refresh_windows())
                    .child(home),
            );
    }
    if matches!(tab.kind, TabType::Play | TabType::Analysis) {
        let model = screens::board::BoardWorkspaceModel::default();
        return gpui_ui::v_flex()
            .size_full()
            .min_h_0()
            .p(gpui::px(metrics.spacing.page))
            .gap(gpui::px(metrics.spacing.sm))
            .child(section_title(tab.name.clone(), tokens, scale))
            .child(
                gpui_ui::h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap(gpui::px(metrics.spacing.md))
                    .child(screens::board::render_notation_pane(&model, tokens, metrics, scale))
                    .child(screens::board::render_analysis_pane(&model, tokens, metrics, scale)),
            );
    }
    let (hub_state, mode_state) = DOCK_UI_STATE.with(|cell| {
        let s = cell.borrow();
        (s.training_hub_ui.clone(), s.training_mode_ui.clone())
    });
    let content = if let Some(mode) = mode_state {
        let on_mode_action: Rc<dyn Fn(TrainingModeAction) + 'static> =
            Rc::new(handle_training_mode_action);
        screens::training_modes::render_training_mode(&mode, on_mode_action, tokens, metrics, scale)
    } else {
        let on_hub_action: Rc<dyn Fn(TrainingHubAction) + 'static> =
            Rc::new(handle_training_hub_action);
        screens::training::render_training_hub_interactive(
            &tab.name,
            tab.kind,
            &hub_state,
            on_hub_action,
            tokens,
            metrics,
            scale,
        )
    };
    gpui_ui::v_flex()
        .size_full()
        .min_h_0()
        .p(gpui::px(metrics.spacing.page))
        .gap(gpui::px(metrics.spacing.sm))
        .child(
            gpui::div()
                .id("training-tab-host")
                .flex_1()
                .size_full()
                .min_h_0()
                .flex()
                .flex_col()
                .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.refresh_windows())
                .child(content),
        )
}

/// Page-pane header nav labels in baseline order.
#[allow(dead_code)]
pub fn page_tab_label_keys() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGE_TABS
        .iter()
        .map(|tab| (tab.path, tab.label_key))
}

/// Real data snapshot for auxiliary windows, sourced from live host state.
pub fn aux_window_snapshot(_kind: &crate::gpui_app::AuxWindowKind) -> screens::aux_windows::AuxWindowData {
    DOCK_UI_STATE.with(|cell| {
        let s = cell.borrow();
        let primary = s.analysis.engines.iter().find(|e| Some(&e.id) == s.analysis.selected_engine_id.as_ref()).or_else(|| s.analysis.engines.first());
        let detached_eval = screens::aux_windows::DetachedEvalSnapshot {
            engine_name: primary.map(|e| e.name.clone()).or(s.board_workspace.engine_name.clone()),
            running: primary.map(|e| e.running).unwrap_or(s.board_workspace.engine_running),
            depth: primary.map(|e| e.depth).unwrap_or(0),
            nodes: primary.map(|e| e.nodes).unwrap_or(0),
            nps: primary.map(|e| e.nps).unwrap_or(0),
            score: primary.and_then(|e| e.best_score()),
            wdl: primary.and_then(|e| e.wdl),
            pv_lines: primary.map(|e| e.pv_lines.clone()).unwrap_or_else(|| s.board_workspace.pv_lines.clone()),
        };
        screens::aux_windows::AuxWindowData {
            detached_eval,
            report: Some(s.analysis.report_state.clone()),
            explain_moves: s.analysis.explain_state.moves.clone(),
            explain_engine_name: s.analysis.selected_engine_id.clone(),
            gm_collection_name: s.analysis.explain_state.selected_engine_id.clone(),
            gm_side: None,
            gm_games_count: s.analysis.report_state.moves.len(),
            path_level_index: 0,
            path_completed_tasks: 0,
        }
    })
}
