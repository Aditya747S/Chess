//! Shared UI foundation: Aero design tokens, typography contract, adaptive
//! layout metrics and the localization runtime.
//!
//! Pure modules stay independent of GPUI; the optional `gpui-ui` feature adds
//! the GPUI component-theme and widget bridge.
//!
//! Baseline: new app scale 100% equals the old CSS rendered at root font-size
//! 125% (rem-derived values *1.25, fixed CSS px unchanged). The new persisted
//! font setting is `font-size-v3`; old `font-size-v2` / `font-size` values stay
//! untouched and migrate with `FontScale::migrate_legacy` (old 125 -> new 100,
//! old 100 -> new 80, old 150 -> new 120).

pub mod board;
pub mod i18n;
pub mod metrics;
pub mod theme;
pub mod typography;
pub mod widgets;

#[cfg(feature = "gpui-ui")]
pub mod gpui_ui;

#[cfg(feature = "gpui-ui")]
pub use widgets::gpui as gpui_widgets;

pub use i18n::{Locale, current_locale, set_locale, t, t_locale, t_with, t_with_locale};
pub use metrics::{
    ControlMetrics, EdgeInsets, LabelFit, LabelPolicy, LayoutMetrics, MetricOrigin,
    PSEUDO_LONG_FACTORS, RADII, ResolvedTableLayout, SpacingScale, TableColumnPolicy,
    TextExpansion, locale_text_expansion, resolve_table_layout,
};
pub use theme::{Color, ColorScheme, ThemePreset, ThemeScheme, ThemeTokens, WorkbenchTokens};
pub use widgets::{
    AccordionState, ButtonVariant, CalendarMonth, ControlSize, ControlState, Date, DateFormat,
    DialogSize, DurationUnit, GapToken, IconSpec, KeyModifiers, NotificationHost, OverlayLayer,
    PaginationState, RangeValue, SortDirection, SortState, TableColumnSpec, TimedToast, Tone,
    TooltipConfig, TransitionSpec, ValidationIssue, VirtualListWindow, WidgetDirection,
    format_duration, parse_duration_ms, time_seconds,
};
pub use typography::{
    BASELINE_REM_PX, BASELINE_SCALE_FROM_LEGACY, CSS_ROOT_REM_PX, DpiScale, FONT_SIZE_STORAGE_KEY,
    FontScale, FontSizeControl, LEGACY_FONT_SIZE_STORAGE_KEY, LEGACY_FONT_SIZE_V2_STORAGE_KEY,
    TextRole, Typography, commit_draft, preview_percent, snap_to_five, snap_to_five_exact,
};
