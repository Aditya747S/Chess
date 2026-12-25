//! Screen hosts, split-pane host and resizable mosaic layout renderer.
//!
//! Navigation, routing, persisted splits, mosaic drag handles and route
//! placeholder screens live here. Settings has its own real host in
//! `view::ShellView::render_settings_body` because it is driven by
//! `SettingsStore`, `KeyMap`, locale and font state.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use chess_core::{Color as ChessColor, GameTree, NodeId};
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
use crate::gpui_app::screens::analysis_panel::{
    self, AnalysisPanelAction, AnalysisPanelState, EngineInstanceState, EvalDisplay,
};
use crate::gpui_app::screens::board_panels::{
    self, AnnotationEditorMode, AnnotationPanelState, BoardPanelAction, ClockDisplayState,
    EditingCardState, EvalBarState, EvalChartMode, EvalChartState, EvalDisplayMode,
    InfoPanelState, NotationViewState, OpeningsBookState, PanelActionHandler, PgnExportOption,
};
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
    /// Optional cursor override when clicking « ‹ › » or a move inside the notation dock.
    nav_cursor_override: Option<NodeId>,
    /// Last `board_model.current_node_id()` observed from `ShellView` so external
    /// board moves automatically clear `nav_cursor_override`.
    last_model_node: Option<NodeId>,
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
            nav_cursor_override: None,
            last_model_node: None,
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

fn pane_title(pane: PaneId) -> &'static str {
    match pane {
        PaneId::Left | PaneId::AnalysisBoard => "Board",
        PaneId::Clocks => "Clocks",
        PaneId::TopRight => "Analysis",
        PaneId::BottomRight => "Notation",
        PaneId::Material => "Material",
        PaneId::EvalBarWhite | PaneId::EvalBarBlack => "Eval",
        PaneId::ExplainMoves => "Explain Moves",
        PaneId::EvalChart => "Eval Chart",
        PaneId::PositionSetup => "Position Setup",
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

fn handle_board_panel_action(action: BoardPanelAction, tree: &GameTree, current_id: NodeId) {
    DOCK_UI_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match action {
            BoardPanelAction::SelectDockTab(tab) => {
                state.notation.active_tab = tab;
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
                if let Some(pos) = state
                    .notation
                    .expanded_variations
                    .iter()
                    .position(|&x| x == id)
                {
                    state.notation.expanded_variations.remove(pos);
                } else {
                    state.notation.expanded_variations.push(id);
                }
            }
            BoardPanelAction::MoveFirst => {
                state.nav_cursor_override = Some(GameTree::ROOT);
            }
            BoardPanelAction::MovePrev => {
                let prev = tree.node(current_id).parent.unwrap_or(GameTree::ROOT);
                state.nav_cursor_override = Some(prev);
            }
            BoardPanelAction::MoveNext => {
                let next = tree
                    .node(current_id)
                    .children
                    .first()
                    .copied()
                    .unwrap_or(current_id);
                state.nav_cursor_override = Some(next);
            }
            BoardPanelAction::MoveLast => {
                let last = tree.mainline().last().copied().unwrap_or(current_id);
                state.nav_cursor_override = Some(last);
            }
            BoardPanelAction::JumpToNode(id) => {
                state.nav_cursor_override = Some(id);
            }
            BoardPanelAction::JumpToPly(ply) => {
                if let Some(&id) = tree.mainline().get(ply) {
                    state.nav_cursor_override = Some(id);
                }
            }
            BoardPanelAction::EngineGo => {
                state.notation.go_armed = !state.notation.go_armed;
            }
            BoardPanelAction::SetBookSource(src) => {
                state.book.source = src;
            }
            BoardPanelAction::SetBookSubTab(tab) => {
                state.book.sub_tab = tab;
            }
            BoardPanelAction::BookPrevPage => {
                state.book.page = state.book.page.saturating_sub(1).max(1);
            }
            BoardPanelAction::BookNextPage => {
                state.book.page = state.book.page.saturating_add(1);
            }
            BoardPanelAction::ToggleNagGlyph(glyph) => {
                if let Some(pos) = state
                    .annotation
                    .active_glyphs
                    .iter()
                    .position(|g| g == &glyph)
                {
                    state.annotation.active_glyphs.remove(pos);
                } else {
                    state.annotation.active_glyphs.push(glyph);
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
            BoardPanelAction::SetResult(result) => {
                state.info.result = result;
            }
            BoardPanelAction::SetVariant(variant) => {
                state.info.variant = variant;
            }
            BoardPanelAction::CopyFen => {
                state.info.fen_copied = true;
            }
            BoardPanelAction::CopyPgn => {
                state.info.pgn_copied = true;
            }
            BoardPanelAction::UpdatePgn => {
                state.info.pgn_dirty = false;
            }
            BoardPanelAction::TogglePgnOption(opt) => match opt {
                PgnExportOption::Comments => {
                    state.info.include_comments = !state.info.include_comments;
                }
                PgnExportOption::Glyphs => {
                    state.info.include_glyphs = !state.info.include_glyphs;
                }
                PgnExportOption::Variations => {
                    state.info.include_variations = !state.info.include_variations;
                }
                PgnExportOption::ExtraMarkups => {
                    state.info.include_extra_markups = !state.info.include_extra_markups;
                }
            },
            _ => {}
        }
    });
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
            .child(muted("Hidden panels:", tokens, scale));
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
                            .child(label("Dock", TextRole::Caption, scale, tokens.ink)),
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
                        ui::i18n::t("Board.Analysis.Title").to_owned(),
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
                        let a = &mut state.analysis;
                        match action {
                            AnalysisPanelAction::SelectTab(tab) => a.active_tab = tab,
                            AnalysisPanelAction::ToggleEvalDisplay => {
                                a.eval_display = match a.eval_display {
                                    EvalDisplay::Cp => EvalDisplay::Wdl,
                                    EvalDisplay::Wdl => EvalDisplay::Cp,
                                };
                            }
                            AnalysisPanelAction::ToggleAllEngines => {
                                let any_on = a.engines.iter().any(|e| e.enabled);
                                for e in &mut a.engines {
                                    e.enabled = !any_on;
                                    e.running = !any_on;
                                }
                            }
                            AnalysisPanelAction::SelectEngine(id) => {
                                a.selected_engine_id = Some(id);
                            }
                            AnalysisPanelAction::ToggleEngineEnabled(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.enabled = !e.enabled;
                                    e.running = e.enabled;
                                }
                            }
                            AnalysisPanelAction::ToggleEngineThreat(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.threat = !e.threat;
                                }
                            }
                            AnalysisPanelAction::ToggleEngineExpanded(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.expanded = !e.expanded;
                                }
                            }
                            AnalysisPanelAction::ToggleEngineSettings(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.settings_open = !e.settings_open;
                                }
                            }
                            AnalysisPanelAction::ToggleEngineDetach(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.is_detached = !e.is_detached;
                                }
                            }
                            AnalysisPanelAction::SetEngineGoMode(id, mode) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.go_mode = mode;
                                }
                            }
                            AnalysisPanelAction::SetEngineMultipv(id, lines) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.multipv = lines;
                                }
                            }
                            AnalysisPanelAction::SetEngineThreads(id, threads) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.threads = threads;
                                }
                            }
                            AnalysisPanelAction::SetEngineHashMb(id, hash_mb) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.hash_mb = hash_mb;
                                }
                            }
                            AnalysisPanelAction::ToggleEngineSynced(id) => {
                                if let Some(e) = a.engines.iter_mut().find(|e| e.id == id) {
                                    e.synced = !e.synced;
                                }
                            }
                            AnalysisPanelAction::ToggleTablebaseExpanded => {
                                a.tablebase_state.expanded = !a.tablebase_state.expanded;
                            }
                            AnalysisPanelAction::OpenReportModal => {
                                a.report_state.modal_open = true;
                            }
                            AnalysisPanelAction::CloseReportModal => {
                                a.report_state.modal_open = false;
                            }
                            AnalysisPanelAction::ToggleReportReversed => {
                                a.report_state.reversed = !a.report_state.reversed;
                            }
                            AnalysisPanelAction::ToggleReportShowVariations => {
                                a.report_state.show_variations = !a.report_state.show_variations;
                            }
                            AnalysisPanelAction::ToggleReportAnnotateNovelties => {
                                a.report_state.annotate_novelties =
                                    !a.report_state.annotate_novelties;
                            }
                            AnalysisPanelAction::SetReportPhaseFilter(filter) => {
                                a.report_state.phase_filter = filter;
                            }
                            AnalysisPanelAction::SetReportSideFilter(filter) => {
                                a.report_state.side_filter = filter;
                            }
                            AnalysisPanelAction::SetMonteCarloGames(g) => {
                                a.montecarlo_state.games = g;
                            }
                            AnalysisPanelAction::SetMonteCarloMovetimeMs(ms) => {
                                a.montecarlo_state.movetime_ms = ms;
                            }
                            AnalysisPanelAction::SetMonteCarloMultipv(mpv) => {
                                a.montecarlo_state.multipv = mpv;
                            }
                            AnalysisPanelAction::SetMonteCarloTemperature(t) => {
                                a.montecarlo_state.temperature = t;
                            }
                            AnalysisPanelAction::SetExplainQualityFilter(f) => {
                                a.explain_state.quality_filter = f;
                            }
                            AnalysisPanelAction::SetExplainLimit(limit) => {
                                a.explain_state.limit = limit;
                            }
                            AnalysisPanelAction::OpenEnginesManager
                            | AnalysisPanelAction::KillEngine(_)
                            | AnalysisPanelAction::PlayPvMove { .. }
                            | AnalysisPanelAction::RefreshLogs(_)
                            | AnalysisPanelAction::GenerateReport
                            | AnalysisPanelAction::CancelReport
                            | AnalysisPanelAction::OpenFullReport
                            | AnalysisPanelAction::SetReportGoMode(_)
                            | AnalysisPanelAction::SetReportEngine(_)
                            | AnalysisPanelAction::StartMonteCarlo
                            | AnalysisPanelAction::CancelMonteCarlo
                            | AnalysisPanelAction::SetMonteCarloEngine(_)
                            | AnalysisPanelAction::PlayTablebaseMove(_)
                            | AnalysisPanelAction::SetExplainEngine(_)
                            | AnalysisPanelAction::SelectExplainMove(_) => {}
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
            let mut display_model = board_model.clone();
            let model_node = board_model.current_node_id();
            let (notation_state, book_state, annotation_state, info_state, active_id) =
                DOCK_UI_STATE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    if state.last_model_node != Some(model_node) {
                        state.last_model_node = Some(model_node);
                        state.nav_cursor_override = None;
                    }
                    if let Some(target_id) = state.nav_cursor_override {
                        if !display_model.cursor.goto(&display_model.tree, target_id) {
                            state.nav_cursor_override = None;
                        }
                    }
                    let mut info = InfoPanelState::from_model(&display_model);
                    info.result = state.info.result.clone();
                    info.variant = state.info.variant;
                    info.include_comments = state.info.include_comments;
                    info.include_glyphs = state.info.include_glyphs;
                    info.include_variations = state.info.include_variations;
                    info.include_extra_markups = state.info.include_extra_markups;
                    info.fen_copied = state.info.fen_copied;
                    info.pgn_copied = state.info.pgn_copied;
                    info.pgn_dirty = state.info.pgn_dirty;
                    (
                        state.notation.clone(),
                        state.book.clone(),
                        state.annotation.clone(),
                        info,
                        display_model.current_node_id(),
                    )
                });
            let tree_snapshot = display_model.tree.clone();
            let on_action: PanelActionHandler = Rc::new(move |action| {
                handle_board_panel_action(action, &tree_snapshot, active_id);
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

/// Body of a page-route pane. `Route::Settings` is rendered by `ShellView`
/// (real settings controls); the remaining screens use the modular `screens::*`
/// renderers backed by real app paths, `engines.json`, database format
/// detection and non-sensitive account session summaries.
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
            let split = render_split_host(
                SplitPane::Accounts,
                screens::accounts::render_accounts_list(ctx.settings, tokens, metrics, scale),
                screens::accounts::render_accounts_detail(ctx.settings, tokens, metrics, scale),
                ctx.splits.get(SplitPane::Accounts),
                tokens,
                metrics,
                cx,
            );
            page_frame("Workbench.Accounts", split, tokens, metrics, scale)
        }
        Route::Databases | Route::DatabaseDetail { .. } => {
            let active = match route {
                Route::DatabaseDetail { database_id } => Some(database_id.as_str()),
                Route::Databases => ctx.active_database,
                _ => None,
            };
            let split = render_split_host(
                SplitPane::Databases,
                screens::databases::render_databases_list(
                    ctx.databases_dir,
                    active,
                    tokens,
                    metrics,
                    scale,
                ),
                screens::databases::render_database_detail(
                    ctx.databases_dir,
                    active,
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
        }
        Route::Engines { selected } => {
            let split = render_split_host(
                SplitPane::Engines,
                screens::engines::render_engines_list(
                    ctx.engines_file,
                    ctx.engines_loaded,
                    *selected,
                    tokens,
                    metrics,
                    scale,
                ),
                screens::engines::render_engine_detail(
                    ctx.engines_file,
                    *selected,
                    tokens,
                    metrics,
                    scale,
                ),
                ctx.splits.get(SplitPane::Engines),
                tokens,
                metrics,
                cx,
            );
            page_frame("Workbench.Engines", split, tokens, metrics, scale)
        }
        Route::Files => {
            let split = render_split_host(
                SplitPane::Files,
                screens::files::render_files_list(
                    ctx.document_dir,
                    ctx.settings_file,
                    tokens,
                    metrics,
                    scale,
                ),
                screens::files::render_files_detail(ctx.document_dir, tokens, metrics, scale),
                ctx.splits.get(SplitPane::Files),
                tokens,
                metrics,
                cx,
            );
            page_frame("Workbench.Files", split, tokens, metrics, scale)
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
    if matches!(tab.kind, TabType::New | TabType::Play | TabType::Analysis) {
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
    gpui_ui::v_flex()
        .size_full()
        .min_h_0()
        .p(gpui::px(metrics.spacing.page))
        .gap(gpui::px(metrics.spacing.sm))
        .child(screens::training::render_training_hub(
            &tab.name,
            tab.kind,
            tokens,
            metrics,
            scale,
        ))
}

/// Page-pane header nav labels in baseline order.
#[allow(dead_code)]
pub fn page_tab_label_keys() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGE_TABS
        .iter()
        .map(|tab| (tab.path, tab.label_key))
}
