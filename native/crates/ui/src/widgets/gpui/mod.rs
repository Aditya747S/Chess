//! GPUI widget renderers behind the `gpui-ui` feature.
//!
//! Every visual value comes from [`ThemeTokens`] or [`LayoutMetrics`]; handlers
//! are stored as `Rc` closures (UI thread only) and labels are localized
//! `SharedString`s supplied by the caller. Stateful text/select/slider editing
//! stays in `gpui-component` entities so IME, selection and keyboard handling
//! are not reimplemented here.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, SharedString, Stateful,
    Window, div, point, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::LayoutMetrics;
use crate::theme::{Color as AeroColor, ShadowStack, ThemeTokens};
use crate::typography::TextRole;
use crate::widgets::animation::{TOAST_TRANSITION_MS, TransitionSpec};
use crate::widgets::icon::{IconSource, IconSpec};
use crate::widgets::overlay::{FloatingPlacement, OverlayLayer, tooltip_theme};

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

pub(crate) fn color_hsla(color: AeroColor) -> gpui::Hsla {
    color_rgba(color).into()
}

/// Converts Aero `ShadowStack` tokens into layered GPUI box shadows (CSS
/// shadow values are fixed px tokens, not rem-scaled).
pub fn aero_box_shadows(stack: ShadowStack) -> Vec<gpui::BoxShadow> {
    let mut out = Vec::with_capacity(2);
    let push = |out: &mut Vec<gpui::BoxShadow>, shadow: crate::theme::Shadow| {
        out.push(gpui::BoxShadow {
            color: color_hsla(shadow.color),
            offset: point(px(shadow.x), px(shadow.y)),
            blur_radius: px(shadow.blur),
            spread_radius: px(shadow.spread),
            inset: false,
        });
    };
    push(&mut out, stack.first);
    if let Some(second) = stack.second {
        push(&mut out, second);
    }
    out
}

/// 2px translucent focus ring matching aero.css `box-shadow: 0 0 0 2px var(--ui-focus-ring)`.
pub(crate) fn focus_ring_shadows(tokens: &ThemeTokens) -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow {
        color: color_hsla(tokens.focus_ring),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(2.0),
        inset: false,
    }]
}

pub(crate) fn child_id(parent: &ElementId, name: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(parent.clone()), name.into())
}

/// Paints an icon from an SVG asset path (current Tabler/custom ribbon icon
/// assets) or falls back to a glyph. Icons are sized in logical px from the
/// active typography/metrics tokens.
pub fn render_icon(spec: &IconSpec, size: f32, color: AeroColor) -> AnyElement {
    match &spec.source {
        IconSource::Asset(path) => gpui::svg()
            .path(SharedString::from(path.clone()))
            .size(px(size))
            .flex_none()
            .text_color(color_rgba(color))
            .into_any_element(),
        IconSource::Glyph(glyph) => div()
            .flex_none()
            .font_family(SANS_FAMILY)
            .text_size(px(size))
            .line_height(px(size))
            .text_color(color_rgba(color))
            .child(SharedString::from(glyph.clone()))
            .into_any_element(),
    }
}

/// Renders a themed tooltip surface matching `.mantine-Tooltip-tooltip`
/// (tokens, caption role, padding, border, popover shadow, optional multiline).
pub fn tooltip_bubble(
    content: impl Into<SharedString>,
    multiline: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let theme = tooltip_theme(tokens, metrics);
    let content: SharedString = content.into();
    let mut bubble = div()
        .max_w(px(metrics.typography.rem_px(18.0)))
        .px(px(theme.padding.left))
        .py(px(theme.padding.top))
        .rounded(px(theme.radius))
        .border_1()
        .border_color(color_rgba(theme.border))
        .bg(color_rgba(theme.bg))
        .font_family(SANS_FAMILY)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(metrics.typography.px(theme.font)))
        .text_color(color_rgba(theme.fg))
        .shadow(aero_box_shadows(theme.shadow));
    bubble = if multiline {
        bubble.whitespace_normal()
    } else {
        bubble.whitespace_nowrap()
    };
    bubble.child(content)
}

/// Positions a floating overlay at logical viewport `(x, y)` using GPUI
/// `anchored` + `deferred` priority matching Mantine z-index levels.
pub fn floating_layer(
    child: impl IntoElement,
    placement: FloatingPlacement,
    layer: OverlayLayer,
) -> impl IntoElement {
    gpui::deferred(
        gpui::anchored()
            .position(point(px(placement.x), px(placement.y)))
            .child(div().occlude().child(child)),
    )
    .with_priority(layer.deferred_priority() as usize)
}

/// Converts a Mantine transition spec into a GPUI `Animation` duration.
pub(crate) fn transition_duration(spec: TransitionSpec) -> std::time::Duration {
    std::time::Duration::from_millis(spec.duration_ms.max(1) as u64)
}

/// Toast transition duration helper.
#[allow(dead_code)]
pub(crate) fn toast_transition_duration() -> std::time::Duration {
    std::time::Duration::from_millis(TOAST_TRANSITION_MS as u64)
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
