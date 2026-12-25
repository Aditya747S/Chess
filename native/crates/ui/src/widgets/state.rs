//! Pure interaction state helpers: disabled/read-only/loading/focus flags,
//! keyboard navigation, bounded toast queue, form validation and accordion
//! state. All user-facing error text is supplied by callers/localization.

use std::collections::VecDeque;

/// Maximum number of simultaneous toasts kept by [`ToastQueue`].
pub const MAX_TOASTS: usize = 4;

/// Interactive state flags shared by all controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlState {
    pub disabled: bool,
    pub read_only: bool,
    pub loading: bool,
    pub invalid: bool,
    pub focused: bool,
}

impl ControlState {
    pub const fn new() -> Self {
        Self {
            disabled: false,
            read_only: false,
            loading: false,
            invalid: false,
            focused: false,
        }
    }

    pub const fn disabled(mut self, value: bool) -> Self {
        self.disabled = value;
        self
    }

    pub const fn read_only(mut self, value: bool) -> Self {
        self.read_only = value;
        self
    }

    pub const fn loading(mut self, value: bool) -> Self {
        self.loading = value;
        self
    }

    pub const fn invalid(mut self, value: bool) -> Self {
        self.invalid = value;
        self
    }

    pub const fn focused(mut self, value: bool) -> Self {
        self.focused = value;
        self
    }

    /// Buttons/menus accept activation while not disabled and not loading.
    pub const fn interactive(self) -> bool {
        !self.disabled && !self.loading
    }

    /// Inputs accept edits while interactive and not read-only.
    pub const fn editable(self) -> bool {
        self.interactive() && !self.read_only
    }

    /// Focusable controls skip disabled/loading nodes.
    pub const fn focusable(self) -> bool {
        !self.disabled
    }

    pub const fn show_focus_ring(self) -> bool {
        self.focused && self.focusable()
    }

    /// Accessibility disabled attribute includes loading state.
    pub const fn aria_disabled(self) -> bool {
        self.disabled || self.loading
    }
}

/// Keyboard action resolved for a modal dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKeyAction {
    Close,
    Confirm,
    None,
}

/// Resolves Escape to close and Enter to confirm. `confirm_on_enter` should be
/// false for forms containing multiline inputs.
pub fn dialog_key_action(key: &str, confirm_on_enter: bool, can_confirm: bool) -> DialogKeyAction {
    match key {
        "escape" => DialogKeyAction::Close,
        "enter" if confirm_on_enter && can_confirm => DialogKeyAction::Confirm,
        _ => DialogKeyAction::None,
    }
}

/// Moves a roving selection up/down by `delta` within `len` items.
pub fn move_selection(
    current: Option<usize>,
    delta: i32,
    len: usize,
    wrap: bool,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    let Some(current) = current else {
        return Some(if delta < 0 { last } else { 0 });
    };
    let current = current.min(last) as i64;
    let mut next = current + delta as i64;
    if wrap {
        next = next.rem_euclid(len as i64);
        Some(next as usize)
    } else {
        if next < 0 {
            next = 0;
        } else if next > last as i64 {
            next = last as i64;
        }
        Some(next as usize)
    }
}

/// Keyboard helper for tabs/segmented controls: left/up = -1, right/down = +1.
pub fn horizontal_selection_step(key: &str) -> Option<i32> {
    match key {
        "arrowleft" | "arrowup" => Some(-1),
        "arrowright" | "arrowdown" => Some(1),
        "home" => Some(i32::MIN),
        "end" => Some(i32::MAX),
        _ => None,
    }
}

/// Applies a navigation key to a single-selection index.
pub fn navigate_selection(
    current: Option<usize>,
    key: &str,
    len: usize,
    wrap: bool,
) -> Option<usize> {
    match key {
        "home" if len > 0 => Some(0),
        "end" if len > 0 => Some(len - 1),
        _ => horizontal_selection_step(key)
            .map(|step| move_selection(current, step, len, wrap))
            .unwrap_or(current.filter(|index| *index < len)),
    }
}

/// Which items are open in a single/multiple accordion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccordionState {
    open: Vec<bool>,
    multiple: bool,
}

impl AccordionState {
    pub fn new(len: usize, multiple: bool) -> Self {
        Self {
            open: vec![false; len],
            multiple,
        }
    }

    pub fn len(&self) -> usize {
        self.open.len()
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn multiple(&self) -> bool {
        self.multiple
    }

    pub fn is_open(&self, index: usize) -> bool {
        self.open.get(index).copied().unwrap_or(false)
    }

    pub fn set_open(&mut self, index: usize, open: bool) {
        if index >= self.open.len() {
            return;
        }
        if open && !self.multiple {
            self.open.fill(false);
        }
        self.open[index] = open;
    }

    pub fn toggle(&mut self, index: usize) {
        let next = !self.is_open(index);
        self.set_open(index, next);
    }

    pub fn close_all(&mut self) {
        self.open.fill(false);
    }
}

/// Bounded FIFO toast/notification queue; pushing past capacity drops the oldest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastQueue<T> {
    capacity: usize,
    next_id: u64,
    items: VecDeque<(u64, T)>,
}

impl<T> Default for ToastQueue<T> {
    fn default() -> Self {
        Self::new(MAX_TOASTS)
    }
}

impl<T> ToastQueue<T> {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            next_id: 1,
            items: VecDeque::with_capacity(capacity),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn push(&mut self, value: T) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back((id, value));
        id
    }

    pub fn dismiss(&mut self, id: u64) -> Option<T> {
        let index = self.items.iter().position(|(item_id, _)| *item_id == id)?;
        self.items.remove(index).map(|(_, value)| value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (u64, &T)> + '_ {
        self.items.iter().map(|(id, value)| (*id, value))
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Caller-supplied text validation rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRules {
    pub required: bool,
    pub min_chars: usize,
    pub max_chars: Option<usize>,
    pub trim: bool,
}

impl TextRules {
    pub const fn new() -> Self {
        Self {
            required: false,
            min_chars: 0,
            max_chars: None,
            trim: false,
        }
    }

    pub const fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub const fn min_chars(mut self, min_chars: usize) -> Self {
        self.min_chars = min_chars;
        self
    }

    pub const fn max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = Some(max_chars);
        self
    }

    pub const fn trim(mut self, trim: bool) -> Self {
        self.trim = trim;
        self
    }
}

impl Default for TextRules {
    fn default() -> Self {
        Self::new()
    }
}

/// Pure validation issues; callers localize their own messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationIssue {
    Required,
    TooShort { min: usize },
    TooLong { max: usize },
    NotANumber,
    OutOfRange,
    InvalidDuration,
    InvalidColor,
}

/// Validates and returns the normalized (optionally trimmed) text.
pub fn validate_text<'a>(value: &'a str, rules: &TextRules) -> Result<&'a str, ValidationIssue> {
    let value = if rules.trim { value.trim() } else { value };
    let chars = value.chars().count();
    if rules.required && chars == 0 {
        return Err(ValidationIssue::Required);
    }
    if chars > 0 && chars < rules.min_chars {
        return Err(ValidationIssue::TooShort {
            min: rules.min_chars,
        });
    }
    if let Some(max) = rules.max_chars
        && chars > max
    {
        return Err(ValidationIssue::TooLong { max });
    }
    Ok(value)
}

/// Clamps text to a maximum number of Unicode scalar values without allocating
/// when it already fits.
pub fn enforce_max_chars(text: &str, max_chars: usize) -> std::borrow::Cow<'_, str> {
    if text.chars().count() <= max_chars {
        return std::borrow::Cow::Borrowed(text);
    }
    let end = text
        .char_indices()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    std::borrow::Cow::Borrowed(&text[..end])
}

/// Parses a decimal number with optional finite min/max bounds.
pub fn parse_number(text: &str, min: Option<f64>, max: Option<f64>) -> Result<f64, ValidationIssue> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| ValidationIssue::NotANumber)?;
    if !value.is_finite() {
        return Err(ValidationIssue::NotANumber);
    }
    if min.is_some_and(|min| value < min) || max.is_some_and(|max| value > max) {
        return Err(ValidationIssue::OutOfRange);
    }
    Ok(value)
}

/// Clamps a numeric value into optional bounds.
pub fn clamp_number(value: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    if !value.is_finite() {
        return min.unwrap_or(0.0).max(0.0);
    }
    let mut value = value;
    if let Some(min) = min.filter(|min| min.is_finite()) {
        value = value.max(min);
    }
    if let Some(max) = max.filter(|max| max.is_finite()) {
        value = value.min(max);
    }
    value
}

/// Steps a numeric value by `step * direction`, clamping to bounds. The step is
/// snapped to avoid floating point drift beyond the bounds.
pub fn step_number(
    value: f64,
    step: f64,
    direction: i32,
    min: Option<f64>,
    max: Option<f64>,
) -> f64 {
    let step = if step.is_finite() && step > 0.0 {
        step
    } else {
        1.0
    };
    let direction = direction.signum() as f64;
    clamp_number(value + step * direction, min, max)
}

/// Normalizes a hex color string using `#RRGGBB`.
pub fn parse_hex_color(input: &str) -> Result<crate::theme::Color, ValidationIssue> {
    let trimmed = input.trim();
    let normalized = if trimmed.starts_with('#') {
        trimmed.to_owned()
    } else {
        format!("#{trimmed}")
    };
    crate::theme::Color::parse_hex(&normalized).map_err(|_| ValidationIssue::InvalidColor)
}

/// Filters labels for a searchable select/autocomplete into a bounded output
/// buffer. Matching is case-insensitive substring search; `limit` caps results.
pub fn filter_labels_into(
    labels: &[impl AsRef<str>],
    query: &str,
    out: &mut Vec<usize>,
    limit: usize,
) {
    out.clear();
    let limit = limit.max(1);
    let query = query.trim();
    if query.is_empty() {
        for index in 0..labels.len().min(limit) {
            out.push(index);
        }
        return;
    }
    let needle = query.to_lowercase();
    for (index, label) in labels.iter().enumerate() {
        if label.as_ref().to_lowercase().contains(&needle) {
            out.push(index);
            if out.len() >= limit {
                break;
            }
        }
    }
}

/// Slider helpers (pure geometry/value mapping).
pub fn slider_fraction(value: f64, min: f64, max: f64) -> f32 {
    if !(min.is_finite() && max.is_finite() && value.is_finite()) || max <= min {
        return 0.0;
    }
    ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
}

pub fn slider_value(fraction: f32, min: f64, max: f64) -> f64 {
    if !(min.is_finite() && max.is_finite()) || max <= min {
        return min;
    }
    let f = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };
    min + (max - min) * f
}

pub fn snap_to_step(value: f64, min: f64, step: f64, max: f64) -> f64 {
    if !step.is_finite() || step <= 0.0 {
        return clamp_number(value, Some(min), Some(max));
    }
    let steps = ((value - min) / step).round();
    clamp_number(min + steps * step, Some(min), Some(max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_state_disabled_readonly_loading_and_focus() {
        let idle = ControlState::new();
        assert!(idle.interactive());
        assert!(idle.editable());
        assert!(idle.focusable());
        assert!(!idle.show_focus_ring());
        assert!(!idle.aria_disabled());

        let disabled = ControlState::new().disabled(true).focused(true);
        assert!(!disabled.interactive());
        assert!(!disabled.editable());
        assert!(!disabled.focusable());
        assert!(!disabled.show_focus_ring());
        assert!(disabled.aria_disabled());

        let loading = ControlState::new().loading(true);
        assert!(!loading.interactive());
        assert!(!loading.editable());
        assert!(loading.aria_disabled());
        assert!(loading.focusable());

        let read_only = ControlState::new().read_only(true).focused(true);
        assert!(read_only.interactive());
        assert!(!read_only.editable());
        assert!(read_only.show_focus_ring());
        assert!(!read_only.aria_disabled());

        assert!(!ControlState::new().invalid(true).aria_disabled());
    }

    #[test]
    fn dialog_key_actions_match_escape_enter_rules() {
        assert_eq!(dialog_key_action("escape", true, true), DialogKeyAction::Close);
        assert_eq!(dialog_key_action("escape", false, false), DialogKeyAction::Close);
        assert_eq!(dialog_key_action("enter", true, true), DialogKeyAction::Confirm);
        assert_eq!(dialog_key_action("enter", false, true), DialogKeyAction::None);
        assert_eq!(dialog_key_action("enter", true, false), DialogKeyAction::None);
        assert_eq!(dialog_key_action("space", true, true), DialogKeyAction::None);
    }

    #[test]
    fn selection_navigation_is_bounded_and_wraps() {
        assert_eq!(move_selection(None, 1, 0, true), None);
        assert_eq!(move_selection(None, 1, 3, false), Some(0));
        assert_eq!(move_selection(None, -1, 3, false), Some(2));
        assert_eq!(move_selection(Some(0), -1, 3, false), Some(0));
        assert_eq!(move_selection(Some(2), 1, 3, false), Some(2));
        assert_eq!(move_selection(Some(2), 1, 3, true), Some(0));
        assert_eq!(move_selection(Some(0), -1, 3, true), Some(2));
        assert_eq!(navigate_selection(Some(1), "arrowright", 3, false), Some(2));
        assert_eq!(navigate_selection(Some(1), "arrowleft", 3, true), Some(0));
        assert_eq!(navigate_selection(Some(1), "home", 3, false), Some(0));
        assert_eq!(navigate_selection(Some(1), "end", 3, false), Some(2));
        assert_eq!(navigate_selection(Some(1), "x", 3, false), Some(1));
        assert_eq!(navigate_selection(Some(5), "x", 3, false), None);
    }

    #[test]
    fn accordion_single_and_multiple_open() {
        let mut single = AccordionState::new(3, false);
        single.toggle(1);
        assert!(single.is_open(1));
        single.toggle(2);
        assert!(!single.is_open(1));
        assert!(single.is_open(2));
        single.toggle(2);
        assert!(!single.is_open(2));

        let mut multiple = AccordionState::new(3, true);
        multiple.toggle(0);
        multiple.toggle(2);
        assert!(multiple.is_open(0));
        assert!(multiple.is_open(2));
        multiple.set_open(99, true);
        multiple.toggle(99);
        assert!(!multiple.is_open(99));
        multiple.close_all();
        assert!(!multiple.is_open(0));
    }

    #[test]
    fn toast_queue_is_bounded_and_dismisses() {
        let mut queue: ToastQueue<u32> = ToastQueue::default();
        assert_eq!(queue.capacity(), MAX_TOASTS);
        assert!(queue.is_empty());
        for value in 0..MAX_TOASTS as u32 + 2 {
            queue.push(value);
        }
        assert_eq!(queue.len(), MAX_TOASTS);
        assert_eq!(queue.iter().next().map(|(_, value)| *value), Some(2));
        let id = queue.iter().next().unwrap().0;
        assert_eq!(queue.dismiss(id), Some(2));
        assert_eq!(queue.len(), MAX_TOASTS - 1);
        assert_eq!(queue.dismiss(id), None);
        queue.clear();
        assert!(queue.is_empty());
        assert!(ToastQueue::new(0).capacity() >= 1);
    }

    #[test]
    fn text_validation_and_bounded_length() {
        let rules = TextRules::new()
            .required(true)
            .min_chars(2)
            .max_chars(5)
            .trim(true);
        assert_eq!(validate_text("  ", &rules), Err(ValidationIssue::Required));
        assert_eq!(validate_text("a", &rules), Err(ValidationIssue::TooShort { min: 2 }));
        assert_eq!(validate_text("  ab  ", &rules), Ok("ab"));
        assert_eq!(validate_text("abcdef", &rules), Err(ValidationIssue::TooLong { max: 5 }));
        // Unicode scalar counting, not bytes.
        assert_eq!(validate_text("éé", &rules), Ok("éé"));
        assert_eq!(
            validate_text("日本語", &TextRules::new().max_chars(2)),
            Err(ValidationIssue::TooLong { max: 2 })
        );
        assert_eq!(enforce_max_chars("日本語ab", 3).as_ref(), "日本語");
        assert_eq!(enforce_max_chars("ab", 5).as_ref(), "ab");
        assert!(matches!(enforce_max_chars("ab", 5), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn numeric_slider_color_and_filter_helpers() {
        assert_eq!(parse_number(" 1.5 ", None, None), Ok(1.5));
        assert_eq!(parse_number("abc", None, None), Err(ValidationIssue::NotANumber));
        assert_eq!(parse_number("NaN", None, None), Err(ValidationIssue::NotANumber));
        assert_eq!(parse_number("11", Some(0.0), Some(10.0)), Err(ValidationIssue::OutOfRange));
        assert_eq!(clamp_number(12.0, Some(0.0), Some(10.0)), 10.0);
        assert_eq!(clamp_number(-3.0, Some(0.0), None), 0.0);
        assert_eq!(clamp_number(f64::NAN, Some(2.0), None), 2.0);
        assert_eq!(step_number(9.5, 1.0, 1, Some(0.0), Some(10.0)), 10.0);
        assert_eq!(step_number(0.0, 1.0, -1, Some(0.0), None), 0.0);
        assert_eq!(step_number(5.0, 0.0, 1, None, None), 6.0);
        assert_eq!(step_number(5.0, f64::NAN, -1, None, None), 4.0);

        assert_eq!(parse_hex_color("#2563a8").unwrap(), crate::theme::Color::hex(0x2563a8));
        assert_eq!(parse_hex_color(" 2563A8 ").unwrap(), crate::theme::Color::hex(0x2563a8));
        assert_eq!(parse_hex_color("nope"), Err(ValidationIssue::InvalidColor));

        assert!((slider_fraction(5.0, 0.0, 10.0) - 0.5).abs() < 1e-4);
        assert_eq!(slider_fraction(5.0, 10.0, 0.0), 0.0);
        assert_eq!(slider_value(0.5, 0.0, 10.0), 5.0);
        assert_eq!(slider_value(f32::NAN, 2.0, 10.0), 2.0);
        assert_eq!(snap_to_step(5.3, 0.0, 1.0, 10.0), 5.0);
        assert_eq!(snap_to_step(10.6, 0.0, 1.0, 10.0), 10.0);

        let labels = ["Save", "Save as", "Delete", "Settings"];
        let mut out = Vec::new();
        filter_labels_into(&labels, "sa", &mut out, 10);
        assert_eq!(out, vec![0, 1]);
        filter_labels_into(&labels, "", &mut out, 2);
        assert_eq!(out, vec![0, 1]);
        filter_labels_into(&labels, "zzz", &mut out, 10);
        assert!(out.is_empty());
    }
}
