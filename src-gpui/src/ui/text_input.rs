use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Entity, EntityInputHandler, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, SharedString, Styled, UTF16Selection, Window, div, px,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::app::theme::{GraphiteTheme, current_ui_scale, scale_px};
use crate::typeset::document_model::{PlatformUtf16, VisibleByte};

const MAX_UNDO_HISTORY: usize = 100;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct EditSnapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

/// Shared single/multi-line text input entity with grapheme navigation,
/// selection, clipboard, undo/redo, IME composition, and UTF-8/UTF-16 mapping.
pub struct TextInput {
    pub focus_handle: FocusHandle,
    pub placeholder: SharedString,
    text: String,
    cursor: usize,
    anchor: usize,
    marked_range: Option<Range<usize>>,
    composition_commit_pending: bool,
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
    pub multiline: bool,
    pub on_submit: Option<Box<dyn Fn(&str, &mut Window, &mut Context<Self>)>>,
    pub on_change: Option<Box<dyn Fn(&str, &mut Window, &mut Context<Self>)>>,
    pub on_history: Option<Box<dyn Fn(bool, &mut Window, &mut Context<Self>)>>,
}

pub(crate) fn word_delete_range(text: &str, caret: usize, forward: bool) -> (usize, usize) {
    // Skip horizontal whitespace, then consume one Unicode word or punctuation
    // unit. Never jump over a line break to reach a word on another line.
    let mut count = 0;
    let mut consume = |part: &str| {
        if part.contains(['\r', '\n']) {
            return false;
        }
        count += part.len();
        part.chars().all(char::is_whitespace)
    };
    if forward {
        for part in text[caret..].split_word_bounds() {
            if !consume(part) {
                break;
            }
        }
        (caret, caret + count)
    } else {
        for part in text[..caret].split_word_bounds().rev() {
            if !consume(part) {
                break;
            }
        }
        (caret - count, caret)
    }
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            placeholder: placeholder.into(),
            text: String::new(),
            cursor: 0,
            anchor: 0,
            marked_range: None,
            composition_commit_pending: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            multiline: false,
            on_submit: None,
            on_change: None,
            on_history: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.text = value.into();
        let len = self.text.len();
        self.cursor = len;
        self.anchor = len;
        self.marked_range = None;
        self.composition_commit_pending = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        cx.notify();
    }

    pub fn selection_utf8(&self) -> Range<usize> {
        let start = self.anchor.min(self.cursor).min(self.text.len());
        let end = self.anchor.max(self.cursor).min(self.text.len());
        start..end
    }

    pub fn selected_text(&self) -> &str {
        let range = self.selection_utf8();
        &self.text[range]
    }

    pub fn cursor_offset(&self) -> usize {
        self.cursor
    }

    pub fn has_marked_text(&self) -> bool {
        self.marked_range.is_some()
    }

    pub fn take_composition_commit(&mut self) -> bool {
        std::mem::take(&mut self.composition_commit_pending)
    }

    pub fn select_offset(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        self.cursor = offset;
        if !extend {
            self.anchor = offset;
        }
        cx.notify();
    }

    pub fn set_selection_offsets(&mut self, anchor: usize, cursor: usize, cx: &mut Context<Self>) {
        self.anchor = snap_char_boundary(&self.text, anchor);
        self.cursor = snap_char_boundary(&self.text, cursor);
        cx.notify();
    }

    fn push_undo(&mut self) {
        if self.on_history.is_some() {
            return;
        }
        self.undo_stack.push(EditSnapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        while self.undo_stack.len() > 1
            && (self.undo_stack.len() > MAX_UNDO_HISTORY
                || self
                    .undo_stack
                    .iter()
                    .map(|snapshot| snapshot.text.len())
                    .sum::<usize>()
                    > MAX_HISTORY_BYTES)
        {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(EditSnapshot {
                text: self.text.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.text = prev.text;
            self.cursor = prev.cursor.min(self.text.len());
            self.anchor = prev.anchor.min(self.text.len());
            self.marked_range = None;
            self.emit_change(window, cx);
            cx.notify();
        }
    }

    pub fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(EditSnapshot {
                text: self.text.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.text = next.text;
            self.cursor = next.cursor.min(self.text.len());
            self.anchor = next.anchor.min(self.text.len());
            self.marked_range = None;
            self.emit_change(window, cx);
            cx.notify();
        }
    }

    fn emit_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = self.on_change.take() {
            cb(&self.text, window, cx);
            self.on_change = Some(cb);
        }
    }

    fn prev_grapheme_boundary(&self, idx: usize) -> usize {
        let clamped = idx.min(self.text.len());
        self.text[..clamped]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_grapheme_boundary(&self, idx: usize) -> usize {
        let clamped = idx.min(self.text.len());
        self.text[clamped..]
            .grapheme_indices(true)
            .nth(1)
            .map(|(i, _)| clamped + i)
            .unwrap_or(self.text.len())
    }

    pub fn move_left(&mut self, extend: bool, cx: &mut Context<Self>) {
        let next = if !extend && self.cursor != self.anchor {
            self.selection_utf8().start
        } else {
            self.prev_grapheme_boundary(self.cursor)
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
        cx.notify();
    }

    pub fn move_right(&mut self, extend: bool, cx: &mut Context<Self>) {
        let next = if !extend && self.cursor != self.anchor {
            self.selection_utf8().end
        } else {
            self.next_grapheme_boundary(self.cursor)
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.cursor = self.text.len();
        cx.notify();
    }

    pub fn backspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_utf8();
        if !range.is_empty() {
            self.replace_utf8_range(range, "", window, cx);
        } else if self.cursor > 0 {
            let prev = self.prev_grapheme_boundary(self.cursor);
            self.replace_utf8_range(prev..self.cursor, "", window, cx);
        }
    }

    pub fn delete_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_utf8();
        if !range.is_empty() {
            self.replace_utf8_range(range, "", window, cx);
        } else if self.cursor < self.text.len() {
            let next = self.next_grapheme_boundary(self.cursor);
            self.replace_utf8_range(self.cursor..next, "", window, cx);
        }
    }

    fn replace_utf8_range(
        &mut self,
        range: Range<usize>,
        replacement: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_undo();
        let start = range.start.min(self.text.len());
        let end = range.end.min(self.text.len()).max(start);
        self.text.replace_range(start..end, replacement);
        let new_pos = start + replacement.len();
        self.cursor = new_pos;
        self.anchor = new_pos;
        self.marked_range = None;
        self.emit_change(window, cx);
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_key_down(event, window, cx, true);
    }

    pub fn handle_rendered_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_key_down(event, window, cx, false);
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(callback) = self.on_submit.take() {
            callback(&self.text, window, cx);
            self.on_submit = Some(callback);
        }
    }

    fn edit_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
        accept_key_char: bool,
    ) {
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        if mods.control {
            match key {
                "backspace" | "delete" => {
                    let mut range = self.selection_utf8();
                    if range.is_empty() {
                        let (start, end) =
                            word_delete_range(&self.text, self.cursor, key == "delete");
                        range = start..end;
                    }
                    if !range.is_empty() {
                        self.replace_utf8_range(range, "", window, cx);
                    }
                    return;
                }
                "a" => {
                    self.select_all(cx);
                    return;
                }
                "c" => {
                    let sel = self.selected_text().to_string();
                    if !sel.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(sel));
                    }
                    return;
                }
                "x" => {
                    let sel = self.selected_text().to_string();
                    if !sel.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(sel));
                        let range = self.selection_utf8();
                        self.replace_utf8_range(range, "", window, cx);
                    }
                    return;
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(pasted) = item.text()
                    {
                        let clean = if self.multiline {
                            pasted
                        } else {
                            pasted.replace(['\r', '\n'], " ")
                        };
                        let range = self.selection_utf8();
                        self.replace_utf8_range(range, &clean, window, cx);
                    }
                    return;
                }
                "z" if mods.shift => {
                    self.dispatch_history(true, window, cx);
                    return;
                }
                "z" => {
                    self.dispatch_history(false, window, cx);
                    return;
                }
                "y" => {
                    self.dispatch_history(true, window, cx);
                    return;
                }
                _ => {}
            }
        }

        match key {
            "left" => self.move_left(mods.shift, cx),
            "right" => self.move_right(mods.shift, cx),
            "home" => {
                self.cursor = 0;
                if !mods.shift {
                    self.anchor = 0;
                }
                cx.notify();
            }
            "end" => {
                self.cursor = self.text.len();
                if !mods.shift {
                    self.anchor = self.cursor;
                }
                cx.notify();
            }
            "backspace" => self.backspace(window, cx),
            "delete" => self.delete_forward(window, cx),
            "enter" => {
                if self.multiline {
                    let range = self.selection_utf8();
                    self.replace_utf8_range(range, "\n", window, cx);
                } else {
                    self.submit(window, cx);
                }
            }
            _ => {
                if accept_key_char
                    && !mods.control
                    && !mods.alt
                    && let Some(ch) = &event.keystroke.key_char
                    && !ch.chars().any(char::is_control)
                {
                    let range = self.selection_utf8();
                    self.replace_utf8_range(range, ch, window, cx);
                }
            }
        }
    }

    fn dispatch_history(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(callback) = self.on_history.take() {
            callback(redo, window, cx);
            self.on_history = Some(callback);
        } else if redo {
            self.redo(window, cx);
        } else {
            self.undo(window, cx);
        }
    }
}

pub fn utf8_offset_to_utf16(text: &str, offset: usize) -> usize {
    let clamped = offset.min(text.len());
    text[..clamped].encode_utf16().count()
}

fn snap_char_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

pub fn utf16_offset_to_utf8(text: &str, offset_utf16: usize) -> usize {
    let mut u16_count = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if u16_count >= offset_utf16 {
            return byte_idx;
        }
        u16_count += ch.len_utf16();
    }
    text.len()
}

pub fn utf8_range_to_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    utf8_offset_to_utf16(text, range.start)..utf8_offset_to_utf16(text, range.end)
}

pub fn utf16_range_to_utf8(text: &str, range: Range<usize>) -> Range<usize> {
    let start = utf16_offset_to_utf8(text, range.start);
    let end = utf16_offset_to_utf8(text, range.end).max(start);
    start..end
}

pub fn visible_range_to_platform_utf16(
    text: &str,
    range: Range<VisibleByte>,
) -> Range<PlatformUtf16> {
    PlatformUtf16::new(utf8_offset_to_utf16(text, range.start.get()))
        ..PlatformUtf16::new(utf8_offset_to_utf16(text, range.end.get()))
}

pub fn platform_utf16_range_to_visible(
    text: &str,
    range: Range<PlatformUtf16>,
) -> Range<VisibleByte> {
    let utf8 = utf16_range_to_utf8(text, range.start.get()..range.end.get());
    VisibleByte::new(utf8.start)..VisibleByte::new(utf8.end)
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = utf16_range_to_utf8(&self.text, range_utf16);
        *adjusted_range = Some(utf8_range_to_utf16(&self.text, range.clone()));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.selection_utf8();
        Some(UTF16Selection {
            range: utf8_range_to_utf16(&self.text, sel),
            reversed: self.cursor < self.anchor,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .clone()
            .map(|r| utf8_range_to_utf16(&self.text, r))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.composition_commit_pending = self.marked_range.is_some();
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|r| utf16_range_to_utf8(&self.text, r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selection_utf8());
        self.replace_utf8_range(range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|r| utf16_range_to_utf8(&self.text, r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selection_utf8());
        let start = range.start.min(self.text.len());
        let end = range.end.min(self.text.len()).max(start);
        self.text.replace_range(start..end, new_text);
        let mark_end = start + new_text.len();
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(start..mark_end)
        };
        self.composition_commit_pending = false;
        if let Some(sel_u16) = new_selected_range_utf16 {
            let local_utf8 = utf16_range_to_utf8(new_text, sel_u16);
            self.anchor = start + local_utf8.start;
            self.cursor = start + local_utf8.end;
        } else {
            self.anchor = mark_end;
            self.cursor = mark_end;
        }
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf8_offset_to_utf16(&self.text, self.cursor))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        let focused = self.focus_handle.is_focused(window);
        let border = if focused {
            theme.accent
        } else {
            theme.border_subtle
        };
        let display_text = if self.text.is_empty() {
            self.placeholder.clone()
        } else {
            SharedString::from(self.text.clone())
        };
        let text_color = if self.text.is_empty() {
            theme.text_muted
        } else {
            theme.text_primary
        };
        let content: AnyElement = if self.multiline && !self.text.is_empty() {
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_start()
                .children(self.text.split('\n').map(|line| {
                    div().w_full().child(if line.is_empty() {
                        " ".to_string()
                    } else {
                        line.to_string()
                    })
                }))
                .into_any_element()
        } else {
            div().child(display_text).into_any_element()
        };

        let ui_scale = current_ui_scale(cx);
        div()
            .track_focus(&self.focus_handle)
            .key_context("TextInput")
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                }),
            )
            .min_h(scale_px(if self.multiline { 56.0 } else { 30.0 }, ui_scale))
            .px(scale_px(10.0, ui_scale))
            .py(scale_px(5.0, ui_scale))
            .rounded(px(6.0))
            .border_1()
            .border_color(border)
            .bg(theme.bg_surface)
            .text_color(text_color)
            .text_size(scale_px(13.0, ui_scale))
            .flex()
            .items_center()
            .when(self.multiline, |el| el.items_start())
            .when(focused && !self.text.is_empty(), |el| {
                el.border_color(theme.accent)
            })
            .child(content)
    }
}

pub fn render_input_box(input: &Entity<TextInput>, _theme: &GraphiteTheme) -> impl IntoElement {
    input.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_utf16_roundtrip_handles_multibyte_and_emoji() {
        let sample = "aé𝄞b";
        // 'a' = 1 u8 / 1 u16
        // 'é' = 2 u8 / 1 u16
        // '𝄞' = 4 u8 / 2 u16
        // 'b' = 1 u8 / 1 u16
        assert_eq!(utf8_offset_to_utf16(sample, 0), 0);
        assert_eq!(utf8_offset_to_utf16(sample, 1), 1);
        assert_eq!(utf8_offset_to_utf16(sample, 3), 2);
        assert_eq!(utf8_offset_to_utf16(sample, 7), 4);
        assert_eq!(utf8_offset_to_utf16(sample, 8), 5);

        assert_eq!(utf16_offset_to_utf8(sample, 0), 0);
        assert_eq!(utf16_offset_to_utf8(sample, 1), 1);
        assert_eq!(utf16_offset_to_utf8(sample, 2), 3);
        assert_eq!(utf16_offset_to_utf8(sample, 4), 7);
        assert_eq!(utf16_offset_to_utf8(sample, 5), 8);
    }

    #[test]
    fn typed_projection_ranges_preserve_visible_and_platform_units() {
        let sample = "A🧪e\u{301}Z";
        let visible = VisibleByte::new(1)..VisibleByte::new(8);
        let platform = visible_range_to_platform_utf16(sample, visible);
        assert_eq!(platform, PlatformUtf16::new(1)..PlatformUtf16::new(5));
        assert_eq!(
            platform_utf16_range_to_visible(sample, platform),
            VisibleByte::new(1)..VisibleByte::new(8)
        );
    }
}
