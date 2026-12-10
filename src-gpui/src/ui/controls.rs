use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, Styled, Window, div, px,
};

use crate::app::theme::{GraphiteTheme, scale_px};
use crate::ui::icons::{IconKind, render_icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Sm,
    Md,
}

pub fn icon_button(
    id: impl Into<SharedString>,
    icon: AnyElement,
    active: bool,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> Stateful<Div> {
    let id_str: SharedString = id.into();
    div()
        .id(id_str)
        .w(scale_px(28.0, ui_scale))
        .h(scale_px(28.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(if active {
            theme.accent
        } else {
            gpui::transparent_black()
        })
        .bg(if active {
            theme.accent_subtle
        } else {
            gpui::transparent_black()
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| {
            s.bg(if active {
                theme.accent_subtle
            } else {
                theme.bg_subtle
            })
        })
        .child(icon)
}

pub fn action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> Stateful<Div> {
    let id_str: SharedString = id.into();
    let label_str: SharedString = label.into();
    let (bg, hover_bg, border, text) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.accent,
            theme.accent_contrast,
        ),
        ButtonVariant::Secondary => (
            theme.bg_elevated,
            theme.bg_subtle,
            theme.border_strong,
            theme.text_primary,
        ),
        ButtonVariant::Ghost => (
            gpui::transparent_black(),
            theme.bg_subtle,
            gpui::transparent_black(),
            theme.text_secondary,
        ),
        ButtonVariant::Danger => (
            theme.status_error_bg,
            theme.accent,
            theme.accent,
            theme.status_error,
        ),
    };

    let (h, px_pad, font_sz) = match size {
        ButtonSize::Sm => (
            scale_px(28.0, ui_scale),
            scale_px(10.0, ui_scale),
            scale_px(12.0, ui_scale),
        ),
        ButtonSize::Md => (
            scale_px(32.0, ui_scale),
            scale_px(14.0, ui_scale),
            scale_px(13.0, ui_scale),
        ),
    };

    let mut el = div()
        .id(id_str)
        .h(h)
        .px(px_pad)
        .flex()
        .items_center()
        .justify_center()
        .gap(scale_px(6.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(text)
        .text_size(font_sz)
        .child(label_str);

    if disabled {
        el = el.opacity(0.45);
    } else {
        el = el.cursor_pointer().hover(move |s| s.bg(hover_bg));
    }
    el
}

pub fn switch_control(
    id: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> Stateful<Div> {
    let id_str: SharedString = id.into();
    let track_bg = if checked {
        theme.accent
    } else {
        theme.bg_subtle
    };
    let track_border = if checked {
        theme.accent
    } else {
        theme.border_strong
    };

    let mut track = div()
        .id(id_str)
        .w(scale_px(36.0, ui_scale))
        .h(scale_px(20.0, ui_scale))
        .rounded(px(999.0))
        .border_1()
        .border_color(track_border)
        .bg(track_bg)
        .p(px(2.0))
        .flex()
        .items_center()
        .when(checked, |this| this.justify_end())
        .when(!checked, |this| this.justify_start())
        .child(
            div()
                .w(scale_px(14.0, ui_scale))
                .h(scale_px(14.0, ui_scale))
                .rounded(px(999.0))
                .bg(theme.text_primary),
        );

    if disabled {
        track = track.opacity(0.45);
    } else {
        track = track.cursor_pointer();
    }
    track
}

pub fn loading_state(label: &str, theme: &GraphiteTheme, ui_scale: u32) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(scale_px(10.0, ui_scale))
        .text_color(theme.text_secondary)
        .text_size(scale_px(13.0, ui_scale))
        .child(label.to_string())
        .into_any_element()
}

pub fn error_banner(
    title: &str,
    message: &str,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> AnyElement {
    div()
        .p(scale_px(14.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(theme.accent)
        .bg(theme.status_error_bg)
        .flex()
        .flex_col()
        .gap(scale_px(6.0, ui_scale))
        .child(
            div()
                .text_color(theme.text_primary)
                .text_size(scale_px(14.0, ui_scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_color(theme.text_secondary)
                .text_size(scale_px(12.5, ui_scale))
                .child(message.to_string()),
        )
        .into_any_element()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastTone {
    #[default]
    Info,
    Success,
    Error,
}

pub fn toast_pill(
    message: &str,
    tone: ToastTone,
    theme: &GraphiteTheme,
    ui_scale: u32,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (border, icon_kind, icon_color) = match tone {
        ToastTone::Info => (theme.border_strong, IconKind::Info, theme.text_secondary),
        ToastTone::Success => (theme.status_success, IconKind::Check, theme.status_success),
        ToastTone::Error => (theme.status_error, IconKind::Alert, theme.status_error),
    };
    div()
        .px(scale_px(12.0, ui_scale))
        .py(scale_px(8.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(border)
        .bg(theme.bg_elevated)
        .flex()
        .items_center()
        .gap(scale_px(8.0, ui_scale))
        .text_color(theme.text_primary)
        .text_size(scale_px(12.0, ui_scale))
        .child(render_icon(icon_kind, scale_px(14.0, ui_scale), icon_color))
        .child(
            div()
                .max_w(scale_px(420.0, ui_scale))
                .child(message.to_string()),
        )
        .child(
            div()
                .id("toast-dismiss-btn")
                .w(scale_px(20.0, ui_scale))
                .h(scale_px(20.0, ui_scale))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_subtle))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    on_dismiss(window, cx);
                })
                .child(render_icon(
                    IconKind::Close,
                    scale_px(11.0, ui_scale),
                    theme.text_muted,
                )),
        )
        .into_any_element()
}
