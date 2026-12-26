//! Adaptive layout metrics derived from [`Typography`], [`FontScale`] and text roles.
//!
//! Baseline rule: new app scale 100% equals the old CSS rendered with root
//! `font-size: 125%`.
//! - Old `rem`-derived baselines multiply by 1.25 (`1rem` = 20 logical px).
//! - Old fixed CSS `px` baselines stay unchanged at the new 100% baseline.
//! - On top of that baseline, the new app font scale (70..=150, default 100)
//!   multiplies every text/control/spacing metric by `N / 100`, so text,
//!   controls, rows, gaps and padding stay proportional instead of clipping.
//!   Border radii stay fixed CSS px tokens (`--ui-radius-*`).
//! - DPI/OS scale is separate and only converts logical px to physical px.
//!
//! Screens ask these metrics for heights, gaps, padding, row heights and
//! radii instead of hardcoding layout pixels. Long translated labels grow
//! layouts via [`LabelPolicy`] / [`TableColumnPolicy`] instead of shrinking
//! text or changing strings.

use crate::i18n::Locale;
use crate::theme::Radii;
use crate::typography::{BASELINE_REM_PX, DpiScale, FontScale, TextRole, Typography};

/// Pseudo-long text factors used to verify that labels grow rather than clip.
pub const PSEUDO_LONG_FACTORS: [f32; 3] = [1.25, 1.5, 2.0];

const AVG_GLYPH_EM: f32 = 0.56;
const SPACE_GLYPH_EM: f32 = 0.28;
const WIDE_GLYPH_EM: f32 = 1.0;

/// Logical insets/padding at the current scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl EdgeInsets {
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub const fn all(value: f32) -> Self {
        Self::new(value, value, value, value)
    }

    pub const fn xy(x: f32, y: f32) -> Self {
        Self::new(y, x, y, x)
    }

    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }

    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    pub fn total(self) -> f32 {
        self.vertical() + self.horizontal()
    }
}

/// Source unit of a legacy CSS baseline.
///
/// At the new 100% baseline (old root 125%), `Rem` multiplies by 1.25 while
/// `Px` stays unchanged. At new app scale `N`, both scale by `N / 100` so
/// controls and spacing adapt with the type scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MetricOrigin {
    /// Old CSS rem value; new baseline = `rem * 20px`.
    Rem(f32),
    /// Old fixed CSS px value; unchanged at new 100%.
    Px(f32),
}

impl MetricOrigin {
    pub fn baseline_px(self) -> f32 {
        match self {
            Self::Rem(rem) => rem * BASELINE_REM_PX,
            Self::Px(px) => px,
        }
    }

    pub fn resolved_px(self, scale: FontScale) -> f32 {
        self.baseline_px() * scale.factor()
    }

    pub const fn is_rem(self) -> bool {
        matches!(self, Self::Rem(_))
    }
}

/// Spacing tokens for gaps and padding. Values are logical px at the current
/// app scale; baseline values match the old CSS at root 125%.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpacingScale {
    /// 2px CSS: dock tab gap, ribbon small row gap, status spacing.
    pub xxs: f32,
    /// 4px CSS: popover padding, filter chip gap, tab row gap.
    pub xs: f32,
    /// 6px CSS: ribbon body gap, menu item vertical padding, Explain gaps.
    pub sm: f32,
    /// 8px CSS: menu icon gap, title bar padding, Explain gaps.
    pub md: f32,
    /// 10px CSS: Explain header/toolbar, board canvas padding.
    pub lg: f32,
    /// 12px CSS: Explain horizontal padding, ribbon panel padding.
    pub xl: f32,
    /// 16px CSS: modal body padding, ribbon group padding.
    pub xxl: f32,
    /// 18px CSS: ribbon tab horizontal padding.
    pub xxxl: f32,
    /// 24px CSS: page/dialog spacing.
    pub page: f32,
    /// Mantine `--mantine-spacing-xs` (0.625rem): 12.5px at new 100%.
    pub mantine_xs: f32,
    /// Mantine `--mantine-spacing-sm` (0.75rem): 15px at new 100%.
    pub mantine_sm: f32,
    /// Mantine `--mantine-spacing-md` (1rem): 20px at new 100%.
    pub mantine_md: f32,
    /// Mantine `--mantine-spacing-lg` (1.25rem): 25px at new 100%.
    pub mantine_lg: f32,
    /// Mantine `--mantine-spacing-xl` (2rem): 40px at new 100%.
    pub mantine_xl: f32,
}

impl SpacingScale {
    pub fn new(scale: FontScale) -> Self {
        let px = |value: f32| MetricOrigin::Px(value).resolved_px(scale);
        let rem = |value: f32| MetricOrigin::Rem(value).resolved_px(scale);
        Self {
            xxs: px(2.0),
            xs: px(4.0),
            sm: px(6.0),
            md: px(8.0),
            lg: px(10.0),
            xl: px(12.0),
            xxl: px(16.0),
            xxxl: px(18.0),
            page: px(24.0),
            mantine_xs: rem(0.625),
            mantine_sm: rem(0.75),
            mantine_md: rem(1.0),
            mantine_lg: rem(1.25),
            mantine_xl: rem(2.0),
        }
    }
}

/// Control, row, padding and icon/text-gap metrics at one app scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlMetrics {
    scale: FontScale,
    spacing: SpacingScale,
}

impl ControlMetrics {
    pub fn new(scale: FontScale, spacing: SpacingScale) -> Self {
        Self { scale, spacing }
    }

    fn factor(&self) -> f32 {
        self.scale.factor()
    }

    /// Line box height for a text role at the current scale.
    pub fn text_height(&self, role: TextRole) -> f32 {
        role.line_height_px(self.scale)
    }

    /// Text line box plus symmetric vertical padding (scaled values).
    pub fn row_height(&self, role: TextRole, vertical_padding: f32) -> f32 {
        self.text_height(role) + 2.0 * vertical_padding
    }

    /// Text line box plus asymmetric padding.
    pub fn padded_height(&self, role: TextRole, padding: EdgeInsets) -> f32 {
        self.text_height(role) + padding.vertical()
    }

    /// Content height from line height + scaled vertical padding, with a
    /// scaled CSS min-height floor so existing minimum targets are preserved.
    pub fn control_height(&self, role: TextRole, vertical_padding: f32, min_height: f32) -> f32 {
        self.row_height(role, vertical_padding).max(min_height)
    }

    fn centered_height(&self, role: TextRole, height: MetricOrigin) -> f32 {
        let padding_y = self.centered_padding_y(role, height);
        self.control_height(role, padding_y, 0.0)
    }

    fn centered_padding_y(&self, role: TextRole, height: MetricOrigin) -> f32 {
        let line = role.baseline_px() * role.line_height();
        (height.baseline_px() - line).max(0.0) * 0.5 * self.factor()
    }

    // ---------- Buttons (compact flat desktop, v0.3.3-proportioned) ----------

    pub fn button_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(
            MetricOrigin::Rem(0.625).resolved_px(self.scale),
            self.centered_padding_y(TextRole::Button, MetricOrigin::Rem(1.75)),
        )
    }

    pub fn button_height(&self) -> f32 {
        self.centered_height(TextRole::Button, MetricOrigin::Rem(1.75))
    }

    pub fn compact_button_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(
            MetricOrigin::Rem(0.4375).resolved_px(self.scale),
            self.centered_padding_y(TextRole::Button, MetricOrigin::Rem(1.5)),
        )
    }

    pub fn compact_button_height(&self) -> f32 {
        self.centered_height(TextRole::Button, MetricOrigin::Rem(1.5))
    }

    /// Mantine `xs` button tier, between compact and default.
    pub fn medium_button_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(
            MetricOrigin::Rem(0.5).resolved_px(self.scale),
            self.centered_padding_y(TextRole::Button, MetricOrigin::Rem(1.625)),
        )
    }

    pub fn medium_button_height(&self) -> f32 {
        self.centered_height(TextRole::Button, MetricOrigin::Rem(1.625))
    }

    pub fn mini_button_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(
            MetricOrigin::Rem(0.375).resolved_px(self.scale),
            self.centered_padding_y(TextRole::Button, MetricOrigin::Rem(1.25)),
        )
    }

    pub fn mini_button_height(&self) -> f32 {
        self.centered_height(TextRole::Button, MetricOrigin::Rem(1.25))
    }

    // ---------- Inputs ----------

    pub fn input_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(
            MetricOrigin::Rem(0.5).resolved_px(self.scale),
            MetricOrigin::Rem(0.25).resolved_px(self.scale),
        )
    }

    pub fn input_height(&self) -> f32 {
        let padding = self.input_padding();
        let min_height = MetricOrigin::Rem(1.75).resolved_px(self.scale);
        self.control_height(TextRole::Body, padding.top, min_height)
    }

    // ---------- Menu / tabs / chrome ----------

    pub fn menu_item_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // aero.css .mantine-Menu-item: padding 6px 10px 6px 8px
        EdgeInsets::new(6.0 * s, 10.0 * s, 6.0 * s, 8.0 * s)
    }

    pub fn menu_item_height(&self) -> f32 {
        let padding = self.menu_item_padding();
        let min_height = 34.0 * self.factor();
        self.control_height(TextRole::BodyLarge, padding.top, min_height)
    }

    pub fn menu_label_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // aero.css .mantine-Menu-label: padding 5px 8px 3px
        EdgeInsets::new(5.0 * s, 8.0 * s, 3.0 * s, 8.0 * s)
    }

    pub fn menu_label_height(&self) -> f32 {
        self.padded_height(TextRole::Label, self.menu_label_padding())
    }

    pub fn menu_item_icon_gap(&self) -> f32 {
        // aero.css .mantine-Menu-item gap: 8px
        8.0 * self.factor()
    }

    pub fn tab_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // aero.css .mantine-Tabs-tab: padding 6px 10px 5px
        EdgeInsets::new(6.0 * s, 10.0 * s, 5.0 * s, 10.0 * s)
    }

    pub fn tab_underline_height(&self) -> f32 {
        // Active tab border-bottom: 2px
        2.0 * self.factor()
    }

    pub fn tab_height(&self) -> f32 {
        self.padded_height(TextRole::Tab, self.tab_padding()) + self.tab_underline_height()
    }

    pub fn tab_icon_gap(&self) -> f32 {
        // Workbench .tabRowBtn gap: 7px
        7.0 * self.factor()
    }

    pub fn ribbon_tab_height(&self) -> f32 {
        // Workbench .ribbonTab height: 36px
        self.control_height(TextRole::Body, 0.0, 36.0 * self.factor())
    }

    pub fn ribbon_tabs_height(&self) -> f32 {
        // Workbench .ribbonTabs height: 40px
        self.control_height(TextRole::Body, 0.0, 40.0 * self.factor())
    }

    pub fn ribbon_tab_padding(&self) -> EdgeInsets {
        // v0.3.3: padding 0 18px
        EdgeInsets::xy(18.0 * self.factor(), 0.0)
    }

    pub fn ribbon_panel_padding(&self) -> EdgeInsets {
        // v0.3.3: padding 7px 12px
        let s = self.factor();
        EdgeInsets::new(7.0 * s, 12.0 * s, 7.0 * s, 12.0 * s)
    }

    pub fn ribbon_panel_min_height(&self) -> f32 {
        // v0.3.3: min-height 120px
        120.0 * self.factor()
    }

    pub fn ribbon_group_padding(&self) -> EdgeInsets {
        // v0.3.3: padding 3px 16px
        let s = self.factor();
        EdgeInsets::new(3.0 * s, 16.0 * s, 3.0 * s, 16.0 * s)
    }

    pub fn ribbon_style_button_height(&self) -> f32 {
        self.control_height(TextRole::Compact, 0.0, 28.0 * self.factor())
    }

    pub fn ribbon_small_height(&self) -> f32 {
        self.control_height(TextRole::Compact, 0.0, 26.0 * self.factor())
    }

    pub fn title_bar_height(&self) -> f32 {
        self.control_height(TextRole::Label, 0.0, 32.0 * self.factor())
    }

    pub fn status_bar_height(&self) -> f32 {
        self.control_height(TextRole::Fine, 0.0, 24.0 * self.factor())
    }

    pub fn page_header_height(&self) -> f32 {
        self.control_height(TextRole::Label, 0.0, 42.0 * self.factor())
    }

    pub fn page_nav_button_height(&self) -> f32 {
        self.control_height(TextRole::Label, 0.0, 28.0 * self.factor())
    }

    // ---------- Popovers, tooltips, dialogs ----------

    pub fn popover_padding(&self) -> EdgeInsets {
        // aero.css popover/menu dropdown padding: 4px
        EdgeInsets::all(4.0 * self.factor())
    }

    pub fn tooltip_padding(&self) -> EdgeInsets {
        // Mantine tooltip: padding calc(spacing-xs / 2) spacing-xs (rem-derived)
        EdgeInsets::xy(
            MetricOrigin::Rem(0.625).resolved_px(self.scale),
            MetricOrigin::Rem(0.3125).resolved_px(self.scale),
        )
    }

    pub fn tooltip_height(&self) -> f32 {
        self.padded_height(TextRole::Caption, self.tooltip_padding())
    }

    pub fn dialog_padding(&self) -> EdgeInsets {
        // aero.css .mantine-Modal-body padding: 16px
        EdgeInsets::all(16.0 * self.factor())
    }

    pub fn dialog_header_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // aero.css .mantine-Modal-header padding: 8px 14px
        EdgeInsets::new(8.0 * s, 14.0 * s, 8.0 * s, 14.0 * s)
    }

    pub fn dialog_header_height(&self) -> f32 {
        // aero.css .mantine-Modal-header min-height: 40px
        self.padded_height(TextRole::ModalTitle, self.dialog_header_padding())
            .max(40.0 * self.factor())
    }

    // ---------- Dense v0.3.3 panels and tables ----------

    pub fn chip_height(&self) -> f32 {
        let padding = EdgeInsets::xy(9.0 * self.factor(), 4.0 * self.factor());
        self.padded_height(TextRole::DenseBody, padding)
    }

    pub fn chip_padding(&self) -> EdgeInsets {
        EdgeInsets::xy(9.0 * self.factor(), 4.0 * self.factor())
    }

    pub fn chip_icon_gap(&self) -> f32 {
        5.0 * self.factor()
    }

    pub fn explain_header_padding(&self) -> EdgeInsets {
        let s = self.factor();
        EdgeInsets::new(10.0 * s, 12.0 * s, 10.0 * s, 12.0 * s)
    }

    pub fn explain_header_height(&self) -> f32 {
        self.padded_height(TextRole::DenseBody, self.explain_header_padding())
    }

    pub fn explain_footer_padding(&self) -> EdgeInsets {
        let s = self.factor();
        EdgeInsets::new(8.0 * s, 12.0 * s, 8.0 * s, 12.0 * s)
    }

    pub fn explain_row_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // ExplainMovesModal.module.css .moveRow: padding 9px 12px
        EdgeInsets::new(9.0 * s, 12.0 * s, 9.0 * s, 12.0 * s)
    }

    pub fn explain_row_height(&self) -> f32 {
        self.padded_height(TextRole::DenseBody, self.explain_row_padding())
    }

    pub fn table_cell_padding(&self) -> EdgeInsets {
        let s = self.factor();
        // GameReport Table verticalSpacing=4, horizontalSpacing=6
        EdgeInsets::xy(6.0 * s, 4.0 * s)
    }

    pub fn table_row_height(&self, role: TextRole) -> f32 {
        self.padded_height(role, self.table_cell_padding())
    }

    // ---------- Shared icon/text gaps ----------

    /// Default gap between an icon and adjacent text (8px baseline).
    pub fn icon_text_gap(&self) -> f32 {
        self.spacing.md
    }

    pub fn button_icon_gap(&self) -> f32 {
        // Workbench .ribbonStyleBtn gap: 5px
        5.0 * self.factor()
    }

    pub fn status_icon_gap(&self) -> f32 {
        // Workbench .statusItem gap: 5px
        5.0 * self.factor()
    }
}

/// Resolved adaptive layout metrics. All values are logical px; convert with
/// [`LayoutMetrics::physical_px`] only for raster/export math.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutMetrics {
    pub typography: Typography,
    pub spacing: SpacingScale,
    pub controls: ControlMetrics,
    pub radii: Radii,
}

impl LayoutMetrics {
    pub fn new(typography: Typography) -> Self {
        let spacing = SpacingScale::new(typography.scale);
        let controls = ControlMetrics::new(typography.scale, spacing);
        Self {
            typography,
            spacing,
            controls,
            radii: Radii::default(),
        }
    }

    pub fn from_scale(scale: FontScale) -> Self {
        Self::new(Typography::new(scale, DpiScale::default()))
    }

    pub fn with_dpi(self, dpi: DpiScale) -> Self {
        Self::new(self.typography.with_dpi(dpi))
    }

    pub fn scale(&self) -> FontScale {
        self.typography.scale
    }

    pub fn line_height(&self, role: TextRole) -> f32 {
        role.line_height_px(self.typography.scale)
    }

    pub fn row_height(&self, role: TextRole, vertical_padding: f32) -> f32 {
        self.controls.row_height(role, vertical_padding)
    }

    pub fn control_height(&self, role: TextRole, vertical_padding: f32, min_height: f32) -> f32 {
        self.controls
            .control_height(role, vertical_padding, min_height)
    }

    pub fn physical_px(&self, logical_px: f32) -> f32 {
        self.typography.dpi.to_physical(logical_px)
    }

    /// Conservative estimated single-line text width in logical px.
    /// `expansion` multiplies the baseline width (e.g. locale factor / pseudo
    /// long factor); it never shrinks below 1.0.
    pub fn estimate_text_width(&self, role: TextRole, text: &str, expansion: f32) -> f32 {
        let factor = if expansion.is_finite() {
            expansion.max(1.0)
        } else {
            1.0
        };
        let em_sum: f32 = text.chars().map(glyph_width_em).sum();
        (em_sum * role.px(self.typography.scale) * factor).ceil()
    }

    /// Height of wrapped text at `available_width`, including padding.
    pub fn wrapping_height(
        &self,
        role: TextRole,
        text_width: f32,
        available_width: f32,
        padding: EdgeInsets,
    ) -> f32 {
        let usable = (available_width - padding.horizontal()).max(1.0);
        let lines = (text_width / usable).ceil().max(1.0);
        lines * self.line_height(role) + padding.vertical()
    }

    /// Generic growable label policy for buttons, tabs and menus: preferred
    /// width follows the translated text, min-width is 0 so it can shrink with
    /// ellipsis+tooltip instead of clipping or shrinking the font.
    pub fn growable_label_policy(
        &self,
        role: TextRole,
        label: &str,
        expansion: f32,
        padding: EdgeInsets,
        icon_gap: f32,
    ) -> LabelPolicy {
        let text_width = self.estimate_text_width(role, label, expansion);
        LabelPolicy {
            role,
            text_width,
            preferred_width: (text_width + padding.horizontal() + icon_gap).ceil(),
            min_width: 0.0,
            max_width: None,
            fit: LabelFit::EllipsisWithTooltip,
            grow: true,
            tooltip_on_truncate: true,
            padding,
            icon_gap,
        }
    }

    pub fn button_policy(&self, label: &str, expansion: f32) -> LabelPolicy {
        self.growable_label_policy(
            TextRole::Button,
            label,
            expansion,
            self.controls.button_padding(),
            self.controls.button_icon_gap(),
        )
    }

    pub fn tab_policy(&self, role: TextRole, label: &str, expansion: f32) -> LabelPolicy {
        self.growable_label_policy(
            role,
            label,
            expansion,
            self.controls.tab_padding(),
            self.controls.tab_icon_gap(),
        )
    }

    pub fn menu_item_policy(&self, label: &str, expansion: f32) -> LabelPolicy {
        self.growable_label_policy(
            TextRole::BodyLarge,
            label,
            expansion,
            self.controls.menu_item_padding(),
            self.controls.menu_item_icon_gap(),
        )
    }

    pub fn wrapping_label_policy(
        &self,
        role: TextRole,
        label: &str,
        expansion: f32,
    ) -> LabelPolicy {
        let text_width = self.estimate_text_width(role, label, expansion);
        LabelPolicy {
            role,
            text_width,
            preferred_width: text_width.ceil(),
            min_width: 0.0,
            max_width: None,
            fit: LabelFit::Wrap,
            grow: false,
            tooltip_on_truncate: false,
            padding: EdgeInsets::all(0.0),
            icon_gap: 0.0,
        }
    }

    pub fn ellipsis_label_policy(
        &self,
        role: TextRole,
        label: &str,
        expansion: f32,
    ) -> LabelPolicy {
        let text_width = self.estimate_text_width(role, label, expansion);
        LabelPolicy {
            role,
            text_width,
            preferred_width: text_width.ceil(),
            min_width: 0.0,
            max_width: None,
            fit: LabelFit::EllipsisWithTooltip,
            grow: false,
            tooltip_on_truncate: true,
            padding: EdgeInsets::all(0.0),
            icon_gap: 0.0,
        }
    }

    /// Flexible text table column: min-width 0, wraps when narrower than
    /// preferred, never shrinks the font.
    pub fn table_text_column(
        &self,
        role: TextRole,
        sample: &str,
        expansion: f32,
    ) -> TableColumnPolicy {
        let padding = self.controls.table_cell_padding();
        let width = self.estimate_text_width(role, sample, expansion) + padding.horizontal();
        TableColumnPolicy {
            role,
            min_width: 0.0,
            preferred_width: width.ceil(),
            flex: 1.0,
            wrap: true,
            ellipsize: false,
            numeric: false,
            tooltip_on_truncate: true,
        }
    }

    /// Fixed numeric table column: no wrap, width from header/sample text.
    pub fn table_numeric_column(
        &self,
        role: TextRole,
        header: &str,
        sample: &str,
    ) -> TableColumnPolicy {
        let padding = self.controls.table_cell_padding();
        let content = self
            .estimate_text_width(role, header, 1.0)
            .max(self.estimate_text_width(role, sample, 1.0));
        let width = (content + padding.horizontal()).ceil();
        TableColumnPolicy {
            role,
            min_width: width,
            preferred_width: width,
            flex: 0.0,
            wrap: false,
            ellipsize: false,
            numeric: true,
            tooltip_on_truncate: false,
        }
    }
}

/// Text-expansion factor helper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextExpansion {
    pub factor: f32,
}

impl TextExpansion {
    pub fn new(factor: f32) -> Self {
        Self {
            factor: if factor.is_finite() {
                factor.max(1.0)
            } else {
                1.0
            },
        }
    }

    pub const fn none() -> Self {
        Self { factor: 1.0 }
    }

    pub fn for_locale(locale: Locale) -> Self {
        Self::new(locale_text_expansion(locale))
    }

    pub fn scale_width(self, base_width: f32) -> f32 {
        (base_width * self.factor).ceil()
    }
}

/// Conservative long-text budget factor per shipped locale (longest shipped
/// strings and pseudo-long tests use these on top of the measured baseline).
pub fn locale_text_expansion(locale: Locale) -> f32 {
    match locale {
        Locale::EnUs | Locale::EnGb => 1.0,
        Locale::DeDe
        | Locale::FrFr
        | Locale::EsEs
        | Locale::ItIt
        | Locale::PtPt
        | Locale::RuRu
        | Locale::UkUa
        | Locale::BeBy
        | Locale::PlPl
        | Locale::CsCz
        | Locale::NbNo
        | Locale::TrTr
        | Locale::HiIn
        | Locale::ArEg => 1.15,
        Locale::ZhCn | Locale::ZhTw | Locale::KoKr => 1.0,
    }
}

fn glyph_width_em(ch: char) -> f32 {
    if ch.is_whitespace() {
        return SPACE_GLYPH_EM;
    }
    let cp = ch as u32;
    let wide = matches!(
        cp,
        0x1100..=0x115f
            | 0x2e80..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe30..=0xfe4f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x20000..=0x3fffd
    );
    if wide { WIDE_GLYPH_EM } else { AVG_GLYPH_EM }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelFit {
    Wrap,
    EllipsisWithTooltip,
}

/// Label sizing policy for localized text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelPolicy {
    pub role: TextRole,
    /// Estimated single-line text width before padding.
    pub text_width: f32,
    pub preferred_width: f32,
    pub min_width: f32,
    pub max_width: Option<f32>,
    pub fit: LabelFit,
    pub grow: bool,
    pub tooltip_on_truncate: bool,
    pub padding: EdgeInsets,
    pub icon_gap: f32,
}

impl LabelPolicy {
    pub fn with_min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width.max(0.0).min(self.preferred_width);
        self
    }

    pub fn with_max_width(mut self, max_width: f32) -> Self {
        self.max_width = Some(max_width.max(self.min_width).max(0.0));
        self
    }

    pub fn min_width_zero(&self) -> bool {
        self.min_width <= 0.0
    }

    pub fn grows(&self) -> bool {
        self.grow
    }

    pub fn wraps(&self) -> bool {
        self.fit == LabelFit::Wrap
    }

    pub fn ellipsizes(&self) -> bool {
        self.fit == LabelFit::EllipsisWithTooltip
    }

    /// Width actually allocated inside `available_width`: grows up to the
    /// preferred width when there is room, shrinks toward `min_width` (0 for
    /// flexible text) when constrained. Never changes the font size.
    pub fn width_for(&self, available_width: f32) -> f32 {
        let available = available_width.max(0.0);
        let cap = self
            .max_width
            .map_or(self.preferred_width, |max| max.min(self.preferred_width));
        if available < self.min_width {
            self.min_width
        } else if available < cap {
            available
        } else {
            cap
        }
    }

    /// True when the preferred full label does not fit in `available_width`.
    pub fn truncated(&self, available_width: f32) -> bool {
        available_width + 1e-4 < self.preferred_width
    }

    pub fn needs_tooltip(&self, available_width: f32) -> bool {
        self.tooltip_on_truncate && self.truncated(available_width)
    }

    /// Current policy height at `available_width`; wrapped labels grow in
    /// number of lines, single-line labels keep their line box height.
    pub fn height_for(&self, metrics: &LayoutMetrics, available_width: f32) -> f32 {
        match self.fit {
            LabelFit::Wrap => metrics.wrapping_height(
                self.role,
                self.text_width,
                available_width.max(1.0),
                self.padding,
            ),
            LabelFit::EllipsisWithTooltip => {
                metrics.line_height(self.role) + self.padding.vertical()
            }
        }
    }
}

/// Flexible or fixed table column policy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableColumnPolicy {
    pub role: TextRole,
    pub min_width: f32,
    pub preferred_width: f32,
    /// Flex weight for the leftover width; 0 means fixed/numeric.
    pub flex: f32,
    pub wrap: bool,
    pub ellipsize: bool,
    pub numeric: bool,
    pub tooltip_on_truncate: bool,
}

impl TableColumnPolicy {
    pub fn fixed(&self) -> bool {
        self.flex <= 0.0
    }

    pub fn with_min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width.max(0.0);
        self.preferred_width = self.preferred_width.max(self.min_width);
        self
    }
}

/// Result of resolving table columns into pixel widths.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTableLayout {
    pub widths: Vec<f32>,
    pub content_width: f32,
    pub overflows: bool,
}

/// Resolves flexible/min column widths without tightening numeric cells.
pub fn resolve_table_layout(
    columns: &[TableColumnPolicy],
    available_width: f32,
    column_gap: f32,
) -> ResolvedTableLayout {
    let count = columns.len();
    let gaps = if count > 1 {
        column_gap * (count - 1) as f32
    } else {
        0.0
    };
    let usable = (available_width - gaps).max(0.0);
    let flex_total: f32 = columns
        .iter()
        .filter(|column| column.flex > 0.0)
        .map(|column| column.flex)
        .sum();
    let fixed_total: f32 = columns
        .iter()
        .filter(|column| column.fixed())
        .map(|column| column.preferred_width.max(column.min_width))
        .sum();
    let flexible_min_total: f32 = columns
        .iter()
        .filter(|column| !column.fixed())
        .map(|column| column.min_width)
        .sum();

    let remaining = (usable - fixed_total).max(0.0);
    let distributable = (remaining - flexible_min_total).max(0.0);
    let widths: Vec<f32> = columns
        .iter()
        .map(|column| {
            if column.fixed() {
                column.preferred_width.max(column.min_width)
            } else if flex_total > 0.0 {
                column.min_width + distributable * (column.flex / flex_total)
            } else {
                column.min_width
            }
        })
        .collect();
    let content_width = widths.iter().sum::<f32>() + gaps;
    ResolvedTableLayout {
        widths,
        content_width,
        overflows: content_width > available_width + 1e-4,
    }
}

/// Shared baseline radii from `aero.css` (`--ui-radius-*`, fixed px).
pub const RADII: Radii = Radii {
    xs: 3.0,
    sm: 4.0,
    md: 6.0,
    lg: 8.0,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{load_locale, Locale};

    fn approx(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-3,
            "expected {expected}, got {actual}"
        );
    }

    fn approx_insets(actual: EdgeInsets, expected: EdgeInsets) {
        approx(actual.top, expected.top);
        approx(actual.right, expected.right);
        approx(actual.bottom, expected.bottom);
        approx(actual.left, expected.left);
    }

    #[test]
    fn baseline_metrics_match_old_css_at_125() {
        let metrics = LayoutMetrics::from_scale(FontScale::default());
        assert_eq!(metrics.scale().percent(), 100);

        // Radii are fixed CSS px tokens and unchanged.
        assert_eq!(metrics.radii, Radii { xs: 3.0, sm: 4.0, md: 6.0, lg: 8.0 });
        assert_eq!(metrics.radii, RADII);

        // Fixed CSS px spacing tokens stay unchanged at new 100%.
        approx(metrics.spacing.xxs, 2.0);
        approx(metrics.spacing.xs, 4.0);
        approx(metrics.spacing.sm, 6.0);
        approx(metrics.spacing.md, 8.0);
        approx(metrics.spacing.lg, 10.0);
        approx(metrics.spacing.xl, 12.0);
        approx(metrics.spacing.xxl, 16.0);
        approx(metrics.spacing.xxxl, 18.0);
        approx(metrics.spacing.page, 24.0);
        // Mantine rem spacing multiplies by 1.25 at new 100%.
        approx(metrics.spacing.mantine_xs, 12.5);
        approx(metrics.spacing.mantine_sm, 15.0);
        approx(metrics.spacing.mantine_md, 20.0);
        approx(metrics.spacing.mantine_lg, 25.0);
        approx(metrics.spacing.mantine_xl, 40.0);

        let c = metrics.controls;
        approx(c.button_height(), 35.0); // compact desktop 1.75rem * 20
        approx(c.compact_button_height(), 30.0); // 1.5rem * 20
        approx(c.mini_button_height(), 25.0); // 1.25rem * 20
        approx(c.input_height(), 35.1875); // body line box + 5px padding, 35px floor
        approx(c.menu_item_height(), 34.0);
        approx(c.menu_label_height(), 26.75);
        approx(c.tab_height(), 27.6);
        approx(c.ribbon_tab_height(), 36.0);
        approx(c.ribbon_tabs_height(), 40.0);
        approx(c.ribbon_tab_padding().left, 18.0);
        approx(c.ribbon_panel_padding().left, 12.0);
        approx(c.ribbon_panel_padding().top, 7.0);
        approx(c.ribbon_panel_min_height(), 120.0);
        approx(c.ribbon_group_padding().left, 16.0);
        approx(c.ribbon_group_padding().top, 3.0);
        approx(c.ribbon_style_button_height(), 28.0);
        approx(c.ribbon_small_height(), 26.0);
        approx(c.title_bar_height(), 32.0);
        approx(c.status_bar_height(), 24.0);
        approx(c.page_header_height(), 42.0);
        approx(c.page_nav_button_height(), 28.0);
        approx(c.popover_padding().left, 4.0);
        approx(c.tooltip_padding().left, 12.5);
        approx(c.tooltip_padding().right, 12.5);
        approx(c.tooltip_padding().top, 6.25);
        approx(c.tooltip_padding().bottom, 6.25);
        approx(c.tooltip_height(), 13.75 * 1.45 + 12.5);
        approx(c.dialog_padding().left, 16.0);
        approx(c.dialog_header_height(), 40.0);
        approx(c.table_cell_padding().horizontal(), 12.0);
        approx(c.table_cell_padding().vertical(), 8.0);
        approx(c.icon_text_gap(), 8.0);
        approx(c.menu_item_icon_gap(), 8.0);
        approx(c.tab_icon_gap(), 7.0);
        approx(c.button_icon_gap(), 5.0);
        approx(c.status_icon_gap(), 5.0);
        approx(c.chip_icon_gap(), 5.0);

        approx_insets(
            c.menu_item_padding(),
            EdgeInsets::new(6.0, 10.0, 6.0, 8.0),
        );
        approx_insets(
            c.tab_padding(),
            EdgeInsets::new(6.0, 10.0, 5.0, 10.0),
        );
        approx_insets(
            c.dialog_header_padding(),
            EdgeInsets::new(8.0, 14.0, 8.0, 14.0),
        );
        approx_insets(
            c.explain_row_padding(),
            EdgeInsets::new(9.0, 12.0, 9.0, 12.0),
        );

        // Content-derived heights = line box + scaled vertical padding.
        let button_pad = c.button_padding();
        approx(
            c.button_height(),
            c.text_height(TextRole::Button) + 2.0 * button_pad.top,
        );
        approx(
            c.menu_item_height(),
            (c.text_height(TextRole::BodyLarge) + 12.0).max(34.0),
        );
        approx(
            c.tab_height(),
            c.text_height(TextRole::Tab) + 6.0 + 5.0 + 2.0,
        );
        let input_pad = c.input_padding();
        approx(
            c.input_height(),
            (c.text_height(TextRole::Body) + 2.0 * input_pad.top).max(35.0),
        );
        // New baseline typography in metrics: Body is 16.25px, not old 13px.
        approx(c.text_height(TextRole::Body), 16.25 * 1.55);
        approx(c.text_height(TextRole::DenseBody), 13.5 * 1.42);
        approx(c.row_height(TextRole::Notation, 8.0), 16.0 * 1.4 + 16.0);

        // Rem-derived metric baseline: old 1.625rem move line at root 125% -> 32.5.
        approx(MetricOrigin::Rem(1.625).baseline_px(), 32.5);
        approx(MetricOrigin::Px(13.5).baseline_px(), 13.5);
        assert!(MetricOrigin::Rem(1.0).is_rem());
    }

    #[test]
    fn metrics_scale_linearly_at_70_and_150() {
        let low = LayoutMetrics::from_scale(FontScale::new(70));
        let base = LayoutMetrics::from_scale(FontScale::new(100));
        let high = LayoutMetrics::from_scale(FontScale::new(150));

        let check = |name: &str, low_v: f32, base_v: f32, high_v: f32| {
            approx(low_v, base_v * 0.7);
            approx(high_v, base_v * 1.5);
            assert!(high_v > base_v && base_v > low_v, "{name} must grow");
        };

        check(
            "button",
            low.controls.button_height(),
            base.controls.button_height(),
            high.controls.button_height(),
        );
        check(
            "compact_button",
            low.controls.compact_button_height(),
            base.controls.compact_button_height(),
            high.controls.compact_button_height(),
        );
        check(
            "input",
            low.controls.input_height(),
            base.controls.input_height(),
            high.controls.input_height(),
        );
        check(
            "menu_item",
            low.controls.menu_item_height(),
            base.controls.menu_item_height(),
            high.controls.menu_item_height(),
        );
        check(
            "menu_label",
            low.controls.menu_label_height(),
            base.controls.menu_label_height(),
            high.controls.menu_label_height(),
        );
        check(
            "tab",
            low.controls.tab_height(),
            base.controls.tab_height(),
            high.controls.tab_height(),
        );
        check(
            "dialog_header",
            low.controls.dialog_header_height(),
            base.controls.dialog_header_height(),
            high.controls.dialog_header_height(),
        );
        check(
            "tooltip",
            low.controls.tooltip_height(),
            base.controls.tooltip_height(),
            high.controls.tooltip_height(),
        );
        check(
            "spacing_xs",
            low.spacing.xs,
            base.spacing.xs,
            high.spacing.xs,
        );
        check(
            "spacing_mantine_md",
            low.spacing.mantine_md,
            base.spacing.mantine_md,
            high.spacing.mantine_md,
        );
        approx(low.spacing.mantine_md, 14.0);
        approx(base.spacing.mantine_md, 20.0);
        approx(high.spacing.mantine_md, 30.0);
        approx(low.controls.menu_item_padding().top, 6.0 * 0.7);
        approx(high.controls.menu_item_padding().top, 6.0 * 1.5);
        // Radii stay fixed CSS tokens at every scale.
        assert_eq!(low.radii, base.radii);
        assert_eq!(high.radii, base.radii);
    }

    #[test]
    fn dpi_is_separate_from_font_scale() {
        let logical = LayoutMetrics::from_scale(FontScale::new(120));
        let hidpi = logical.with_dpi(DpiScale::new(2.0));
        assert_eq!(logical.scale(), hidpi.scale());
        assert_eq!(logical.spacing, hidpi.spacing);
        assert_eq!(logical.controls, hidpi.controls);
        assert_eq!(logical.radii, hidpi.radii);
        approx(hidpi.controls.button_height(), logical.controls.button_height());
        approx(hidpi.controls.menu_item_height(), logical.controls.menu_item_height());
        approx(
            hidpi.physical_px(logical.controls.button_height()),
            logical.controls.button_height() * 2.0,
        );
    }

    #[test]
    fn long_labels_grow_and_never_shrink_font_or_require_clipping() {
        let metrics = LayoutMetrics::from_scale(FontScale::default());
        let short = "Save";
        let long = "Save a copy of the current annotated game to the selected database";

        let short_w = metrics.estimate_text_width(TextRole::Button, short, 1.0);
        let long_w = metrics.estimate_text_width(TextRole::Button, long, 1.0);
        assert!(long_w > short_w);

        // Pseudo-long factors grow widths monotonically.
        let mut previous = 0.0;
        for factor in PSEUDO_LONG_FACTORS {
            let w = metrics.estimate_text_width(TextRole::Button, short, factor);
            assert!(w > previous, "factor {factor} must grow width");
            previous = w;
        }
        let twice = metrics.estimate_text_width(TextRole::Button, short, 2.0);
        let once = metrics.estimate_text_width(TextRole::Button, short, 1.0);
        assert!(twice >= once * 2.0 - 1.0);

        // Growable button/tab/menu policies expand and keep min-width 0.
        for policy in [
            metrics.button_policy(long, 1.0),
            metrics.tab_policy(TextRole::Tab, long, 1.5),
            metrics.menu_item_policy(long, 1.5),
        ] {
            assert!(policy.grows());
            assert!(policy.min_width_zero());
            assert!(policy.ellipsizes());
            assert!(policy.tooltip_on_truncate);
            assert!(policy.preferred_width > metrics.controls.button_height());
            let narrow = policy.width_for(40.0);
            approx(narrow, 40.0);
            assert!(policy.needs_tooltip(narrow));
            // The font scale stays untouched; texts are not shrunk.
            assert_eq!(metrics.scale(), FontScale::default());
        }

        let base_button = metrics.button_policy(short, 1.0);
        let grown_button = metrics.button_policy(short, 2.0);
        assert!(grown_button.preferred_width > base_button.preferred_width);
        let capped = base_button.with_max_width(60.0);
        approx(capped.width_for(500.0), 60.0);
        let floored = capped.with_min_width(24.0);
        approx(floored.width_for(10.0), 24.0);

        // Wrapping labels increase height instead of truncating.
        let wrap = metrics.wrapping_label_policy(TextRole::Body, long, 1.0);
        assert!(wrap.wraps());
        assert!(!wrap.ellipsizes());
        let single_line = wrap.height_for(&metrics, wrap.preferred_width + 1.0);
        let narrow_line = wrap.height_for(&metrics, wrap.preferred_width / 3.0);
        assert!(narrow_line > single_line);
        assert!(narrow_line >= metrics.line_height(TextRole::Body) * 2.0);

        // Ellipsis policy requires a tooltip only when constrained.
        let ellipsis = metrics.ellipsis_label_policy(TextRole::Body, long, 1.0);
        assert!(ellipsis.ellipsizes());
        assert!(ellipsis.needs_tooltip(ellipsis.preferred_width / 2.0));
        assert!(!ellipsis.needs_tooltip(ellipsis.preferred_width + 4.0));

        // Expansion helper factors.
        assert_eq!(TextExpansion::none().factor, 1.0);
        assert_eq!(TextExpansion::new(2.0).scale_width(10.0), 20.0);
        assert!(TextExpansion::new(0.5).factor >= 1.0);
        assert_eq!(TextExpansion::for_locale(Locale::EnUs).factor, 1.0);
        assert!(TextExpansion::for_locale(Locale::DeDe).factor >= 1.15);
    }

    #[test]
    fn longest_shipped_locale_strings_expand_layout_math() {
        let metrics = LayoutMetrics::from_scale(FontScale::default());
        let catalog = load_locale(Locale::DeDe).expect("de-DE");
        let longest = catalog
            .keys()
            .filter_map(|key| catalog.get(key))
            .max_by_key(|text| text.chars().count())
            .expect("German translations");
        assert!(longest.chars().count() > 80);

        let expansion = TextExpansion::for_locale(Locale::DeDe).factor;
        let width = metrics.estimate_text_width(TextRole::Body, longest, expansion);
        let base_width = metrics.estimate_text_width(TextRole::Body, longest, 1.0);
        assert!(width > base_width);
        assert!(width + 1.0 >= (base_width * expansion).ceil());
        assert!(width <= (base_width * expansion).ceil() + 1.0);

        let label = metrics.ellipsis_label_policy(TextRole::Body, longest, expansion);
        assert!(label.preferred_width >= width.ceil());
        assert!(label.needs_tooltip(metrics.spacing.page * 4.0));
        assert!(label.width_for(60.0) <= 60.0 + 1e-3);

        let wrap = metrics.wrapping_label_policy(TextRole::Body, longest, expansion);
        let tall = wrap.height_for(&metrics, 120.0);
        let taller = wrap.height_for(&metrics, 60.0);
        assert!(tall > metrics.line_height(TextRole::Body));
        assert!(taller > tall);
        // Growth across font scales, not font shrink.
        let scaled = LayoutMetrics::from_scale(FontScale::new(150));
        assert!(
            scaled.estimate_text_width(TextRole::Body, longest, expansion)
                > metrics.estimate_text_width(TextRole::Body, longest, expansion)
        );
    }

    #[test]
    fn table_policies_grow_flexible_text_and_never_wrap_numeric_cells() {
        let metrics = LayoutMetrics::from_scale(FontScale::default());
        let name = metrics.table_text_column(
            TextRole::Body,
            "A very long localized player or opening name that must wrap",
            1.5,
        );
        let numeric = metrics.table_numeric_column(TextRole::Body, "Rating", "2850");
        assert!(name.wrap);
        assert!(!name.numeric);
        assert_eq!(name.min_width, 0.0);
        assert!(numeric.numeric);
        assert!(!numeric.wrap);
        assert!(numeric.fixed());
        assert!(numeric.min_width >= numeric.preferred_width);
        let numeric_width = numeric.preferred_width;

        let columns = [name, numeric];
        let wide = resolve_table_layout(&columns, 640.0, metrics.spacing.sm);
        assert!(!wide.overflows);
        approx(wide.widths[1], numeric_width);
        assert!(wide.widths[0] >= 0.0);
        approx(
            wide.content_width,
            wide.widths.iter().sum::<f32>() + metrics.spacing.sm,
        );

        // Under pressure numeric width is preserved and the table reports
        // overflow instead of wrapping/truncating numeric cells.
        let narrow = resolve_table_layout(&columns, numeric_width + 3.0, metrics.spacing.sm);
        assert!(narrow.overflows);
        approx(narrow.widths[1], numeric_width);
        approx(narrow.widths[0], 0.0);

        // Longer translated text grows the flexible preferred width.
        let short_name = metrics.table_text_column(TextRole::Body, "Name", 1.0);
        let long_name = metrics.table_text_column(
            TextRole::Body,
            "A very long localized player or opening name that must wrap",
            1.0,
        );
        assert!(long_name.preferred_width > short_name.preferred_width);
        let p = resolve_table_layout(
            &[long_name, numeric],
            640.0,
            metrics.spacing.sm,
        );
        let s = resolve_table_layout(&[short_name, numeric], 640.0, metrics.spacing.sm);
        assert_eq!(p.widths[1], s.widths[1]);
    }
}
