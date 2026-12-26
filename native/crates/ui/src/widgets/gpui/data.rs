//! Data-display widgets: sortable table shell, fixed numeric/flexible text
//! columns, row hover/selection and a bounded virtualized list helper.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, MouseButton, RenderOnce,
    SharedString, Stateful, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::{LayoutMetrics, TableColumnPolicy};
use crate::theme::ThemeTokens;
use crate::typography::TextRole;
use crate::widgets::policy::GapToken;
use crate::widgets::table::{PaginationState, SortState, TableColumnSpec, resolve_columns};

use super::primitives::button;
use super::{
    ValueHandler, child_id, color_rgba, h_flex, v_flex,
};
use crate::widgets::policy::{ButtonVariant, ControlSize};

/// A table column with its resolved adaptive policy. Build once with
/// [`TableColumn::text`] / [`TableColumn::numeric`] and share as `Rc<[TableColumn]>`.
#[derive(Clone)]
pub struct TableColumn {
    pub header: SharedString,
    pub role: TextRole,
    pub policy: TableColumnPolicy,
    pub sortable: bool,
}

impl TableColumn {
    /// Flexible text column: wraps, min-width 0, tooltip on truncation.
    pub fn text(
        metrics: &LayoutMetrics,
        header: impl Into<SharedString>,
        sample: impl Into<SharedString>,
        expansion: f32,
    ) -> Self {
        let header = header.into();
        let sample = sample.into();
        let role = TextRole::Body;
        let policy = metrics.table_text_column(role, sample.as_ref(), expansion);
        Self {
            header,
            role,
            policy,
            sortable: false,
        }
    }

    /// Fixed numeric column: never wraps or shrinks below its content width.
    pub fn numeric(
        metrics: &LayoutMetrics,
        header: impl Into<SharedString>,
        sample: impl Into<SharedString>,
    ) -> Self {
        let header = header.into();
        let sample = sample.into();
        let role = TextRole::Body;
        let policy = metrics.table_numeric_column(role, header.as_ref(), sample.as_ref());
        Self {
            header,
            role,
            policy,
            sortable: false,
        }
    }

    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self.policy.role = role;
        self
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    pub fn fixed(&self) -> bool {
        self.policy.fixed()
    }

    pub fn is_numeric(&self) -> bool {
        self.policy.numeric
    }

    /// Resolves pixel widths for this column list using the shared pure table
    /// math (useful for custom renderers).
    pub fn resolve_widths(
        metrics: &LayoutMetrics,
        columns: &[Self],
        available_width: f32,
    ) -> crate::metrics::ResolvedTableLayout {
        let policies: Vec<TableColumnPolicy> = columns.iter().map(|column| column.policy).collect();
        crate::metrics::resolve_table_layout(&policies, available_width, metrics.spacing.sm)
    }
}

/// Bordered table/panel container with rounded corners and clipping.
pub fn table_shell(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .rounded(px(metrics.radii.md))
        .border_1()
        .border_color(color_rgba(tokens.border))
        .bg(color_rgba(tokens.surface))
        .overflow_hidden()
}

/// Sortable table header row. Clicking or pressing Enter/Space on a sortable
/// column calls `on_sort(index)`; callers update [`SortState`] and re-render.
#[derive(IntoElement)]
pub struct TableHeader {
    id: ElementId,
    columns: Rc<[TableColumn]>,
    sort: SortState,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_sort: Option<ValueHandler<usize>>,
}

pub fn table_header(
    id: impl Into<ElementId>,
    columns: impl Into<Rc<[TableColumn]>>,
    sort: SortState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> TableHeader {
    TableHeader {
        id: id.into(),
        columns: columns.into(),
        sort,
        tokens: *tokens,
        metrics: *metrics,
        on_sort: None,
    }
}

impl TableHeader {
    pub fn on_sort(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TableHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let TableHeader {
            id,
            columns,
            sort,
            tokens,
            metrics,
            on_sort,
        } = self;
        let pad = metrics.controls.table_cell_padding();
        let row_height = metrics.controls.table_row_height(TextRole::Body);
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .bg(color_rgba(tokens.surface_subtle))
            .border_b_1()
            .border_color(color_rgba(tokens.border));
        for (index, column) in columns.iter().enumerate() {
            let cell_id = child_id(&id, format!("head-{index}"));
            let sorted = sort.for_column(index);
            let sortable = column.sortable;
            let focus = window
                .use_keyed_state(cell_id.clone(), cx, move |_, cx| {
                    cx.focus_handle().tab_stop(sortable)
                })
                .read(cx)
                .clone();
            let mut cell = h_flex()
                .id(cell_id)
                .key_context("AeroTableHeader")
                .track_focus(&focus)
                .min_h(px(row_height))
                .px(px(pad.left))
                .py(px(pad.top))
                .gap(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.xs))
                .border_1()
                .border_color(gpui::transparent_black())
                .font_family(SANS_FAMILY)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(metrics.typography.px(column.role)))
                .text_color(color_rgba(if sorted.is_some() {
                    tokens.ink
                } else {
                    tokens.ink_muted
                }));
            cell = if column.fixed() {
                cell.flex_none()
                    .w(px(column.policy.preferred_width.max(column.policy.min_width)))
            } else {
                cell.flex_1().min_w_0()
            };
            if column.is_numeric() {
                cell = cell.justify_end();
            }
            if !column.header.is_empty() {
                let text = column.header.clone();
                cell = cell.tooltip(move |window, cx| {
                    Tooltip::new(text.clone()).build(window, cx)
                });
            }
            if column.sortable {
                let focus_color = color_rgba(tokens.accent);
                let hover_bg = color_rgba(tokens.hover);
                cell = cell
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .focus_visible(move |style| {
                        style.border_1().border_color(focus_color)
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    });
                let click = on_sort.clone();
                cell = cell.on_click(move |_, window, cx| {
                    if let Some(handler) = &click {
                        handler(index, window, cx);
                    }
                });
                let keys = on_sort.clone();
                cell = cell.on_key_down(move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if (key == "enter" || key == "space")
                        && !event.keystroke.modifiers.modified()
                        && let Some(handler) = &keys
                    {
                        handler(index, window, cx);
                        cx.stop_propagation();
                    }
                });
            }
            let arrow_color = if sorted.is_some() {
                tokens.accent
            } else {
                tokens.ink_subtle.with_alpha(0.45)
            };
            let arrow = sorted.map(|direction| direction.arrow()).unwrap_or("↕");
            cell = cell
                .child(div().min_w_0().truncate().child(column.header.clone()))
                .child(
                    div()
                        .flex_none()
                        .font_family(SANS_FAMILY)
                        .text_size(px(metrics.typography.px(TextRole::Caption)))
                        .text_color(color_rgba(arrow_color))
                        .child(arrow),
                );
            if column.sortable {
                cell = cell.role(gpui::Role::Button);
                if sorted.is_some() {
                    cell = cell.aria_toggled(gpui::Toggled::True);
                }
            }
            row = row.child(cell);
        }
        row
    }
}

/// Table row with hover/selection background, adaptive min height and bottom
/// rule. Caller chains `.on_click`/`.on_double_click` and `.child(cell)`s.
pub fn table_row(
    id: impl Into<ElementId>,
    selected: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let row_height = metrics.controls.table_row_height(TextRole::Body);
    let hover_bg = color_rgba(if selected {
        tokens.accent_soft.with_alpha(0.75)
    } else {
        tokens.hover
    });
    let selected_bg = color_rgba(tokens.accent_soft);
    let mut row = div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .min_h(px(row_height))
        .border_b_1()
        .border_color(color_rgba(tokens.border_subtle))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg));
    if selected {
        row = row.bg(selected_bg);
    }
    row
}

/// Empty cell container for one table column (fixed/right-aligned for numeric,
/// flexible/full-width for text).
pub fn table_cell(column: &TableColumn, metrics: &LayoutMetrics) -> Div {
    let pad = metrics.controls.table_cell_padding();
    let mut cell = div()
        .flex()
        .items_center()
        .min_w_0()
        .px(px(pad.left))
        .py(px(pad.top))
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(column.role)));
    if column.fixed() {
        cell = cell
            .flex_none()
            .w(px(column.policy.preferred_width.max(column.policy.min_width)));
    } else {
        cell = cell.flex_1().min_w_0();
    }
    if column.is_numeric() {
        cell = cell.justify_end().whitespace_nowrap();
    }
    cell
}

/// Text cell with policy-driven wrap/ellipsis and token color.
pub fn table_text_cell(
    text: impl Into<SharedString>,
    column: &TableColumn,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let text: SharedString = text.into();
    let mut inner = div()
        .min_w_0()
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(column.role)))
        .text_color(color_rgba(tokens.ink));
    if column.policy.wrap {
        inner = inner.whitespace_normal();
    } else if column.policy.ellipsize {
        inner = inner.truncate();
    } else {
        inner = inner.whitespace_nowrap();
    }
    table_cell(column, metrics).child(inner.child(text))
}

/// Virtualized fixed-row-height list. Only the rows requested by GPUI's
/// visible range are allocated each frame via `render_range`; use
/// [`crate::widgets::virtual_list_window`] for custom scrollers.
pub fn virtual_list(
    id: impl Into<ElementId>,
    item_count: usize,
    scroll: &UniformListScrollHandle,
    render_range: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> impl IntoElement {
    uniform_list(id.into(), item_count, move |range, window, cx| {
        render_range(range, window, cx)
    })
    .track_scroll(scroll)
    .size_full()
}

/// Compact pagination bar matching mantine-datatable: localized prev/next
/// labels, page number buttons and numeric range summary. `max_buttons` bounds
/// visible page buttons.
pub fn pagination_bar(
    id: impl Into<ElementId>,
    state: PaginationState,
    max_buttons: usize,
    prev_label: impl Into<SharedString>,
    next_label: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    on_page: Option<ValueHandler<usize>>,
) -> Div {
    let id: ElementId = id.into();
    let state = state;
    let page_count = state.page_count();
    let mut row = h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(px(metrics.spacing.sm))
        .flex_wrap()
        .child(
            div()
                .font_family(SANS_FAMILY)
                .text_size(px(metrics.typography.px(TextRole::Caption)))
                .text_color(color_rgba(tokens.ink_muted))
                .child(SharedString::from(format!(
                    "{}–{} / {}",
                    state.first_record(),
                    state.last_record(),
                    state.total_records
                ))),
        );
    let mut pages = h_flex()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .items_center();
    let prev_handler = on_page.clone();
    pages = pages.child(
        button(
            child_id(&id, "prev"),
            prev_label,
            ButtonVariant::Default,
            tokens,
            metrics,
        )
        .size(ControlSize::Compact)
        .disabled(state.page <= 1)
        .on_click(move |window, cx| {
            if let Some(handler) = &prev_handler {
                handler(state.page.saturating_sub(1).max(1), window, cx);
            }
        }),
    );
    for page in state.page_indices(max_buttons.max(1)) {
        let active = page == state.page;
        let handler = on_page.clone();
        pages = pages.child(
            button(
                child_id(&id, format!("page-{page}")),
                SharedString::from(page.to_string()),
                if active {
                    ButtonVariant::Light
                } else {
                    ButtonVariant::Subtle
                },
                tokens,
                metrics,
            )
            .size(ControlSize::Compact)
            .selected(active)
            .on_click(move |window, cx| {
                if let Some(handler) = &handler {
                    handler(page, window, cx);
                }
            }),
        );
    }
    let next_handler = on_page;
    pages = pages.child(
        button(
            child_id(&id, "next"),
            next_label,
            ButtonVariant::Default,
            tokens,
            metrics,
        )
        .size(ControlSize::Compact)
        .disabled(state.page >= page_count)
        .on_click(move |window, cx| {
            if let Some(handler) = &next_handler {
                handler((state.page + 1).min(page_count), window, cx);
            }
        }),
    );
    row = row.child(pages);
    row
}

/// Compact helper to derive table specs for tests/callers using the pure
/// resolver; mirrors the GPUI [`TableColumn`] constructors.
pub fn resolve_table_specs(
    metrics: &LayoutMetrics,
    specs: &[TableColumnSpec],
    available_width: f32,
) -> crate::metrics::ResolvedTableLayout {
    resolve_columns(metrics, specs, available_width, metrics.spacing.sm)
}

/// Convenience gap defaults for table/toolbar layouts.
pub fn table_section_gap() -> GapToken {
    GapToken::Sm
}
