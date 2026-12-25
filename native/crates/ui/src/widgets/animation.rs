//! Pure transition/timer constants and interpolation helpers matching the
//! v0.3.3 CSS/Mantine motion behavior. GPUI widgets use these for keyed
//! `with_animation` and timer-driven toasts.

pub const BUTTON_TRANSITION_MS: u32 = 100;
pub const SWITCH_TRANSITION_MS: u32 = 150;
pub const SWITCH_THUMB_TRANSITION_MS: u32 = 160;
pub const CHECKBOX_TRANSITION_MS: u32 = 100;
pub const RADIO_TRANSITION_MS: u32 = 100;
pub const RADIO_ICON_TRANSITION_MS: u32 = 200;
pub const SEGMENTED_TRANSITION_MS: u32 = 200;
pub const PROGRESS_TRANSITION_MS: u32 = 100;
pub const PROGRESS_ANIMATION_MS: u32 = 1000;
pub const MODAL_TRANSITION_MS: u32 = 200;
pub const POPOVER_TRANSITION_MS: u32 = 150;
pub const MENU_TRANSITION_MS: u32 = 150;
pub const TOOLTIP_TRANSITION_MS: u32 = 100;
pub const TOOLTIP_CLOSE_DELAY_MS: u32 = 100;
pub const CONTEXT_MENU_TRANSITION_MS: u32 = 200;
pub const CONTEXT_SUBMENU_DELAY_MS: u32 = 500;
pub const CONTEXT_MENU_CLOSE_DELAY_MS: u32 = 0;
pub const TOAST_AUTOCLOSE_MS: u32 = 4000;
pub const TOAST_TRANSITION_MS: u32 = 250;
pub const NOTIFICATION_LIMIT: usize = 5;
pub const NOTIFICATION_CONTAINER_WIDTH_REM: f32 = 22.0;
pub const NOTIFICATION_MAX_HEIGHT_REM: f32 = 10.0;
pub const NOTIFICATION_STACK_GAP: f32 = 16.0;
pub const NOTIFICATION_FALLBACK_HEIGHT: f32 = 80.0;
pub const TOAST_PROGRESS_HEIGHT_REM: f32 = 0.1875;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    Fade,
    FadeDown,
    Scale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionSpec {
    pub duration_ms: u32,
    pub kind: TransitionKind,
}

impl TransitionSpec {
    pub const fn fade(duration_ms: u32) -> Self {
        Self {
            duration_ms,
            kind: TransitionKind::Fade,
        }
    }

    pub const fn fade_down(duration_ms: u32) -> Self {
        Self {
            duration_ms,
            kind: TransitionKind::FadeDown,
        }
    }

    pub const fn modal() -> Self {
        Self::fade_down(MODAL_TRANSITION_MS)
    }

    pub const fn popover() -> Self {
        Self::fade(POPOVER_TRANSITION_MS)
    }

    pub const fn menu() -> Self {
        Self::fade(MENU_TRANSITION_MS)
    }

    pub const fn tooltip() -> Self {
        Self::fade(TOOLTIP_TRANSITION_MS)
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

pub fn fade_opacity(progress: f32) -> f32 {
    progress.clamp(0.0, 1.0)
}

/// Mantine `fade-down`: starts slightly above and slides down into place.
/// Returns `(opacity, translate_y_logical_px)` where translate is negative at
/// progress 0 and reaches 0 at progress 1.
pub fn fade_down(progress: f32, distance: f32) -> (f32, f32) {
    let eased = ease_out_cubic(progress);
    (fade_opacity(progress), -distance * (1.0 - eased))
}

/// Mantine pop/scale transition.
pub fn pop_scale(progress: f32) -> f32 {
    0.85 + 0.15 * ease_out_back(progress)
}

/// Switch thumb inset-inline-start interpolation matching CSS
/// `transition: inset-inline-start 160ms cubic-bezier(0.22, 1, 0.36, 1)`.
pub fn switch_thumb_left(
    checked: bool,
    progress: f32,
    track_w: f32,
    track_h: f32,
    thumb: f32,
) -> f32 {
    let pad = (track_h - thumb) * 0.5;
    let off = pad;
    let on = (track_w - thumb - pad).max(off);
    let p = ease_out_cubic(progress);
    if checked {
        off + (on - off) * p
    } else {
        on + (off - on) * p
    }
}

/// Progress track fill fraction and easing; file UI uses smooth width change
/// 100ms ease. For animated stripes, returns phase in `0..1`.
pub fn progress_phase(elapsed_ms: u32, duration_ms: u32) -> f32 {
    if duration_ms == 0 {
        0.0
    } else {
        (elapsed_ms % duration_ms) as f32 / duration_ms as f32
    }
}

/// Indeterminate busy segment offset in relative units, matching v0.3.3
/// `busy_bar` (0.3 wide sliding from -0.3 to 1.0 over 1200ms).
pub fn busy_segment_left(progress: f32) -> f32 {
    (progress.clamp(0.0, 1.0) as f32) * 1.3 - 0.3
}

/// Reduces component transition durations to 1ms when the OS asks for reduced
/// motion (Mantine `respectReducedMotion` pattern).
pub fn effective_duration_ms(duration_ms: u32, reduce_motion: bool) -> u32 {
    if reduce_motion {
        1
    } else {
        duration_ms
    }
}

/// Returns an auto-close duration after a hover/focus pause and resume so
/// timers do not reset; caller passes remaining milliseconds.
pub fn resume_remaining(remaining_ms: u32, elapsed_paused_ms: u32) -> u32 {
    let _ = elapsed_paused_ms;
    remaining_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "expected {b}, got {a}");
    }

    #[test]
    fn transitions_match_current_css_durations() {
        assert_eq!(BUTTON_TRANSITION_MS, 100);
        assert_eq!(SWITCH_TRANSITION_MS, 150);
        assert_eq!(SWITCH_THUMB_TRANSITION_MS, 160);
        assert_eq!(MODAL_TRANSITION_MS, 200);
        assert_eq!(POPOVER_TRANSITION_MS, 150);
        assert_eq!(TOAST_AUTOCLOSE_MS, 4000);
        assert_eq!(TOAST_TRANSITION_MS, 250);
        assert_eq!(NOTIFICATION_LIMIT, 5);
        assert_eq!(CONTEXT_SUBMENU_DELAY_MS, 500);
        assert_eq!(TransitionSpec::modal().kind, TransitionKind::FadeDown);
        assert_eq!(effective_duration_ms(200, true), 1);
        assert_eq!(effective_duration_ms(200, false), 200);
    }

    #[test]
    fn easing_and_fade_transitions() {
        approx(ease_out_cubic(0.0), 0.0);
        approx(ease_out_cubic(1.0), 1.0);
        assert!(ease_out_cubic(0.5) > 0.5);
        approx(fade_opacity(-1.0), 0.0);
        approx(fade_opacity(2.0), 1.0);
        let (opacity, offset) = fade_down(0.0, 10.0);
        approx(opacity, 0.0);
        approx(offset, -10.0);
        let (opacity, offset) = fade_down(1.0, 10.0);
        approx(opacity, 1.0);
        approx(offset, 0.0);
        let mid = fade_down(0.5, 10.0);
        assert!(mid.0 > 0.0 && mid.0 < 1.0);
        assert!(mid.1 > -10.0 && mid.1 < 0.0);
        assert!(pop_scale(1.0) > 0.99);
        approx(progress_phase(2500, 1000), 0.5);
        approx(progress_phase(5, 0), 0.0);
    }

    #[test]
    fn switch_thumb_slides_between_insets() {
        let off = switch_thumb_left(false, 1.0, 100.0, 20.0, 16.0);
        let on = switch_thumb_left(true, 1.0, 100.0, 20.0, 16.0);
        assert!(on > off);
        approx(off, 2.0);
        approx(on, 82.0);
        let start = switch_thumb_left(true, 0.0, 100.0, 20.0, 16.0);
        approx(start, 2.0);
        let mid = switch_thumb_left(true, 0.5, 100.0, 20.0, 16.0);
        assert!(mid > off && mid < on);
        approx(busy_segment_left(0.0), -0.3);
        approx(busy_segment_left(1.0), 1.0);
        approx(busy_segment_left(0.5), 0.35);
    }
}
