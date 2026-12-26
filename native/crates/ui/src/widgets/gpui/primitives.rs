//! Primitive adaptive controls: buttons, inputs, selects, steppers, sliders,
//! check/radio/switch/segmented groups, color/duration fields, chips, badges
//! and progress bars.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Context, Div, ElementId,
    Entity, Focusable as _, FontWeight, IntoElement, MouseButton, RenderOnce, SharedString,
    Subscription, Window, div, prelude::*, px, relative,
};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::select::{SearchableVec, Select, SelectState};
use gpui_component::slider::{Slider, SliderState};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::{MONO_FAMILY, SANS_FAMILY};
use crate::metrics::{EdgeInsets, LayoutMetrics};
use crate::theme::{Color as AeroColor, ThemeTokens};
use crate::typography::TextRole;
use crate::widgets::animation::{
    PROGRESS_ANIMATION_MS, SWITCH_THUMB_TRANSITION_MS, busy_segment_left, switch_thumb_left,
};
use crate::widgets::color::normalize_hex_strict;
use crate::widgets::duration::{DurationUnit, parse_duration_ms};
use crate::widgets::icon::IconSpec;
use crate::widgets::overlay::parse_number_input;
use crate::widgets::policy::{
    ButtonVariant, ControlSize, Tone, badge_height, button_sizing, checkbox_size, input_sizing,
    progress_fraction, switch_geometry, textarea_height,
};
use crate::widgets::state::{
    ControlState, KeyModifiers, ValidationIssue, edit_key_allowed, enforce_max_chars,
    filter_labels_into, navigate_selection, pointer_allowed, select_key_allowed, step_number,
};

use super::{
    ActionHandler, ValueHandler, child_id, color_rgba, focus_ring_shadows, h_flex, render_icon,
    tone_colors, tone_solid, v_flex,
};

fn char_count(text: &str) -> usize {
    text.chars().count()
}

fn key_modifiers(modifiers: gpui::Modifiers) -> KeyModifiers {
    KeyModifiers {
        control: modifiers.control,
        alt: modifiers.alt,
        shift: modifiers.shift,
        platform: modifiers.platform,
    }
}

fn pointer_block_overlay() -> Div {
    div().absolute().inset_0().occlude()
}

fn fallback_id(id: Option<ElementId>, fallback: &'static str) -> ElementId {
    id.unwrap_or_else(|| fallback.into())
}

#[derive(Clone, Copy)]
struct ButtonPalette {
    bg: Option<AeroColor>,
    hover_bg: AeroColor,
    fg: AeroColor,
    hover_fg: AeroColor,
    border: Option<AeroColor>,
    hover_border: Option<AeroColor>,
}

fn button_palette(variant: ButtonVariant, tokens: &ThemeTokens) -> ButtonPalette {
    match variant {
        ButtonVariant::Default => ButtonPalette {
            bg: Some(tokens.surface),
            hover_bg: tokens.hover,
            fg: tokens.ink,
            hover_fg: tokens.ink,
            border: Some(tokens.border),
            hover_border: Some(tokens.accent_border),
        },
        ButtonVariant::Filled => ButtonPalette {
            bg: Some(tokens.accent),
            hover_bg: tokens.accent_hover,
            fg: tokens.on_accent,
            hover_fg: tokens.on_accent,
            border: Some(tokens.accent),
            hover_border: Some(tokens.accent_hover),
        },
        ButtonVariant::Light => ButtonPalette {
            bg: Some(tokens.accent_soft),
            hover_bg: tokens.hover,
            fg: tokens.accent_ink,
            hover_fg: tokens.accent_ink,
            border: Some(tokens.accent_border),
            hover_border: Some(tokens.accent_border),
        },
        ButtonVariant::Outline => ButtonPalette {
            bg: None,
            hover_bg: tokens.accent_soft,
            fg: tokens.accent_ink,
            hover_fg: tokens.accent_ink,
            border: Some(tokens.accent_border),
            hover_border: Some(tokens.accent),
        },
        ButtonVariant::Subtle => ButtonPalette {
            bg: None,
            hover_bg: tokens.hover,
            fg: tokens.ink_muted,
            hover_fg: tokens.ink,
            border: None,
            hover_border: None,
        },
        ButtonVariant::Danger => ButtonPalette {
            bg: Some(tokens.danger),
            hover_bg: tokens.danger.mix(tokens.ink, 0.14),
            fg: tokens.on_accent,
            hover_fg: tokens.on_accent,
            border: Some(tokens.danger),
            hover_border: Some(tokens.danger.mix(tokens.ink, 0.14)),
        },
    }
}

fn disabled_palette(tokens: &ThemeTokens) -> ButtonPalette {
    ButtonPalette {
        bg: Some(tokens.disabled),
        hover_bg: tokens.disabled,
        fg: tokens.disabled_color,
        hover_fg: tokens.disabled_color,
        border: Some(tokens.disabled_border),
        hover_border: Some(tokens.disabled_border),
    }
}

/// Adaptive Aero button supporting filled/light/outline/subtle/default/danger,
/// compact/mini/medium/default sizes, icon-only buttons, disabled/loading and
/// tooltip. Labels ellipsize inside constrained flex layouts and always carry a
/// tooltip.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    variant: ButtonVariant,
    size: ControlSize,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    icon: Option<SharedString>,
    icon_spec: Option<IconSpec>,
    trailing: Option<SharedString>,
    tooltip: Option<SharedString>,
    disabled: bool,
    loading: bool,
    selected: bool,
    full_width: bool,
    grow: bool,
    on_click: Option<ActionHandler>,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Button {
    Button {
        id: id.into(),
        label: Some(label.into()),
        variant,
        size: ControlSize::Default,
        tokens: *tokens,
        metrics: *metrics,
        icon: None,
        icon_spec: None,
        trailing: None,
        tooltip: None,
        disabled: false,
        loading: false,
        selected: false,
        full_width: false,
        grow: false,
        on_click: None,
    }
}

pub fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Button {
    Button {
        id: id.into(),
        label: None,
        variant,
        size: ControlSize::Default,
        tokens: *tokens,
        metrics: *metrics,
        icon: Some(icon.into()),
        icon_spec: None,
        trailing: None,
        tooltip: Some(tooltip.into()),
        disabled: false,
        loading: false,
        selected: false,
        full_width: false,
        grow: false,
        on_click: None,
    }
}

/// Icon button using an SVG asset hook (Tabler icon name or custom ribbon path)
/// with the same behaviour as [`icon_button`].
pub fn asset_icon_button(
    id: impl Into<ElementId>,
    asset_path: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Button {
    let mut button = icon_button(id, "×", tooltip, variant, tokens, metrics);
    button.icon = None;
    button.icon_spec = Some(IconSpec::asset(asset_path.into().to_string()));
    button
}

impl Button {
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon_spec = None;
        self.icon = Some(icon.into());
        self
    }

    pub fn icon_spec(mut self, icon: IconSpec) -> Self {
        self.icon_spec = Some(icon);
        self
    }

    pub fn icon_asset(mut self, asset_path: impl Into<String>) -> Self {
        self.icon_spec = Some(IconSpec::asset(asset_path));
        self
    }

    pub fn trailing_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.trailing = Some(icon.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Button {
            id,
            label,
            variant,
            size,
            tokens,
            metrics,
            icon,
            icon_spec,
            trailing,
            tooltip,
            disabled,
            loading,
            selected,
            full_width,
            grow,
            on_click,
        } = self;
        let spinner_id = child_id(&id, "spinner");
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let state = ControlState::new().disabled(disabled).loading(loading);
        let sizing = button_sizing(size, &metrics);
        let icon_only = label.is_none() && trailing.is_none();
        let palette = if disabled {
            disabled_palette(&tokens)
        } else if selected {
            ButtonPalette {
                bg: Some(tokens.accent_soft),
                hover_bg: tokens.accent_soft,
                fg: tokens.accent_ink,
                hover_fg: tokens.accent_ink,
                border: Some(tokens.accent_border),
                hover_border: Some(tokens.accent_border),
            }
        } else {
            button_palette(variant, &tokens)
        };

        let mut element = h_flex()
            .id(id)
            .key_context("AeroButton")
            .track_focus(&focus)
            .flex_none()
            .justify_center()
            .h(px(sizing.height))
            .min_w_0()
            .gap(px(sizing.gap))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(metrics.typography.px(sizing.role)))
            .text_color(color_rgba(palette.fg))
            .whitespace_nowrap();

        if icon_only {
            element = element.w(px(sizing.height)).px(px(0.0));
        } else {
            element = element.px(px(sizing.padding.left));
            if full_width {
                element = element.w_full();
            } else if grow {
                element = element.flex_1().min_w_0();
            }
        }
        if let Some(bg) = palette.bg {
            element = element.bg(color_rgba(bg));
        }
        element = match palette.border {
            Some(border) => element.border_color(color_rgba(border)),
            None => element.border_color(gpui::transparent_black()),
        };

        let hover_bg = color_rgba(palette.hover_bg);
        let hover_fg = color_rgba(palette.hover_fg);
        let hover_border = palette
            .hover_border
            .map(color_rgba)
            .unwrap_or_else(|| color_rgba(tokens.surface.with_alpha(0.0)));
        if state.interactive() {
            element = element
                .cursor_pointer()
                .hover(move |style| {
                    style
                        .bg(hover_bg)
                        .text_color(hover_fg)
                        .border_color(hover_border)
                })
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
        }

        if state.interactive() {
            let click = on_click.clone();
            element = element.on_click(move |_, window, cx| {
                if let Some(handler) = &click {
                    handler(window, cx);
                }
            });
            let key_handler = on_click;
            element = element.on_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if (key == "enter" || key == "space")
                    && !event.keystroke.modifiers.modified()
                    && let Some(handler) = &key_handler
                {
                    handler(window, cx);
                    cx.stop_propagation();
                }
            });
        }
        let focus_color = color_rgba(tokens.accent);
        let ring_tokens = tokens;
        element = element.focus_visible(move |style| {
            style
                .border_color(focus_color)
                .shadow(focus_ring_shadows(&ring_tokens))
        });

        // Accessible name: explicit tooltip, label, or icon-only tooltip.
        let accessible = tooltip
            .clone()
            .or_else(|| label.clone())
            .or_else(|| icon.clone())
            .or_else(|| {
                icon_spec.as_ref().and_then(|spec| match &spec.source {
                    crate::widgets::icon::IconSource::Asset(path) => {
                        Some(SharedString::from(path.clone()))
                    }
                    crate::widgets::icon::IconSource::Glyph(glyph) => {
                        Some(SharedString::from(glyph.clone()))
                    }
                })
            });
        element = element.role(gpui::Role::Button);
        if let Some(name) = accessible.clone() {
            element = element.aria_label(name);
        }
        if selected {
            element = element.aria_toggled(gpui::Toggled::True);
        }
        let tip = tooltip.or_else(|| label.clone()).or_else(|| icon.clone());
        if let Some(text) = tip.filter(|text| !text.is_empty()) {
            element = element.tooltip(move |window, cx| {
                Tooltip::new(text.clone()).build(window, cx)
            });
        }

        if loading {
            let spinner_side = sizing.icon_size * 0.72;
            let spinner = div()
                .flex_none()
                .size(px(spinner_side))
                .rounded_full()
                .border_2()
                .border_color(color_rgba(palette.fg))
                .with_animation(
                    spinner_id,
                    Animation::new(Duration::from_millis(
                        crate::widgets::animation::BUTTON_TRANSITION_MS as u64 * 9,
                    ))
                    .repeat(),
                    |el, delta| {
                        let pulse = 0.35 + 0.65 * (0.5 + 0.5 * (delta * std::f32::consts::TAU).cos());
                        el.opacity(pulse)
                    },
                );
            element = element.child(spinner);
        } else if let Some(spec) = icon_spec {
            element = element.child(render_icon(&spec, sizing.icon_size, palette.fg));
        } else if let Some(icon) = icon {
            element = element.child(render_icon(
                &IconSpec::glyph(icon.to_string()),
                sizing.icon_size,
                palette.fg,
            ));
        }

        if let Some(label) = label {
            element = element.child(div().min_w_0().truncate().child(label));
        }
        if let Some(trailing) = trailing {
            element = element.child(
                div()
                    .flex_none()
                    .font_family(SANS_FAMILY)
                    .text_size(px(sizing.icon_size))
                    .line_height(px(sizing.icon_size))
                    .child(trailing),
            );
        }
        element
    }
}

/// Clamps a live `InputState` value to `max_chars` Unicode scalars. Call from
/// an `InputEvent::Change` subscription to enforce `TextField::max_chars`.
pub fn clamp_input_chars(
    state: &Entity<InputState>,
    max_chars: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let text = state.read(cx).value().to_string();
    let clamped = enforce_max_chars(&text, max_chars).into_owned();
    if clamped != text {
        state.update(cx, |state, cx| {
            state.set_value(SharedString::from(clamped), window, cx)
        });
    }
}

/// Clamps a live `TextareaState` value to `max_chars` Unicode scalars.
pub fn clamp_textarea_chars(
    state: &Entity<TextareaState>,
    max_chars: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let text = state.read(cx).value().to_string();
    let clamped = enforce_max_chars(&text, max_chars).into_owned();
    if clamped != text {
        state.update(cx, |state, cx| {
            state.set_value(SharedString::from(clamped), window, cx)
        });
    }
}

/// Wires bounded-length enforcement into an `InputState` entity via an
/// `InputEvent::Change` subscription (live clamp on every edit). Callers keep
/// the returned `Subscription` alive for the lifetime of the field.
pub fn subscribe_input_max_chars<T: 'static>(
    cx: &mut Context<T>,
    state: &Entity<InputState>,
    max_chars: usize,
    window: &mut Window,
) -> Subscription {
    let state = state.clone();
    cx.subscribe_in(&state, window, move |_, state, event: &InputEvent, window, cx| {
        if matches!(event, InputEvent::Change) {
            clamp_input_chars(state, max_chars, window, cx);
        }
    })
}

/// Wires bounded-length enforcement into a `TextareaState` entity.
pub fn subscribe_textarea_max_chars<T: 'static>(
    cx: &mut Context<T>,
    state: &Entity<TextareaState>,
    max_chars: usize,
    window: &mut Window,
) -> Subscription {
    let state = state.clone();
    cx.subscribe_in(&state, window, move |_, state, event: &InputEvent, window, cx| {
        if matches!(event, InputEvent::Change) {
            clamp_textarea_chars(state, max_chars, window, cx);
        }
    })
}

/// Styled field label; ellipsizes within its flex column and attaches its
/// tooltip when the field has a caller-supplied element id.
fn field_label(
    id: Option<&ElementId>,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    invalid: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Option<AnyElement> {
    let label = label?;
    let color = if invalid {
        tokens.danger
    } else {
        tokens.ink_muted
    };
    let base = h_flex()
        .min_w_0()
        .w_full()
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(TextRole::Label)))
        .text_color(color_rgba(color));
    if let Some(parent) = id {
        let tip = tooltip.unwrap_or_else(|| label.clone());
        Some(
            base.id(child_id(parent, "label"))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(div().min_w_0().truncate().child(label))
                .into_any_element(),
        )
    } else {
        Some(
            base.child(div().min_w_0().truncate().child(label))
                .into_any_element(),
        )
    }
}

fn field_meta(
    error: Option<SharedString>,
    hint: Option<SharedString>,
    counter: Option<SharedString>,
    invalid: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Option<Div> {
    if error.is_none() && hint.is_none() && counter.is_none() {
        return None;
    }
    let color = if invalid { tokens.danger } else { tokens.ink_subtle };
    let scale = metrics.typography.scale;
    let mut row = h_flex().w_full().min_w_0().gap(px(metrics.spacing.sm));
    if let Some(error) = error.or(hint) {
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(SANS_FAMILY)
                .text_size(px(metrics.typography.px(TextRole::Caption)))
                .text_color(color_rgba(color))
                .child(error),
        );
    } else {
        row = row.child(div().flex_1());
    }
    if let Some(counter) = counter {
        row = row.child(
            div()
                .flex_none()
                .font_family(SANS_FAMILY)
                .text_size(px(TextRole::Caption.px(scale)))
                .text_color(color_rgba(color))
                .child(counter),
        );
    }
    Some(row)
}

/// Single-line / bounded text input wrapping `gpui-component`'s [`InputState`]
/// with adaptive Aero frame, label, error/hint, focus ring and max-length
/// counter. Enforce the limit on change with `state::enforce_max_chars`.
#[derive(IntoElement)]
pub struct TextField {
    id: Option<ElementId>,
    state: Entity<InputState>,
    label: Option<SharedString>,
    error: Option<SharedString>,
    hint: Option<SharedString>,
    tooltip: Option<SharedString>,
    flags: ControlState,
    monospace: bool,
    max_chars: Option<usize>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn text_field(
    state: &Entity<InputState>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> TextField {
    TextField {
        id: None,
        state: state.clone(),
        label: None,
        error: None,
        hint: None,
        tooltip: None,
        flags: ControlState::new(),
        monospace: false,
        max_chars: None,
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl TextField {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.flags = self.flags.invalid(invalid);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    pub fn monospace(mut self) -> Self {
        self.monospace = true;
        self
    }

    pub fn max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = Some(max_chars);
        self
    }

    fn resolved_state(&self, window: &Window, cx: &App) -> ControlState {
        let focused = self.state.read(cx).focus_handle(cx).is_focused(window);
        self.flags.focused(focused || self.flags.focused)
    }

    fn input_frame(&self, flags: ControlState, invalid: bool, height: f32, padding: EdgeInsets) -> Div {
        let tokens = self.tokens;
        let border = if invalid {
            tokens.danger
        } else if flags.disabled {
            tokens.disabled_border
        } else if flags.show_focus_ring() {
            tokens.accent
        } else {
            tokens.border
        };
        let bg = if flags.disabled {
            tokens.disabled
        } else if flags.read_only {
            tokens.surface_subtle
        } else {
            tokens.input
        };
        let fg = if flags.disabled {
            tokens.disabled_color
        } else {
            tokens.ink
        };
        let mut frame = h_flex()
            .relative()
            .w_full()
            .min_w_0()
            .h(px(height))
            .px(px(padding.left))
            .gap(px(self.metrics.controls.icon_text_gap()))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(color_rgba(border))
            .bg(color_rgba(bg))
            .text_color(color_rgba(fg));
        if !flags.disabled && !flags.show_focus_ring() && !invalid {
            let hover_border = color_rgba(tokens.accent_border);
            frame = frame.hover(move |style| style.border_color(hover_border));
        }
        if flags.show_focus_ring() && !flags.disabled {
            frame = frame
                .border_color(color_rgba(tokens.accent))
                .shadow(focus_ring_shadows(&tokens));
        }
        frame.child(
            Input::new(&self.state)
                .appearance(false)
                .w_full()
                .font_family(if self.monospace {
                    MONO_FAMILY
                } else {
                    SANS_FAMILY
                })
                .text_size(px(self.metrics.typography.px(TextRole::Body)))
                .text_color(color_rgba(fg)),
        )
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let flags = self.resolved_state(window, cx);
        let sizing = input_sizing(TextRole::Body, &self.metrics);
        let value_len = char_count(self.state.read(cx).value().as_ref());
        let over_limit = self.max_chars.is_some_and(|max| value_len > max);
        let invalid = flags.invalid || over_limit;
        let token = self.tokens;
        let metrics = self.metrics;
        let guard_id = fallback_id(self.id.clone(), "aero-text-field");
        let block_pointer = !pointer_allowed(flags, true);
        let mut frame = self.input_frame(flags, invalid, sizing.height, sizing.padding);
        if block_pointer {
            frame = frame.child(pointer_block_overlay());
        }
        let label = field_label(
            self.id.as_ref(),
            self.label,
            self.tooltip,
            invalid,
            &token,
            &metrics,
        );
        let counter = self
            .max_chars
            .map(|max| SharedString::from(format!("{value_len}/{max}")));
        let meta = field_meta(self.error, self.hint, counter, invalid, &token, &metrics);
        v_flex()
            .id(guard_id)
            .key_context("Input")
            .capture_key_down(move |event, _, cx| {
                if !edit_key_allowed(
                    event.keystroke.key.as_str(),
                    key_modifiers(event.keystroke.modifiers),
                    flags,
                ) {
                    cx.stop_propagation();
                }
            })
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(frame)
            .children(meta)
    }
}

/// Multiline textarea with bounded row height derived from typography metrics.
/// Bounded length behaves like [`TextField`].
#[derive(IntoElement)]
pub struct TextAreaField {
    id: Option<ElementId>,
    state: Entity<TextareaState>,
    label: Option<SharedString>,
    error: Option<SharedString>,
    hint: Option<SharedString>,
    tooltip: Option<SharedString>,
    flags: ControlState,
    rows: usize,
    max_rows: usize,
    max_chars: Option<usize>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn textarea_field(
    state: &Entity<TextareaState>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> TextAreaField {
    TextAreaField {
        id: None,
        state: state.clone(),
        label: None,
        error: None,
        hint: None,
        tooltip: None,
        flags: ControlState::new(),
        rows: 3,
        max_rows: 8,
        max_chars: None,
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl TextAreaField {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self.max_rows = self.max_rows.max(self.rows);
        self
    }

    pub fn max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = max_rows.max(self.rows);
        self
    }

    pub fn max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = Some(max_chars);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.flags = self.flags.invalid(invalid);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }
}

impl RenderOnce for TextAreaField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let focused = self
            .state
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let flags = self.flags.focused(focused || self.flags.focused);
        let value_len = char_count(self.state.read(cx).value().as_ref());
        let over_limit = self.max_chars.is_some_and(|max| value_len > max);
        let invalid = flags.invalid || over_limit;
        let border = if invalid {
            token.danger
        } else if flags.disabled {
            token.disabled_border
        } else if flags.show_focus_ring() {
            token.accent
        } else {
            token.border
        };
        let bg = if flags.disabled {
            token.disabled
        } else if flags.read_only {
            token.surface_subtle
        } else {
            token.input
        };
        let height = textarea_height(&metrics, self.rows, TextRole::Body).min(
            textarea_height(&metrics, self.max_rows, TextRole::Body),
        );
        let guard_id = fallback_id(self.id.clone(), "aero-textarea-field");
        let block_pointer = !pointer_allowed(flags, true);
        let label = field_label(
            self.id.as_ref(),
            self.label,
            self.tooltip,
            invalid,
            &token,
            &metrics,
        );
        let counter = self
            .max_chars
            .map(|max| SharedString::from(format!("{value_len}/{max}")));
        let meta = field_meta(self.error, self.hint, counter, invalid, &token, &metrics);
        v_flex()
            .id(guard_id)
            .key_context("Input")
            .capture_key_down(move |event, _, cx| {
                if !edit_key_allowed(
                    event.keystroke.key.as_str(),
                    key_modifiers(event.keystroke.modifiers),
                    flags,
                ) {
                    cx.stop_propagation();
                }
            })
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .h(px(height))
                    .rounded(px(token.radii.sm))
                    .border_1()
                    .border_color(color_rgba(border))
                    .bg(color_rgba(bg))
                    .overflow_hidden()
                    .when(!flags.disabled && !flags.show_focus_ring() && !invalid, |frame| {
                        let hover_border = color_rgba(token.accent_border);
                        frame.hover(move |style| style.border_color(hover_border))
                    })
                    .when(flags.show_focus_ring() && !flags.disabled, |frame| {
                        frame
                            .border_color(color_rgba(token.accent))
                            .shadow(focus_ring_shadows(&token))
                    })
                    .child(
                        Textarea::new(&self.state)
                            .appearance(false)
                            .w_full()
                            .h(px(height))
                            .text_size(px(metrics.typography.px(TextRole::Body)))
                            .font_family(SANS_FAMILY),
                    )
                    .when(block_pointer, |frame| frame.child(pointer_block_overlay())),
            )
            .children(meta)
    }
}

/// Searchable/plain select entity type (compatible with `gpui-component`).
pub type TextSelect = Entity<SelectState<SearchableVec<SharedString>>>;

/// Creates a plain single-select state.
pub fn new_select_state(
    items: impl IntoIterator<Item = SharedString>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> TextSelect {
    let items: Vec<SharedString> = items.into_iter().collect();
    cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(items),
            selected.map(gpui_component::IndexPath::new),
            window,
            cx,
        )
    })
}

/// Creates a searchable dropdown state (Mantine Combobox/Select search mode).
pub fn new_searchable_select_state(
    items: impl IntoIterator<Item = SharedString>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> TextSelect {
    let items: Vec<SharedString> = items.into_iter().collect();
    cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(items),
            selected.map(gpui_component::IndexPath::new),
            window,
            cx,
        )
        .searchable(true)
    })
}

/// Autocomplete uses the same searchable select state; filter options for
/// custom dropdowns with [`filter_labels_into`].
pub fn new_autocomplete_state(
    items: impl IntoIterator<Item = SharedString>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> TextSelect {
    new_searchable_select_state(items, selected, window, cx)
}

/// Replaces select options without rebuilding the entity (searchable selects).
pub fn set_select_items(
    state: &TextSelect,
    items: impl IntoIterator<Item = SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let items: Vec<SharedString> = items.into_iter().collect();
    state.update(cx, |state, cx| {
        state.set_items(SearchableVec::new(items), window, cx);
    });
}

/// Returns indices of `labels` matching `query`, bounded to `limit` entries,
/// using the shared autocomplete filter semantics.
pub fn filtered_option_indices(labels: &[SharedString], query: &str, limit: usize) -> Vec<usize> {
    let mut indices = Vec::with_capacity(limit.min(labels.len()));
    filter_labels_into(labels, query, &mut indices, limit);
    indices
}

/// Select/combobox wrapper with adaptive height, label and error state.
#[derive(IntoElement)]
pub struct SelectField {
    id: Option<ElementId>,
    state: TextSelect,
    label: Option<SharedString>,
    error: Option<SharedString>,
    tooltip: Option<SharedString>,
    flags: ControlState,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn select_field(
    state: &TextSelect,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> SelectField {
    SelectField {
        id: None,
        state: state.clone(),
        label: None,
        error: None,
        tooltip: None,
        flags: ControlState::new(),
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl SelectField {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.flags = self.flags.invalid(invalid);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }
}

impl RenderOnce for SelectField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let sizing = input_sizing(TextRole::Body, &metrics);
        let flags = self.flags;
        let invalid = flags.invalid;
        let guard_id = fallback_id(self.id.clone(), "aero-select-field");
        let block_pointer = !pointer_allowed(flags, false);
        let border = if invalid {
            token.danger
        } else if flags.disabled {
            token.disabled_border
        } else {
            token.border
        };
        let bg = if flags.disabled {
            token.disabled
        } else if flags.read_only {
            token.surface_subtle
        } else {
            token.input
        };
        let label = field_label(
            self.id.as_ref(),
            self.label,
            self.tooltip,
            invalid,
            &token,
            &metrics,
        );
        let meta = field_meta(self.error, None, None, invalid, &token, &metrics);
        let height = sizing.height;
        v_flex()
            .id(guard_id)
            .key_context("Select")
            .capture_key_down(move |event, _, cx| {
                if !select_key_allowed(event.keystroke.key.as_str(), flags) {
                    cx.stop_propagation();
                }
            })
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .h(px(height))
                    .rounded(px(token.radii.sm))
                    .border_1()
                    .border_color(color_rgba(border))
                    .bg(color_rgba(bg))
                    .overflow_hidden()
                    .when(!flags.disabled && !invalid, |frame| {
                        let hover_border = color_rgba(token.accent_border);
                        frame.hover(move |style| style.border_color(hover_border))
                    })
                    .child(
                        Select::new(&self.state)
                            .w_full()
                            .h(px(height))
                            .text_size(px(metrics.typography.px(TextRole::Body))),
                    )
                    .when(block_pointer, |frame| frame.child(pointer_block_overlay())),
            )
            .children(meta)
    }
}

/// Numeric input with min/max/step spec and compact +/- buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberInputSpec {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
    pub decimals: Option<usize>,
}

impl Default for NumberInputSpec {
    fn default() -> Self {
        Self {
            min: None,
            max: None,
            step: 1.0,
            decimals: None,
        }
    }
}

impl NumberInputSpec {
    pub const fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    pub const fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    pub const fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub const fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }
}

fn format_number(value: f64, decimals: Option<usize>) -> String {
    match decimals {
        Some(decimals) => format!("{:.*}", decimals, value),
        None => {
            if value.fract() == 0.0 {
                format!("{value:.0}")
            } else {
                format!("{value}")
            }
        }
    }
}

#[derive(IntoElement)]
pub struct NumberInput {
    id: ElementId,
    state: Entity<InputState>,
    label: Option<SharedString>,
    spec: NumberInputSpec,
    flags: ControlState,
    monospace: bool,
    tooltips: (Option<SharedString>, Option<SharedString>),
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_step: Option<ValueHandler<f64>>,
}

pub fn number_input(
    id: impl Into<ElementId>,
    state: &Entity<InputState>,
    spec: NumberInputSpec,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> NumberInput {
    NumberInput {
        id: id.into(),
        state: state.clone(),
        label: None,
        spec,
        flags: ControlState::new(),
        monospace: false,
        tooltips: (None, None),
        tokens: *tokens,
        metrics: *metrics,
        on_step: None,
    }
}

impl NumberInput {
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn monospace(mut self) -> Self {
        self.monospace = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.flags = self.flags.invalid(invalid);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    pub fn tooltips(
        self,
        decrement: impl Into<SharedString>,
        increment: impl Into<SharedString>,
    ) -> Self {
        Self {
            tooltips: (Some(decrement.into()), Some(increment.into())),
            ..self
        }
    }

    pub fn on_step(mut self, handler: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_step = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for NumberInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let raw = self.state.read(cx).value().to_string();
        let current = parse_number_input(&raw, self.spec.min, self.spec.max, None)
            .unwrap_or_else(|| self.spec.min.unwrap_or(0.0).max(0.0));
        let down = step_number(current, self.spec.step, -1, self.spec.min, self.spec.max);
        let up = step_number(current, self.spec.step, 1, self.spec.min, self.spec.max);
        let editable = self.flags.editable();
        let state = self.state.clone();
        let make_step = |next: f64| {
            let state = state.clone();
            let handler = self.on_step.clone();
            let decimals = self.spec.decimals;
            move |window: &mut Window, cx: &mut App| {
                let text = format_number(next, decimals);
                state.update(cx, |state, cx| {
                    state.set_value(SharedString::from(text), window, cx)
                });
                if let Some(handler) = &handler {
                    handler(next, window, cx);
                }
            }
        };
        let down_click = make_step(down);
        let up_click = make_step(up);
        let mut input = text_field(&self.state, &token, &metrics)
            .id(child_id(&self.id, "input"))
            .monospace()
            .disabled(self.flags.disabled)
            .read_only(self.flags.read_only)
            .invalid(self.flags.invalid);
        if let Some(label) = self.label.clone() {
            input = input.label(label);
        }
        let row = h_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .child(div().flex_1().min_w_0().child(input))
            .child(
                div().flex_none().child(
                    button(child_id(&self.id, "down"), "−", ButtonVariant::Default, &token, &metrics)
                        .size(ControlSize::Default)
                        .disabled(!editable || (down - current).abs() < f64::EPSILON)
                        .tooltip(self.tooltips.0.clone().unwrap_or_else(|| "−".into()))
                        .on_click(down_click),
                ),
            )
            .child(
                div().flex_none().child(
                    button(child_id(&self.id, "up"), "+", ButtonVariant::Default, &token, &metrics)
                        .size(ControlSize::Default)
                        .disabled(!editable || (up - current).abs() < f64::EPSILON)
                        .tooltip(self.tooltips.1.clone().unwrap_or_else(|| "+".into()))
                        .on_click(up_click),
                ),
            );
        let _ = window;
        row
    }
}

/// Date input wrapper with strict `YYYY-MM-DD` / `YYYY.MM.DD` parsing, min/max
/// bounds and Mantine `clearable` action.
#[derive(IntoElement)]
pub struct DateInputField {
    id: Option<ElementId>,
    state: Entity<InputState>,
    label: Option<SharedString>,
    error: Option<SharedString>,
    tooltip: Option<SharedString>,
    clear_label: Option<SharedString>,
    flags: ControlState,
    format: crate::widgets::date::DateFormat,
    min: Option<crate::widgets::date::Date>,
    max: Option<crate::widgets::date::Date>,
    clearable: bool,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_clear: Option<ActionHandler>,
}

pub fn date_input(
    state: &Entity<InputState>,
    format: crate::widgets::date::DateFormat,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> DateInputField {
    DateInputField {
        id: None,
        state: state.clone(),
        label: None,
        error: None,
        tooltip: None,
        clear_label: None,
        flags: ControlState::new(),
        format,
        min: None,
        max: None,
        clearable: false,
        tokens: *tokens,
        metrics: *metrics,
        on_clear: None,
    }
}

impl DateInputField {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn min(mut self, date: crate::widgets::date::Date) -> Self {
        self.min = Some(date);
        self
    }

    pub fn max(mut self, date: crate::widgets::date::Date) -> Self {
        self.max = Some(date);
        self
    }

    pub fn clearable(mut self, clearable: bool, label: impl Into<SharedString>) -> Self {
        self.clearable = clearable;
        self.clear_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    pub fn on_clear(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_clear = Some(Rc::new(handler));
        self
    }

    pub fn value(&self, cx: &App) -> Result<Option<crate::widgets::date::Date>, crate::widgets::date::DateInputError> {
        let text = self.state.read(cx).value().to_string();
        crate::widgets::date::parse_date_input(
            &text,
            self.format,
            self.min,
            self.max,
            self.clearable,
        )
    }
}

impl RenderOnce for DateInputField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let value = self.state.read(cx).value().to_string();
        let parsed = crate::widgets::date::parse_date_input(
            &value,
            self.format,
            self.min,
            self.max,
            self.clearable,
        );
        let invalid = parsed.is_err() && !value.trim().is_empty();
        let id = fallback_id(self.id.clone(), "aero-date-input");
        let mut field = text_field(&self.state, &token, &metrics)
            .id(child_id(&id, "text"))
            .monospace()
            .disabled(self.flags.disabled)
            .read_only(self.flags.read_only)
            .invalid(invalid);
        if let Some(label) = self.label {
            field = field.label(label);
        }
        if let Some(error) = self.error {
            field = field.error(error);
        }
        if let Some(tooltip) = self.tooltip {
            field = field.tooltip(tooltip);
        }
        let clear = if self.clearable && !value.trim().is_empty() && !self.flags.disabled {
            let label = self.clear_label.unwrap_or_else(|| "×".into());
            let state = self.state.clone();
            let on_clear = self.on_clear;
            Some(
                icon_button(
                    child_id(&id, "clear"),
                    "×",
                    label,
                    ButtonVariant::Subtle,
                    &token,
                    &metrics,
                )
                .size(ControlSize::Compact)
                .disabled(self.flags.read_only)
                .on_click(move |window, cx| {
                    state.update(cx, |state, cx| {
                        state.set_value(SharedString::from(""), window, cx)
                    });
                    if let Some(handler) = &on_clear {
                        handler(window, cx);
                    }
                }),
            )
        } else {
            None
        };
        let _ = (window, invalid);
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(metrics.spacing.xs))
            .child(div().flex_1().min_w_0().child(field))
            .children(clear)
    }
}

/// Month calendar panel matching Mantine DatePicker six-week grid. Weekday and
/// month labels are caller-localized; day cells respect min/max bounds.
pub fn calendar_panel(
    weekday_labels: [SharedString; 7],
    month: crate::widgets::date::CalendarMonth,
    selected: Option<crate::widgets::date::Date>,
    min: Option<crate::widgets::date::Date>,
    max: Option<crate::widgets::date::Date>,
    week_starts_monday: bool,
    id: ElementId,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    on_select: Option<ValueHandler<crate::widgets::date::Date>>,
) -> Div {
    let token = *tokens;
    let metrics = *metrics;
    let labels = weekday_labels;
    let handle = on_select.clone();
    let cells = month.cells(week_starts_monday);
    let mut grid = v_flex()
        .w_full()
        .min_w(px(metrics.typography.rem_px(16.0)))
        .gap(px(metrics.spacing.xxs))
        .p(px(metrics.spacing.xs))
        .rounded(px(token.radii.md))
        .border_1()
        .border_color(color_rgba(token.border))
        .bg(color_rgba(token.surface))
        .shadow(super::aero_box_shadows(token.shadow_popover));
    let mut header = h_flex().w_full().gap(px(metrics.spacing.xxs));
    for label in labels {
        header = header.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .justify_center()
                .font_family(SANS_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(metrics.typography.px(TextRole::Caption)))
                .text_color(color_rgba(token.ink_subtle))
                .child(label),
        );
    }
    grid = grid.child(header);
    for row in 0..6 {
        let mut row_el = h_flex().w_full().gap(px(metrics.spacing.xxs));
        for col in 0..7 {
            let cell = cells[row * 7 + col];
            let day_el = if let Some(day) = cell {
                let date = month.date(day);
                let allowed = date
                    .map(|date| crate::widgets::date::date_allowed(date, min, max))
                    .unwrap_or(false);
                let is_selected = date.is_some() && date == selected;
                let day_id = child_id(&id, format!("d-{row}-{col}"));
                let day_text = if is_selected {
                    token.on_accent
                } else if !allowed {
                    token.disabled_color
                } else if day == 1 && date.is_some_and(|d| d.month == month.month) {
                    token.accent_ink
                } else {
                    token.ink
                };
                let mut day_btn = h_flex()
                    .id(day_id)
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .h(px(metrics.controls.compact_button_height()))
                    .rounded(px(token.radii.xs))
                    .font_family(SANS_FAMILY)
                    .text_size(px(metrics.typography.px(TextRole::Body)))
                    .text_color(color_rgba(day_text))
                    .child(SharedString::from(day.to_string()));
                if is_selected {
                    day_btn = day_btn.bg(color_rgba(token.accent));
                }
                if allowed && let Some(date) = date {
                    let click = handle.clone();
                    let keys = handle.clone();
                    let hover_bg = color_rgba(token.hover);
                    day_btn = day_btn
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover_bg))
                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.prevent_default()
                        })
                        .on_click(move |_, window, cx| {
                            if let Some(handler) = &click {
                                handler(date, window, cx);
                            }
                        })
                        .on_key_down(move |event, window, cx| {
                            let key = event.keystroke.key.as_str();
                            if (key == "enter" || key == "space")
                                && !event.keystroke.modifiers.modified()
                            {
                                if let Some(handler) = &keys {
                                    handler(date, window, cx);
                                }
                                cx.stop_propagation();
                            }
                        });
                }
                day_btn.into_any_element()
            } else {
                div().flex_1().min_w_0().h(px(metrics.controls.compact_button_height())).into_any_element()
            };
            row_el = row_el.child(day_el);
        }
        grid = grid.child(row_el);
    }
    grid
}

/// Compact two-thumb range slider wrapper (Mantine RangeSlider equivalent
/// semantics; caller owns a SliderState per thumb and keeps them normalized
/// with [`crate::widgets::overlay::normalize_range`]).
pub fn range_slider_field(
    low: &Entity<SliderState>,
    high: &Entity<SliderState>,
    low_label: impl Into<SharedString>,
    high_label: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(slider_field(low, low_label, tokens, metrics))
        .child(slider_field(high, high_label, tokens, metrics))
}

/// Adaptive slider wrapper around `gpui-component`'s [`SliderState`].
#[derive(IntoElement)]
pub struct SliderField {
    id: Option<ElementId>,
    state: Entity<SliderState>,
    label: Option<SharedString>,
    accessibility_label: SharedString,
    flags: ControlState,
    range: (f64, f64),
    marks: Vec<(f64, SharedString)>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn slider_field(
    state: &Entity<SliderState>,
    accessibility_label: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> SliderField {
    SliderField {
        id: None,
        state: state.clone(),
        label: None,
        accessibility_label: accessibility_label.into(),
        flags: ControlState::new(),
        range: (0.0, 1.0),
        marks: Vec::new(),
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl SliderField {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.range = (min, max);
        self
    }

    pub fn marks(mut self, marks: impl IntoIterator<Item = (f64, SharedString)>) -> Self {
        self.marks = marks.into_iter().collect();
        self
    }
}

impl RenderOnce for SliderField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let flags = self.flags;
        let guard_id = fallback_id(self.id.clone(), "aero-slider-field");
        let block_pointer = !pointer_allowed(flags, false);
        let label = field_label(self.id.as_ref(), self.label, None, false, &token, &metrics);
        let marks = if self.marks.is_empty() {
            None
        } else {
            let height = metrics.line_height(TextRole::Caption);
            let mut row = div().relative().w_full().h(px(height));
            for (value, text) in self.marks {
                let fraction = crate::widgets::overlay::slider_mark_fraction(
                    value,
                    self.range.0,
                    self.range.1,
                )
                .unwrap_or(0.0);
                row = row.child(
                    div()
                        .absolute()
                        .left(relative(fraction))
                        .font_family(SANS_FAMILY)
                        .text_size(px(metrics.typography.px(TextRole::Caption)))
                        .text_color(color_rgba(if flags.disabled {
                            token.disabled_color
                        } else {
                            token.ink_muted
                        }))
                        .child(text),
                );
            }
            Some(row)
        };
        v_flex()
            .id(guard_id)
            .key_context("Slider")
            .capture_key_down(move |event, _, cx| {
                if !edit_key_allowed(
                    event.keystroke.key.as_str(),
                    key_modifiers(event.keystroke.modifiers),
                    flags,
                ) {
                    cx.stop_propagation();
                }
            })
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(
                div().relative().w_full().min_w_0().child(
                    Slider::new(&self.state)
                        .accessibility_label(self.accessibility_label)
                        .w_full()
                        .bg(color_rgba(if flags.disabled {
                            token.disabled_color
                        } else {
                            token.accent
                        })),
                )
                .when(block_pointer, |wrapper| {
                    wrapper.child(pointer_block_overlay())
                }),
            )
            .children(marks)
    }
}

/// Checkbox with keyboard toggle (Space/Enter), focus ring and adaptive mark.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_change: Option<ValueHandler<bool>>,
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Checkbox {
    Checkbox {
        id: id.into(),
        label: label.into(),
        checked,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_change: None,
    }
}

impl Checkbox {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Checkbox {
            id,
            label,
            checked,
            disabled,
            tooltip,
            tokens,
            metrics,
            on_change,
        } = self;
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let state = ControlState::new().disabled(disabled);
        let mark = checkbox_size(&metrics);
        let fg = if disabled {
            tokens.disabled_color
        } else if checked {
            tokens.on_accent
        } else {
            tokens.surface
        };
        let mut element = h_flex()
            .id(id)
            .key_context("AeroCheckbox")
            .track_focus(&focus)
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(gpui::transparent_black())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(mark))
                    .rounded(px(tokens.radii.xs))
                    .border_1()
                    .border_color(color_rgba(if checked {
                        tokens.accent
                    } else {
                        tokens.border
                    }))
                    .bg(color_rgba(if checked {
                        tokens.accent
                    } else if disabled {
                        tokens.disabled
                    } else {
                        tokens.surface
                    }))
                    .text_color(color_rgba(fg))
                    .text_size(px(metrics.typography.px(TextRole::Caption)))
                    .children(checked.then(|| SharedString::from("✓"))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(SANS_FAMILY)
                    .text_size(px(metrics.typography.px(TextRole::Body)))
                    .text_color(color_rgba(if disabled {
                        tokens.disabled_color
                    } else {
                        tokens.ink
                    }))
                    .child(label.clone()),
            );
        let focus_color = color_rgba(tokens.accent);
        let ring_tokens = tokens;
        element = element.focus_visible(move |style| {
            style
                .border_color(focus_color)
                .shadow(focus_ring_shadows(&ring_tokens))
        });
        let tip = tooltip.or(Some(label));
        if let Some(text) = tip {
            element = element.tooltip(move |window, cx| {
                Tooltip::new(text.clone()).build(window, cx)
            });
        }
        if state.interactive() {
            element = element.cursor_pointer();
            let click = on_change.clone();
            element = element
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &click {
                        handler(!checked, window, cx);
                    }
                });
            let key_handler = on_change;
            element = element.on_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if (key == "space" || key == "enter")
                    && !event.keystroke.modifiers.modified()
                    && let Some(handler) = &key_handler
                {
                    handler(!checked, window, cx);
                    cx.stop_propagation();
                }
            });
        }
        element
    }
}

/// Switch/checkbox toggle with an animated-track look (track colors from tokens).
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    checked: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_change: Option<ValueHandler<bool>>,
}

pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Switch {
    Switch {
        id: id.into(),
        label: label.into(),
        checked,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_change: None,
    }
}

impl Switch {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Switch {
            id,
            label,
            checked,
            disabled,
            tooltip,
            tokens,
            metrics,
            on_change,
        } = self;
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let (track_w, track_h, thumb) = switch_geometry(&metrics);
        let thumb_id = child_id(&id, if checked { "thumb-on" } else { "thumb-off" });
        let state = ControlState::new().disabled(disabled);
        let track_bg = if disabled {
            tokens.disabled
        } else if checked {
            tokens.accent
        } else {
            tokens.border
        };
        let mut element = h_flex()
            .id(id)
            .key_context("AeroSwitch")
            .track_focus(&focus)
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(gpui::transparent_black())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(track_w))
                    .h(px(track_h))
                    .rounded_full()
                    .bg(color_rgba(track_bg))
                    .child(
                        div()
                            .absolute()
                            .top(px((track_h - thumb) * 0.5))
                            .size(px(thumb))
                            .rounded_full()
                            .bg(color_rgba(tokens.surface))
                            .with_animation(
                                thumb_id,
                                Animation::new(Duration::from_millis(
                                    SWITCH_THUMB_TRANSITION_MS as u64,
                                ))
                                .with_easing(gpui::ease_out_quint()),
                                move |el, delta| {
                                    let left = switch_thumb_left(
                                        checked, delta, track_w, track_h, thumb,
                                    );
                                    el.left(px(left))
                                },
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(SANS_FAMILY)
                    .text_size(px(metrics.typography.px(TextRole::Body)))
                    .text_color(color_rgba(if disabled {
                        tokens.disabled_color
                    } else {
                        tokens.ink
                    }))
                    .child(label.clone()),
            );
        let focus_color = color_rgba(tokens.accent);
        let ring_tokens = tokens;
        element = element.focus_visible(move |style| {
            style
                .border_color(focus_color)
                .shadow(focus_ring_shadows(&ring_tokens))
        });
        if let Some(text) = tooltip.or(Some(label)) {
            element = element.tooltip(move |window, cx| {
                Tooltip::new(text.clone()).build(window, cx)
            });
        }
        if state.interactive() {
            element = element.cursor_pointer();
            let click = on_change.clone();
            element = element
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &click {
                        handler(!checked, window, cx);
                    }
                });
            let key_handler = on_change;
            element = element.on_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if (key == "space" || key == "enter")
                    && !event.keystroke.modifiers.modified()
                    && let Some(handler) = &key_handler
                {
                    handler(!checked, window, cx);
                    cx.stop_propagation();
                }
            });
        }
        element
    }
}

/// One option for radio/segmented/toggle groups.
#[derive(Clone)]
pub struct Choice<V> {
    pub value: V,
    pub label: SharedString,
    pub disabled: bool,
    pub tooltip: Option<SharedString>,
}

impl<V> Choice<V> {
    pub fn new(value: V, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            disabled: false,
            tooltip: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// Radio button group with focusable options and keyboard selection.
#[derive(IntoElement)]
pub struct RadioGroup<V: Copy + PartialEq + 'static> {
    id: ElementId,
    label: Option<SharedString>,
    options: Vec<Choice<V>>,
    selected: Option<V>,
    disabled: bool,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_select: Option<ValueHandler<V>>,
}

pub fn radio_group<V: Copy + PartialEq + 'static>(
    id: impl Into<ElementId>,
    options: Vec<Choice<V>>,
    selected: Option<V>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> RadioGroup<V> {
    RadioGroup {
        id: id.into(),
        label: None,
        options,
        selected,
        disabled: false,
        tokens: *tokens,
        metrics: *metrics,
        on_select: None,
    }
}

impl<V: Copy + PartialEq + 'static> RadioGroup<V> {
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(V, &mut Window, &mut App) + 'static) -> Self
    where
        V: 'static,
    {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl<V: Copy + PartialEq + 'static> RenderOnce for RadioGroup<V> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let label = field_label(Some(&self.id), self.label, None, false, &token, &metrics);
        let mark = checkbox_size(&metrics);
        let dot = mark * 0.45;
        let option_count = self.options.len();
        let values: Rc<[V]> = self
            .options
            .iter()
            .map(|choice| choice.value)
            .collect::<Vec<_>>()
            .into();
        let handles: Rc<[gpui::FocusHandle]> = (0..option_count)
            .map(|index| {
                let option_id = child_id(&self.id, format!("radio-{index}"));
                window
                    .use_keyed_state(option_id, cx, |_, cx| cx.focus_handle().tab_stop(true))
                    .read(cx)
                    .clone()
            })
            .collect::<Vec<_>>()
            .into();
        let mut group = v_flex().w_full().min_w_0().gap(px(metrics.spacing.sm));
        for (index, choice) in self.options.iter().enumerate() {
            let option_id = child_id(&self.id, format!("radio-{index}"));
            let focus = handles[index].clone();
            let selected = self.selected.is_some_and(|value| value == choice.value);
            let disabled = self.disabled || choice.disabled;
            let on_select = self.on_select.clone();
            let value = choice.value;
            let focus_color = color_rgba(token.accent);
            let ring_token = token;
            let mut option = h_flex()
                .id(option_id)
                .key_context("AeroRadio")
                .track_focus(&focus)
                .w_full()
                .min_w_0()
                .gap(px(metrics.spacing.sm))
                .rounded(px(token.radii.sm))
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(move |style| {
                    style
                        .border_color(focus_color)
                        .shadow(focus_ring_shadows(&ring_token))
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(mark))
                        .rounded_full()
                        .border_1()
                        .border_color(color_rgba(if selected {
                            token.accent
                        } else {
                            token.border
                        }))
                        .bg(color_rgba(if disabled {
                            token.disabled
                        } else {
                            token.surface
                        }))
                        .children((selected && !disabled).then(|| {
                            div()
                                .size(px(dot))
                                .rounded_full()
                                .bg(color_rgba(token.accent))
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(SANS_FAMILY)
                        .text_size(px(metrics.typography.px(TextRole::Body)))
                        .text_color(color_rgba(if disabled {
                            token.disabled_color
                        } else {
                            token.ink
                        }))
                        .child(choice.label.clone()),
                );
            if let Some(text) = choice
                .tooltip
                .clone()
                .or_else(|| Some(choice.label.clone()))
            {
                option = option.tooltip(move |window, cx| {
                    Tooltip::new(text.clone()).build(window, cx)
                });
            }
            if !disabled {
                option = option.cursor_pointer();
                let click = on_select.clone();
                option = option
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &click {
                            handler(value, window, cx);
                        }
                    });
                let handles_for_keys = handles.clone();
                let values = Rc::clone(&values);
                option = option.on_key_down(move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if (key == "space" || key == "enter")
                        && !event.keystroke.modifiers.modified()
                    {
                        if let Some(handler) = &on_select {
                            handler(value, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if let Some(next) = navigate_selection(Some(index), key, option_count, true)
                        && next != index
                    {
                        if let Some(handle) = handles_for_keys.get(next) {
                            handle.focus(window, cx);
                        }
                        if let Some(handler) = &on_select {
                            if let Some(next_value) = values.get(next) {
                                handler(*next_value, window, cx);
                            }
                        }
                        cx.stop_propagation();
                    }
                });
            }
            group = group.child(option);
        }
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(group)
    }
}

/// Segmented control (one selected chip on an inset track).
#[derive(IntoElement)]
pub struct SegmentedControl<V: Copy + PartialEq + 'static> {
    id: ElementId,
    options: Vec<Choice<V>>,
    selected: V,
    disabled: bool,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_select: Option<ValueHandler<V>>,
}

pub fn segmented_control<V: Copy + PartialEq + 'static>(
    id: impl Into<ElementId>,
    options: Vec<Choice<V>>,
    selected: V,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> SegmentedControl<V> {
    SegmentedControl {
        id: id.into(),
        options,
        selected,
        disabled: false,
        tokens: *tokens,
        metrics: *metrics,
        on_select: None,
    }
}

impl<V: Copy + PartialEq + 'static> SegmentedControl<V> {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(V, &mut Window, &mut App) + 'static) -> Self
    where
        V: 'static,
    {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl<V: Copy + PartialEq + 'static> RenderOnce for SegmentedControl<V> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let label = field_label(Some(&self.id), None, None, false, &token, &metrics);
        let sizing = button_sizing(ControlSize::Compact, &metrics);
        let option_count = self.options.len();
        let values: Rc<[V]> = self
            .options
            .iter()
            .map(|choice| choice.value)
            .collect::<Vec<_>>()
            .into();
        let handles: Rc<[gpui::FocusHandle]> = (0..option_count)
            .map(|index| {
                let option_id = child_id(&self.id, format!("segment-{index}"));
                window
                    .use_keyed_state(option_id, cx, |_, cx| cx.focus_handle().tab_stop(true))
                    .read(cx)
                    .clone()
            })
            .collect::<Vec<_>>()
            .into();
        let mut track = h_flex()
            .w_full()
            .min_w_0()
            .p(px(metrics.spacing.xxs))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(token.radii.md))
            .border_1()
            .border_color(color_rgba(token.border_subtle))
            .bg(color_rgba(token.surface_subtle));
        for (index, choice) in self.options.iter().enumerate() {
            let option_id = child_id(&self.id, format!("segment-{index}"));
            let focus = handles[index].clone();
            let selected = choice.value == self.selected;
            let disabled = self.disabled || choice.disabled;
            let bg = if selected {
                Some(token.accent_soft)
            } else {
                None
            };
            let fg = if disabled {
                token.disabled_color
            } else if selected {
                token.accent_ink
            } else {
                token.ink_muted
            };
            let border = if selected {
                token.accent_border
            } else {
                token.surface_subtle.with_alpha(0.0)
            };
            let on_select = self.on_select.clone();
            let value = choice.value;
            let focus_color = color_rgba(token.accent);
            let ring_token = token;
            let mut segment = h_flex()
                .id(option_id)
                .key_context("AeroSegment")
                .track_focus(&focus)
                .flex_1()
                .min_w_0()
                .justify_center()
                .h(px(sizing.height))
                .px(px(sizing.padding.left))
                .rounded(px(token.radii.sm))
                .border_1()
                .border_color(color_rgba(border))
                .font_family(SANS_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(metrics.typography.px(TextRole::Button)))
                .text_color(color_rgba(fg))
                .whitespace_nowrap()
                .focus_visible(move |style| {
                    style
                        .border_color(focus_color)
                        .shadow(focus_ring_shadows(&ring_token))
                });
            if let Some(bg) = bg {
                segment = segment.bg(color_rgba(bg));
            }
            if let Some(text) = choice
                .tooltip
                .clone()
                .or_else(|| Some(choice.label.clone()))
            {
                segment = segment.tooltip(move |window, cx| {
                    Tooltip::new(text.clone()).build(window, cx)
                });
            }
            if !disabled {
                let hover_bg = color_rgba(if selected {
                    token.accent_soft
                } else {
                    token.hover
                });
                let hover_fg = color_rgba(if selected {
                    token.accent_ink
                } else {
                    token.ink
                });
                segment = segment
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg).text_color(hover_fg));
                let click = on_select.clone();
                let handles_for_keys = handles.clone();
                let values_for_keys = values.clone();
                segment = segment
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &click {
                            handler(value, window, cx);
                        }
                    })
                    .on_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if (key == "space" || key == "enter")
                            && !event.keystroke.modifiers.modified()
                        {
                            if let Some(handler) = &on_select {
                                handler(value, window, cx);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        if let Some(next) =
                            navigate_selection(Some(index), key, option_count, true)
                            && next != index
                        {
                            if let Some(handle) = handles_for_keys.get(next) {
                                handle.focus(window, cx);
                            }
                            if let Some(handler) = &on_select
                                && let Some(next_value) = values_for_keys.get(next)
                            {
                                handler(*next_value, window, cx);
                            }
                            cx.stop_propagation();
                        }
                    });
            }
            track = track.child(
                segment.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(choice.label.clone()),
                ),
            );
        }
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(track)
    }
}

/// One toggle option for [`ToggleButtonGroup`].
#[derive(Clone)]
pub struct ToggleChoice<V> {
    pub value: V,
    pub label: SharedString,
    pub toggled: bool,
    pub disabled: bool,
    pub tooltip: Option<SharedString>,
}

impl<V> ToggleChoice<V> {
    pub fn new(value: V, label: impl Into<SharedString>, toggled: bool) -> Self {
        Self {
            value,
            label: label.into(),
            toggled,
            disabled: false,
            tooltip: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// Grid/row of independent toggle buttons (used by the board editor and
/// piece/color style pickers).
#[derive(IntoElement)]
pub struct ToggleButtonGroup<V: Copy + 'static> {
    id: ElementId,
    label: Option<SharedString>,
    options: Vec<ToggleChoice<V>>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_toggle: Option<ValueHandler<V>>,
}

pub fn toggle_button_group<V: Copy + 'static>(
    id: impl Into<ElementId>,
    options: Vec<ToggleChoice<V>>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> ToggleButtonGroup<V> {
    ToggleButtonGroup {
        id: id.into(),
        label: None,
        options,
        tokens: *tokens,
        metrics: *metrics,
        on_toggle: None,
    }
}

impl<V: Copy + 'static> ToggleButtonGroup<V> {
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(V, &mut Window, &mut App) + 'static) -> Self
    where
        V: 'static,
    {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl<V: Copy + 'static> RenderOnce for ToggleButtonGroup<V> {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let label = field_label(Some(&self.id), self.label, None, false, &token, &metrics);
        let mut buttons = h_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.sm))
            .flex_wrap();
        for (index, option) in self.options.into_iter().enumerate() {
            let id = child_id(&self.id, format!("toggle-{index}"));
            let handler = self.on_toggle.clone();
            let value = option.value;
            let variant = if option.toggled {
                ButtonVariant::Light
            } else {
                ButtonVariant::Default
            };
            let mut button_el = button(id, option.label, variant, &token, &metrics)
                .size(ControlSize::Compact)
                .selected(option.toggled)
                .disabled(option.disabled)
                .grow();
            if let Some(tooltip) = option.tooltip {
                button_el = button_el.tooltip(tooltip);
            }
            button_el = button_el.on_click(move |window, cx| {
                if let Some(handler) = &handler {
                    handler(value, window, cx);
                }
            });
            buttons = buttons.child(button_el);
        }
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(buttons)
    }
}

/// Color swatch button used by accent/surface/board color pickers.
#[derive(IntoElement)]
pub struct ColorSwatch {
    id: ElementId,
    color: AeroColor,
    selected: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_click: Option<ActionHandler>,
}

pub fn color_swatch(
    id: impl Into<ElementId>,
    color: AeroColor,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> ColorSwatch {
    ColorSwatch {
        id: id.into(),
        color,
        selected: false,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_click: None,
    }
}

impl ColorSwatch {
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ColorSwatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let token = self.tokens;
        let metrics = self.metrics;
        let side = button_sizing(ControlSize::Compact, &metrics).height;
        let state = ControlState::new().disabled(self.disabled);
        let mut element = h_flex()
            .id(self.id)
            .key_context("AeroColorSwatch")
            .track_focus(&focus)
            .flex_none()
            .justify_center()
            .size(px(side))
            .rounded(px(token.radii.sm))
            .border_1()
            .border_color(color_rgba(if self.selected {
                token.accent
            } else {
                token.border
            }))
            .bg(color_rgba(self.color));
        if self.selected {
            element = element
                .border_2()
                .child(
                    div()
                        .size(px(side * 0.32))
                        .rounded_full()
                        .border_1()
                        .border_color(color_rgba(token.accent)),
                );
        }
        let focus_color = color_rgba(token.accent);
        let ring_token = token;
        element = element.focus_visible(move |style| {
            style
                .border_color(focus_color)
                .shadow(focus_ring_shadows(&ring_token))
        });
        if let Some(tooltip) = self.tooltip {
            element = element.tooltip(move |window, cx| {
                Tooltip::new(tooltip.clone()).build(window, cx)
            });
        }
        if state.interactive() {
            element = element.cursor_pointer();
            let click = self.on_click;
            if click.is_some() {
                element = element
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &click {
                            handler(window, cx);
                        }
                    });
            }
        }
        element
    }
}

/// Hex color input with a live swatch preview and parse validation.
#[derive(IntoElement)]
pub struct ColorInput {
    id: Option<ElementId>,
    state: Entity<InputState>,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    flags: ControlState,
    swatches: Vec<AeroColor>,
    swatches_per_row: usize,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_change: Option<ValueHandler<AeroColor>>,
}

pub fn color_input(
    state: &Entity<InputState>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> ColorInput {
    ColorInput {
        id: None,
        state: state.clone(),
        label: None,
        tooltip: None,
        flags: ControlState::new(),
        swatches: Vec::new(),
        swatches_per_row: 6,
        tokens: *tokens,
        metrics: *metrics,
        on_change: None,
    }
}

impl ColorInput {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    pub fn swatches(
        mut self,
        swatches: impl IntoIterator<Item = AeroColor>,
        per_row: usize,
    ) -> Self {
        self.swatches = swatches.into_iter().collect();
        self.swatches_per_row = per_row.max(1);
        self
    }

    pub fn on_change(mut self, handler: impl Fn(AeroColor, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ColorInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let text = self.state.read(cx).value().to_string();
        let trimmed = text.trim();
        let normalized = normalize_hex_strict(trimmed);
        let invalid = !trimmed.is_empty() && normalized.is_none();
        let swatch_color = normalized.unwrap_or(token.surface_subtle);
        let id = fallback_id(self.id.clone(), "aero-color-input");
        let label = field_label(
            self.id.as_ref(),
            self.label,
            self.tooltip,
            invalid,
            &token,
            &metrics,
        );
        let _ = window;
        let swatch_side = button_sizing(ControlSize::Compact, &metrics).height;
        let mut root = v_flex()
            .id(id.clone())
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(metrics.spacing.sm))
                    .child(
                        div()
                            .flex_none()
                            .size(px(swatch_side))
                            .rounded(px(token.radii.sm))
                            .border_1()
                            .border_color(color_rgba(if invalid {
                                token.danger
                            } else {
                                token.border
                            }))
                            .bg(color_rgba(swatch_color)),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            text_field(&self.state, &token, &metrics)
                                .id(child_id(&id, "text"))
                                .monospace()
                                .invalid(invalid)
                                .disabled(self.flags.disabled)
                                .read_only(self.flags.read_only),
                        ),
                    ),
            );
        if !self.swatches.is_empty() {
            let per_row = self.swatches_per_row.max(1) as f32;
            let mut grid = h_flex()
                .w_full()
                .min_w_0()
                .flex_wrap()
                .gap(px(metrics.spacing.xs));
            for (index, color) in self.swatches.iter().copied().enumerate() {
                let selected = normalized == Some(color);
                let state = self.state.clone();
                let handler = self.on_change.clone();
                grid = grid.child(
                    div().w(relative(1.0 / per_row)).min_w_0().child(
                        color_swatch(child_id(&id, format!("swatch-{index}")), color, &token, &metrics)
                            .selected(selected)
                            .disabled(self.flags.disabled || self.flags.read_only)
                            .on_click(move |window, cx| {
                                let hex = color.to_hex();
                                state.update(cx, |state, cx| {
                                    state.set_value(SharedString::from(hex.clone()), window, cx);
                                });
                                if let Some(handler) = &handler {
                                    handler(color, window, cx);
                                }
                            }),
                    ),
                );
            }
            root = root.child(grid);
        }
        root
    }
}

/// Duration/time input composing a bounded text field and unit select.
#[derive(IntoElement)]
pub struct DurationInput {
    id: Option<ElementId>,
    value_state: Entity<InputState>,
    unit_state: TextSelect,
    label: Option<SharedString>,
    flags: ControlState,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn duration_input(
    value_state: &Entity<InputState>,
    unit_state: &TextSelect,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> DurationInput {
    DurationInput {
        id: None,
        value_state: value_state.clone(),
        unit_state: unit_state.clone(),
        label: None,
        flags: ControlState::new(),
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl DurationInput {
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.flags = self.flags.disabled(disabled);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.flags = self.flags.read_only(read_only);
        self
    }

    /// Parses the current input in its selected unit into exact milliseconds.
    pub fn value_ms(&self, cx: &App) -> Result<u64, ValidationIssue> {
        let text = self.value_state.read(cx).value().to_string();
        let unit = self
            .unit_state
            .read(cx)
            .selected_index(cx)
            .and_then(|index| DurationUnit::from_index(index.row))
            .unwrap_or_default();
        parse_duration_ms(&text, unit)
    }
}

impl RenderOnce for DurationInput {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let guard_id = fallback_id(self.id.clone(), "aero-duration-input");
        let label = field_label(self.id.as_ref(), self.label, None, false, &token, &metrics);
        let unit_width = metrics.typography.rem_px(6.0);
        v_flex()
            .id(guard_id.clone())
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xs))
            .children(label)
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(metrics.spacing.sm))
                    .child(
                        div().flex_1().min_w_0().child(
                            text_field(&self.value_state, &token, &metrics)
                                .id(child_id(&guard_id, "value"))
                                .monospace()
                                .disabled(self.flags.disabled)
                                .read_only(self.flags.read_only),
                        ),
                    )
                    .child(
                        div().flex_none().w(px(unit_width)).child(
                            select_field(&self.unit_state, &token, &metrics)
                                .id(child_id(&guard_id, "unit"))
                                .disabled(self.flags.disabled)
                                .read_only(self.flags.read_only),
                        ),
                    ),
            )
    }
}

/// Small badge/label chip in a semantic tone.
pub fn badge(
    label: impl Into<SharedString>,
    tone: Tone,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let (fg, bg, border) = tone_colors(tokens, tone);
    let height = badge_height(metrics);
    let padding = metrics.controls.chip_padding();
    h_flex()
        .flex_none()
        .h(px(height))
        .px(px(padding.left))
        .rounded(px(metrics.radii.sm))
        .border_1()
        .border_color(color_rgba(border))
        .bg(color_rgba(bg))
        .font_family(SANS_FAMILY)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(metrics.typography.px(TextRole::Caption)))
        .text_color(color_rgba(fg))
        .whitespace_nowrap()
        .child(label.into())
}

/// Status pill with a solid dot before the localized label.
pub fn status_badge(
    label: impl Into<SharedString>,
    tone: Tone,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let (fg, bg, border) = tone_colors(tokens, tone);
    let height = badge_height(metrics);
    let padding = metrics.controls.chip_padding();
    let dot = metrics.typography.px(TextRole::Caption) * 0.5;
    h_flex()
        .flex_none()
        .h(px(height))
        .px(px(padding.left))
        .gap(px(metrics.controls.chip_icon_gap()))
        .rounded_full()
        .border_1()
        .border_color(color_rgba(border))
        .bg(color_rgba(bg))
        .font_family(SANS_FAMILY)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(metrics.typography.px(TextRole::Caption)))
        .text_color(color_rgba(fg))
        .whitespace_nowrap()
        .child(
            div()
                .flex_none()
                .size(px(dot))
                .rounded_full()
                .bg(color_rgba(tone_solid(tokens, tone))),
        )
        .child(label.into())
}

/// Removable tag/chip with an optional localized close button.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    tone: Tone,
    close_label: Option<SharedString>,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_close: Option<ActionHandler>,
}

pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Tone,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Chip {
    Chip {
        id: id.into(),
        label: label.into(),
        tone,
        close_label: None,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_close: None,
    }
}

impl Chip {
    pub fn close_label(mut self, label: impl Into<SharedString>) -> Self {
        self.close_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let token = self.tokens;
        let metrics = self.metrics;
        let (fg, bg, border) = tone_colors(&token, self.tone);
        let height = badge_height(&metrics);
        let padding = metrics.controls.chip_padding();
        let mut row = h_flex()
            .id(self.id.clone())
            .flex_none()
            .min_w_0()
            .h(px(height))
            .px(px(padding.left))
            .gap(px(metrics.controls.chip_icon_gap()))
            .rounded_full()
            .border_1()
            .border_color(color_rgba(border))
            .bg(color_rgba(bg))
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(metrics.typography.px(TextRole::DenseBody)))
            .text_color(color_rgba(if self.disabled {
                token.disabled_color
            } else {
                fg
            }))
            .whitespace_nowrap()
            .child(div().min_w_0().truncate().child(self.label.clone()));
        if !self.disabled
            && let Some(handler) = self.on_close
        {
            let close_label = self.close_label.unwrap_or_else(|| "×".into());
            row = row.child(
                button(
                    child_id(&self.id, "close"),
                    "×",
                    ButtonVariant::Subtle,
                    &token,
                    &metrics,
                )
                .size(ControlSize::Mini)
                .tooltip(close_label)
                .on_click(move |window, cx| handler(window, cx)),
            );
        }
        if let Some(tooltip) = self.tooltip {
            row = row.tooltip(move |window, cx| {
                Tooltip::new(tooltip.clone()).build(window, cx)
            });
        }
        row
    }
}

/// Adaptive determinate progress bar (fraction clamped to `0..=1`), with
/// optional Mantine animated/striped highlight and 100ms width transition.
pub fn progress_bar(
    fraction: f32,
    tone: Tone,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    progress_bar_animated(fraction, tone, false, false, tokens, metrics)
}

/// Progress bar variant matching Mantine `animated`/`striped` options.
pub fn progress_bar_animated(
    fraction: f32,
    tone: Tone,
    animated: bool,
    striped: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let height = metrics.spacing.sm;
    let fill = progress_fraction(fraction);
    let bar = div()
        .w_full()
        .h(px(height))
        .flex_none()
        .rounded(px(metrics.radii.xs))
        .bg(color_rgba(tokens.border_subtle))
        .child(
            div()
                .relative()
                .h_full()
                .w(relative(fill))
                .rounded(px(metrics.radii.xs))
                .bg(color_rgba(tone_solid(tokens, tone)))
                .when(animated || striped, |fill_el| {
                    fill_el.child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .w(relative(0.22))
                            .rounded(px(metrics.radii.xs))
                            .bg(color_rgba(tokens.on_accent.with_alpha(0.18)))
                            .with_animation(
                                ElementId::from("aero-progress-stripe"),
                                Animation::new(Duration::from_millis(PROGRESS_ANIMATION_MS as u64))
                                    .repeat(),
                                |el, delta| el.left(relative(delta * 1.1 - 0.1)),
                            ),
                    )
                }),
        );
    bar
}

/// Indeterminate sliding busy bar matching Fast/v0.3.3 `busy_bar` for work of
/// unknown length.
pub fn busy_bar(
    id: impl Into<ElementId>,
    tone: Tone,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let height = (metrics.spacing.xxs * 1.5).max(2.0);
    div()
        .relative()
        .w_full()
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .bg(color_rgba(tokens.border_subtle))
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(relative(0.3))
                .bg(color_rgba(tone_solid(tokens, tone)))
                .with_animation(
                    id.into(),
                    Animation::new(Duration::from_millis(1200)).repeat(),
                    |bar, delta| bar.left(relative(busy_segment_left(delta))),
                ),
        )
}
