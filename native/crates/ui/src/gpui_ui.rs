//! Opt-in GPUI integration (`gpui-ui` feature).
//!
//! The pure design-system, typography and i18n modules stay usable without GPUI.
//! This module is a deliberately small foundation: font registration hooks,
//! component-theme mapping and baseline Aero-styled elements. No font binaries
//! are invented or bundled here; the current app references host fonts by family
//! (`Noto Sans`, etc.) and the app crate can pass bundled Noto bytes to
//! [`register_fonts`] when available.
//!
//! The GPUI component-theme mapping and style-extension pattern are adapted from
//! Disservin/fast `crates/ui/src/theme.rs` and `widgets/ext.rs`
//! (GPL-3.0-or-later), with Chess's own Aero tokens and typography.

use std::borrow::Cow;

use gpui::{App, Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px};
use gpui_component::{Theme as ComponentTheme, ThemeMode, ThemeTokens as ComponentTokens};

use crate::i18n::Locale;
use crate::metrics::{LayoutMetrics, RADII};
use crate::theme::{Color, ColorScheme, ThemeTokens};
use crate::typography::{DpiScale, FontScale, TextRole, Typography};

/// Primary UI families from `theme.ts` / `aero.css`, in fallback order.
pub const SANS_FAMILY: &str = "Noto Sans";
pub const MONO_FAMILY: &str = "Liberation Mono";
pub const SERIF_FAMILY: &str = "Noto Serif";

/// System font families for shipped scripts; used only when installed.
pub const ARABIC_FALLBACK: &str = "Noto Sans Arabic";
pub const CJK_SC_FALLBACK: &str = "Noto Sans CJK SC";
pub const CJK_TC_FALLBACK: &str = "Noto Sans CJK TC";
pub const DEVANAGARI_FALLBACK: &str = "Noto Sans Devanagari";
pub const CYRILLIC_FALLBACK: &str = "DejaVu Sans";

/// Preferred fallback family for a shipped locale, if one is known.
pub const fn script_fallback(locale: Locale) -> Option<&'static str> {
    match locale {
        Locale::ArEg => Some(ARABIC_FALLBACK),
        Locale::ZhCn => Some(CJK_SC_FALLBACK),
        Locale::ZhTw => Some(CJK_TC_FALLBACK),
        Locale::HiIn => Some(DEVANAGARI_FALLBACK),
        Locale::RuRu | Locale::UkUa | Locale::BeBy => Some(CYRILLIC_FALLBACK),
        _ => None,
    }
}

/// Adds app-supplied font files to GPUI's text system.
///
/// No files are bundled by this crate. Call this from the app crate with
/// embedded Noto Sans + script fallback bytes if/when they are shipped; without
/// it GPUI's platform font backend uses the installed system fonts.
pub fn register_fonts(cx: &App, fonts: Vec<Cow<'static, [u8]>>) -> Result<(), String> {
    if fonts.is_empty() {
        return Ok(());
    }
    cx.text_system()
        .add_fonts(fonts)
        .map_err(|err| err.to_string())
}

fn hsla(color: Color) -> gpui::Hsla {
    gpui::rgba(color.to_rgba_u32()).into()
}

/// Converts a `TextRole` + app scale into GPUI logical pixels.
pub fn font_size(role: TextRole, scale: FontScale) -> gpui::Pixels {
    px(role.px(scale))
}

/// Typography helper for the GPUI boundary.
pub fn typography(scale: FontScale, dpi: DpiScale) -> Typography {
    Typography::new(scale, dpi)
}

/// Adaptive layout metrics for the current app scale (logical px; DPI separate).
pub fn layout_metrics(scale: FontScale) -> LayoutMetrics {
    LayoutMetrics::from_scale(scale)
}

/// Applies the resolved Aero tokens to `gpui_component::Theme`.
pub fn apply_component_theme(cx: &mut App, tokens: &ThemeTokens, scale: FontScale) {
    let type_sizes = Typography::new(scale, DpiScale::default());
    ComponentTheme::update(cx, |theme| {
        theme.font_family = SANS_FAMILY.into();
        theme.mono_font_family = MONO_FAMILY.into();
        theme.font_size = px(type_sizes.px(TextRole::Body));
        theme.mono_font_size = px(type_sizes.px(TextRole::Compact));
        theme.radius = px(tokens.radii.sm);
        theme.radius_lg = px(tokens.radii.lg);
        theme.shadow = false;

        let white = Color::rgb(255, 255, 255);
        let c = &mut theme.colors;
        c.background = hsla(tokens.canvas);
        c.foreground = hsla(tokens.ink);
        c.border = hsla(tokens.border);
        c.input = hsla(tokens.border);
        c.ring = hsla(tokens.accent);
        c.caret = hsla(tokens.ink);
        c.selection = hsla(tokens.accent_soft);
        c.primary = hsla(tokens.accent);
        c.primary_hover = hsla(tokens.accent_hover);
        c.primary_active = hsla(tokens.accent_hover);
        c.primary_foreground = hsla(white);
        c.secondary = hsla(tokens.surface);
        c.secondary_hover = hsla(tokens.hover);
        c.secondary_active = hsla(tokens.active);
        c.secondary_foreground = hsla(tokens.ink);
        c.muted = hsla(tokens.surface_subtle);
        c.muted_foreground = hsla(tokens.ink_muted);
        c.accent = hsla(tokens.accent_soft);
        c.accent_foreground = hsla(tokens.accent_ink);
        c.popover = hsla(tokens.surface);
        c.popover_foreground = hsla(tokens.ink);
        c.list = hsla(tokens.surface);
        c.list_active = hsla(tokens.accent_soft);
        c.list_hover = hsla(tokens.hover);
        c.list_active_border = hsla(tokens.accent);
        c.slider_bar = hsla(tokens.accent);
        c.slider_thumb = hsla(tokens.accent);
        c.scrollbar = gpui::transparent_black();
        c.scrollbar_thumb = hsla(tokens.scrollbar);
        c.scrollbar_thumb_hover = hsla(tokens.scrollbar_hover);
        c.overlay = hsla(tokens.overlay);
        c.window_border = hsla(tokens.border);
        c.success = hsla(tokens.success);
        c.success_foreground = hsla(white);
        c.warning = hsla(tokens.warning);
        c.warning_foreground = hsla(white);
        c.danger = hsla(tokens.danger);
        c.danger_foreground = hsla(white);
        c.info = hsla(tokens.accent);
        c.info_foreground = hsla(white);
        c.accordion = hsla(tokens.surface);
        c.button = hsla(tokens.surface);
        c.group_box = hsla(tokens.surface);
        c.list_head = hsla(tokens.surface);
        c.sidebar = hsla(tokens.chrome);
        // Tabs: v0.3.3-like - bar sits on chrome, active tab merges into surface.
        c.tab = hsla(tokens.chrome);
        c.table = hsla(tokens.surface);
        c.table_head = hsla(tokens.surface_subtle);
        c.table_foot = hsla(tokens.surface_subtle);
        c.title_bar = hsla(tokens.chrome);
        c.status_bar = hsla(tokens.chrome);
        c.list_even = hsla(tokens.surface_subtle);
        c.skeleton = hsla(tokens.surface_subtle);
        c.tab_bar = hsla(tokens.chrome);
        c.tab_bar_segmented = hsla(tokens.surface_subtle);
        c.table_even = hsla(tokens.surface_subtle);
        c.button_hover = hsla(tokens.hover);
        c.button_active = hsla(tokens.active);
        c.drop_target = hsla(tokens.accent_soft);
        c.sidebar_accent = hsla(tokens.accent_soft);
        c.tab_active = hsla(tokens.surface);
        c.table_active = hsla(tokens.accent_soft);
        c.table_hover = hsla(tokens.hover);
        c.button_foreground = hsla(tokens.ink);
        c.group_box_foreground = hsla(tokens.ink);
        c.sidebar_foreground = hsla(tokens.ink);
        c.tab_active_foreground = hsla(tokens.accent_ink);
        c.table_head_foreground = hsla(tokens.ink_muted);
        c.table_foot_foreground = hsla(tokens.ink_muted);
        c.tab_foreground = hsla(tokens.ink_muted);
        c.sidebar_border = hsla(tokens.border);
        c.table_row_border = hsla(tokens.border);
        c.title_bar_border = hsla(tokens.border);
        c.status_bar_border = hsla(tokens.border);
        c.drag_border = hsla(tokens.accent);
        c.link = hsla(tokens.accent_ink);
        c.link_active = hsla(tokens.accent_ink);
        c.sidebar_primary = hsla(tokens.accent);
        c.progress_bar = hsla(tokens.accent);
        c.table_active_border = hsla(tokens.accent);
        c.link_hover = hsla(tokens.accent_hover);
        c.sidebar_primary_foreground = hsla(white);
        c.switch_thumb = hsla(tokens.surface);
        c.switch = hsla(tokens.border);
        c.button_primary = hsla(tokens.accent);
        c.button_primary_hover = hsla(tokens.accent_hover);
        c.button_primary_active = hsla(tokens.accent);
        c.button_primary_foreground = hsla(white);
        c.button_secondary = hsla(tokens.surface);
        c.button_secondary_hover = hsla(tokens.hover);
        c.button_secondary_active = hsla(tokens.active);
        c.button_secondary_foreground = hsla(tokens.ink);
        c.button_danger = hsla(tokens.danger);
        c.button_danger_hover = hsla(tokens.danger);
        c.button_danger_active = hsla(tokens.danger);
        c.button_danger_foreground = hsla(white);
        c.button_info = hsla(tokens.accent);
        c.button_info_hover = hsla(tokens.accent_hover);
        c.button_info_active = hsla(tokens.accent);
        c.button_info_foreground = hsla(white);
        c.button_success = hsla(tokens.success);
        c.button_success_hover = hsla(tokens.success);
        c.button_success_active = hsla(tokens.success);
        c.button_success_foreground = hsla(white);
        c.button_warning = hsla(tokens.warning);
        c.button_warning_hover = hsla(tokens.warning);
        c.button_warning_active = hsla(tokens.warning);
        c.button_warning_foreground = hsla(white);
        // Derived token copy used by tooltips/popups; keep it in step.
        theme.tokens = ComponentTokens::from(theme.colors);
    });
}

/// Switches the component-library mode and re-applies the Aero tokens.
pub fn set_theme(cx: &mut App, tokens: &ThemeTokens, scale: FontScale) {
    ComponentTheme::change(
        match tokens.scheme {
            ColorScheme::Light => ThemeMode::Light,
            ColorScheme::Dark => ThemeMode::Dark,
        },
        None,
        cx,
    );
    apply_component_theme(cx, tokens, scale);
    cx.refresh_windows();
}

/// Aero styling helpers for GPUI elements; sizes always come from `TextRole`.
pub trait AeroStyleExt: Styled + Sized {
    fn font_sans(self) -> Self {
        self.font_family(SANS_FAMILY)
    }

    fn font_mono(self) -> Self {
        self.font_family(MONO_FAMILY)
    }

    fn text_role(self, role: TextRole, scale: FontScale) -> Self {
        self.text_size(px(role.px(scale)))
    }

    fn text_aero(self, color: Color) -> Self {
        self.text_color(gpui::rgba(color.to_rgba_u32()))
    }

    fn bg_aero(self, color: Color) -> Self {
        self.bg(gpui::rgba(color.to_rgba_u32()))
    }

    fn border_aero(self, color: Color) -> Self {
        self.border_1().border_color(gpui::rgba(color.to_rgba_u32()))
    }
}

impl<E: Styled> AeroStyleExt for E {}

pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

pub fn v_flex() -> Div {
    div().flex().flex_col()
}

/// Styled text using the shared type scale.
pub fn text(
    content: impl Into<SharedString>,
    role: TextRole,
    scale: FontScale,
    color: Color,
) -> Div {
    let content: SharedString = content.into();
    div()
        .font_family(SANS_FAMILY)
        .text_size(px(role.px(scale)))
        .text_color(gpui::rgba(color.to_rgba_u32()))
        .child(content)
}

/// Uppercase-style section caption (11px workbench caption baseline).
pub fn section_label(
    content: impl Into<SharedString>,
    tokens: &ThemeTokens,
    scale: FontScale,
) -> Div {
    let content: SharedString = content.into();
    h_flex()
        .font_family(SANS_FAMILY)
        .text_size(px(TextRole::Caption.px(scale)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::rgba(tokens.ink_subtle.to_rgba_u32()))
        .child(content)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Default,
    Filled,
    Light,
    Subtle,
}

/// Baseline button styled after `.mantine-Button-root` in `aero.css`.
/// Callers chain `.on_click(...)` (and focus handling) as needed.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    scale: FontScale,
) -> Stateful<Div> {
    adaptive_button(
        id,
        label,
        variant,
        tokens,
        &LayoutMetrics::from_scale(scale),
    )
}

/// Adaptive button constructor driven by [`LayoutMetrics`].
pub fn adaptive_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let (bg, hover_bg, fg, border, hover_border) = match variant {
        ButtonVariant::Default => (
            Some(tokens.surface),
            Some(tokens.hover),
            tokens.ink,
            Some(tokens.border),
            Some(tokens.accent_border),
        ),
        ButtonVariant::Filled => (
            Some(tokens.accent),
            Some(tokens.accent_hover),
            Color::rgb(255, 255, 255),
            Some(tokens.accent),
            Some(tokens.accent_hover),
        ),
        ButtonVariant::Light => (
            Some(tokens.accent_soft),
            Some(tokens.hover),
            tokens.accent_ink,
            Some(tokens.accent_border),
            Some(tokens.accent_border),
        ),
        ButtonVariant::Subtle => (None, Some(tokens.hover), tokens.ink_muted, None, None),
    };

    let padding = metrics.controls.button_padding();
    let label: SharedString = label.into();
    let mut element = h_flex()
        .id(id)
        .h(px(metrics.controls.button_height()))
        .px(px(padding.left))
        .gap(px(metrics.controls.button_icon_gap()))
        .rounded(px(metrics.radii.sm))
        .border_1()
        .font_family(SANS_FAMILY)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(metrics.typography.px(TextRole::Button)))
        .text_color(gpui::rgba(fg.to_rgba_u32()))
        .whitespace_nowrap()
        .child(label);

    if let Some(bg) = bg {
        element = element.bg(gpui::rgba(bg.to_rgba_u32()));
    }
    element = match border {
        Some(border) => element.border_color(gpui::rgba(border.to_rgba_u32())),
        None => element.border_color(gpui::transparent_black()),
    };
    if let Some(hover_bg) = hover_bg {
        let hover = gpui::rgba(hover_bg.to_rgba_u32());
        let hover_border_color = hover_border
            .or(border)
            .map(|color| gpui::rgba(color.to_rgba_u32()))
            .unwrap_or_else(gpui::transparent_black);
        element = element
            .cursor_pointer()
            .hover(move |style| style.bg(hover).border_color(hover_border_color));
    }
    element
}

/// Input frame matching `.mantine-Input-input` (radius 4, input surface, border).
pub fn input_frame(tokens: &ThemeTokens, scale: FontScale) -> Div {
    adaptive_input_frame(tokens, &LayoutMetrics::from_scale(scale))
}

/// Adaptive input frame driven by [`LayoutMetrics`].
pub fn adaptive_input_frame(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let padding = metrics.controls.input_padding();
    h_flex()
        .h(px(metrics.controls.input_height()))
        .px(px(padding.left))
        .rounded(px(metrics.radii.sm))
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(TextRole::Body)))
        .text_color(gpui::rgba(tokens.ink.to_rgba_u32()))
        .bg(gpui::rgba(tokens.input.to_rgba_u32()))
        .border_1()
        .border_color(gpui::rgba(tokens.border.to_rgba_u32()))
}

/// Flat workbench panel with the standard 6px radius and 1px border.
pub fn panel(tokens: &ThemeTokens) -> Div {
    div()
        .rounded(px(RADII.md))
        .bg(gpui::rgba(tokens.surface.to_rgba_u32()))
        .border_1()
        .border_color(gpui::rgba(tokens.border.to_rgba_u32()))
}

/// Adaptive panel helper for callers with current metrics.
pub fn adaptive_panel(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    div()
        .rounded(px(metrics.radii.md))
        .bg(gpui::rgba(tokens.surface.to_rgba_u32()))
        .border_1()
        .border_color(gpui::rgba(tokens.border.to_rgba_u32()))
}

/// 32px baseline workbench title bar chrome, scaled via metrics.
pub fn title_bar(tokens: &ThemeTokens) -> Div {
    adaptive_title_bar(tokens, &LayoutMetrics::from_scale(FontScale::default()))
}

/// Adaptive title bar driven by [`LayoutMetrics`].
pub fn adaptive_title_bar(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    h_flex()
        .h(px(metrics.controls.title_bar_height()))
        .px(px(metrics.spacing.md))
        .bg(gpui::rgba(tokens.chrome.to_rgba_u32()))
        .border_b_1()
        .border_color(gpui::rgba(tokens.border.to_rgba_u32()))
}
