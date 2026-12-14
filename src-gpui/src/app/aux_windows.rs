use std::path::Path;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ListAlignment,
    ListState, MouseButton, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div, list, px, rgb,
    size,
};
use graphite_core::documents::{
    StandaloneWindowRecord, delete_standalone_window, list_standalone_windows,
    upsert_standalone_window,
};
use graphite_core::notes::{
    NoteColor, StickyNoteRecord, UpdateNoteInput, list_notes, set_note_open_state, update_note,
};
use graphite_core::state::AppState;
use graphite_core::window::sanitize_window_placement;

use crate::app::theme::{GraphiteTheme, current_ui_scale, scale_px};
use crate::platform::open::open_file_externally;
use crate::platform::window::{
    active_window_raw_hwnd, available_monitor_rects, set_window_always_on_top_by_hwnd,
};
use crate::typeset::reader::{ReaderCallbacks, TypesetDocumentCache};
use crate::typeset::smooth_scroll::{
    SmoothScrollController, SmoothScrollTarget, smooth_scroll_container, vertical_scrollbar,
};
use crate::typeset::tabs::{DocumentKind, classify_document_kind};
use crate::ui::controls::{ButtonSize, ButtonVariant, action_button};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::text_input::{TextInput, render_input_box};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub line_index: usize,
    pub checked: bool,
    pub text: String,
}

/// Extracts `- [ ]` / `- [x]` checklist items from sticky note Markdown text.
pub fn extract_checklist_items(content: &str) -> Vec<ChecklistItem> {
    let mut items = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed
            .strip_prefix("- [ ] ")
            .or_else(|| trimmed.strip_prefix("* [ ] "))
        {
            items.push(ChecklistItem {
                line_index: idx,
                checked: false,
                text: rest.to_string(),
            });
        } else if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
            .or_else(|| trimmed.strip_prefix("* [x] "))
            .or_else(|| trimmed.strip_prefix("* [X] "))
        {
            items.push(ChecklistItem {
                line_index: idx,
                checked: true,
                text: rest.to_string(),
            });
        }
    }
    items
}

/// Toggles `- [ ]` <-> `- [x]` on a specific line index in sticky note content.
pub fn toggle_checklist_line(content: &str, target_line: usize) -> String {
    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    if let Some(line) = lines.get_mut(target_line) {
        if let Some(pos) = line.find("[ ]") {
            line.replace_range(pos..pos + 3, "[x]");
        } else if let Some(pos) = line.find("[x]").or_else(|| line.find("[X]")) {
            line.replace_range(pos..pos + 3, "[ ]");
        }
    }
    lines.join("\n")
}

/// Standalone read-only document window (`viewer_<hash>`).
pub struct StandaloneViewerWindow {
    pub state: Arc<AppState>,
    pub record: StandaloneWindowRecord,
    pub kind: DocumentKind,
    pub content_preview: String,
    pub cache: Option<Arc<TypesetDocumentCache>>,
    pub list_state: ListState,
    pub text_scroll_handle: ScrollHandle,
    pub smooth_scroll: SmoothScrollController,
    pub copied_code_start: Option<usize>,
    pub copied_code_gen: u64,
    pub error: Option<String>,
    pub hwnd: Option<isize>,
    bounds_gen: u64,
}

impl StandaloneViewerWindow {
    fn new(
        state: Arc<AppState>,
        record: StandaloneWindowRecord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let kind = classify_document_kind(Path::new(&record.doc_path));
        let (content_preview, error) = match std::fs::read_to_string(&record.doc_path) {
            Ok(text) => (text, None),
            Err(err) => (
                String::new(),
                Some(format!("Failed to load document: {err}")),
            ),
        };
        let cache = if error.is_none() && kind == DocumentKind::Markdown {
            Some(Arc::new(TypesetDocumentCache::build(
                &record.window_id,
                &content_preview,
                &record.title,
                Some(Path::new(&record.doc_path)),
            )))
        } else {
            None
        };
        let block_count = cache.as_ref().map(|c| c.block_count()).unwrap_or(0);
        let list_state = ListState::new(block_count, ListAlignment::Top, px(240.0));

        window.set_window_title(&format!("{} — Graffiti", record.title));

        let hwnd = active_window_raw_hwnd();
        if let Some(h) = hwnd
            && record.always_on_top
        {
            set_window_always_on_top_by_hwnd(h, true);
        }

        let state_close = Arc::clone(&state);
        let window_id_close = record.window_id.clone();
        window.on_window_should_close(cx, move |_window, _cx| {
            let _ = delete_standalone_window(&state_close.storage.db, &window_id_close);
            true
        });

        cx.observe_window_bounds(window, |this, window, cx| {
            this.bounds_gen = this.bounds_gen.wrapping_add(1);
            let generation = this.bounds_gen;
            let bounds = window.bounds();
            let x = f32::from(bounds.origin.x).round() as i32;
            let y = f32::from(bounds.origin.y).round() as i32;
            let w = (f32::from(bounds.size.width).round() as i32).max(480) as u32;
            let h = (f32::from(bounds.size.height).round() as i32).max(360) as u32;
            cx.spawn(async move |entity, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let _ = entity.update(cx, |view, _| {
                    if view.bounds_gen == generation {
                        view.record.x = Some(x);
                        view.record.y = Some(y);
                        view.record.width = w;
                        view.record.height = h;
                        let _ = upsert_standalone_window(&view.state.storage.db, &view.record);
                    }
                });
            })
            .detach();
        })
        .detach();

        Self {
            state,
            record,
            kind,
            content_preview,
            cache,
            list_state,
            text_scroll_handle: ScrollHandle::new(),
            smooth_scroll: SmoothScrollController::default(),
            copied_code_start: None,
            copied_code_gen: 0,
            error,
            hwnd,
            bounds_gen: 0,
        }
    }

    fn toggle_always_on_top(&mut self, cx: &mut Context<Self>) {
        self.record.always_on_top = !self.record.always_on_top;
        if let Some(h) = self.hwnd.or_else(active_window_raw_hwnd) {
            self.hwnd = Some(h);
            set_window_always_on_top_by_hwnd(h, self.record.always_on_top);
        }
        let _ = upsert_standalone_window(&self.state.storage.db, &self.record);
        cx.notify();
    }

    fn mark_copied_code(&mut self, start: usize, cx: &mut Context<Self>) {
        self.copied_code_start = Some(start);
        self.copied_code_gen = self.copied_code_gen.wrapping_add(1);
        let generation = self.copied_code_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.copied_code_gen == generation {
                    view.copied_code_start = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for StandaloneViewerWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.hwnd.is_none() {
            self.hwnd = active_window_raw_hwnd();
            if let Some(h) = self.hwnd
                && self.record.always_on_top
            {
                set_window_always_on_top_by_hwnd(h, true);
            }
        }
        let theme = GraphiteTheme::default();
        let ui_prefs = self.state.storage.ui_preferences.get().unwrap_or_default();
        let ui_scale = current_ui_scale(cx).max(ui_prefs.ui_scale);
        let pinned = self.record.always_on_top;
        let doc_path = self.record.doc_path.clone();
        let preferred_editor = self
            .state
            .storage
            .settings
            .get()
            .ok()
            .and_then(|s| s.preferred_editor_path);

        let body = if let Some(err) = &self.error {
            div()
                .flex_1()
                .p(scale_px(18.0, ui_scale))
                .child(
                    div()
                        .p(scale_px(14.0, ui_scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(theme.accent)
                        .bg(theme.status_error_bg)
                        .text_size(scale_px(13.0, ui_scale))
                        .text_color(theme.text_primary)
                        .child(err.clone()),
                )
                .into_any_element()
        } else if let Some(cache) = &self.cache {
            let cache_clone = Arc::clone(cache);
            let width_pref = ui_prefs.document_width;
            let typography = ui_prefs.typeset_typography.clone();
            let entity_copy = cx.entity().clone();
            let callbacks = ReaderCallbacks {
                copied_code_start: self.copied_code_start,
                on_copy_code: Some(Arc::new(move |start, _window, cx| {
                    entity_copy.update(cx, |view, cx| view.mark_copied_code(start, cx));
                })),
                ..Default::default()
            };
            let list_state = self.list_state.clone();
            let list_el = list(list_state.clone(), move |ix, _window, _cx| {
                cache_clone.render_block_item(
                    ix,
                    width_pref,
                    &typography,
                    ui_scale,
                    &theme,
                    &callbacks,
                )
            })
            .size_full();
            let target = SmoothScrollTarget::List(list_state);
            let scroll_view = smooth_scroll_container(
                "viewer-smooth-scroll",
                self.smooth_scroll.clone(),
                target.clone(),
                list_el,
            );
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(scroll_view)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .child(vertical_scrollbar(
                            "viewer-scrollbar-md",
                            target,
                            self.smooth_scroll.clone(),
                            theme,
                        )),
                )
                .into_any_element()
        } else {
            let display_text = if self.kind == DocumentKind::Json {
                serde_json::from_str::<serde_json::Value>(&self.content_preview)
                    .and_then(|v| serde_json::to_string_pretty(&v))
                    .unwrap_or_else(|_| self.content_preview.clone())
            } else {
                self.content_preview.clone()
            };
            let scroll_handle = self.text_scroll_handle.clone();
            let text_el = div()
                .id("viewer-plain-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll_handle)
                .p(scale_px(20.0, ui_scale))
                .font_family(crate::app::theme::mono_font_family())
                .text_size(scale_px(
                    ui_prefs.typeset_typography.font_size as f32,
                    ui_scale,
                ))
                .line_height(gpui::relative(
                    ui_prefs.typeset_typography.line_height as f32,
                ))
                .text_color(theme.text_primary)
                .child(display_text);
            let target = SmoothScrollTarget::Div(scroll_handle);
            let scroll_view = smooth_scroll_container(
                "viewer-plain-smooth-scroll",
                self.smooth_scroll.clone(),
                target.clone(),
                text_el,
            );
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(scroll_view)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .child(vertical_scrollbar(
                            "viewer-scrollbar-plain",
                            target,
                            self.smooth_scroll.clone(),
                            theme,
                        )),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .bg(theme.bg_canvas)
            .text_color(theme.text_primary)
            .font_family(crate::app::theme::ui_font_family())
            .flex()
            .flex_col()
            .child(
                div()
                    .px(scale_px(14.0, ui_scale))
                    .py(scale_px(8.0, ui_scale))
                    .bg(theme.bg_surface)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(scale_px(13.5, ui_scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(self.record.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(self.record.doc_path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(6.0, ui_scale))
                            .child(
                                action_button(
                                    "viewer-pin-aot",
                                    if pinned { "Pinned" } else { "Pin" },
                                    if pinned {
                                        ButtonVariant::Primary
                                    } else {
                                        ButtonVariant::Secondary
                                    },
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| this.toggle_always_on_top(cx)),
                                ),
                            )
                            .child(
                                action_button(
                                    "viewer-open-external",
                                    "Open External",
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, _, cx| {
                                        let path = doc_path.clone();
                                        let preferred_editor = preferred_editor.clone();
                                        cx.background_executor()
                                            .spawn(async move {
                                                let _ = open_file_externally(
                                                    Path::new(&path),
                                                    preferred_editor.as_deref(),
                                                );
                                            })
                                            .detach();
                                    },
                                ),
                            ),
                    ),
            )
            .child(body)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StickySaveState {
    Idle,
    Saving,
    Saved,
}

fn note_color_palette(color: NoteColor) -> (u32, u32, u32) {
    // (bg, border, swatch)
    match color {
        NoteColor::Default => (0x0d0d0d, 0x262626, 0x737373),
        NoteColor::Amber => (0x1a150b, 0x6b4f1d, 0xd97706),
        NoteColor::Sage => (0x0c1711, 0x1e4d35, 0x22c55e),
        NoteColor::Sky => (0x0c141d, 0x1f476b, 0x38bdf8),
        NoteColor::Rose => (0x1c0d12, 0x5c1f2b, 0xe04455),
        NoteColor::Slate => (0x121417, 0x343a44, 0x94a3b8),
    }
}

/// Interactive sticky quick-capture window (`sticky_<id>`).
pub struct StickyNoteWindow {
    pub state: Arc<AppState>,
    pub note: StickyNoteRecord,
    pub title_input: Entity<TextInput>,
    pub content_input: Entity<TextInput>,
    save_state: StickySaveState,
    save_gen: u64,
    bounds_gen: u64,
    error: Option<String>,
    hwnd: Option<isize>,
}

impl StickyNoteWindow {
    fn new(
        state: Arc<AppState>,
        note: StickyNoteRecord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_title = note.title.clone();
        let initial_content = note.content.clone();
        let title_input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "Note title (optional)");
            input.set_text(initial_title, cx);
            input
        });
        let content_input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "Quick note or Markdown checklist (- [ ] task)…");
            input.multiline = true;
            input.set_text(initial_content, cx);
            input
        });

        let hwnd = active_window_raw_hwnd();
        if let Some(h) = hwnd {
            set_window_always_on_top_by_hwnd(h, note.always_on_top);
        }
        window.set_window_title("Graffiti Note");

        let state_close = Arc::clone(&state);
        let note_id_close = note.id.clone();
        let title_close = title_input.clone();
        let content_close = content_input.clone();
        let entity_close = cx.entity().clone();
        window.on_window_should_close(cx, move |_window, cx| {
            let (color, always_on_top) = {
                let guard = entity_close.read(cx);
                (guard.note.color, guard.note.always_on_top)
            };
            let title = title_close.read(cx).text().to_string();
            let content = content_close.read(cx).text().to_string();
            let _ = update_note(
                &state_close.storage.db,
                UpdateNoteInput {
                    id: note_id_close.clone(),
                    title: Some(title),
                    content: Some(content),
                    project_id: None,
                    color: Some(color),
                    pinned: None,
                    archived: None,
                    always_on_top: Some(always_on_top),
                },
            );
            let _ = set_note_open_state(&state_close.storage.db, &note_id_close, false);
            true
        });

        cx.observe_window_bounds(window, |this, window, cx| {
            this.bounds_gen = this.bounds_gen.wrapping_add(1);
            let generation = this.bounds_gen;
            let bounds = window.bounds();
            let x = f32::from(bounds.origin.x).round() as i32;
            let y = f32::from(bounds.origin.y).round() as i32;
            let w = (f32::from(bounds.size.width).round() as i32).max(240) as u32;
            let h = (f32::from(bounds.size.height).round() as i32).max(200) as u32;
            cx.spawn(async move |entity, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let _ = entity.update(cx, |view, _| {
                    if view.bounds_gen == generation {
                        view.note.x = Some(x);
                        view.note.y = Some(y);
                        view.note.width = w;
                        view.note.height = h;
                        let _ = graphite_core::notes::update_note_geometry(
                            &view.state.storage.db,
                            &view.note.id,
                            Some(x),
                            Some(y),
                            w,
                            h,
                        );
                    }
                });
            })
            .detach();
        })
        .detach();

        cx.observe(&title_input, |this, _, cx| {
            this.schedule_autosave(cx);
        })
        .detach();
        cx.observe(&content_input, |this, _, cx| {
            this.schedule_autosave(cx);
        })
        .detach();

        let _ = set_note_open_state(&state.storage.db, &note.id, true);

        Self {
            state,
            note,
            title_input,
            content_input,
            save_state: StickySaveState::Idle,
            save_gen: 0,
            bounds_gen: 0,
            error: None,
            hwnd,
        }
    }

    fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        self.save_gen = self.save_gen.wrapping_add(1);
        let generation = self.save_gen;
        self.save_state = StickySaveState::Saving;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(350))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.save_gen == generation {
                    view.persist_now(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn persist_now(&mut self, cx: &mut Context<Self>) {
        self.save_gen = self.save_gen.wrapping_add(1);
        self.save_state = StickySaveState::Saving;
        let title = self.title_input.read(cx).text().to_string();
        let content = self.content_input.read(cx).text().to_string();
        match update_note(
            &self.state.storage.db,
            UpdateNoteInput {
                id: self.note.id.clone(),
                title: Some(title),
                content: Some(content),
                project_id: None,
                color: Some(self.note.color),
                pinned: None,
                archived: None,
                always_on_top: Some(self.note.always_on_top),
            },
        ) {
            Ok(updated) => {
                self.note = updated;
                self.save_state = StickySaveState::Saved;
                self.error = None;
            }
            Err(err) => {
                self.save_state = StickySaveState::Idle;
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn insert_task(&mut self, cx: &mut Context<Self>) {
        let current = self.content_input.read(cx).text().to_string();
        let next = if current.is_empty() {
            "- [ ] ".to_string()
        } else {
            format!("{}\n- [ ] ", current.trim_end())
        };
        self.content_input
            .update(cx, |input, cx| input.set_text(next, cx));
        self.schedule_autosave(cx);
    }

    fn toggle_task_line(&mut self, line_index: usize, cx: &mut Context<Self>) {
        let current = self.content_input.read(cx).text().to_string();
        let next = toggle_checklist_line(&current, line_index);
        self.content_input
            .update(cx, |input, cx| input.set_text(next, cx));
        self.persist_now(cx);
    }

    fn set_color(&mut self, color: NoteColor, cx: &mut Context<Self>) {
        self.note.color = color;
        self.persist_now(cx);
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.note.always_on_top = !self.note.always_on_top;
        if let Some(h) = self.hwnd.or_else(active_window_raw_hwnd) {
            self.hwnd = Some(h);
            set_window_always_on_top_by_hwnd(h, self.note.always_on_top);
        }
        self.persist_now(cx);
    }

    fn hide_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist_now(cx);
        let _ = set_note_open_state(&self.state.storage.db, &self.note.id, false);
        window.remove_window();
    }
}

impl Render for StickyNoteWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.hwnd.is_none() {
            self.hwnd = active_window_raw_hwnd();
            if let Some(h) = self.hwnd {
                set_window_always_on_top_by_hwnd(h, self.note.always_on_top);
            }
        }
        let theme = GraphiteTheme::default();
        let ui_scale = current_ui_scale(cx);
        let (bg_hex, border_hex, _) = note_color_palette(self.note.color);
        let current_content = self.content_input.read(cx).text().to_string();
        let checklist = extract_checklist_items(&current_content);

        let colors = [
            NoteColor::Default,
            NoteColor::Amber,
            NoteColor::Sage,
            NoteColor::Sky,
            NoteColor::Rose,
            NoteColor::Slate,
        ];
        let save_label = match self.save_state {
            StickySaveState::Saving => "Saving…",
            StickySaveState::Saved => "Saved",
            StickySaveState::Idle => "",
        };

        div()
            .size_full()
            .bg(rgb(bg_hex))
            .border_1()
            .border_color(rgb(border_hex))
            .text_color(theme.text_primary)
            .font_family(crate::app::theme::ui_font_family())
            .p(scale_px(10.0, ui_scale))
            .flex()
            .flex_col()
            .gap(scale_px(8.0, ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(6.0, ui_scale))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(render_input_box(&self.title_input, &theme)),
                    )
                    .child(
                        action_button(
                            "sticky-pin-btn",
                            if self.note.always_on_top {
                                "Pinned"
                            } else {
                                "Pin"
                            },
                            if self.note.always_on_top {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            },
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.toggle_pin(cx)),
                        ),
                    )
                    .child(
                        action_button(
                            "sticky-add-task",
                            "+ Task",
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.insert_task(cx)),
                        ),
                    )
                    .child(
                        action_button(
                            "sticky-hide-btn",
                            "Hide",
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.hide_note(window, cx)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(6.0, ui_scale))
                            .children(colors.into_iter().map(|c| {
                                let (_, _, swatch_hex) = note_color_palette(c);
                                let active = self.note.color == c;
                                div()
                                    .id(SharedString::from(format!("sticky-swatch-{}", c.as_str())))
                                    .w(scale_px(16.0, ui_scale))
                                    .h(scale_px(16.0, ui_scale))
                                    .rounded(px(999.0))
                                    .bg(rgb(swatch_hex))
                                    .border_1()
                                    .border_color(if active {
                                        theme.text_primary
                                    } else {
                                        theme.border_strong
                                    })
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| this.set_color(c, cx)),
                                    )
                            })),
                    )
                    .child(
                        div()
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child(save_label),
                    ),
            )
            .when_some(self.error.as_ref(), |el, err| {
                el.child(
                    div()
                        .px(scale_px(8.0, ui_scale))
                        .py(scale_px(5.0, ui_scale))
                        .rounded(px(4.0))
                        .bg(theme.status_error_bg)
                        .border_1()
                        .border_color(theme.status_error)
                        .text_size(scale_px(11.5, ui_scale))
                        .text_color(theme.status_error)
                        .child(err.clone()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(render_input_box(&self.content_input, &theme)),
            )
            .when(!checklist.is_empty(), |el| {
                el.child(
                    div()
                        .pt(scale_px(4.0, ui_scale))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(scale_px(4.0, ui_scale))
                        .children(checklist.into_iter().take(8).map(|item| {
                            let line_idx = item.line_index;
                            let checked = item.checked;
                            div()
                                .id(SharedString::from(format!("sticky-check-{line_idx}")))
                                .flex()
                                .items_center()
                                .gap(scale_px(6.0, ui_scale))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_task_line(line_idx, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .w(scale_px(14.0, ui_scale))
                                        .h(scale_px(14.0, ui_scale))
                                        .rounded(px(3.0))
                                        .border_1()
                                        .border_color(if checked {
                                            theme.accent
                                        } else {
                                            theme.border_strong
                                        })
                                        .bg(if checked {
                                            theme.accent
                                        } else {
                                            theme.bg_surface
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(checked, |box_el| {
                                            box_el.child(render_icon(
                                                IconKind::Check,
                                                scale_px(10.0, ui_scale),
                                                theme.accent_contrast,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_size(scale_px(12.0, ui_scale))
                                        .text_color(if checked {
                                            theme.text_muted
                                        } else {
                                            theme.text_primary
                                        })
                                        .child(item.text),
                                )
                        })),
                )
            })
    }
}

pub fn open_standalone_viewer_window(
    state: Arc<AppState>,
    record: StandaloneWindowRecord,
    cx: &mut App,
) {
    let monitors = available_monitor_rects();
    let (sx, sy, sw, sh) = sanitize_window_placement(
        record.x,
        record.y,
        record.width.max(480),
        record.height.max(360),
        480,
        360,
        &monitors,
    );
    let bounds = Bounds {
        origin: gpui::Point {
            x: px(sx.unwrap_or(120) as f32),
            y: px(sy.unwrap_or(100) as f32),
        },
        size: size(px(sw as f32), px(sh as f32)),
    };
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(480.0), px(360.0))),
        ..Default::default()
    };

    let task = cx.open_window(opts, move |window, cx| {
        cx.new(|cx| StandaloneViewerWindow::new(state, record, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(err) = task.await {
            log::error!("Failed to open standalone viewer window: {err:#}");
        }
    })
    .detach();
}

pub fn open_sticky_note_window(state: Arc<AppState>, note: StickyNoteRecord, cx: &mut App) {
    let monitors = available_monitor_rects();
    let (sx, sy, sw, sh) = sanitize_window_placement(
        note.x,
        note.y,
        note.width.max(260),
        note.height.max(200),
        260,
        200,
        &monitors,
    );
    let bounds = Bounds {
        origin: gpui::Point {
            x: px(sx.unwrap_or(160) as f32),
            y: px(sy.unwrap_or(140) as f32),
        },
        size: size(px(sw as f32), px(sh as f32)),
    };
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(260.0), px(200.0))),
        ..Default::default()
    };

    let task = cx.open_window(opts, move |window, cx| {
        cx.new(|cx| StickyNoteWindow::new(state, note, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(err) = task.await {
            log::error!("Failed to open sticky note window: {err:#}");
        }
    })
    .detach();
}

/// Restores persisted standalone viewer and open sticky-note windows on startup.
pub fn restore_auxiliary_windows(state: &Arc<AppState>, cx: &mut App) {
    if let Ok(records) = list_standalone_windows(&state.storage.db) {
        for record in records {
            if !Path::new(&record.doc_path).is_file() {
                let _ = delete_standalone_window(&state.storage.db, &record.window_id);
                continue;
            }
            open_standalone_viewer_window(Arc::clone(state), record, cx);
        }
    }

    if let Ok(notes) = list_notes(&state.storage.db) {
        for note in notes.into_iter().filter(|n| n.is_open) {
            open_sticky_note_window(Arc::clone(state), note, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_extract_and_toggle_roundtrips() {
        let src = "Header\n- [ ] First task\n- [x] Done task\nPlain line";
        let items = extract_checklist_items(src);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].line_index, 1);
        assert!(!items[0].checked);
        assert_eq!(items[0].text, "First task");
        assert_eq!(items[1].line_index, 2);
        assert!(items[1].checked);

        let toggled = toggle_checklist_line(src, 1);
        assert!(toggled.contains("- [x] First task"));
        let reverted = toggle_checklist_line(&toggled, 1);
        assert_eq!(reverted, src);
    }
}
