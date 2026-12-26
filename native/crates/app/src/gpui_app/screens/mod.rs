//! Real GPUI feature screens for the native Chess rewrite (v0.4.0, baseline v0.3.3).
//!
//! Every screen uses `ui::typography::TextRole`, `ui::metrics::LayoutMetrics`,
//! `ui::theme::ThemeTokens` and `ui::i18n::t` exclusively — no hardcoded font
//! sizes, pixel gaps or user-facing strings.

pub mod accounts;
pub mod analysis_panel;
pub mod aux_windows;
pub mod board;
pub mod board_panels;
pub mod databases;
pub mod engines;
pub mod files;
pub mod modals;
pub mod training;
pub mod training_modes;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

pub(crate) fn t(key: &str) -> String {
    ui::i18n::t(key).to_owned()
}

pub(crate) fn rgba(color: Color) -> gpui::Rgba {
    gpui::rgba(color.to_rgba_u32())
}

pub(crate) fn label(
    text: impl Into<SharedString>,
    role: TextRole,
    scale: FontScale,
    color: Color,
) -> Div {
    gpui_ui::text(text, role, scale, color)
}

pub(crate) fn section_title(
    text: impl Into<SharedString>,
    tokens: &ThemeTokens,
    scale: FontScale,
) -> Div {
    label(text, TextRole::Label, scale, tokens.ink)
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
}

pub(crate) fn muted(text: impl Into<SharedString>, tokens: &ThemeTokens, scale: FontScale) -> Div {
    label(text, TextRole::Caption, scale, tokens.ink_muted).truncate()
}

pub(crate) fn body_text(
    text: impl Into<SharedString>,
    tokens: &ThemeTokens,
    scale: FontScale,
) -> Div {
    label(text, TextRole::Body, scale, tokens.ink_muted)
}

pub(crate) fn card(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::adaptive_panel(tokens, metrics)
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.lg))
}

pub(crate) fn row(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    scale: FontScale,
) -> Div {
    let hover = rgba(tokens.hover);
    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(px(metrics.spacing.md))
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.sm))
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

pub(crate) fn mono_row(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    scale: FontScale,
) -> Div {
    let hover = rgba(tokens.hover);
    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.md))
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .hover(move |style| style.bg(hover))
        .child(
            label(name, TextRole::Compact, scale, tokens.ink)
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap(),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .max_w(gpui::relative(0.62))
                .px(px(metrics.spacing.sm))
                .py(px(4.0))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .text_aero(tokens.ink_muted)
                .text_right()
                .truncate()
                .child(value.into()),
        )
}

pub(crate) fn badge(
    text: impl Into<SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(color)
        .bg_aero(tokens.surface_subtle)
        .text_role(TextRole::Caption, scale)
        .text_aero(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

pub(crate) fn empty_state(
    title_key: &'static str,
    detail_key: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .w_full()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap(px(metrics.spacing.xs))
        .p(px(metrics.spacing.lg))
        .child(section_title(t(title_key), tokens, scale))
        .child(muted(t(detail_key), tokens, scale))
}
