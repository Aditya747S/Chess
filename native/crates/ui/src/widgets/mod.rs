//! Reusable adaptive widget foundation for the native GPUI rewrite.
//!
//! Pure modules (`animation`, `color`, `date`, `duration`, `icon`, `overlay`,
//! `policy`, `state`, `table`, `virtual_list`) compile without GPUI and hold
//! all sizing, truncation, validation, sort, virtual-window, colour/date,
//! animation, overlay and state logic so it can be tested by inspection and
//! used by the default pure feature. The `gpui` submodule is gated behind the
//! existing `gpui-ui` feature and only applies Aero tokens/metrics to GPUI
//! elements and the `gpui-component` input/select/slider primitives.
//!
//! See `widgets/README.md` for API, token use, adaptive rules and known gaps.

pub mod animation;
pub mod color;
pub mod date;
pub mod drag;
pub mod duration;
pub mod icon;
pub mod overlay;
pub mod policy;
pub mod state;
pub mod table;
pub mod virtual_list;

#[cfg(feature = "gpui-ui")]
pub mod gpui;

pub use animation::{
    BUTTON_TRANSITION_MS, CHECKBOX_TRANSITION_MS, CONTEXT_MENU_TRANSITION_MS,
    CONTEXT_SUBMENU_DELAY_MS, MODAL_TRANSITION_MS, NOTIFICATION_LIMIT, POPOVER_TRANSITION_MS,
    PROGRESS_TRANSITION_MS, RADIO_TRANSITION_MS, SEGMENTED_TRANSITION_MS,
    SWITCH_THUMB_TRANSITION_MS, SWITCH_TRANSITION_MS, TOAST_AUTOCLOSE_MS, TOAST_TRANSITION_MS,
    TOOLTIP_CLOSE_DELAY_MS, TOOLTIP_TRANSITION_MS, TransitionKind, TransitionSpec,
    busy_segment_left, ease_out_back, ease_out_cubic, effective_duration_ms, fade_down,
    fade_opacity, pop_scale, progress_phase, switch_thumb_left,
};
pub use color::{
    Hsv, coord_color_for_square, hex_to_hsv, hsv_to_rgb, hsv_to_hex, is_light_color,
    normalize_hex_strict, normalize_hex_string, relative_luminance, rgb_to_hsv,
    swatch_check_color,
};
pub use date::{
    CalendarKey, CalendarMonth, Date, DateFormat, DateInputError, Month, calendar_key_action,
    clamp_date, date_allowed, days_in_month, is_leap_year, parse_date_input, parse_year,
};
pub use drag::{
    DRAG_START_THRESHOLD_PX, drop_slot, exceeds_drag_threshold, reorder_insert_index,
    reorder_move,
};
pub use duration::{
    DurationUnit, format_duration, parse_duration_ms, time_seconds,
};
pub use icon::{
    IconSource, IconSpec, RIBBON_ICON_NAMES, RIBBON_ICON_DIR, TABLER_ICON_DIR, icon_asset_path,
    is_ribbon_icon, ribbon_asset_path, tabler_asset_path,
};
pub use overlay::{
    DialogSize, FloatingPlacement, OverlayLayer, RangeValue, TooltipConfig, TooltipPlacement,
    TooltipTheme, WidgetDirection, Z_APP, Z_CONTEXT_MENU, Z_MAX, Z_MODAL, Z_OVERLAY, Z_POPOVER,
    component_shadow, menu_navigation, modal_content_max_width, normalize_range,
    parse_number_input, place_context_menu, place_popover, shadow_layers, slider_mark_fraction,
    tooltip_theme,
};
pub use policy::{
    ButtonVariant, ControlSize, ControlSizing, FittedLabel, GapToken, StackDirection, Tone,
    badge_height, button_sizing, checkbox_size, dialog_max_width, ellipsize_text, fit_label,
    input_height, input_sizing, menu_item_sizing, menu_min_width, progress_fraction, switch_geometry,
    tab_sizing, textarea_height,
};
pub use state::{
    AccordionState, ControlState, DialogKeyAction, KeyModifiers, MAX_TOASTS, NotificationHost,
    TextRules, TimedToast, ToastOptions, ToastQueue, ValidationIssue, clamp_number,
    dialog_key_action, edit_key_allowed, enforce_max_chars, filter_labels_into,
    focus_cycle_next, move_selection, navigate_selection, parse_hex_color, parse_number,
    pointer_allowed, select_key_allowed, slider_fraction, slider_value, snap_to_step,
    step_number, toast_remaining_fraction, validate_text,
};
pub use table::{
    PaginationState, SortDirection, SortState, TableColumnSpec, column_policy, resolve_columns,
};
pub use virtual_list::{
    DEFAULT_OVERSCAN, MAX_OVERSCAN, VirtualListWindow, virtual_content_height,
    virtual_list_window, virtual_list_window_variable, virtual_row_offset, visible_slice,
};
