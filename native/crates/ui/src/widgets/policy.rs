//! Pure adaptive sizing, label fitting and token policies shared by GPUI widgets
//! and their tests. No GPUI types are referenced here.

use std::borrow::Cow;

use crate::metrics::{EdgeInsets, LabelPolicy, LayoutMetrics, TableColumnPolicy};
use crate::typography::TextRole;

/// Mantine-compatible button variants used by the Aero widget library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Default,
    Filled,
    Light,
    Outline,
    Subtle,
    Danger,
}

/// Semantic tone for badges, chips, progress bars, toasts and status dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Info,
    Success,
    Warning,
    Danger,
}

/// Button size tiers. Every dimension comes from [`LayoutMetrics`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlSize {
    Default,
    Medium,
    Compact,
    Mini,
}

/// Resolved geometry for one adaptive control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSizing {
    pub height: f32,
    pub padding: EdgeInsets,
    pub role: TextRole,
    pub line_height: f32,
    pub icon_size: f32,
    pub gap: f32,
}

fn sizing(
    metrics: &LayoutMetrics,
    role: TextRole,
    height: f32,
    padding: EdgeInsets,
    gap: f32,
) -> ControlSizing {
    ControlSizing {
        height,
        padding,
        role,
        line_height: metrics.line_height(role),
        icon_size: metrics.line_height(role),
        gap,
    }
}

/// Resolves a button size using only the adaptive metrics.
pub fn button_sizing(size: ControlSize, metrics: &LayoutMetrics) -> ControlSizing {
    let gap = metrics.controls.button_icon_gap();
    match size {
        ControlSize::Default => sizing(
            metrics,
            TextRole::Button,
            metrics.controls.button_height(),
            metrics.controls.button_padding(),
            gap,
        ),
        ControlSize::Medium => sizing(
            metrics,
            TextRole::Button,
            metrics.controls.medium_button_height(),
            metrics.controls.medium_button_padding(),
            gap,
        ),
        ControlSize::Compact => sizing(
            metrics,
            TextRole::Button,
            metrics.controls.compact_button_height(),
            metrics.controls.compact_button_padding(),
            gap,
        ),
        ControlSize::Mini => sizing(
            metrics,
            TextRole::Button,
            metrics.controls.mini_button_height(),
            metrics.controls.mini_button_padding(),
            gap,
        ),
    }
}

/// Input sizing grows with the requested text role while preserving the
/// baseline input floor from the metrics scaled by the role's line-height ratio.
pub fn input_sizing(role: TextRole, metrics: &LayoutMetrics) -> ControlSizing {
    let padding = metrics.controls.input_padding();
    let base_line = metrics.line_height(TextRole::Body);
    let role_line = metrics.line_height(role);
    let ratio = if base_line > 0.0 {
        role_line / base_line
    } else {
        1.0
    };
    let min_height = metrics.controls.input_height() * ratio;
    let height = metrics.controls.control_height(role, padding.top, min_height);
    sizing(
        metrics,
        role,
        height,
        padding,
        metrics.controls.icon_text_gap(),
    )
}

/// Textarea height for a row count, derived from typography and input padding.
pub fn textarea_height(metrics: &LayoutMetrics, rows: usize, role: TextRole) -> f32 {
    let rows = rows.max(1) as f32;
    let padding = metrics.controls.input_padding();
    rows * metrics.line_height(role) + padding.vertical()
}

/// Menu item sizing (row height and padding from `aero.css`).
pub fn menu_item_sizing(metrics: &LayoutMetrics) -> ControlSizing {
    sizing(
        metrics,
        TextRole::BodyLarge,
        metrics.controls.menu_item_height(),
        metrics.controls.menu_item_padding(),
        metrics.controls.menu_item_icon_gap(),
    )
}

/// Tab sizing for underline/header tabs.
pub fn tab_sizing(metrics: &LayoutMetrics) -> ControlSizing {
    sizing(
        metrics,
        TextRole::Tab,
        metrics.controls.tab_height(),
        metrics.controls.tab_padding(),
        metrics.controls.tab_icon_gap(),
    )
}

/// Badge height matches the dense v0.3.3 chip metrics.
pub fn badge_height(metrics: &LayoutMetrics) -> f32 {
    metrics.controls.chip_height()
}

/// Checkbox mark side (Mantine sm 1.25rem at the baseline).
pub fn checkbox_size(metrics: &LayoutMetrics) -> f32 {
    metrics.typography.rem_px(1.25)
}

/// Switch geometry derived from body line height.
pub fn switch_geometry(metrics: &LayoutMetrics) -> (f32, f32, f32) {
    let height = metrics.line_height(TextRole::Body);
    let width = height * 1.75;
    let thumb = height * 0.75;
    (width, height, thumb)
}

/// Popup/dropdown menu minimum width derived from rem typography.
pub fn menu_min_width(metrics: &LayoutMetrics) -> f32 {
    metrics.typography.rem_px(12.0)
}

/// Dialog maximum width derived from rem typography (22rem = 440px baseline).
pub fn dialog_max_width(metrics: &LayoutMetrics) -> f32 {
    metrics.typography.rem_px(22.0)
}

/// Gap token names backed by [`crate::metrics::SpacingScale`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapToken {
    Xxs,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
    Xxxl,
    Page,
    MantineXs,
    MantineSm,
    MantineMd,
    MantineLg,
    MantineXl,
}

impl GapToken {
    pub fn px(self, metrics: &LayoutMetrics) -> f32 {
        let s = &metrics.spacing;
        match self {
            Self::Xxs => s.xxs,
            Self::Xs => s.xs,
            Self::Sm => s.sm,
            Self::Md => s.md,
            Self::Lg => s.lg,
            Self::Xl => s.xl,
            Self::Xxl => s.xxl,
            Self::Xxxl => s.xxxl,
            Self::Page => s.page,
            Self::MantineXs => s.mantine_xs,
            Self::MantineSm => s.mantine_sm,
            Self::MantineMd => s.mantine_md,
            Self::MantineLg => s.mantine_lg,
            Self::MantineXl => s.mantine_xl,
        }
    }
}

/// Stack orientation for layout helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackDirection {
    Horizontal,
    Vertical,
}

/// Resolved label geometry/tooltip flags.
#[derive(Clone, Debug, PartialEq)]
pub struct FittedLabel<'a> {
    pub text: Cow<'a, str>,
    pub width: f32,
    pub height: f32,
    pub truncated: bool,
    pub tooltip: bool,
}

/// Fits a label using the [`LabelPolicy`] from [`LayoutMetrics`].
pub fn fit_label<'a>(
    metrics: &LayoutMetrics,
    policy: &LabelPolicy,
    text: &'a str,
    available_width: f32,
) -> FittedLabel<'a> {
    let width = policy.width_for(available_width);
    let height = policy.height_for(metrics, available_width);
    let truncated = policy.truncated(available_width);
    if policy.ellipsizes() {
        let (fit, cut) = ellipsize_text(metrics, policy.role, text, 1.0, width);
        FittedLabel {
            text: fit,
            width,
            height,
            truncated: truncated || cut,
            tooltip: policy.needs_tooltip(available_width) || cut,
        }
    } else {
        FittedLabel {
            text: Cow::Borrowed(text),
            width,
            height,
            truncated,
            tooltip: policy.needs_tooltip(available_width),
        }
    }
}

/// Ellipsizes `text` at a character boundary using estimated glyph widths.
/// Returns the original borrowed string when it already fits and allocates only
/// when truncation is needed. Never changes the font size or shrinks below 1em.
pub fn ellipsize_text<'a>(
    metrics: &LayoutMetrics,
    role: TextRole,
    text: &'a str,
    expansion: f32,
    max_width: f32,
) -> (Cow<'a, str>, bool) {
    let max_width = if max_width.is_finite() {
        max_width.max(0.0)
    } else {
        0.0
    };
    if text.is_empty() || metrics.estimate_text_width(role, text, expansion) <= max_width {
        return (Cow::Borrowed(text), false);
    }
    let ellipsis_width = metrics.estimate_text_width(role, "…", expansion);
    if max_width < ellipsis_width {
        return (Cow::Borrowed(""), true);
    }
    let budget = max_width - ellipsis_width;
    let mut best = 0usize;
    for (index, _) in text.char_indices() {
        if index == 0 {
            continue;
        }
        if metrics.estimate_text_width(role, &text[..index], expansion) <= budget {
            best = index;
        } else {
            break;
        }
    }
    let mut out = String::with_capacity(best + "…".len());
    out.push_str(&text[..best]);
    out.push('…');
    (Cow::Owned(out), true)
}

/// Clamps a progress/slider fraction to `0..=1`; non-finite values become 0.
pub fn progress_fraction(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Adaptive input height lookup used by callers that only need a height.
pub fn input_height(role: TextRole, metrics: &LayoutMetrics) -> f32 {
    input_sizing(role, metrics).height
}

/// Convenience constructor for a flexible text table column.
pub fn text_column(
    metrics: &LayoutMetrics,
    role: TextRole,
    sample: &str,
    expansion: f32,
) -> TableColumnPolicy {
    metrics.table_text_column(role, sample, expansion)
}

/// Convenience constructor for a fixed numeric table column.
pub fn numeric_column(
    metrics: &LayoutMetrics,
    role: TextRole,
    header: &str,
    sample: &str,
) -> TableColumnPolicy {
    metrics.table_numeric_column(role, header, sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typography::FontScale;
    use crate::metrics::PSEUDO_LONG_FACTORS;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "expected {b}, got {a}");
    }

    #[test]
    fn button_sizes_are_adaptive_and_ordered() {
        let base = LayoutMetrics::from_scale(FontScale::new(100));
        let low = LayoutMetrics::from_scale(FontScale::new(70));
        let high = LayoutMetrics::from_scale(FontScale::new(150));

        let mini = button_sizing(ControlSize::Mini, &base);
        let compact = button_sizing(ControlSize::Compact, &base);
        let medium = button_sizing(ControlSize::Medium, &base);
        let default = button_sizing(ControlSize::Default, &base);
        assert!(mini.height < compact.height);
        assert!(compact.height < medium.height);
        assert!(medium.height < default.height);
        approx(default.height, 35.0);
        approx(compact.height, 30.0);
        approx(medium.height, 32.5);
        approx(mini.height, 25.0);
        for size in [
            ControlSize::Mini,
            ControlSize::Compact,
            ControlSize::Medium,
            ControlSize::Default,
        ] {
            let b = button_sizing(size, &base);
            let l = button_sizing(size, &low);
            let h = button_sizing(size, &high);
            approx(l.height, b.height * 0.7);
            approx(h.height, b.height * 1.5);
            approx(l.padding.left, b.padding.left * 0.7);
            approx(h.padding.left, b.padding.left * 1.5);
            assert_eq!(b.role, TextRole::Button);
            assert!(b.icon_size > 0.0);
        }
    }

    #[test]
    fn inputs_and_textareas_adapt_to_role_and_font_scale() {
        let base = LayoutMetrics::from_scale(FontScale::new(100));
        let high = LayoutMetrics::from_scale(FontScale::new(150));
        let body = input_sizing(TextRole::Body, &base);
        let heading = input_sizing(TextRole::Heading, &base);
        assert!(heading.height > body.height);
        approx(body.height, base.controls.input_height());
        let high_body = input_sizing(TextRole::Body, &high);
        approx(high_body.height, body.height * 1.5);

        let one = textarea_height(&base, 1, TextRole::Body);
        let four = textarea_height(&base, 4, TextRole::Body);
        assert!(four > one * 2.0);
        assert!(textarea_height(&base, 0, TextRole::Body) >= one);
        assert!(textarea_height(&high, 4, TextRole::Body) > four);
    }

    #[test]
    fn adaptive_label_ellipsizes_and_requests_tooltip_only_when_needed() {
        let metrics = LayoutMetrics::from_scale(FontScale::new(100));
        let long = "Save a copy of the current annotated game to the selected database";
        let policy = metrics.ellipsis_label_policy(TextRole::Body, long, 1.0);
        let full = fit_label(&metrics, &policy, long, policy.preferred_width + 20.0);
        assert!(!full.truncated);
        assert!(!full.tooltip);
        assert_eq!(full.text.as_ref(), long);

        let narrow = fit_label(&metrics, &policy, long, 90.0);
        assert!(narrow.truncated);
        assert!(narrow.tooltip);
        assert!(narrow.text.ends_with('…'));
        assert!(narrow.width <= 90.0 + 1e-3);
        assert!(metrics.estimate_text_width(TextRole::Body, &narrow.text, 1.0) <= 90.5);

        // Long localized / pseudo-long labels truncate but never shrink the font.
        for factor in PSEUDO_LONG_FACTORS {
            let expanded = ellipsize_text(&metrics, TextRole::Body, long, factor, 120.0);
            assert!(expanded.1);
            assert!(expanded.0.ends_with('…'));
        }
        let (empty, cut) = ellipsize_text(&metrics, TextRole::Body, long, 1.0, 1.0);
        assert!(cut);
        assert!(empty.is_empty());

        let wrap = metrics.wrapping_label_policy(TextRole::Body, long, 1.0);
        let tall = fit_label(&metrics, &wrap, long, 140.0);
        let taller = fit_label(&metrics, &wrap, long, 70.0);
        assert!(tall.height < taller.height);
        assert_eq!(taller.text.as_ref(), long);
    }

    #[test]
    fn gap_tokens_and_sizes_scale_with_scale() {
        let base = LayoutMetrics::from_scale(FontScale::new(100));
        let high = LayoutMetrics::from_scale(FontScale::new(150));
        assert_eq!(GapToken::Xs.px(&base), base.spacing.xs);
        assert_eq!(GapToken::MantineMd.px(&base), base.spacing.mantine_md);
        approx(GapToken::Page.px(&base), 24.0);
        approx(GapToken::Page.px(&high), 36.0);
        approx(progress_fraction(0.4), 0.4);
        assert_eq!(progress_fraction(-2.0), 0.0);
        assert_eq!(progress_fraction(4.0), 1.0);
        assert_eq!(progress_fraction(f32::NAN), 0.0);

        let (w, h, thumb) = switch_geometry(&base);
        assert!(w > h);
        assert!(h > thumb);
        assert!(checkbox_size(&base) > 0.0);
        assert!(menu_min_width(&base) > 0.0);
        assert!(dialog_max_width(&base) > 0.0);
    }
}
