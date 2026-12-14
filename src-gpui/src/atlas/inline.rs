use gpui::prelude::FluentBuilder;
use gpui::{
    App, Bounds, ElementInputHandler, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, SharedString, Styled, StyledText, Window, canvas, div, fill, point,
    px, size,
};

use super::workspace::AtlasWorkspace;
use crate::app::theme::GraphiteTheme;

/// One layout for display, hit testing, selection and native text input.
#[derive(IntoElement)]
pub struct ResourceLabel {
    pub owner: Entity<AtlasWorkspace>,
    pub identity: String,
    pub field: String,
    pub value: String,
    pub placeholder: String,
    pub rail: bool,
    pub multiline: bool,
}

impl RenderOnce for ResourceLabel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        let ws = self.owner.read(cx);
        let input = ws.inline_edit_input.clone();
        let editing = ws.inline_edit.as_ref().is_some_and(|e| {
            e.identity == self.identity && e.field == self.field && e.rail == self.rail
        });
        let error = editing.then(|| ws.edit_error.clone()).flatten();
        let text = if editing {
            input.read(cx).text()
        } else {
            &self.value
        };
        let empty = text.is_empty();
        let shown = if empty {
            self.placeholder.as_str()
        } else {
            text
        };
        let styled = StyledText::new(if shown.is_empty() { "\u{200b}" } else { shown }.to_owned());
        let layout = styled.layout().clone();
        let hit = layout.clone();
        let drag = layout.clone();
        let focus = input.read(cx).focus_handle.clone();
        let owner = self.owner.clone();
        let commit = self.owner.clone();
        let down = input.clone();
        let keys = input.clone();
        let motion = input.clone();
        let multiline = self.multiline;
        let rail = self.rail;
        let label = div()
            .id(SharedString::from(format!(
                "resource-label-{}-{}-{}",
                self.identity, self.field, rail
            )))
            .relative()
            .min_w_0()
            .w_full()
            .cursor(if rail && !editing {
                gpui::CursorStyle::PointingHand
            } else {
                gpui::CursorStyle::IBeam
            })
            .when(empty, |s| s.text_color(theme.text_muted))
            .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                if rail && !editing && ev.click_count < 2 {
                    return;
                }
                cx.stop_propagation();
                let offset = hit.index_for_position(ev.position).unwrap_or_else(|i| i);
                if !editing {
                    let started = owner.update(cx, |ws, cx| {
                        ws.begin_inline_edit(
                            &self.identity,
                            &self.field,
                            &self.value,
                            multiline,
                            window,
                            cx,
                        );
                        if let Some(edit) = ws.inline_edit.as_mut()
                            && edit.identity == self.identity
                            && edit.field == self.field
                        {
                            edit.rail = rail;
                            return true;
                        }
                        false
                    });
                    if !started {
                        return;
                    }
                }
                window.focus(&down.read(cx).focus_handle.clone(), cx);
                down.update(cx, |input, cx| {
                    if ev.click_count >= 3 || (rail && !editing) {
                        input.select_all(cx);
                    } else if ev.click_count == 2 {
                        let word = crate::typeset::editor::word_range_at(input.text(), offset);
                        input.select_offset(word.start, false, cx);
                        input.select_offset(word.end, true, cx);
                    } else {
                        input.select_offset(offset, editing && ev.modifiers.shift, cx);
                    }
                });
            })
            .when(editing, |s| {
                s.track_focus(&focus)
                    .key_context("TextInput")
                    .on_mouse_move(move |ev, window, cx| {
                        if ev.pressed_button == Some(MouseButton::Left)
                            && motion.read(cx).focus_handle.is_focused(window)
                        {
                            let offset = drag.index_for_position(ev.position).unwrap_or_else(|i| i);
                            motion.update(cx, |input, cx| input.select_offset(offset, true, cx));
                        }
                    })
                    .on_mouse_down_out(move |_, _, cx| {
                        if commit.update(cx, |ws, cx| {
                            ws.save_resource_edit(cx);
                            ws.inline_edit.is_some()
                        }) {
                            cx.stop_propagation();
                        }
                    })
                    .on_key_down(move |ev, window, cx| {
                        let key = ev.keystroke.key.as_str();
                        if keys.read(cx).has_marked_text() {
                            return;
                        }
                        if key == "escape" {
                            self.owner.update(cx, |ws, cx| ws.cancel_inline_edit(cx));
                        } else if (key == "enter" && (!multiline || ev.keystroke.modifiers.control))
                            || (ev.keystroke.modifiers.control && key == "s")
                        {
                            self.owner.update(cx, |ws, cx| ws.save_resource_edit(cx));
                        } else {
                            keys.update(cx, |input, cx| {
                                input.handle_rendered_key_down(ev, window, cx)
                            });
                            if !ev.keystroke.modifiers.control
                                && ev.keystroke.key_char.is_some()
                                && key != "enter"
                            {
                                return;
                            }
                        }
                        cx.stop_propagation();
                    })
            })
            .child(styled)
            .when(editing, |s| {
                s.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            if !focus.is_focused(window) {
                                return;
                            }
                            window.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, input.clone()),
                                cx,
                            );
                            let state = input.read(cx);
                            let range = state.selection_utf8();
                            let height = layout.line_height().max(px(1.));
                            if !range.is_empty()
                                && let (Some(start), Some(end)) = (
                                    layout.position_for_index(range.start),
                                    layout.position_for_index(range.end),
                                )
                            {
                                let mut y = start.y;
                                while y <= end.y {
                                    let left = if y == start.y { start.x } else { bounds.left() };
                                    let right = if y + height > end.y {
                                        end.x
                                    } else {
                                        bounds.right()
                                    };
                                    window.paint_quad(fill(
                                        Bounds {
                                            origin: point(left, y),
                                            size: size((right - left).max(px(1.)), height),
                                        },
                                        theme.accent.opacity(0.25),
                                    ));
                                    y += height;
                                }
                            }
                            if let Some(origin) = layout.position_for_index(state.cursor_offset()) {
                                window.paint_quad(fill(
                                    Bounds {
                                        origin,
                                        size: size(px(1.), height),
                                    },
                                    theme.accent,
                                ));
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            });
        div()
            .min_w_0()
            .w_full()
            .child(label)
            .when_some(error, |s, msg| {
                s.child(
                    div()
                        .text_color(theme.status_error)
                        .text_size(px(11.))
                        .child(msg),
                )
            })
    }
}
