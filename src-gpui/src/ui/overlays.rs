use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px,
};

use crate::app::theme::{GraphiteTheme, scale_px};

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub shortcut: Option<String>,
}

/// Renders a modal backdrop + centered dialog surface.
pub fn modal_backdrop(
    id: impl Into<SharedString>,
    content: AnyElement,
    theme: &GraphiteTheme,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .absolute()
        .inset_0()
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.65))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(520.0))
                .max_w(px(620.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.border_strong)
                .bg(theme.bg_elevated)
                .p(px(16.0))
                .child(content),
        )
}

/// Renders a compact dropdown menu panel.
pub fn menu_panel(
    id: impl Into<SharedString>,
    items: Vec<AnyElement>,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .min_w(scale_px(200.0, ui_scale))
        .p(scale_px(4.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.bg_elevated)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children(items)
}

pub fn menu_row(
    id: impl Into<SharedString>,
    label: &str,
    shortcut: Option<&str>,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px(scale_px(10.0, ui_scale))
        .py(scale_px(6.0, ui_scale))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(scale_px(12.0, ui_scale))
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_subtle))
        .child(
            div()
                .text_color(theme.text_primary)
                .text_size(scale_px(12.5, ui_scale))
                .child(label.to_string()),
        )
        .when_some(shortcut, |el, sc| {
            el.child(
                div()
                    .text_color(theme.text_muted)
                    .text_size(scale_px(11.0, ui_scale))
                    .child(sc.to_string()),
            )
        })
}
