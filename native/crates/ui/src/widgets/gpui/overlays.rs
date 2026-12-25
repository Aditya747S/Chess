//! Overlay widgets: modal dialog/confirm, popover surface, toast host and
//! tooltip helpers (tooltips use `gpui-component` via [`super::attach_tooltip`]).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, MouseButton, RenderOnce,
    SharedString, Window, div, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;

use crate::gpui_ui::SANS_FAMILY;
use crate::metrics::LayoutMetrics;
use crate::theme::ThemeTokens;
use crate::typography::TextRole;
use crate::widgets::policy::{
    ButtonVariant, ControlSize, Tone, dialog_max_width, menu_min_width,
};
use crate::widgets::state::{DialogKeyAction, dialog_key_action};

use super::primitives::{button, icon_button};
use super::{
    ActionHandler, ValueHandler, child_id, color_rgba, h_flex, tone_colors, tone_solid, v_flex,
};

/// Flat popover/menu surface matching `aero.css` dropdowns. Callers position
/// and add children; GPUI shadow tokens are not painted (documented gap).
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
}

/// Modal dialog shell with fixed header/footer and independently scrolling
/// body. Escape closes; Enter confirms when `confirm_on_enter` is true and an
/// `on_confirm` handler is present. Set `confirm_on_enter(false)` for forms
/// with multiline inputs.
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
            tokens,
            metrics,
        } = self;
        let focus = window
            .use_keyed_state(id.clone(), cx, |window, cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                focus
            })
            .read(cx)
            .clone();
        let header_pad = metrics.controls.dialog_header_padding();
        let body_pad = metrics.controls.dialog_padding();
        let can_confirm = on_confirm.is_some();

        let close_for_key = on_close.clone();
        let confirm_for_key = on_confirm.clone();
        let close_for_backdrop = on_close.clone();
        let title_id = child_id(&id, "title");

        let mut panel = v_flex()
            .w_full()
            .min_w_0()
            .max_w(px(dialog_max_width(&metrics)))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(tokens.radii.lg))
            .border_1()
            .border_color(color_rgba(tokens.border))
            .bg(color_rgba(tokens.surface))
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
            .tooltip(move |window, cx| {
                Tooltip::new(title.clone()).build(window, cx)
            });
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
        if let (Some(label), Some(handler)) = (close_label, on_close.clone()) {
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

        let overlay_id = id.clone();
        div()
            .id(id)
            .track_focus(&focus)
            .key_context("Dialog")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(metrics.spacing.page))
            .bg(color_rgba(tokens.overlay))
            .capture_key_down(move |event, window, cx| {
                match dialog_key_action(
                    event.keystroke.key.as_str(),
                    confirm_on_enter,
                    can_confirm,
                ) {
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
            )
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
}

/// One toast card with tone accent, title/message and optional localized
/// dismiss tooltip.
pub fn toast_card(
    toast: ToastMessage,
    dismiss_label: Option<SharedString>,
    on_dismiss: Option<ValueHandler<u64>>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let (_, _, border) = tone_colors(tokens, toast.tone);
    let id = toast.id;
    let dot = metrics.typography.px(TextRole::Caption) * 0.6;
    let mut card = h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(metrics.spacing.sm))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.md))
        .border_1()
        .border_color(color_rgba(border))
        .bg(color_rgba(tokens.surface))
        .child(
            div()
                .flex_none()
                .mt(px(metrics.spacing.xs))
                .size(px(dot))
                .rounded_full()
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
                        .font_weight(FontWeight::SEMIBOLD)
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
    card
}

/// Toast host positioned at the bottom-right. Callers should render it only
/// when the bounded `ToastQueue` is non-empty.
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
        .p(px(metrics.spacing.xxl))
        .gap(px(metrics.spacing.sm))
        .w(px(metrics.typography.rem_px(22.0)))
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
