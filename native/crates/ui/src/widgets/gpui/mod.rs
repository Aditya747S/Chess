//! GPUI widget renderers behind the `gpui-ui` feature.
//!
//! Every visual value comes from [`ThemeTokens`] or [`LayoutMetrics`]; handlers
//! are stored as `Rc` closures (UI thread only) and labels are localized
//! `SharedString`s supplied by the caller. Stateful text/select/slider editing
//! stays in `gpui-component` entities so IME, selection and keyboard handling
//! are not reimplemented here.

use std::rc::Rc;

use gpui::{App, Div, ElementId, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::LayoutMetrics;
use crate::theme::{Color as AeroColor, ThemeTokens};
use crate::typography::TextRole;

pub mod data;
pub mod layout;
pub mod navigation;
pub mod overlays;
pub mod primitives;

pub use data::*;
pub use layout::*;
pub use navigation::*;
pub use overlays::*;
pub use primitives::*;

/// UI-thread click/action handler (same pattern as Fast's widget closures).
pub type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;
/// UI-thread value handler used by checkboxes, toggles and selects.
pub type ValueHandler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

pub(crate) fn color_rgba(color: AeroColor) -> gpui::Rgba {
    gpui::rgba(color.to_rgba_u32())
}

pub(crate) fn child_id(parent: &ElementId, name: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(parent.clone()), name.into())
}

pub(crate) fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

pub(crate) fn v_flex() -> Div {
    div().flex().flex_col()
}

/// Styled text using a typography role and metric-derived logical size.
pub fn text_element(
    content: impl Into<SharedString>,
    role: TextRole,
    metrics: &LayoutMetrics,
    color: AeroColor,
) -> Div {
    let content: SharedString = content.into();
    div()
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(role)))
        .text_color(color_rgba(color))
        .child(content)
}

/// Attaches a GPUI component tooltip to a stateful element.
pub fn attach_tooltip(element: Stateful<Div>, text: SharedString) -> Stateful<Div> {
    element.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
}

/// Text and surface colors for a semantic tone, derived only from theme tokens.
pub(crate) fn tone_colors(tokens: &ThemeTokens, tone: crate::widgets::Tone) -> (AeroColor, AeroColor, AeroColor) {
    match tone {
        crate::widgets::Tone::Neutral => (tokens.ink_muted, tokens.surface_subtle, tokens.border_subtle),
        crate::widgets::Tone::Accent => (tokens.accent_ink, tokens.accent_soft, tokens.accent_border),
        crate::widgets::Tone::Info => (tokens.accent, tokens.accent_soft, tokens.accent_border),
        crate::widgets::Tone::Success => (
            tokens.success,
            tokens.success.with_alpha(0.14),
            tokens.success.with_alpha(0.4),
        ),
        crate::widgets::Tone::Warning => (
            tokens.warning,
            tokens.warning.with_alpha(0.14),
            tokens.warning.with_alpha(0.4),
        ),
        crate::widgets::Tone::Danger => (
            tokens.danger,
            tokens.danger_soft,
            tokens.danger.with_alpha(0.4),
        ),
    }
}

/// Solid tone color for fills (progress, status dot).
pub(crate) fn tone_solid(tokens: &ThemeTokens, tone: crate::widgets::Tone) -> AeroColor {
    match tone {
        crate::widgets::Tone::Neutral => tokens.ink_subtle,
        crate::widgets::Tone::Accent | crate::widgets::Tone::Info => tokens.accent,
        crate::widgets::Tone::Success => tokens.success,
        crate::widgets::Tone::Warning => tokens.warning,
        crate::widgets::Tone::Danger => tokens.danger,
    }
}
