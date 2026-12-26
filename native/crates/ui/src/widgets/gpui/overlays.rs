//! Overlay widgets: modal dialog/confirm, popover surface, context menu, toast
//! host and tooltip helpers. Shadows, z priorities, transitions and timer
//! metadata mirror Mantine 8 / v0.3.3 CSS and source defaults.

use std::rc::Rc;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, FocusHandle, FontWeight,
    IntoElement, MouseButton, RenderOnce, SharedString, Window, div, point, prelude::*, px,
    relative,
};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::LayoutMetrics;
use crate::theme::ThemeTokens;
use crate::typography::TextRole;
use crate::widgets::animation::{
    NOTIFICATION_CONTAINER_WIDTH_REM, TransitionSpec, fade_down,
};
use crate::widgets::icon::IconSpec;
use crate::widgets::overlay::{
    DialogSize, OverlayLayer, WidgetDirection, menu_navigation, place_context_menu,
};
use crate::widgets::policy::{ButtonVariant, ControlSize, Tone, menu_min_width};
use crate::widgets::state::{DialogKeyAction, dialog_key_action, focus_cycle_next};

use super::primitives::{button, icon_button};
use super::{
    ActionHandler, ValueHandler, aero_box_shadows, child_id, color_rgba, h_flex, render_icon,
    tone_colors, tone_solid, transition_duration, v_flex,
};

fn with_return_focus(
    handler: Option<ActionHandler>,
    return_focus: Option<FocusHandle>,
) -> Option<ActionHandler> {
    handler.map(|handler| {
        let return_focus = return_focus.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            if let Some(handle) = &return_focus {
                handle.focus(window, cx);
            }
            handler(window, cx);
        }) as ActionHandler
    })
}

/// Flat popover/menu surface matching `aero.css` dropdowns with Mantine
/// `shadow="md"` popover shadow tokens.
pub fn popover_panel(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let padding = metrics.controls.popover_padding();
    v_flex()
        .min_w(px(menu_min_width(metrics)))
        .p(px(padding.left))
        .gap(px(metrics.spacing.xxs))
        .rounded(px(metrics.radii.md))
        .border_1()
        .border_color(color_rgba(tokens.border))
        .bg(color_rgba(tokens.surface))
        .shadow(aero_box_shadows(tokens.shadow_popover))
}

struct DialogFocusState {
    focus: FocusHandle,
    index: usize,
}

/// Modal dialog shell with fixed header/footer and independently scrolling
/// body. Escape closes; Enter confirms when `confirm_on_enter` is true and an
/// `on_confirm` handler is present. Focus is trapped to `focus_order` when
/// provided and returned to `return_focus` on explicit close/confirm.
#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    body: AnyElement,
    footer: Option<AnyElement>,
    close_label: Option<SharedString>,
    on_close: Option<ActionHandler>,
    on_confirm: Option<ActionHandler>,
    confirm_on_enter: bool,
    centered: bool,
    size: DialogSize,
    trap_focus: bool,
    focus_order: Rc<[FocusHandle]>,
    return_focus: Option<FocusHandle>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn dialog(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Dialog {
    Dialog {
        id: id.into(),
        title: title.into(),
        body: body.into_any_element(),
        footer: None,
        close_label: None,
        on_close: None,
        on_confirm: None,
        confirm_on_enter: true,
        centered: false,
        size: DialogSize::Md,
        trap_focus: true,
        focus_order: Rc::from([]),
        return_focus: None,
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl Dialog {
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    pub fn close_label(mut self, label: impl Into<SharedString>) -> Self {
        self.close_label = Some(label.into());
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    pub fn on_confirm(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(handler));
        self
    }

    pub fn confirm_on_enter(mut self, confirm_on_enter: bool) -> Self {
        self.confirm_on_enter = confirm_on_enter;
        self
    }

    pub fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    pub fn trap_focus(mut self, trap_focus: bool) -> Self {
        self.trap_focus = trap_focus;
        self
    }

    pub fn focus_order(mut self, handles: impl IntoIterator<Item = FocusHandle>) -> Self {
        self.focus_order = handles.into_iter().collect::<Vec<_>>().into();
        self
    }

    pub fn return_focus(mut self, handle: FocusHandle) -> Self {
        self.return_focus = Some(handle);
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Dialog {
            id,
            title,
            body,
            footer,
            close_label,
            on_close,
            on_confirm,
            confirm_on_enter,
            centered,
            size,
            trap_focus,
            focus_order,
            return_focus,
            tokens,
            metrics,
        } = self;
        let initial_focus = focus_order.first().cloned();
        let focus_entity = window.use_keyed_state(id.clone(), cx, move |window, cx| {
            let focus = cx.focus_handle();
            if let Some(initial) = initial_focus {
                initial.focus(window, cx);
            } else {
                focus.focus(window, cx);
            }
            DialogFocusState { focus, index: 0 }
        });
        let focus = focus_entity.read(cx).focus.clone();
        let header_pad = metrics.controls.dialog_header_padding();
        let body_pad = metrics.controls.dialog_padding();
        let can_confirm = on_confirm.is_some();
        let close_handler = with_return_focus(on_close, return_focus.clone());
        let confirm_handler = with_return_focus(on_confirm, return_focus);

        let close_for_key = close_handler.clone();
        let confirm_for_key = confirm_handler.clone();
        let close_for_backdrop = close_handler.clone();
        let title_id = child_id(&id, "title");
        let animation_id = child_id(&id, "panel-anim");

        let mut panel = v_flex()
            .relative()
            .w_full()
            .min_w_0()
            .max_w(px(size.max_width_px(&metrics)))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(tokens.radii.lg))
            .border_1()
            .border_color(color_rgba(tokens.border))
            .bg(color_rgba(tokens.surface))
            .shadow(aero_box_shadows(tokens.shadow_modal))
            .overflow_hidden();

        let title_row = h_flex()
            .id(title_id)
            .flex_1()
            .min_w_0()
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(metrics.typography.px(TextRole::ModalTitle)))
            .text_color(color_rgba(tokens.ink))
            .child(div().min_w_0().truncate().child(title.clone()))
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx));
        let mut header = h_flex()
            .w_full()
            .min_w_0()
            .flex_none()
            .min_h(px(metrics.controls.dialog_header_height()))
            .px(px(header_pad.left))
            .py(px(header_pad.top))
            .gap(px(metrics.spacing.sm))
            .bg(color_rgba(tokens.chrome))
            .border_b_1()
            .border_color(color_rgba(tokens.border_subtle))
            .child(title_row);
        if let (Some(label), Some(handler)) = (close_label, close_handler.clone()) {
            header = header.child(
                icon_button(
                    child_id(&id, "close"),
                    "×",
                    label,
                    ButtonVariant::Subtle,
                    &tokens,
                    &metrics,
                )
                .size(ControlSize::Mini)
                .on_click(move |window, cx| handler(window, cx)),
            );
        }
        panel = panel.child(header).child(
            div()
                .id(child_id(&id, "body"))
                .w_full()
                .min_w_0()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(body_pad.left))
                .child(body),
        );
        if let Some(footer) = footer {
            panel = panel.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .justify_end()
                    .gap(px(metrics.spacing.sm))
                    .px(px(body_pad.left))
                    .py(px(metrics.spacing.md))
                    .border_t_1()
                    .border_color(color_rgba(tokens.border_subtle))
                    .child(footer),
            );
        }

        let panel = panel.with_animation(
            animation_id,
            Animation::new(transition_duration(TransitionSpec::modal()))
                .with_easing(gpui::ease_out_quint()),
            move |el, delta| {
                let (opacity, ty) = fade_down(delta, metrics.spacing.page);
                el.opacity(opacity).top(px(ty))
            },
        );

        let overlay_id = id.clone();
        let mut overlay = div()
            .id(id)
            .track_focus(&focus)
            .key_context("Dialog")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .p(px(metrics.spacing.page))
            .bg(color_rgba(tokens.overlay));
        overlay = if centered {
            overlay.items_center()
        } else {
            overlay.items_start().pt(px(metrics.spacing.page))
        };
        let focus_order_for_keys = focus_order.clone();
        let focus_entity_for_keys = focus_entity.clone();
        let overlay = overlay
            .capture_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if key == "tab" && trap_focus {
                    if focus_order_for_keys.is_empty() {
                        cx.stop_propagation();
                        return;
                    }
                    let backwards = event.keystroke.modifiers.shift;
                    let current = focus_entity_for_keys.read(cx).index;
                    if let Some(next) = focus_cycle_next(
                        Some(current),
                        backwards,
                        focus_order_for_keys.len(),
                        true,
                    ) {
                        let _ = focus_entity_for_keys.update(cx, |state, _| {
                            state.index = next;
                        });
                        if let Some(handle) = focus_order_for_keys.get(next) {
                            handle.focus(window, cx);
                        }
                    }
                    cx.stop_propagation();
                    return;
                }
                match dialog_key_action(key, confirm_on_enter, can_confirm) {
                    DialogKeyAction::Close => {
                        if let Some(handler) = &close_for_key {
                            handler(window, cx);
                        }
                        cx.stop_propagation();
                    }
                    DialogKeyAction::Confirm => {
                        if let Some(handler) = &confirm_for_key {
                            handler(window, cx);
                        }
                        cx.stop_propagation();
                    }
                    DialogKeyAction::None => {}
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if let Some(handler) = &close_for_backdrop {
                    handler(window, cx);
                }
            })
            .child(
                div()
                    .id(child_id(&overlay_id, "panel-wrap"))
                    .max_w_full()
                    .max_h_full()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(panel),
            );
        gpui::deferred(overlay).with_priority(OverlayLayer::Modal.deferred_priority() as usize)
    }
}

/// Confirmation modal with caller-localized title/description/cancel/confirm
/// labels and destructive/danger styling for the confirm action.
pub fn confirm_dialog(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    cancel_label: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    destructive: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
) -> Dialog {
    let id: ElementId = id.into();
    let title: SharedString = title.into();
    let description: SharedString = description.into();
    let cancel_label: SharedString = cancel_label.into();
    let confirm_label: SharedString = confirm_label.into();
    let cancel: ActionHandler = Rc::new(on_cancel);
    let confirm: ActionHandler = Rc::new(on_confirm);
    let body = div()
        .w_full()
        .min_w_0()
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(TextRole::Body)))
        .text_color(color_rgba(tokens.ink_muted))
        .whitespace_normal()
        .child(description);

    let cancel_click = cancel.clone();
    let confirm_click = confirm.clone();
    let cancel_button = button(
        child_id(&id, "cancel"),
        cancel_label.clone(),
        ButtonVariant::Default,
        tokens,
        metrics,
    )
    .size(ControlSize::Default)
    .on_click(move |window, cx| cancel_click(window, cx));
    let confirm_button = button(
        child_id(&id, "confirm"),
        confirm_label,
        if destructive {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Filled
        },
        tokens,
        metrics,
    )
    .size(ControlSize::Default)
    .on_click(move |window, cx| confirm_click(window, cx));
    let footer = h_flex()
        .w_full()
        .justify_end()
        .gap(px(metrics.spacing.sm))
        .child(cancel_button)
        .child(confirm_button);

    let close = cancel.clone();
    dialog(id, title, body, tokens, metrics)
        .footer(footer)
        .close_label(cancel_label)
        .centered(true)
        .on_close(move |window, cx| close(window, cx))
        .on_confirm(move |window, cx| confirm(window, cx))
        .confirm_on_enter(true)
}

/// Toast/notification content; callers localize all text.
#[derive(Clone)]
pub struct ToastMessage {
    pub id: u64,
    pub title: SharedString,
    pub message: Option<SharedString>,
    pub tone: Tone,
    /// Optional auto-close progress fraction `0..=1` (Mantine progress bar).
    pub progress: Option<f32>,
    pub paused: bool,
}

impl ToastMessage {
    pub fn new(
        id: u64,
        title: impl Into<SharedString>,
        message: Option<SharedString>,
        tone: Tone,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            message,
            tone,
            progress: None,
            paused: false,
        }
    }

    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = Some(progress.clamp(0.0, 1.0));
        self
    }

    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }
}

/// One toast card with Mantine notification anatomy: 6px colour strip, title,
/// message, optional localized dismiss button, shadow and auto-close progress.
pub fn toast_card(
    toast: ToastMessage,
    dismiss_label: Option<SharedString>,
    on_dismiss: Option<ValueHandler<u64>>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let (_, _, border) = tone_colors(tokens, toast.tone);
    let id = toast.id;
    let stripe_w = metrics.spacing.sm;
    let padding_start = metrics.typography.rem_px(1.375);
    let padding_end = metrics.spacing.mantine_xs;
    let padding_y = metrics.spacing.mantine_xs;
    let mut card = h_flex()
        .relative()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(metrics.spacing.sm))
        .pt(px(padding_y))
        .pb(px(padding_y))
        .pl(px(padding_start))
        .pr(px(padding_end))
        .rounded(px(metrics.radii.md))
        .border_1()
        .border_color(color_rgba(border))
        .bg(color_rgba(tokens.surface))
        .shadow(aero_box_shadows(tokens.shadow_modal))
        .child(
            div()
                .absolute()
                .top(px(metrics.radii.md))
                .bottom(px(metrics.radii.md))
                .left(px(metrics.spacing.xs))
                .w(px(stripe_w))
                .rounded(px(metrics.radii.md))
                .bg(color_rgba(tone_solid(tokens, toast.tone))),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(metrics.spacing.xxs))
                .child(
                    div()
                        .min_w_0()
                        .font_family(SANS_FAMILY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(metrics.typography.px(TextRole::Label)))
                        .text_color(color_rgba(tokens.ink))
                        .child(toast.title),
                )
                .children(toast.message.map(|message| {
                    div()
                        .min_w_0()
                        .font_family(SANS_FAMILY)
                        .text_size(px(metrics.typography.px(TextRole::Body)))
                        .text_color(color_rgba(tokens.ink_muted))
                        .whitespace_normal()
                        .child(message)
                })),
        );
    if let (Some(label), Some(handler)) = (dismiss_label, on_dismiss) {
        card = card.child(
            icon_button(
                ("toast-dismiss", id as usize),
                "×",
                label,
                ButtonVariant::Subtle,
                tokens,
                metrics,
            )
            .size(ControlSize::Mini)
            .on_click(move |window, cx| handler(id, window, cx)),
        );
    }
    if let Some(progress) = toast.progress {
        let progress = progress.clamp(0.0, 1.0);
        card = card.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(metrics.typography.rem_px(0.1875)))
                .bg(color_rgba(tokens.border_subtle))
                .opacity(if toast.paused { 0.0 } else { 1.0 })
                .child(
                    div()
                        .h_full()
                        .w(relative(progress))
                        .bg(color_rgba(tone_solid(tokens, toast.tone))),
                ),
        );
    }
    card
}

/// Toast host positioned at Mantine's default `bottom-right` with 440px
/// container width, 12.5px viewport padding and 12.5px stack gap. Callers
/// should render it only when the bounded queue is non-empty.
pub fn toast_overlay(
    toasts: impl IntoIterator<Item = ToastMessage>,
    dismiss_label: Option<SharedString>,
    on_dismiss: Option<ValueHandler<u64>>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let mut stack = v_flex()
        .absolute()
        .right_0()
        .bottom_0()
        .p(px(metrics.spacing.mantine_xs))
        .gap(px(metrics.spacing.mantine_xs))
        .w(px(metrics.typography.rem_px(NOTIFICATION_CONTAINER_WIDTH_REM)))
        .max_w_full()
        .items_end();
    for toast in toasts {
        stack = stack.child(toast_card(
            toast,
            dismiss_label.clone(),
            on_dismiss.clone(),
            tokens,
            metrics,
        ));
    }
    stack
}

/// One context-menu entry.
#[derive(Clone)]
pub struct ContextMenuItem {
    pub label: SharedString,
    pub icon: Option<IconSpec>,
    pub shortcut: Option<SharedString>,
    pub disabled: bool,
    pub danger: bool,
    pub on_click: Option<ActionHandler>,
}

impl ContextMenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shortcut: None,
            disabled: false,
            danger: false,
            on_click: Some(Rc::new(on_click)),
        }
    }

    pub fn icon(mut self, icon: IconSpec) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

/// Right-click context menu matching `mantine-contextmenu` behavior: viewport
/// clamped placement, full-screen click-outside/right-click overlay, Escape,
/// ArrowUp/Down/Home/End skipping disabled items, loop, RTL flip and shadow.
#[derive(IntoElement)]
pub struct ContextMenu {
    id: ElementId,
    x: f32,
    y: f32,
    viewport_w: f32,
    viewport_h: f32,
    items: Vec<ContextMenuItem>,
    direction: WidgetDirection,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_close: Option<ActionHandler>,
}

pub fn context_menu(
    id: impl Into<ElementId>,
    x: f32,
    y: f32,
    viewport_w: f32,
    viewport_h: f32,
    items: Vec<ContextMenuItem>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> ContextMenu {
    ContextMenu {
        id: id.into(),
        x,
        y,
        viewport_w,
        viewport_h,
        items,
        direction: WidgetDirection::Ltr,
        tokens: *tokens,
        metrics: *metrics,
        on_close: None,
    }
}

impl ContextMenu {
    pub fn direction(mut self, direction: WidgetDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ContextMenu {
            id,
            x,
            y,
            viewport_w,
            viewport_h,
            items,
            direction,
            tokens,
            metrics,
            on_close,
        } = self;
        let width = menu_min_width(&metrics);
        let item_h = metrics.controls.menu_item_height();
        let padding = metrics.controls.popover_padding();
        let height = item_h * items.len() as f32 + padding.vertical();
        let placed = place_context_menu(
            x,
            y,
            width,
            height,
            viewport_w,
            viewport_h,
            metrics.spacing.md,
            direction,
        );
        let enabled: Vec<bool> = items.iter().map(|item| !item.disabled).collect();
        let first_enabled = enabled.iter().position(|enabled| *enabled);
        let handles: Rc<[FocusHandle]> = (0..items.len())
            .map(|index| {
                let item_id = child_id(&id, format!("item-{index}"));
                let can_focus = !items[index].disabled && items[index].on_click.is_some();
                window
                    .use_keyed_state(item_id, cx, move |_, cx| {
                        cx.focus_handle().tab_stop(can_focus)
                    })
                    .read(cx)
                    .clone()
            })
            .collect::<Vec<_>>()
            .into();
        let overlay_focus = window
            .use_keyed_state(child_id(&id, "overlay-focus"), cx, move |window, cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                focus
            })
            .read(cx)
            .clone();
        if let Some(index) = first_enabled {
            if let Some(handle) = handles.get(index) {
                handle.focus(window, cx);
            }
        }
        let close_for_root = on_close.clone();
        let close_for_key = on_close.clone();
        let close_for_click = on_close.clone();
        let handles_for_keys = handles.clone();
        let enabled_for_keys = Rc::new(enabled);
        let panel = v_flex()
            .relative()
            .min_w(px(width))
            .p(px(padding.left))
            .rounded(px(metrics.radii.xs))
            .border_1()
            .border_color(color_rgba(tokens.border))
            .bg(color_rgba(tokens.surface))
            .shadow(aero_box_shadows(tokens.shadow_popover))
            .child(
                v_flex()
                    .id(child_id(&id, "menu"))
                    .key_context("ContextMenu")
                    .capture_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "escape" {
                            if let Some(handler) = &close_for_key {
                                handler(window, cx);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        if matches!(key, "arrowdown" | "arrowup" | "home" | "end") {
                            let current = handles_for_keys
                                .iter()
                                .position(|handle| handle.is_focused(window));
                            if let Some(next) = menu_navigation(
                                current,
                                key,
                                enabled_for_keys.as_slice(),
                                true,
                            ) {
                                if let Some(handle) = handles_for_keys.get(next) {
                                    handle.focus(window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                    })
                    .children(items.into_iter().enumerate().map(|(index, item)| {
                        let item_id = child_id(&id, format!("item-{index}"));
                        let focus = handles[index].clone();
                        let disabled = item.disabled;
                        let fg = if disabled {
                            tokens.disabled_color
                        } else if item.danger {
                            tokens.danger
                        } else {
                            tokens.ink
                        };
                        let item_pad = metrics.controls.menu_item_padding();
                        let click = item.on_click.clone();
                        let close = close_for_click.clone();
                        let mut row = h_flex()
                            .id(item_id)
                            .key_context("MenuItem")
                            .track_focus(&focus)
                            .w_full()
                            .min_w_0()
                            .h(px(item_h))
                            .px(px(item_pad.left))
                            .gap(px(metrics.controls.menu_item_icon_gap()))
                            .rounded(px(metrics.radii.xs))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .font_family(SANS_FAMILY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
                            .text_color(color_rgba(fg));
                        let focus_color = color_rgba(tokens.accent);
                        row = row.focus_visible(move |style| {
                            style
                                .border_1()
                                .border_color(focus_color)
                                .bg(color_rgba(tokens.accent_soft))
                        });
                        if !disabled {
                            let hover_bg = color_rgba(tokens.accent_soft);
                            row = row
                                .cursor_pointer()
                                .hover(move |style| style.bg(hover_bg))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                });
                            let run_click = click.clone();
                            let run_close = close.clone();
                            row = row.on_click(move |_, window, cx| {
                                if let Some(handler) = &run_close {
                                    handler(window, cx);
                                }
                                if let Some(handler) = &run_click {
                                    handler(window, cx);
                                }
                            });
                            row = row.on_key_down(move |event, window, cx| {
                                let key = event.keystroke.key.as_str();
                                if (key == "enter" || key == "space")
                                    && !event.keystroke.modifiers.modified()
                                {
                                    if let Some(handler) = &close {
                                        handler(window, cx);
                                    }
                                    if let Some(handler) = &click {
                                        handler(window, cx);
                                    }
                                    cx.stop_propagation();
                                }
                            });
                        }
                        if let Some(icon) = item.icon {
                            row = row.child(render_icon(
                                &icon,
                                metrics.line_height(TextRole::Body),
                                fg,
                            ));
                        }
                        row = row.child(div().flex_1().min_w_0().truncate().child(item.label));
                        if let Some(shortcut) = item.shortcut {
                            row = row.child(
                                div()
                                    .flex_none()
                                    .font_family(SANS_FAMILY)
                                    .text_size(px(metrics.typography.px(TextRole::Caption)))
                                    .text_color(color_rgba(tokens.ink_subtle))
                                    .child(shortcut),
                            );
                        }
                        row
                    })),
            );
        let anchored_panel = gpui::anchored()
            .position(point(px(placed.x), px(placed.y)))
            .child(
                panel.on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                }),
            );
        let overlay = div()
            .id(id)
            .key_context("ContextMenu")
            .track_focus(&overlay_focus)
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if let Some(handler) = &close_for_root {
                    handler(window, cx);
                }
                cx.stop_propagation();
            })
            .child(anchored_panel);
        gpui::deferred(overlay).with_priority(OverlayLayer::ContextMenu.deferred_priority() as usize)
    }
}

/// Optional popover layer wrapper with z priority and shadowed surface; callers
/// position it via [`super::floating_layer`].
pub fn popover_at(
    panel: impl IntoElement,
    placement: crate::widgets::overlay::FloatingPlacement,
    tokens: &ThemeTokens,
) -> impl IntoElement {
    let _ = tokens;
    super::floating_layer(panel, placement, OverlayLayer::Popover)
}
