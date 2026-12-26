//! Navigation and disclosure widgets: tabs/underline tabs, popup/context menu
//! items and labels, breadcrumbs and collapsible panels.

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
use crate::widgets::icon::IconSpec;
use crate::widgets::policy::{menu_item_sizing, menu_min_width};
use crate::widgets::state::{ControlState, navigate_selection};

use super::{
    ActionHandler, ValueHandler, aero_box_shadows, child_id, color_rgba, focus_ring_shadows,
    h_flex, render_icon, v_flex,
};

/// One tab in [`TabStrip`].
#[derive(Clone)]
pub struct TabItem {
    pub label: SharedString,
    pub disabled: bool,
    pub tooltip: Option<SharedString>,
}

impl TabItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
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

/// Underline tab strip (or pill variant) with roving keyboard selection.
#[derive(IntoElement)]
pub struct TabStrip {
    id: ElementId,
    items: Vec<TabItem>,
    selected: usize,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    underline: bool,
    on_select: Option<ValueHandler<usize>>,
}

pub fn tab_strip(
    id: impl Into<ElementId>,
    items: Vec<TabItem>,
    selected: usize,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> TabStrip {
    TabStrip {
        id: id.into(),
        items,
        selected,
        tokens: *tokens,
        metrics: *metrics,
        underline: true,
        on_select: None,
    }
}

impl TabStrip {
    pub fn underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let TabStrip {
            id,
            items,
            selected,
            tokens,
            metrics,
            underline,
            on_select,
        } = self;
        let len = items.len();
        let mut row = h_flex()
            .id(id.clone())
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xxs))
            .px(px(metrics.spacing.xs))
            .bg(color_rgba(tokens.surface_subtle))
            .border_b_1()
            .border_color(color_rgba(tokens.border_subtle))
            .overflow_x_scroll();

        for (index, item) in items.iter().enumerate() {
            let tab_id = child_id(&id, format!("tab-{index}"));
            let tab_enabled = !item.disabled;
            let focus = window
                .use_keyed_state(tab_id.clone(), cx, move |_, cx| {
                    cx.focus_handle().tab_stop(tab_enabled)
                })
                .read(cx)
                .clone();
            let active = index == selected;
            let enabled = tab_enabled;
            let padding = metrics.controls.tab_padding();
            let height = metrics.controls.tab_height();
            let underline_color = if active {
                tokens.accent
            } else {
                tokens.surface_subtle.with_alpha(0.0)
            };
            let fg = if !enabled {
                tokens.disabled_color
            } else if active {
                tokens.accent_ink
            } else {
                tokens.ink_muted
            };
            let mut tab = h_flex()
                .id(tab_id)
                .key_context("AeroTab")
                .track_focus(&focus)
                .flex_none()
                .h(px(height))
                .px(px(padding.left))
                .gap(px(metrics.controls.tab_icon_gap()))
                .font_family(SANS_FAMILY)
                .font_weight(if active && underline {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_size(px(metrics.typography.px(TextRole::Tab)))
                .text_color(color_rgba(fg))
                .whitespace_nowrap()
                .border_b_2()
                .border_color(color_rgba(underline_color))
                .rounded(px(if underline { 0.0 } else { tokens.radii.sm }));
            if !underline && active {
                tab = tab.bg(color_rgba(tokens.surface));
            }
            let focus_color = color_rgba(tokens.accent);
            let ring_tokens = tokens;
            tab = tab.focus_visible(move |style| {
                style
                    .border_color(focus_color)
                    .rounded(px(ring_tokens.radii.xs))
                    .shadow(focus_ring_shadows(&ring_tokens))
            });
            if let Some(text) = item.tooltip.clone().or_else(|| Some(item.label.clone())) {
                tab = tab.tooltip(move |window, cx| {
                    Tooltip::new(text.clone()).build(window, cx)
                });
            }
            if enabled {
                let hover_bg = color_rgba(tokens.hover);
                tab = tab.cursor_pointer().hover(move |style| {
                    style.bg(hover_bg).text_color(color_rgba(tokens.ink))
                });
                let select = on_select.clone();
                tab = tab
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &select {
                            handler(index, window, cx);
                        }
                    });
                let keys = on_select.clone();
                tab = tab.on_key_down(move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if (key == "enter" || key == "space")
                        && !event.keystroke.modifiers.modified()
                    {
                        if let Some(handler) = &keys {
                            handler(index, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if let Some(next) = navigate_selection(Some(index), key, len, false)
                        && next != index
                        && let Some(handler) = &keys
                    {
                        handler(next, window, cx);
                        cx.stop_propagation();
                    }
                });
            }
            tab = tab.role(gpui::Role::Tab).aria_label(item.label.clone());
            if active {
                tab = tab.aria_toggled(gpui::Toggled::True);
            }
            row = row.child(tab.child(div().min_w_0().truncate().child(item.label.clone())));
        }
        row
    }
}

/// One popup/context menu row. Labels grow/shrink with the menu width, ellipsize
/// and always carry a tooltip.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    icon_spec: Option<IconSpec>,
    shortcut: Option<SharedString>,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_click: Option<ActionHandler>,
}

pub fn menu_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> MenuItem {
    MenuItem {
        id: id.into(),
        label: label.into(),
        icon: None,
        icon_spec: None,
        shortcut: None,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_click: None,
    }
}

impl MenuItem {
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon_spec = None;
        self.icon = Some(icon.into());
        self
    }

    pub fn icon_spec(mut self, icon: IconSpec) -> Self {
        self.icon_spec = Some(icon);
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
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

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let MenuItem {
            id,
            label,
            icon,
            icon_spec,
            shortcut,
            disabled,
            tooltip,
            tokens,
            metrics,
            on_click,
        } = self;
        let tab_stop = !disabled;
        let focus = window
            .use_keyed_state(id.clone(), cx, move |_, cx| {
                cx.focus_handle().tab_stop(tab_stop)
            })
            .read(cx)
            .clone();
        let sizing = menu_item_sizing(&metrics);
        let state = ControlState::new().disabled(disabled);
        let fg = if disabled {
            tokens.disabled_color
        } else {
            tokens.ink
        };
        let mut element = h_flex()
            .id(id)
            .key_context("AeroMenuItem")
            .track_focus(&focus)
            .w_full()
            .min_w_0()
            .h(px(sizing.height))
            .px(px(sizing.padding.left))
            .gap(px(sizing.gap))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(gpui::transparent_black())
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
            .text_color(color_rgba(fg));
        let focus_color = color_rgba(tokens.accent_ink);
        element = element.focus_visible(move |style| {
            style
                .border_1()
                .border_color(focus_color)
                .bg(color_rgba(tokens.accent_soft))
                .text_color(color_rgba(tokens.accent_ink))
        });
        if let Some(text) = tooltip.or_else(|| Some(label.clone())) {
            element = element.tooltip(move |window, cx| {
                Tooltip::new(text.clone()).build(window, cx)
            });
        }
        if state.interactive() {
            let hover_bg = color_rgba(tokens.accent_soft);
            let hover_fg = color_rgba(tokens.accent_ink);
            element = element
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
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
        if let Some(spec) = icon_spec {
            element = element.child(render_icon(&spec, sizing.icon_size, fg));
        } else if let Some(icon) = icon {
            element = element.child(render_icon(
                &IconSpec::glyph(icon.to_string()),
                sizing.icon_size,
                fg,
            ));
        }
        element = element.child(div().flex_1().min_w_0().truncate().child(label));
        if let Some(shortcut) = shortcut {
            element = element.child(
                div()
                    .flex_none()
                    .font_family(SANS_FAMILY)
                    .text_size(px(metrics.typography.px(TextRole::Caption)))
                    .text_color(color_rgba(tokens.ink_subtle))
                    .child(shortcut),
            );
        }
        element.role(gpui::Role::Button)
    }
}

/// Menu section heading; caller supplies localized text.
pub fn menu_label(
    label: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let padding = metrics.controls.menu_label_padding();
    let label: SharedString = label.into();
    h_flex()
        .w_full()
        .min_h(px(metrics.controls.menu_label_height()))
        .px(px(padding.left))
        .font_family(SANS_FAMILY)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(metrics.typography.px(TextRole::Label)))
        .text_color(color_rgba(tokens.ink_subtle))
        .child(div().min_w_0().truncate().child(label))
}

/// Menu separator rule.
pub fn menu_separator(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let thickness = (metrics.spacing.xxs * 0.5).max(1.0);
    div()
        .w_full()
        .my(px(metrics.spacing.xs))
        .h(px(thickness))
        .bg(color_rgba(tokens.border_subtle))
}

/// One breadcrumb segment (label + optional action).
#[derive(Clone)]
pub struct BreadcrumbItem {
    pub label: SharedString,
    pub disabled: bool,
    pub tooltip: Option<SharedString>,
    pub on_click: Option<ActionHandler>,
}

impl BreadcrumbItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            tooltip: None,
            on_click: None,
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

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

/// Wrapping breadcrumb trail; the last item is styled as current.
#[derive(IntoElement)]
pub struct Breadcrumb {
    id: ElementId,
    items: Vec<BreadcrumbItem>,
    separator: SharedString,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
}

pub fn breadcrumb(
    id: impl Into<ElementId>,
    items: Vec<BreadcrumbItem>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Breadcrumb {
    Breadcrumb {
        id: id.into(),
        items,
        separator: "›".into(),
        tokens: *tokens,
        metrics: *metrics,
    }
}

impl Breadcrumb {
    pub fn separator(mut self, separator: impl Into<SharedString>) -> Self {
        self.separator = separator.into();
        self
    }
}

impl RenderOnce for Breadcrumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Breadcrumb {
            id,
            items,
            separator,
            tokens,
            metrics,
        } = self;
        let len = items.len();
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(metrics.spacing.xs));
        for (index, item) in items.into_iter().enumerate() {
            let crumb_id = child_id(&id, format!("item-{index}"));
            let clickable = item.on_click.is_some() && !item.disabled;
            let focus = window
                .use_keyed_state(crumb_id.clone(), cx, move |_, cx| {
                    cx.focus_handle().tab_stop(clickable)
                })
                .read(cx)
                .clone();
            if index > 0 {
                row = row.child(
                    div()
                        .flex_none()
                        .font_family(SANS_FAMILY)
                        .text_size(px(metrics.typography.px(TextRole::Body)))
                        .text_color(color_rgba(tokens.ink_subtle))
                        .child(separator.clone()),
                );
            }
            let last = index + 1 == len;
            let fg = if item.disabled {
                tokens.disabled_color
            } else if last {
                tokens.ink
            } else {
                tokens.ink_muted
            };
            let mut crumb = h_flex()
                .id(crumb_id)
                .key_context("AeroBreadcrumb")
                .track_focus(&focus)
                .min_w_0()
                .px(px(metrics.spacing.xs))
                .py(px(metrics.spacing.xxs))
                .rounded(px(tokens.radii.xs))
                .border_1()
                .border_color(gpui::transparent_black())
                .font_family(SANS_FAMILY)
                .font_weight(if last {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .text_color(color_rgba(fg));
            if let Some(text) = item.tooltip.or_else(|| Some(item.label.clone())) {
                crumb = crumb.tooltip(move |window, cx| {
                    Tooltip::new(text.clone()).build(window, cx)
                });
            }
            if clickable {
                let focus_color = color_rgba(tokens.accent);
                crumb = crumb
                    .cursor_pointer()
                    .focus_visible(move |style| {
                        style.border_1().border_color(focus_color)
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    });
                if let Some(handler) = item.on_click.clone() {
                    crumb = crumb.on_click(move |_, window, cx| handler(window, cx));
                }
                if let Some(handler) = item.on_click {
                    crumb = crumb.on_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if (key == "enter" || key == "space")
                            && !event.keystroke.modifiers.modified()
                        {
                            handler(window, cx);
                            cx.stop_propagation();
                        }
                    });
                }
            }
            row = row.child(
                crumb.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(item.label),
                ),
            );
        }
        row
    }
}

/// Disclosure/accordion panel. Compose multiple instances with
/// [`crate::widgets::AccordionState`] for single-open accordion behavior.
#[derive(IntoElement)]
pub struct Collapsible {
    id: ElementId,
    title: SharedString,
    open: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    tokens: ThemeTokens,
    metrics: LayoutMetrics,
    on_toggle: Option<ValueHandler<bool>>,
    body: Option<AnyElement>,
}

pub fn collapsible(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    open: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Collapsible {
    Collapsible {
        id: id.into(),
        title: title.into(),
        open,
        disabled: false,
        tooltip: None,
        tokens: *tokens,
        metrics: *metrics,
        on_toggle: None,
        body: None,
    }
}

impl Collapsible {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }
}

impl RenderOnce for Collapsible {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Collapsible {
            id,
            title,
            open,
            disabled,
            tooltip,
            tokens,
            metrics,
            on_toggle,
            body,
        } = self;
        let tab_stop = !disabled;
        let focus = window
            .use_keyed_state(id.clone(), cx, move |_, cx| {
                cx.focus_handle().tab_stop(tab_stop)
            })
            .read(cx)
            .clone();
        let state = ControlState::new().disabled(disabled);
        let row_height = metrics.controls.menu_item_height();
        let mut header = h_flex()
            .id(id)
            .key_context("AeroCollapsible")
            .track_focus(&focus)
            .w_full()
            .min_w_0()
            .min_h(px(row_height))
            .px(px(metrics.spacing.md))
            .gap(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(color_rgba(tokens.border_subtle))
            .bg(color_rgba(tokens.surface))
            .font_family(SANS_FAMILY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(metrics.typography.px(TextRole::Label)))
            .text_color(color_rgba(if disabled {
                tokens.disabled_color
            } else {
                tokens.ink
            }));
        let focus_color = color_rgba(tokens.accent);
        header = header.focus_visible(move |style| {
            style.border_1().border_color(focus_color)
        });
        if let Some(text) = tooltip.or_else(|| Some(title.clone())) {
            header = header.tooltip(move |window, cx| {
                Tooltip::new(text.clone()).build(window, cx)
            });
        }
        if state.interactive() {
            let hover_bg = color_rgba(tokens.hover);
            header = header
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_mouse_down(MouseButton::Left, |_, window, _| {
                    window.prevent_default()
                });
            let click = on_toggle.clone();
            header = header.on_click(move |_, window, cx| {
                if let Some(handler) = &click {
                    handler(!open, window, cx);
                }
            });
            let keys = on_toggle;
            header = header.on_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if (key == "enter" || key == "space")
                    && !event.keystroke.modifiers.modified()
                    && let Some(handler) = &keys
                {
                    handler(!open, window, cx);
                    cx.stop_propagation();
                }
            });
        }
        header = header
            .child(
                div()
                    .flex_none()
                    .font_family(SANS_FAMILY)
                    .text_size(px(metrics.typography.px(TextRole::Body)))
                    .child(if open { "▾" } else { "▸" }),
            )
            .child(div().flex_1().min_w_0().truncate().child(title));

        let mut root = v_flex().w_full().min_w_0().gap(px(metrics.spacing.xs)).child(header);
        if open && let Some(body) = body {
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .p(px(metrics.spacing.md))
                    .child(body),
            );
        }
        root
    }
}

/// Re-export helper so callers can build custom menu/context-menu panels.
pub fn popup_menu_surface(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    let padding = metrics.controls.popover_padding();
    v_flex()
        .min_w(px(menu_min_width(metrics)))
        .p(px(padding.left))
        .rounded(px(metrics.radii.md))
        .border_1()
        .border_color(color_rgba(tokens.border))
        .bg(color_rgba(tokens.surface))
        .shadow(aero_box_shadows(tokens.shadow_popover))
        .gap(px(metrics.spacing.xxs))
}

/// Menu dropdown/context-menu surface (same Aero popover tokens as menus).
pub fn menu_panel(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    popup_menu_surface(tokens, metrics)
}
