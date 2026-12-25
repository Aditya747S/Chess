//! Reusable adaptive widget foundation for the native GPUI rewrite.
//!
//! Pure modules (`policy`, `state`, `duration`, `table`, `virtual_list`) compile
//! without GPUI and hold all sizing, truncation, validation, sort, virtual-window
//! and state logic so it can be tested by inspection and used by the default
//! pure feature. The `gpui` submodule is gated behind the existing `gpui-ui`
//! feature and only applies Aero tokens/metrics to GPUI elements and the
//! `gpui-component` input/select/slider primitives.
//!
//! See `widgets/README.md` for API, token use, adaptive rules and known gaps.

pub mod duration;
pub mod policy;
pub mod state;
pub mod table;
pub mod virtual_list;

#[cfg(feature = "gpui-ui")]
pub mod gpui;

pub use duration::{
    DurationUnit, format_duration, parse_duration_ms, time_seconds,
};
pub use policy::{
    ButtonVariant, ControlSize, ControlSizing, FittedLabel, GapToken, StackDirection, Tone,
    badge_height, button_sizing, checkbox_size, dialog_max_width, ellipsize_text, fit_label,
    input_height, input_sizing, menu_item_sizing, menu_min_width, progress_fraction, switch_geometry,
    tab_sizing, textarea_height,
};
pub use state::{
    AccordionState, ControlState, DialogKeyAction, MAX_TOASTS, TextRules, ToastQueue,
    ValidationIssue, clamp_number, dialog_key_action, enforce_max_chars, filter_labels_into,
    move_selection, navigate_selection, parse_hex_color, parse_number, slider_fraction,
    slider_value, snap_to_step, step_number, validate_text,
};
pub use table::{
    SortDirection, SortState, TableColumnSpec, column_policy, resolve_columns,
};
pub use virtual_list::{
    DEFAULT_OVERSCAN, MAX_OVERSCAN, VirtualListWindow, virtual_content_height,
    virtual_list_window, virtual_row_offset, visible_slice,
};
