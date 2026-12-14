use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, Window,
    WindowControlArea, div, px,
};

use crate::app::theme::{CHROME_HEIGHT_PX, GraphiteTheme, scale_px};
use crate::ui::brand::{render_graffiti_icon, render_ink_icon, render_trace_icon};
use crate::ui::icons::{IconKind, render_icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Atlas,
    Typeset,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveIndicatorState {
    Saving,
    Saved,
    Error,
    Conflict,
}

pub struct ChromeProps {
    pub active_workspace: Workspace,
    pub previous_workspace: Workspace,
    pub rail_open: Option<bool>,
    pub save_state: Option<SaveIndicatorState>,
    pub show_palette_button: bool,
    pub ui_scale: u32,
    pub top_bar_actions: Vec<AnyElement>,
}

pub fn render_window_chrome(
    props: ChromeProps,
    window: &Window,
    theme: &GraphiteTheme,
    on_select_workspace: impl Fn(Workspace, &mut Window, &mut gpui::App) + 'static + Clone,
    on_toggle_rail: Option<Box<dyn Fn(&mut Window, &mut gpui::App)>>,
    on_open_palette: Option<Box<dyn Fn(&mut Window, &mut gpui::App)>>,
    on_retry_save: Option<Box<dyn Fn(&mut Window, &mut gpui::App)>>,
    on_close_window: Option<Box<dyn Fn(&mut Window, &mut gpui::App)>>,
) -> AnyElement {
    let h = scale_px(CHROME_HEIGHT_PX, props.ui_scale);
    let is_maximized = window.is_maximized();

    let nav_btn = |id: &'static str, target: Workspace| {
        let active = props.active_workspace == target;
        let on_select = on_select_workspace.clone();
        let label = match target {
            Workspace::Atlas => "Trace",
            Workspace::Typeset => "Ink",
            Workspace::Settings => "Graffiti",
        };
        let icon = match target {
            Workspace::Atlas => Some(render_trace_icon(scale_px(14.0, props.ui_scale))),
            Workspace::Typeset => Some(render_ink_icon(scale_px(14.0, props.ui_scale))),
            Workspace::Settings => None,
        };
        div()
            .id(id)
            .h(scale_px(24.0, props.ui_scale))
            .px(scale_px(8.0, props.ui_scale))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .gap(scale_px(5.0, props.ui_scale))
            .cursor_pointer()
            .when(active, |el| {
                el.bg(theme.bg_subtle).text_color(theme.text_primary)
            })
            .when(!active, |el| {
                el.text_color(theme.text_secondary)
                    .hover(|s| s.bg(theme.bg_subtle).text_color(theme.text_primary))
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                on_select(target, window, cx);
            })
            .text_size(scale_px(11.5, props.ui_scale))
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .when_some(icon, |el, ic| el.child(ic))
            .child(label)
    };

    let settings_active = props.active_workspace == Workspace::Settings;
    let on_select_settings = on_select_workspace.clone();
    let target_from_settings = if settings_active {
        props.previous_workspace
    } else {
        Workspace::Settings
    };

    let left_group = div()
        .flex()
        .items_center()
        .gap(scale_px(6.0, props.ui_scale))
        .pl(scale_px(8.0, props.ui_scale))
        .when_some(on_toggle_rail, |el, cb| {
            let rail_is_open = props.rail_open.unwrap_or(false);
            el.child(
                div()
                    .id("chrome-rail-toggle")
                    .w(scale_px(24.0, props.ui_scale))
                    .h(scale_px(24.0, props.ui_scale))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(rail_is_open, |b| b.bg(theme.bg_elevated))
                    .hover(|s| s.bg(theme.bg_subtle))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| cb(window, cx))
                    .child(render_icon(
                        IconKind::Rail,
                        scale_px(14.0, props.ui_scale),
                        if rail_is_open {
                            theme.text_primary
                        } else {
                            theme.text_secondary
                        },
                    )),
            )
        })
        .child(render_graffiti_icon(scale_px(21.0, props.ui_scale)))
        .child(nav_btn("nav-atlas", Workspace::Atlas))
        .child(nav_btn("nav-typeset", Workspace::Typeset))
        .child(
            div()
                .id("nav-settings")
                .w(scale_px(24.0, props.ui_scale))
                .h(scale_px(24.0, props.ui_scale))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(settings_active, |b| b.bg(theme.bg_elevated))
                .hover(|s| s.bg(theme.bg_subtle))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    on_select_settings(target_from_settings, window, cx);
                })
                .child(render_icon(
                    IconKind::Settings,
                    scale_px(14.0, props.ui_scale),
                    if settings_active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    },
                )),
        )
        .children(props.top_bar_actions);

    let drag_region = div()
        .id("chrome-drag-region")
        .flex_1()
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |ev, window, _cx| {
            if ev.click_count >= 2 {
                window.zoom_window();
            }
        });

    let right_group = div()
        .flex()
        .items_center()
        .gap(scale_px(4.0, props.ui_scale))
        .h_full()
        .when_some(props.save_state, |el, state| {
            let retryable = on_retry_save.is_some();
            let (label, color, dot_color) = match state {
                SaveIndicatorState::Error => (
                    if retryable {
                        "Save error · Retry"
                    } else {
                        "Save error"
                    },
                    theme.status_error,
                    theme.status_error,
                ),
                SaveIndicatorState::Conflict => (
                    "Resolve save conflict",
                    theme.status_error,
                    theme.status_error,
                ),
                SaveIndicatorState::Saving => {
                    ("Saving", theme.text_secondary, theme.status_warning)
                }
                SaveIndicatorState::Saved => ("Saved", theme.text_muted, theme.status_success),
            };
            el.child(if let Some(cb) = on_retry_save {
                div()
                    .id("chrome-save-status")
                    .h(scale_px(24.0, props.ui_scale))
                    .px(scale_px(8.0, props.ui_scale))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(scale_px(5.0, props.ui_scale))
                    .cursor_pointer()
                    .text_size(scale_px(11.5, props.ui_scale))
                    .text_color(color)
                    .hover(|s| s.bg(theme.bg_subtle))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| cb(window, cx))
                    .child(
                        div()
                            .w(scale_px(6.0, props.ui_scale))
                            .h(scale_px(6.0, props.ui_scale))
                            .rounded(px(999.0))
                            .bg(dot_color),
                    )
                    .child(label)
            } else {
                div()
                    .id("chrome-save-status")
                    .h(scale_px(24.0, props.ui_scale))
                    .px(scale_px(8.0, props.ui_scale))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(scale_px(5.0, props.ui_scale))
                    .text_size(scale_px(11.5, props.ui_scale))
                    .text_color(color)
                    .child(
                        div()
                            .w(scale_px(6.0, props.ui_scale))
                            .h(scale_px(6.0, props.ui_scale))
                            .rounded(px(999.0))
                            .bg(dot_color),
                    )
                    .child(label)
            })
        })
        .when_some(
            if props.show_palette_button {
                on_open_palette
            } else {
                None
            },
            |el, cb| {
                el.child(
                    div()
                        .id("chrome-palette-btn")
                        .h(scale_px(24.0, props.ui_scale))
                        .px(scale_px(8.0, props.ui_scale))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_surface)
                        .flex()
                        .items_center()
                        .gap(scale_px(5.0, props.ui_scale))
                        .cursor_pointer()
                        .text_size(scale_px(11.5, props.ui_scale))
                        .text_color(theme.text_secondary)
                        .hover(|s| s.bg(theme.bg_subtle).text_color(theme.text_primary))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| cb(window, cx))
                        .child(render_icon(
                            IconKind::Search,
                            scale_px(12.0, props.ui_scale),
                            theme.text_secondary,
                        ))
                        .child("Ctrl+K"),
                )
            },
        )
        .child(
            div()
                .flex()
                .items_center()
                .h_full()
                .child(
                    div()
                        .id("win-cap-min")
                        .w(scale_px(38.0, props.ui_scale))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Min)
                        .hover(|s| s.bg(theme.bg_subtle))
                        .on_mouse_down(MouseButton::Left, |_, window, _cx| {
                            window.minimize_window();
                        })
                        .child(render_icon(
                            IconKind::Minimize,
                            scale_px(12.0, props.ui_scale),
                            theme.text_secondary,
                        )),
                )
                .child(
                    div()
                        .id("win-cap-max")
                        .w(scale_px(38.0, props.ui_scale))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Max)
                        .hover(|s| s.bg(theme.bg_subtle))
                        .on_mouse_down(MouseButton::Left, |_, window, _cx| {
                            window.zoom_window();
                        })
                        .child(render_icon(
                            if is_maximized {
                                IconKind::Restore
                            } else {
                                IconKind::Maximize
                            },
                            scale_px(12.0, props.ui_scale),
                            theme.text_secondary,
                        )),
                )
                .child(
                    div()
                        .id("win-cap-close")
                        .w(scale_px(38.0, props.ui_scale))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Close)
                        .hover(|s| s.bg(theme.status_error))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            if let Some(cb) = &on_close_window {
                                cb(window, cx);
                            } else {
                                window.remove_window();
                            }
                        })
                        .child(render_icon(
                            IconKind::Close,
                            scale_px(12.0, props.ui_scale),
                            theme.text_primary,
                        )),
                ),
        );

    div()
        .id("window-chrome")
        .w_full()
        .h(h)
        .bg(theme.bg_surface)
        .border_b_1()
        .border_color(theme.border_subtle)
        .flex()
        .items_center()
        .child(left_group)
        .child(drag_region)
        .child(right_group)
        .into_any_element()
}
