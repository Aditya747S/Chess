//! Pure overlay behaviour ported from Mantine 8 / v0.3.3: z levels, popover /
//! context-menu placement and keyboard navigation, tooltip defaults/theme,
//! logical-direction edge helpers, and shadow/shape metadata.

use crate::metrics::{EdgeInsets, LayoutMetrics};
use crate::theme::{Color, Shadow, ShadowStack, ThemeTokens};

/// Mantine `getDefaultZIndex` levels (notifications use `overlay`).
pub const Z_APP: i32 = 100;
pub const Z_MODAL: i32 = 200;
pub const Z_POPOVER: i32 = 300;
pub const Z_OVERLAY: i32 = 400;
pub const Z_MAX: i32 = 9999;
/// `mantine-contextmenu` provider default z-index.
pub const Z_CONTEXT_MENU: i32 = 9999;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayLayer {
    App,
    Modal,
    Popover,
    Notification,
    ContextMenu,
    Tooltip,
}

impl OverlayLayer {
    pub const fn z_index(self) -> i32 {
        match self {
            Self::App => Z_APP,
            Self::Modal => Z_MODAL,
            Self::Popover => Z_POPOVER,
            Self::Notification => Z_OVERLAY,
            Self::ContextMenu => Z_CONTEXT_MENU,
            Self::Tooltip => Z_POPOVER,
        }
    }

    /// GPUI `deferred(...).with_priority(...)` ordering matching the layer.
    pub const fn deferred_priority(self) -> i32 {
        match self {
            Self::App => 0,
            Self::Modal => 2,
            Self::Popover => 3,
            Self::Notification => 4,
            Self::ContextMenu => 9,
            Self::Tooltip => 5,
        }
    }
}

/// Current app/Mantine CSS defaults to LTR; logical-direction helpers let RTL
/// styling apply when the host sets `dir=rtl` like Mantine does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetDirection {
    #[default]
    Ltr,
    Rtl,
}

impl WidgetDirection {
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }

    /// Converts logical inline `(start, end)` to physical `(left, right)`.
    pub const fn inline_pair(self, start: f32, end: f32) -> (f32, f32) {
        match self {
            Self::Ltr => (start, end),
            Self::Rtl => (end, start),
        }
    }

    /// Logical padding tuple `(top, inline_start, inline_end, bottom)`.
    pub fn padding(self, top: f32, inline_start: f32, inline_end: f32, bottom: f32) -> EdgeInsets {
        let (left, right) = self.inline_pair(inline_start, inline_end);
        EdgeInsets::new(top, right, bottom, left)
    }

    /// Horizontal alignment opposite under RTL.
    pub const fn flip_horizontal(self, value: i32) -> i32 {
        match self {
            Self::Ltr => value,
            Self::Rtl => -value,
        }
    }
}

/// Flattened CSS shadow descriptor in logical px (matches `theme::Shadow`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowLayer {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

impl From<Shadow> for ShadowLayer {
    fn from(shadow: Shadow) -> Self {
        Self {
            x: shadow.x,
            y: shadow.y,
            blur: shadow.blur,
            spread: shadow.spread,
            color: shadow.color,
        }
    }
}

/// Resolves a `ShadowStack` into 1–2 layers (first then optional second).
pub fn shadow_layers(stack: ShadowStack) -> ([ShadowLayer; 2], usize) {
    let first = ShadowLayer::from(stack.first);
    match stack.second {
        Some(second) => ([first, ShadowLayer::from(second)], 2),
        None => ([first, ShadowLayer { x: 0.0, y: 0.0, blur: 0.0, spread: 0.0, color: Color::rgba(0, 0, 0, 0.0) }], 1),
    }
}

/// Logical logical-shadow layers for a component kind.
pub fn component_shadow(tokens: &ThemeTokens, layer: OverlayLayer) -> ShadowStack {
    match layer {
        OverlayLayer::Popover | OverlayLayer::ContextMenu | OverlayLayer::Tooltip => {
            tokens.shadow_popover
        }
        OverlayLayer::Modal | OverlayLayer::Notification => tokens.shadow_modal,
        _ => tokens.shadow_popover,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipPlacement {
    Top,
    Right,
    Bottom,
    Left,
}

/// Mantine tooltip defaults plus source-specific overrides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipConfig {
    pub placement: TooltipPlacement,
    pub open_delay_ms: u32,
    pub close_delay_ms: u32,
    pub offset: f32,
    pub multiline: bool,
    pub interactive: bool,
    pub events_hover: bool,
    pub events_focus: bool,
    pub events_touch: bool,
    pub z_index: i32,
    pub transition_ms: u32,
}

impl Default for TooltipConfig {
    fn default() -> Self {
        Self {
            placement: TooltipPlacement::Top,
            open_delay_ms: 0,
            close_delay_ms: crate::widgets::animation::TOOLTIP_CLOSE_DELAY_MS,
            offset: 5.0,
            multiline: false,
            interactive: false,
            events_hover: true,
            events_focus: false,
            events_touch: false,
            z_index: Z_POPOVER,
            transition_ms: crate::widgets::animation::TOOLTIP_TRANSITION_MS,
        }
    }
}

impl TooltipConfig {
    /// Workbench ribbon tooltip: `position="bottom" openDelay={350}`.
    pub fn ribbon() -> Self {
        Self {
            placement: TooltipPlacement::Bottom,
            open_delay_ms: 350,
            ..Self::default()
        }
    }

    /// Board/MoveControls tooltip: `position="right" openDelay={250}`.
    pub fn board_action() -> Self {
        Self {
            placement: TooltipPlacement::Right,
            open_delay_ms: 250,
            ..Self::default()
        }
    }

    /// Notation/ExplainMoves multiline tooltip (`multiline maw={280}`).
    pub fn multiline_details() -> Self {
        Self {
            multiline: true,
            ..Self::default()
        }
    }
}

/// Resolved tooltip look from [`ThemeTokens`] (aero.css `.mantine-Tooltip-tooltip`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipTheme {
    pub bg: Color,
    pub fg: Color,
    pub border: Color,
    pub radius: f32,
    pub padding: EdgeInsets,
    pub font: crate::typography::TextRole,
    pub shadow: ShadowStack,
}

pub fn tooltip_theme(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> TooltipTheme {
    TooltipTheme {
        bg: tokens.tooltip_bg,
        fg: tokens.tooltip_fg,
        border: tokens.tooltip_border,
        radius: metrics.radii.sm,
        padding: metrics.controls.tooltip_padding(),
        font: crate::typography::TextRole::Caption,
        shadow: tokens.shadow_popover,
    }
}

/// Positioned floating box in logical px relative to its anchor viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatingPlacement {
    pub x: f32,
    pub y: f32,
}

/// Mantine `Modal` size tokens (xs..xl rem values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
}

impl DialogSize {
    pub const fn rem(self) -> f32 {
        match self {
            Self::Xs => 20.0,
            Self::Sm => 23.75,
            Self::Md => 27.5,
            Self::Lg => 38.75,
            Self::Xl => 48.75,
        }
    }

    pub fn max_width_px(self, metrics: &LayoutMetrics) -> f32 {
        metrics.typography.rem_px(self.rem())
    }
}

/// Modal/dialog spread widths for viewport percentages (5vw Mantine x-offset).
pub fn modal_content_max_width(
    size: DialogSize,
    metrics: &LayoutMetrics,
    viewport_width: f32,
) -> f32 {
    let x_offset = viewport_width * 0.05;
    size.max_width_px(metrics).min((viewport_width - 2.0 * x_offset).max(0.0))
}

/// Context-menu placement matching `mantine-contextmenu`: clamps inside the
/// viewport with `spacing.md` gap, flips x under RTL.
pub fn place_context_menu(
    anchor_x: f32,
    anchor_y: f32,
    width: f32,
    height: f32,
    viewport_w: f32,
    viewport_h: f32,
    spacing: f32,
    direction: WidgetDirection,
) -> FloatingPlacement {
    let gap = spacing;
    let x = match direction {
        WidgetDirection::Ltr => {
            if anchor_x + width + gap > viewport_w {
                (viewport_w - width - gap).max(gap)
            } else {
                anchor_x.max(gap)
            }
        }
        WidgetDirection::Rtl => (anchor_x - width).max(gap),
    };
    let y = if anchor_y + height + gap > viewport_h {
        (viewport_h - height - gap).max(gap)
    } else {
        anchor_y.max(gap)
    };
    FloatingPlacement { x, y }
}

/// Popover/dropdown placement with flip/shift fallback; keeps the surface
/// inside the viewport by the given offset. Mirrors Mantine floating-ui
/// `flip` + `shift` behavior.
pub fn place_popover(
    anchor_x: f32,
    anchor_y: f32,
    width: f32,
    height: f32,
    viewport_w: f32,
    viewport_h: f32,
    offset: f32,
    spacing: f32,
) -> FloatingPlacement {
    let preferred_x = anchor_x;
    let preferred_y = anchor_y + offset;
    let x = if preferred_x + width + spacing > viewport_w {
        (viewport_w - width - spacing).max(spacing).min(preferred_x.max(spacing))
    } else {
        preferred_x.max(spacing)
    };
    let y = if preferred_y + height + spacing > viewport_h {
        (anchor_y - offset - height).max(spacing)
    } else {
        preferred_y.max(spacing)
    };
    FloatingPlacement { x, y }
}

/// Context/menu keyboard movement skipping disabled entries, with loop.
pub fn menu_navigation(
    current: Option<usize>,
    key: &str,
    enabled: &[bool],
    wrap: bool,
) -> Option<usize> {
    let len = enabled.len();
    if len == 0 || !enabled.iter().any(|value| *value) {
        return None;
    }
    let enabled_indices = || enabled.iter().enumerate().filter_map(|(i, on)| on.then_some(i));
    match key {
        "home" => enabled_indices().next(),
        "end" => enabled_indices().last(),
        "arrowdown" | "arrowup" => {
            let forward = key == "arrowdown";
            let start = match current {
                Some(index) => index.min(len - 1),
                None => {
                    if forward {
                        return enabled_indices().next();
                    } else {
                        return enabled_indices().last();
                    }
                }
            };
            let mut cursor = start;
            for _ in 0..len {
                cursor = if forward {
                    if cursor + 1 >= len {
                        if wrap { 0 } else { return Some(start) }
                    } else {
                        cursor + 1
                    }
                } else if cursor == 0 {
                    if wrap { len - 1 } else { return Some(start) }
                } else {
                    cursor - 1
                };
                if enabled[cursor] {
                    return Some(cursor);
                }
            }
            Some(start)
        }
        _ => current.filter(|index| *index < len && enabled[*index]),
    }
}

/// Resolved `[0,1]` range for the two thumbs of a Mantine RangeSlider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeValue {
    pub start: f64,
    pub end: f64,
}

/// Normalizes a range slider value enforcing min/max, `min_range`, step snap
/// and start <= end. Matches Mantine `RangeSlider` constraints.
pub fn normalize_range(
    start: f64,
    end: f64,
    min: f64,
    max: f64,
    step: f64,
    min_range: f64,
) -> RangeValue {
    let (lo_bound, hi_bound) = if max >= min { (min, max) } else { (max, min) };
    let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
    let min_range = if min_range.is_finite() {
        min_range.clamp(0.0, (hi_bound - lo_bound).max(0.0))
    } else {
        0.0
    };
    let snap = |value: f64| {
        let value = if value.is_finite() { value } else { lo_bound };
        let steps = ((value - lo_bound) / step).round();
        (lo_bound + steps * step).clamp(lo_bound, hi_bound)
    };
    let mut a = snap(start);
    let mut b = snap(end);
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    if b - a < min_range {
        if b + (min_range - (b - a)) <= hi_bound {
            b = snap(b + (min_range - (b - a)));
        } else {
            a = snap((b - min_range).max(lo_bound));
        }
    }
    RangeValue { start: a, end: b }
}

/// Slider mark fractions for value labels (`marks` array in GameFilters).
pub fn slider_mark_fraction(value: f64, min: f64, max: f64) -> Option<f32> {
    if !(min.is_finite() && max.is_finite() && value.is_finite()) || max <= min {
        return None;
    }
    Some(((value - min) / (max - min)).clamp(0.0, 1.0) as f32)
}

/// Number parse/clamp policy for NumberInput: empty/partial input falls back to
/// `min` (matching GoModeInput/SettingsNumberInput `value || min`).
pub fn parse_number_input(
    text: &str,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
) -> Option<f64> {
    let trimmed = text.trim().replace(',', ".");
    if trimmed.is_empty() || trimmed == "-" || trimmed == "." || trimmed == "-." {
        return min;
    }
    let value: f64 = trimmed.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    let value = crate::widgets::state::clamp_number(value, min, max);
    match step.filter(|step| step.is_finite() && *step > 0.0) {
        Some(step) => Some(crate::widgets::state::snap_to_step(
            value,
            min.unwrap_or(0.0),
            step,
            max.unwrap_or(value),
        )),
        None => Some(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "expected {b}, got {a}");
    }

    #[test]
    fn z_layers_match_mantine_defaults() {
        assert_eq!(Z_APP, 100);
        assert_eq!(Z_MODAL, 200);
        assert_eq!(Z_POPOVER, 300);
        assert_eq!(Z_OVERLAY, 400);
        assert_eq!(Z_MAX, 9999);
        assert_eq!(OverlayLayer::Modal.z_index(), 200);
        assert_eq!(OverlayLayer::Notification.z_index(), 400);
        assert_eq!(OverlayLayer::ContextMenu.z_index(), 9999);
        assert!(OverlayLayer::ContextMenu.deferred_priority() > OverlayLayer::Modal.deferred_priority());
        assert!(OverlayLayer::Popover.deferred_priority() > OverlayLayer::Modal.deferred_priority());
    }

    #[test]
    fn direction_padding_and_placement_flip_like_logical_css() {
        let ltr = WidgetDirection::Ltr;
        let rtl = WidgetDirection::Rtl;
        assert_eq!(ltr.inline_pair(8.0, 10.0), (8.0, 10.0));
        assert_eq!(rtl.inline_pair(8.0, 10.0), (10.0, 8.0));
        let pad = rtl.padding(1.0, 8.0, 10.0, 2.0);
        assert_eq!(pad, EdgeInsets::new(1.0, 8.0, 2.0, 10.0));
        let ltr_menu = place_context_menu(900.0, 500.0, 200.0, 100.0, 1000.0, 600.0, 8.0, ltr);
        approx(ltr_menu.x, 792.0);
        approx(ltr_menu.y, 492.0);
        let rtl_menu = place_context_menu(900.0, 100.0, 200.0, 100.0, 1000.0, 600.0, 8.0, rtl);
        approx(rtl_menu.x, 700.0);
        let pop = place_popover(950.0, 550.0, 200.0, 120.0, 1000.0, 700.0, 8.0, 16.0);
        assert!(pop.x + 200.0 + 16.0 <= 1000.0 + 1e-3);
        assert!(pop.y >= 16.0);
    }

    #[test]
    fn tooltip_defaults_and_theme_match_source() {
        let cfg = TooltipConfig::default();
        assert_eq!(cfg.placement, TooltipPlacement::Top);
        assert_eq!(cfg.open_delay_ms, 0);
        assert_eq!(cfg.close_delay_ms, 100);
        assert_eq!(cfg.offset, 5.0);
        assert_eq!(cfg.z_index, 300);
        assert!(!cfg.multiline);
        assert_eq!(TooltipConfig::ribbon().open_delay_ms, 350);
        assert_eq!(TooltipConfig::ribbon().placement, TooltipPlacement::Bottom);
        assert_eq!(TooltipConfig::board_action().open_delay_ms, 250);
        assert_eq!(TooltipConfig::multiline_details().multiline, true);

        let tokens = ThemeTokens::light();
        let metrics = LayoutMetrics::from_scale(crate::typography::FontScale::new(100));
        let theme = tooltip_theme(&tokens, &metrics);
        assert_eq!(theme.bg, tokens.tooltip_bg);
        assert_eq!(theme.fg, tokens.tooltip_fg);
        assert_eq!(theme.border, tokens.tooltip_border);
        assert_eq!(theme.radius, tokens.radii.sm);
        assert_eq!(theme.font, crate::typography::TextRole::Caption);
        let (layers, count) = shadow_layers(tokens.shadow_modal);
        assert_eq!(count, 1);
        approx(layers[0].blur, 40.0);
        let (_, count) = shadow_layers(tokens.shadow_popover);
        assert_eq!(count, 2);
    }

    #[test]
    fn menu_navigation_skips_disabled_and_loops() {
        let enabled = [true, false, true, true];
        assert_eq!(menu_navigation(None, "arrowdown", &enabled, true), Some(0));
        assert_eq!(menu_navigation(None, "arrowup", &enabled, true), Some(3));
        assert_eq!(menu_navigation(Some(0), "arrowdown", &enabled, true), Some(2));
        assert_eq!(menu_navigation(Some(2), "arrowup", &enabled, true), Some(0));
        assert_eq!(menu_navigation(Some(3), "arrowdown", &enabled, true), Some(0));
        assert_eq!(menu_navigation(Some(3), "arrowdown", &enabled, false), Some(3));
        assert_eq!(menu_navigation(Some(1), "home", &enabled, true), Some(0));
        assert_eq!(menu_navigation(Some(1), "end", &enabled, true), Some(3));
        assert_eq!(menu_navigation(None, "arrowdown", &[false, false], true), None);
    }

    #[test]
    fn range_slider_and_number_input_helpers() {
        let range = normalize_range(1500.0, 500.0, 0.0, 3000.0, 10.0, 0.0);
        assert_eq!(range, RangeValue { start: 500.0, end: 1500.0 });
        let clamped = normalize_range(-50.0, 5000.0, 0.0, 3000.0, 10.0, 0.0);
        assert_eq!(clamped, RangeValue { start: 0.0, end: 3000.0 });
        let min_range = normalize_range(1000.0, 1010.0, 0.0, 3000.0, 10.0, 100.0);
        assert!(min_range.end - min_range.start >= 100.0 - 1e-6);
        let near_top = normalize_range(2940.0, 3000.0, 0.0, 3000.0, 10.0, 100.0);
        approx(near_top.end as f32 - near_top.start as f32, 100.0);
        let mark = slider_mark_fraction(1000.0, 0.0, 3000.0).unwrap();
        approx(mark, 1.0 / 3.0);
        assert_eq!(slider_mark_fraction(1.0, 2.0, 2.0), None);

        assert_eq!(parse_number_input("", Some(1.0), None, None), Some(1.0));
        assert_eq!(parse_number_input("-", Some(0.0), None, None), Some(0.0));
        assert_eq!(parse_number_input("1,5", Some(0.0), Some(10.0), None), Some(1.5));
        assert_eq!(parse_number_input("999", Some(0.0), Some(100.0), Some(10.0)), Some(100.0));
        assert_eq!(parse_number_input("abc", None, None, None), None);
        let metrics = LayoutMetrics::from_scale(crate::typography::FontScale::new(100));
        assert_eq!(DialogSize::Xs.rem(), 20.0);
        assert_eq!(DialogSize::Xl.rem(), 48.75);
        assert_eq!(DialogSize::Md.max_width_px(&metrics), 550.0);
        assert!(modal_content_max_width(DialogSize::Xl, &metrics, 1000.0) < DialogSize::Xl.max_width_px(&metrics));
    }
}
