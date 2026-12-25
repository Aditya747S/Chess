//! Screen hosts, split-pane host and resizable mosaic layout renderer.
//!
//! Navigation, routing, persisted splits, mosaic drag handles and route
//! placeholder screens live here. Settings has its own real host in
//! `view::ShellView::render_settings_body` because it is driven by
//! `SettingsStore`, `KeyMap`, locale and font state.

use std::path::Path;

use gpui::{
    prelude::*, relative, Context, CursorStyle, Div, ElementId, FontWeight, Render, Stateful,
    Window,
};
use gpui_component::input::InputState;
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use crate::gpui_app::screens;
use crate::gpui_app::view::ShellView;
use crate::layout::{
    LayoutMode, MosaicNode, PaneId, SplitDirection, SplitPane, SplitState,
};
use crate::route::Route;
use crate::shell_model::{pane_label_key, PAGE_TABS};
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

/// Renders a persisted mosaic tree with draggable split handles. Resizing
/// updates `BoardLayouts`; `on_drop` persists via
/// `ShellView::commit_layout_change`.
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
    match node {
        MosaicNode::Leaf(pane) => {
            render_mosaic_leaf(*pane, board_model, board_view, tokens, metrics, scale)
                .into_any_element()
        }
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
                                .child(render_mosaic(
                                    first,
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
                                .child(render_mosaic(
                                    second,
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
                                .child(render_mosaic(
                                    first,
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
                                .child(render_mosaic(
                                    second,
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

fn render_mosaic_leaf(
    pane: PaneId,
    board_model: &screens::board::BoardWorkspaceModel,
    board_view: &gpui::Entity<ui::board::BoardView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    match pane {
        PaneId::Left | PaneId::AnalysisBoard => {
            screens::board::render_live_board_pane(board_view, tokens, metrics)
        }
        PaneId::TopRight => {
            screens::board::render_analysis_pane(board_model, tokens, metrics, scale)
        }
        PaneId::BottomRight => {
            screens::board::render_notation_pane(board_model, tokens, metrics, scale)
        }
        PaneId::Clocks => screens::board::render_clocks_pane(board_model, tokens, metrics, scale),
        PaneId::Material => {
            screens::board::render_material_pane(board_model, tokens, metrics, scale)
        }
        PaneId::EvalBarWhite | PaneId::EvalBarBlack => {
            screens::board::render_eval_bar(board_model, tokens, metrics, scale)
        }
        PaneId::ExplainMoves => {
            screens::board::render_explain_pane(board_model, tokens, metrics, scale)
        }
        PaneId::EvalChart => {
            screens::board::render_eval_chart_pane(board_model, tokens, metrics, scale)
        }
        PaneId::PositionSetup => {
            screens::board::render_position_setup_pane(board_model, tokens, metrics, scale)
        }
    }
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
pub fn page_tab_label_keys() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGE_TABS
        .iter()
        .map(|tab| (tab.path, tab.label_key))
}
