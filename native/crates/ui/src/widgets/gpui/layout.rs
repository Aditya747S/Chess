//! Adaptive layout primitives: stacks/groups, dividers, paper/card/panel,
//! scroll area and empty state.

use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px};

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::LayoutMetrics;
use crate::theme::ThemeTokens;
use crate::typography::TextRole;
use crate::widgets::policy::GapToken;

use super::{color_rgba, h_flex, v_flex};

/// Vertical stack with an adaptive gap token.
pub fn v_stack(gap: GapToken, metrics: &LayoutMetrics) -> Div {
    v_flex().flex().gap(px(gap.px(metrics)))
}

/// Horizontal stack with an adaptive gap token.
pub fn h_stack(gap: GapToken, metrics: &LayoutMetrics) -> Div {
    h_flex().flex().gap(px(gap.px(metrics)))
}

/// Wrapping horizontal group (toolbars, filter rows, button groups).
pub fn h_group(gap: GapToken, metrics: &LayoutMetrics) -> Div {
    h_flex()
        .flex()
        .flex_wrap()
        .gap(px(gap.px(metrics)))
}

/// Vertical group with wrap (mostly useful for dense chip grids).
pub fn v_group(gap: GapToken, metrics: &LayoutMetrics) -> Div {
    v_flex().flex().flex_wrap().gap(px(gap.px(metrics)))
}

/// Horizontal or vertical divider using the subtle border token.
pub fn divider(horizontal: bool, tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let thickness = (metrics.spacing.xxs * 0.5).max(1.0);
    if horizontal {
        div()
            .w_full()
            .h(px(thickness))
            .flex_none()
            .bg(color_rgba(tokens.border_subtle))
    } else {
        div()
            .h_full()
            .w(px(thickness))
            .flex_none()
            .bg(color_rgba(tokens.border_subtle))
    }
}

/// Surface paper/panel with standard border and medium radius.
pub fn paper(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    panel(tokens, metrics)
}

/// Flat workbench panel: surface background, border and medium radius.
pub fn panel(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    div()
        .min_w_0()
        .min_h_0()
        .rounded(px(metrics.radii.md))
        .bg(color_rgba(tokens.surface))
        .border_1()
        .border_color(color_rgba(tokens.border))
}

/// Card with the larger radius used by v0.3.3 workbench cards.
pub fn card(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    v_flex()
        .min_w_0()
        .min_h_0()
        .rounded(px(metrics.radii.lg))
        .bg(color_rgba(tokens.surface))
        .border_1()
        .border_color(color_rgba(tokens.border))
}

/// Vertically scrollable container; caller adds children. Use
/// `gpui_component::scroll::ScrollableElement` when a styled scrollbar handle
/// is needed.
pub fn scroll_area(
    id: impl Into<ElementId>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let _ = (tokens, metrics);
    div()
        .id(id)
        .min_h_0()
        .min_w_0()
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
}

/// Horizontally scrollable container for wide tables/toolbars.
pub fn h_scroll_area(
    id: impl Into<ElementId>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let _ = (tokens, metrics);
    div()
        .id(id)
        .min_w_0()
        .overflow_x_scroll()
}

/// Centered empty-state block. All text is supplied/localized by the caller.
pub fn empty_state(
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    glyph: Option<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let title: SharedString = title.into();
    let mut body = v_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_center()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.page));
    if let Some(glyph) = glyph {
        body = body.child(
            div()
                .font_family(SANS_FAMILY)
                .text_size(px(metrics.typography.px(TextRole::Heading)))
                .text_color(color_rgba(tokens.ink_subtle))
                .child(glyph),
        );
    }
    body = body.child(
        div()
            .min_w_0()
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
            .text_color(color_rgba(tokens.ink))
            .child(title),
    );
    if let Some(description) = description {
        body = body.child(
            div()
                .min_w_0()
                .font_family(SANS_FAMILY)
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .text_color(color_rgba(tokens.ink_muted))
                .whitespace_normal()
                .child(description),
        );
    }
    body
}
