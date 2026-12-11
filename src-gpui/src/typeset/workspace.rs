use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ListAlignment,
    ListState, MouseButton, ParentElement, Render, ScrollHandle, StatefulInteractiveElement,
    Styled, Window, div, img, list, px,
};
use graphite_core::documents::{
    DocumentFileData, LineEnding, PdfBytesData, check_document_status, record_recent_document,
    rename_document_file,
};
use graphite_core::error::AppError;
use graphite_core::state::AppState;
use graphite_core::ui_preferences::DocumentWidth;

use crate::app::aux_windows::open_standalone_viewer_window;
use crate::app::theme::{GraphiteTheme, scale_px};
use crate::platform::clipboard::write_text;
use crate::platform::dialogs::{DialogOutcome, FileFilterSpec, pick_open_files};
use crate::platform::open::{open_external_url, open_file_externally, reveal_file};
use crate::typeset::document_model::{Block, update_task_marker};
use crate::typeset::files::{
    canonicalize_for_open, is_accepted_document_path, open_pdf_file, open_relative_file,
    open_text_file, save_text_file,
};
use crate::typeset::layout::document_max_width_px;
use crate::typeset::link_policy::{LinkClassification, classify_link};
use crate::typeset::markdown::toggle_task_marker;
use crate::typeset::outline::OutlineState;
use crate::typeset::palette::{
    TypesetCommand, TypesetPaletteEntry, TypesetPaletteKind, build_typeset_palette_entries,
};
use crate::typeset::pdf::{PDF_BASE_RASTER_WIDTH, PdfViewerState};
use crate::typeset::pdf_worker::{PdfWorkerHandle, PdfWorkerRequest, PdfWorkerResponse};
use crate::typeset::playback::TracePlayer;
use crate::typeset::prose::{ProseDraft, ProseHit, ProseTarget};
use crate::typeset::reader::{ReaderCallbacks, TraceAction, TypesetDocumentCache, hash_content};
use crate::typeset::session::{load_persisted_tabs, persist_tabs, recent_document_paths};
use crate::typeset::smooth_scroll::{
    SmoothScrollController, SmoothScrollTarget, smooth_scroll_container, vertical_scrollbar,
};
use crate::typeset::standalone::build_and_record_standalone_viewer;
use crate::typeset::tabs::{
    DocumentKind, TypesetTab, classify_document_kind, cycle_tab_index, normalize_pin_order,
    reopen_insert_index,
};
use crate::typeset::viz::{ParsedVizSpec, parse_viz_block_with_dir};
use crate::ui::controls::{ButtonSize, ButtonVariant, action_button, error_banner, icon_button};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::overlays::{menu_row, modal_backdrop};
use crate::ui::text_input::{TextInput, render_input_box};

struct ActiveProseEdit {
    tab_id: String,
    block_index: usize,
    draft: ProseDraft,
}

enum OpenedDocument {
    Pdf(PdfBytesData),
    Text(DocumentKind, DocumentFileData),
}

pub struct TypesetWorkspace {
    pub state: Arc<AppState>,
    pub tabs: Vec<TypesetTab>,
    pending_opens: VecDeque<PathBuf>,
    pub active_tab_id: Option<String>,
    pub outline: OutlineState,
    pub pdf_worker: PdfWorkerHandle,
    pub pdf_state: Option<PdfViewerState>,
    pub pdf_generation: u64,
    pub error: Option<String>,
    pub render_cache: Option<Arc<TypesetDocumentCache>>,
    render_generation: u64,
    reload_generation: u64,
    prose_mode: bool,
    prose_edit: Option<ActiveProseEdit>,
    pub list_state: ListState,
    pub text_scroll_handle: ScrollHandle,
    pub smooth_scroll: SmoothScrollController,
    pub last_layout_key: Option<(DocumentWidth, String, u64, u64, u32, u32)>,
    pub copied_code_start: Option<usize>,
    pub copied_code_gen: u64,
    pub code_line_numbers_off: HashSet<usize>,
    pub code_wrap: HashSet<usize>,
    pub code_expanded: HashSet<usize>,
    pub mermaid_zoom: HashMap<usize, f32>,
    pub mermaid_show_source: HashSet<usize>,
    pub trace_players: HashMap<usize, TracePlayer>,
    pub trace_play_gen: u64,
    pub lightbox_image: Option<(String, Arc<gpui::RenderImage>, f32, f32)>,
    pub pdf_outline_open: bool,
    pub pdf_search_open: bool,
    pub pdf_search_input: Entity<TextInput>,
    pub pdf_search_hit_index: usize,
    pub pdf_page_input: Entity<TextInput>,
    pub palette_open: bool,
    pub file_menu_open: bool,
    pub rename_tab_id: Option<String>,
    pub rename_input: Entity<TextInput>,
    pub tab_context_menu_id: Option<String>,
    pub dragging_tab_id: Option<String>,
    pub metadata_popover_open: bool,
    pub status_notice: Option<String>,
    pub status_notice_gen: u64,
    pub palette_search: Entity<TextInput>,
    pub palette_index: usize,
    pub recently_closed: Vec<(usize, TypesetTab)>,
}

impl TypesetWorkspace {
    pub fn new(state: Arc<AppState>, cx: &mut Context<Self>) -> Self {
        let (tabs, restored_active_id) = load_persisted_tabs(&state.storage.db);
        let active_tab_id = restored_active_id.or_else(|| tabs.first().map(|t| t.id.clone()));
        let pdf_worker = PdfWorkerHandle::spawn();
        let palette_search = cx.new(|cx| TextInput::new(cx, "Search commands and open documents…"));
        let rename_input = cx.new(|cx| TextInput::new(cx, "New filename.md"));
        let pdf_search_input = cx.new(|cx| TextInput::new(cx, "Search in PDF…"));
        let pdf_page_input = cx.new(|cx| TextInput::new(cx, "Page"));

        let mut ws = Self {
            state,
            tabs,
            pending_opens: VecDeque::new(),
            active_tab_id,
            outline: OutlineState::default(),
            pdf_worker,
            pdf_state: None,
            pdf_generation: 0,
            error: None,
            render_cache: None,
            prose_mode: false,
            prose_edit: None,
            reload_generation: 0,
            render_generation: 0,
            list_state: ListState::new(0, ListAlignment::Top, px(240.0)),
            text_scroll_handle: ScrollHandle::new(),
            smooth_scroll: SmoothScrollController::default(),
            last_layout_key: None,
            copied_code_start: None,
            copied_code_gen: 0,
            code_line_numbers_off: HashSet::new(),
            code_wrap: HashSet::new(),
            code_expanded: HashSet::new(),
            mermaid_zoom: HashMap::new(),
            mermaid_show_source: HashSet::new(),
            trace_players: HashMap::new(),
            trace_play_gen: 0,
            lightbox_image: None,
            pdf_outline_open: false,
            pdf_search_open: false,
            pdf_search_input,
            pdf_search_hit_index: 0,
            pdf_page_input,
            palette_open: false,
            file_menu_open: false,
            rename_tab_id: None,
            rename_input,
            tab_context_menu_id: None,
            dragging_tab_id: None,
            metadata_popover_open: false,
            status_notice: None,
            status_notice_gen: 0,
            palette_search,
            palette_index: 0,
            recently_closed: Vec::new(),
        };
        ws.sync_active_tab_artifacts(cx);
        cx.observe(&ws.palette_search, |this, _input, cx| {
            this.palette_index = 0;
            cx.notify();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                if this.update(cx, |ws, cx| ws.drain_pdf_worker(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        ws
    }

    pub fn active_tab(&self) -> Option<&TypesetTab> {
        let id = self.active_tab_id.as_deref()?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn toggle_file_menu(&mut self, cx: &mut Context<Self>) {
        self.file_menu_open = !self.file_menu_open;
        cx.notify();
    }

    pub fn top_bar_actions(
        entity: Entity<Self>,
        theme: &GraphiteTheme,
        ui_scale: u32,
    ) -> Vec<AnyElement> {
        vec![
            action_button(
                "typeset-file-menu",
                "…",
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                false,
                theme,
                ui_scale,
            )
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                entity.update(cx, |ws, cx| ws.toggle_file_menu(cx))
            })
            .into_any_element(),
        ]
    }

    fn reload_active(&mut self, cx: &mut Context<Self>) {
        if self.prose_edit.is_some() {
            self.error = Some("Save or cancel the text edit before reloading.".into());
            cx.notify();
            return;
        }
        let Some(tab) = self.active_tab() else {
            return;
        };
        let Some(path) = tab.path.clone() else {
            return;
        };
        if tab.is_pdf() {
            self.sync_active_tab_artifacts(cx);
            cx.notify();
            return;
        }
        let tab_id = tab.id.clone();
        let fingerprint = tab.fingerprint.clone();
        let expected_path = path.clone();
        self.reload_generation = self.reload_generation.wrapping_add(1);
        let generation = self.reload_generation;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { open_text_file(&path) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if generation != ws.reload_generation || ws.prose_edit.is_some() {
                    return;
                }
                let Some(tab) = ws.active_tab_mut().filter(|tab| {
                    tab.id == tab_id
                        && tab.fingerprint == fingerprint
                        && tab.path.as_ref() == Some(&expected_path)
                }) else {
                    return;
                };
                match result {
                    Ok(doc) => {
                        tab.content = doc.content.clone();
                        tab.saved_content = doc.content;
                        tab.fingerprint = Some(doc.fingerprint);
                        tab.line_ending = doc.line_ending;
                        tab.has_bom = doc.has_bom;
                        tab.external_conflict = false;
                        ws.error = None;
                        ws.sync_active_tab_artifacts(cx);
                    }
                    Err(error) => ws.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn active_scroll_target(&self) -> Option<SmoothScrollTarget> {
        let tab = self.active_tab()?;
        match tab.kind {
            DocumentKind::Markdown => Some(SmoothScrollTarget::List(self.list_state.clone())),
            DocumentKind::PlainText | DocumentKind::Json => {
                Some(SmoothScrollTarget::Div(self.text_scroll_handle.clone()))
            }
            DocumentKind::Pdf => None,
        }
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TypesetTab> {
        let id = self.active_tab_id.clone()?;
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn allocate_tab_id(&self, preferred: &str) -> String {
        if !self.tabs.iter().any(|tab| tab.id == preferred) {
            return preferred.to_string();
        }
        let mut number = self.tabs.len() + 1;
        loop {
            let candidate = format!("tab-{number}");
            if !self.tabs.iter().any(|tab| tab.id == candidate) {
                return candidate;
            }
            number += 1;
        }
    }

    pub fn select_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        self.tab_context_menu_id = None;
        self.metadata_popover_open = false;
        if self.active_tab_id.as_deref() == Some(tab_id) {
            self.check_active_tab_disk_status(cx);
            return;
        }
        if !self.save_prose(cx) {
            return;
        }
        self.active_tab_id = Some(tab_id.to_string());
        self.sync_active_tab_artifacts(cx);
        if self.active_tab().is_some_and(|tab| !tab.is_pdf()) {
            self.check_active_tab_disk_status(cx);
        }
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn set_status_notice(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.status_notice = Some(msg.into());
        self.status_notice_gen = self.status_notice_gen.wrapping_add(1);
        let generation = self.status_notice_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.status_notice_gen == generation {
                    ws.status_notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn check_active_tab_disk_status(&mut self, cx: &mut Context<Self>) {
        let Some((tab_id, path, known_fp)) = self.active_tab().and_then(|t| {
            t.path
                .as_ref()
                .map(|p| (t.id.clone(), p.clone(), t.fingerprint.clone()))
        }) else {
            return;
        };
        let worker_path = path.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { check_document_status(&worker_path.display().to_string()) })
                .await;
            let status = match result {
                Ok(status) => status,
                Err(error) => {
                    log::debug!("Could not check Typeset document status: {}", error.code());
                    return;
                }
            };
            let changed = !status.exists || (known_fp.is_some() && status.fingerprint != known_fp);
            let _ = this.update(cx, |ws, cx| {
                if let Some(tab) = ws.tabs.iter_mut().find(|tab| {
                    tab.id == tab_id
                        && tab.path.as_ref() == Some(&path)
                        && tab.fingerprint == known_fp
                }) && tab.external_conflict != changed
                {
                    tab.external_conflict = changed;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn begin_rename_active_tab(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().cloned() else {
            return;
        };
        let Some(path) = &tab.path else {
            return;
        };
        let current_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&tab.title)
            .to_string();
        self.rename_tab_id = Some(tab.id);
        self.rename_input
            .update(cx, |input, cx| input.set_text(current_name, cx));
        if let Some(win) = window {
            let focus = self.rename_input.read(cx).focus_handle.clone();
            win.focus(&focus, cx);
        }
        cx.notify();
    }

    pub fn confirm_rename_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.rename_tab_id.clone() else {
            return;
        };
        let new_name = self.rename_input.read(cx).text().trim().to_string();
        if new_name.is_empty() || new_name.contains(['/', '\\']) {
            self.error = Some("Enter a valid filename without path separators.".to_string());
            cx.notify();
            return;
        }
        let Some(old_path) = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.path.clone())
        else {
            self.rename_tab_id = None;
            return;
        };
        let Some(parent) = old_path.parent() else {
            return;
        };
        let new_path = parent.join(&new_name);
        match rename_document_file(
            &old_path.display().to_string(),
            &new_path.display().to_string(),
        ) {
            Ok(final_raw) => {
                let final_path = std::path::PathBuf::from(final_raw);
                let new_title = final_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&new_name)
                    .to_string();
                let new_kind = classify_document_kind(&final_path);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.path = Some(final_path.clone());
                    tab.title = new_title.clone();
                    tab.kind = new_kind;
                }
                let _ = record_recent_document(
                    &self.state.storage.db,
                    &final_path.display().to_string(),
                    &new_title,
                );
                persist_tabs(
                    &self.state.storage.db,
                    &self.tabs,
                    self.active_tab_id.as_deref(),
                );
                self.rename_tab_id = None;
                self.error = None;
                self.set_status_notice(format!("Renamed to {new_title}"), cx);
            }
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub fn close_other_tabs(&mut self, keep_id: &str, cx: &mut Context<Self>) {
        if self
            .active_tab()
            .is_some_and(|tab| tab.id != keep_id && !tab.pinned)
            && !self.save_prose(cx)
        {
            return;
        }
        let mut kept = Vec::new();
        for (idx, tab) in self.tabs.drain(..).enumerate() {
            if tab.id == keep_id || tab.pinned {
                kept.push(tab);
            } else {
                self.recently_closed.push((idx, tab));
            }
        }
        while self.recently_closed.len() > 10 {
            self.recently_closed.remove(0);
        }
        self.tabs = kept;
        if self
            .active_tab_id
            .as_deref()
            .is_none_or(|id| !self.tabs.iter().any(|t| t.id == id))
        {
            self.active_tab_id = self.tabs.first().map(|t| t.id.clone());
            self.sync_active_tab_artifacts(cx);
        }
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn close_tabs_to_right(&mut self, anchor_id: &str, cx: &mut Context<Self>) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == anchor_id) else {
            return;
        };
        if self.tabs[pos + 1..]
            .iter()
            .any(|tab| Some(&tab.id) == self.active_tab_id.as_ref() && !tab.pinned)
            && !self.save_prose(cx)
        {
            return;
        }
        let mut kept = Vec::new();
        for (idx, tab) in self.tabs.drain(..).enumerate() {
            if idx <= pos || tab.pinned {
                kept.push(tab);
            } else {
                self.recently_closed.push((idx, tab));
            }
        }
        while self.recently_closed.len() > 10 {
            self.recently_closed.remove(0);
        }
        self.tabs = kept;
        if self
            .active_tab_id
            .as_deref()
            .is_none_or(|id| !self.tabs.iter().any(|t| t.id == id))
        {
            self.active_tab_id = self.tabs.last().map(|t| t.id.clone());
            self.sync_active_tab_artifacts(cx);
        }
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn reorder_tab_to(&mut self, dragged_id: &str, target_id: &str, cx: &mut Context<Self>) {
        if dragged_id == target_id {
            return;
        }
        let Some(from_idx) = self.tabs.iter().position(|t| t.id == dragged_id) else {
            return;
        };
        let Some(to_idx) = self.tabs.iter().position(|t| t.id == target_id) else {
            return;
        };
        if self.tabs[from_idx].pinned != self.tabs[to_idx].pinned {
            return;
        }
        let tab = self.tabs.remove(from_idx);
        let insert_idx = to_idx.min(self.tabs.len());
        self.tabs.insert(insert_idx, tab);
        normalize_pin_order(&mut self.tabs);
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn cycle_tabs(&mut self, delta: isize, cx: &mut Context<Self>) {
        let current = self
            .active_tab_id
            .as_deref()
            .and_then(|id| self.tabs.iter().position(|tab| tab.id == id));
        let Some(index) = cycle_tab_index(current, self.tabs.len(), delta) else {
            return;
        };
        let Some(id) = self.tabs.get(index).map(|tab| tab.id.clone()) else {
            return;
        };
        self.select_tab(&id, cx);
    }

    pub fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        self.close_tab(&id, cx);
    }

    pub fn reopen_last_closed(&mut self, cx: &mut Context<Self>) {
        if !self.recently_closed.is_empty() && !self.save_prose(cx) {
            return;
        }
        let Some((index, mut tab)) = self.recently_closed.pop() else {
            return;
        };
        tab.id = self.allocate_tab_id(&tab.id);
        let index = reopen_insert_index(index, self.tabs.len());
        let id = tab.id.clone();
        self.tabs.insert(index, tab);
        normalize_pin_order(&mut self.tabs);
        self.select_tab(&id, cx);
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.outline.open = !self.outline.open;
        cx.notify();
    }

    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        self.palette_index = 0;
        if self.palette_open {
            self.palette_search
                .update(cx, |input, cx| input.set_text("", cx));
            let focus = self.palette_search.read(cx).focus_handle.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    pub fn close_palette(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if let Some(edit) = self.prose_edit.take() {
            self.list_state
                .remeasure_items(edit.block_index..edit.block_index + 1);
            changed = true;
        }
        if self.palette_open {
            self.palette_open = false;
            self.palette_index = 0;
            changed = true;
        }
        if self.file_menu_open {
            self.file_menu_open = false;
            changed = true;
        }
        if self.tab_context_menu_id.take().is_some() {
            changed = true;
        }
        if self.rename_tab_id.take().is_some() {
            changed = true;
        }
        if self.metadata_popover_open {
            self.metadata_popover_open = false;
            changed = true;
        }
        if self.lightbox_image.take().is_some() {
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub fn palette_entries(&self, cx: &gpui::App) -> Vec<TypesetPaletteEntry> {
        let query = self.palette_search.read(cx).text();
        build_typeset_palette_entries(&self.tabs, self.active_tab_id.as_deref(), query)
    }

    pub fn palette_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        let count = self.palette_entries(cx).len();
        if count == 0 {
            return;
        }
        let base = self.palette_index as isize;
        self.palette_index = (base + delta).rem_euclid(count as isize) as usize;
        cx.notify();
    }

    pub fn palette_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        let entries = self.palette_entries(cx);
        if entries.is_empty() {
            return;
        }
        let index = self.palette_index.min(entries.len() - 1);
        let entry = entries[index].clone();
        self.execute_palette_entry(entry, window, cx);
    }

    pub fn execute_palette_entry(
        &mut self,
        entry: TypesetPaletteEntry,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_index = 0;
        match entry.kind {
            TypesetPaletteKind::Tab(tab_id) => self.select_tab(&tab_id, cx),
            TypesetPaletteKind::Command(command) => match command {
                TypesetCommand::OpenFile => self.open_file_dialog(cx),
                TypesetCommand::ToggleOutline => self.toggle_outline(cx),
                TypesetCommand::CloseTab => self.close_active_tab(cx),
                TypesetCommand::ReopenTab => self.reopen_last_closed(cx),
                TypesetCommand::NextTab => self.cycle_tabs(1, cx),
                TypesetCommand::PreviousTab => self.cycle_tabs(-1, cx),
            },
        }
        cx.notify();
    }

    pub fn open_file_dialog(&mut self, cx: &mut Context<Self>) {
        let filters = [
            FileFilterSpec::from_extensions(
                "Documents",
                &[
                    "mdx", "md", "markdown", "mdown", "mkd", "txt", "json", "pdf",
                ],
            ),
            FileFilterSpec::from_extensions("PDF Documents", &["pdf"]),
        ];
        match pick_open_files("Open Documents", None, &filters) {
            Ok(DialogOutcome::Selected(paths)) => {
                for path in paths {
                    self.open_file_path(&path, cx);
                }
            }
            Ok(DialogOutcome::Cancelled) => {}
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub fn open_file_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.save_prose(cx) {
            return;
        }
        let canonical = canonicalize_for_open(path);
        if let Some(existing) = self
            .tabs
            .iter()
            .find(|t| t.path.as_deref() == Some(canonical.as_path()))
        {
            let id = existing.id.clone();
            self.select_tab(&id, cx);
            return;
        }

        if self.pending_opens.contains(&canonical) {
            return;
        }
        let was_idle = self.pending_opens.is_empty();
        self.pending_opens.push_back(canonical);
        if was_idle {
            self.error = None;
            self.start_next_document_open(cx);
        }
        cx.notify();
    }

    fn start_next_document_open(&self, cx: &mut Context<Self>) {
        let Some(path) = self.pending_opens.front().cloned() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move {
                    let kind = classify_document_kind(&path);
                    if kind == DocumentKind::Pdf {
                        open_pdf_file(&path).map(OpenedDocument::Pdf)
                    } else {
                        open_text_file(&path).map(|file| OpenedDocument::Text(kind, file))
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(path) = this.pending_opens.pop_front() else {
                    return;
                };
                this.finish_document_open(path, opened, cx);
                this.start_next_document_open(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_document_open(
        &mut self,
        path: PathBuf,
        opened: Result<OpenedDocument, AppError>,
        cx: &mut Context<Self>,
    ) {
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        self.error = None;
        let tab_id = self.allocate_tab_id(&format!("tab-{}", self.tabs.len() + 1));
        let (kind, original_path, title, content, fingerprint, line_ending, has_bom, pdf_bytes) =
            match opened {
                OpenedDocument::Pdf(pdf) => (
                    DocumentKind::Pdf,
                    pdf.path,
                    pdf.title,
                    String::new(),
                    pdf.fingerprint,
                    LineEnding::Lf,
                    false,
                    Some(pdf.bytes),
                ),
                OpenedDocument::Text(kind, file) => (
                    kind,
                    file.path,
                    file.title,
                    file.content,
                    file.fingerprint,
                    file.line_ending,
                    file.has_bom,
                    None,
                ),
            };
        let _ = record_recent_document(&self.state.storage.db, &original_path, &title);
        self.tabs.push(TypesetTab {
            id: tab_id.clone(),
            path: Some(path.clone()),
            title,
            kind,
            pinned: false,
            dirty: false,
            saved_content: content.clone(),
            content,
            fingerprint: Some(fingerprint.clone()),
            line_ending,
            has_bom,
            scroll_offset: 0.0,
            external_conflict: false,
        });
        normalize_pin_order(&mut self.tabs);
        if self.prose_edit.is_none() {
            self.active_tab_id = Some(tab_id);
            if let Some(bytes) = pdf_bytes {
                self.render_generation = self.render_generation.wrapping_add(1);
                self.render_cache = None;
                self.outline.headings.clear();
                self.list_state.reset(0);
                self.start_pdf_session(path, fingerprint, bytes);
            } else {
                self.sync_active_tab_artifacts(cx);
            }
        }
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
    }

    pub fn close_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if self.active_tab_id.as_deref() == Some(tab_id) && !self.save_prose(cx) {
            return;
        }
        if let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) {
            let tab = self.tabs.remove(idx);
            self.recently_closed.push((idx, tab));
            if self.recently_closed.len() > 10 {
                self.recently_closed.remove(0);
            }
            if self.active_tab_id.as_deref() == Some(tab_id) {
                self.active_tab_id = self
                    .tabs
                    .get(idx.min(self.tabs.len().saturating_sub(1)))
                    .map(|t| t.id.clone());
                self.sync_active_tab_artifacts(cx);
            }
            persist_tabs(
                &self.state.storage.db,
                &self.tabs,
                self.active_tab_id.as_deref(),
            );
            cx.notify();
        }
    }

    pub fn toggle_pin_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            t.pinned = !t.pinned;
            normalize_pin_order(&mut self.tabs);
            persist_tabs(
                &self.state.storage.db,
                &self.tabs,
                self.active_tab_id.as_deref(),
            );
            cx.notify();
        }
    }

    pub fn flush_pending_saves(&mut self, _cx: &mut Context<Self>) {
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
    }

    fn sync_active_tab_artifacts(&mut self, cx: &mut Context<Self>) {
        self.refresh_active_tab_artifacts(false, cx);
    }

    fn start_pdf_session(&mut self, path: PathBuf, fingerprint: String, bytes: Vec<u8>) {
        self.pdf_generation = self.pdf_generation.wrapping_add(1);
        let generation = self.pdf_generation;
        self.pdf_state = Some(PdfViewerState::new(path, fingerprint, generation));
        self.pdf_worker.send(PdfWorkerRequest::OpenBytes {
            generation,
            bytes,
            password: None,
        });
    }

    fn refresh_active_tab_artifacts(&mut self, retain_layout: bool, cx: &mut Context<Self>) {
        self.render_generation = self.render_generation.wrapping_add(1);
        let generation = self.render_generation;
        self.smooth_scroll.cancel();
        self.text_scroll_handle
            .set_offset(gpui::point(px(0.0), px(0.0)));
        self.code_line_numbers_off.clear();
        self.code_wrap.clear();
        self.code_expanded.clear();
        self.mermaid_zoom.clear();
        self.mermaid_show_source.clear();
        self.trace_players.clear();
        self.trace_play_gen = self.trace_play_gen.wrapping_add(1);
        self.lightbox_image = None;
        self.pdf_state = None;
        let Some(tab) = self.active_tab().cloned() else {
            self.outline.headings.clear();
            self.render_cache = None;
            self.list_state.reset(0);
            return;
        };
        if tab.is_pdf()
            && let Some(path) = tab.path
        {
            self.render_cache = None;
            self.outline.headings.clear();
            self.list_state.reset(0);
            let worker_path = path.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { open_pdf_file(&worker_path) })
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    if ws.render_generation != generation {
                        return;
                    }
                    match result {
                        Ok(pdf) => {
                            if let Some(tab) = ws.active_tab_mut() {
                                tab.fingerprint = Some(pdf.fingerprint.clone());
                                tab.external_conflict = false;
                            }
                            ws.error = None;
                            ws.start_pdf_session(path, pdf.fingerprint, pdf.bytes);
                        }
                        Err(error) => ws.error = Some(error.to_string()),
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        if tab.is_markdown() {
            if !retain_layout {
                self.outline.headings.clear();
                self.outline.active_slug = None;
                self.render_cache = None;
                self.list_state.reset(0);
            }
            let tab_id = tab.id.clone();
            let content = tab.content.clone();
            let title = tab.title.clone();
            let doc_path = tab.path.clone();
            cx.spawn(async move |this, cx| {
                let cache = cx
                    .background_executor()
                    .spawn(async move {
                        TypesetDocumentCache::build(&tab_id, &content, &title, doc_path.as_deref())
                    })
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    if ws.render_generation != generation {
                        return;
                    }
                    ws.outline.headings = cache.doc.outline.clone();
                    ws.trace_players.clear();
                    for block in &cache.doc.blocks {
                        if let Block::VizBlock {
                            raw,
                            is_chart_preset,
                            source_range,
                        } = block
                            && let Ok(ParsedVizSpec::Trace(player)) = parse_viz_block_with_dir(
                                raw,
                                *is_chart_preset,
                                cache.doc_dir.as_deref(),
                            )
                        {
                            ws.trace_players.insert(source_range.start, player);
                        }
                    }
                    if retain_layout {
                        if ws.list_state.item_count() == cache.block_count() {
                            ws.list_state.remeasure();
                        } else {
                            let offset = ws.list_state.logical_scroll_top();
                            ws.list_state.reset(cache.block_count());
                            ws.list_state.scroll_to(offset);
                        }
                    } else {
                        ws.list_state.reset(cache.block_count());
                    }
                    ws.render_cache = Some(Arc::new(cache));
                    cx.notify();
                });
            })
            .detach();
        } else {
            self.outline.headings.clear();
            self.render_cache = None;
            self.list_state.reset(0);
        }
    }

    fn toggle_prose_mode(&mut self, cx: &mut Context<Self>) {
        if self.prose_mode && !self.save_prose(cx) {
            return;
        }
        self.prose_mode = !self.prose_mode;
        if self.prose_mode {
            self.set_status_notice("Click text to edit. Enter saves. Escape cancels.", cx);
        }
        cx.notify();
    }

    fn begin_prose_edit(&mut self, hit: ProseHit, window: &mut Window, cx: &mut Context<Self>) {
        if self.prose_edit.is_some() {
            self.set_status_notice("Press Enter to save this edit or Escape to cancel.", cx);
            return;
        }
        let Some(tab) = self
            .active_tab()
            .filter(|tab| tab.path.is_some() && tab.fingerprint.is_some() && !tab.dirty)
        else {
            return;
        };
        let Some(cache) = self
            .render_cache
            .as_ref()
            .filter(|cache| cache.content_hash == hash_content(&tab.content))
        else {
            return;
        };
        let Some(block_index) = cache
            .doc
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&hit.block.start))
        else {
            return;
        };
        let Some(target) =
            ProseTarget::find(&tab.content, hit.block, hit.context, hit.run, &hit.text)
        else {
            self.set_status_notice(
                "This text uses Markdown structure that requires source editing.",
                cx,
            );
            return;
        };
        let tab_id = tab.id.clone();
        let draft = ProseDraft::begin(
            target,
            hit.cursor,
            |this: &mut Self, cx| {
                if let Some(edit) = &this.prose_edit {
                    this.list_state
                        .remeasure_items(edit.block_index..edit.block_index + 1);
                    cx.notify();
                }
            },
            |this, cx| {
                this.save_prose(cx);
            },
            window,
            cx,
        );
        self.prose_edit = Some(ActiveProseEdit {
            tab_id,
            block_index,
            draft,
        });
        cx.notify();
    }

    pub fn save_prose(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.prose_edit.as_ref() else {
            return true;
        };
        let Some(tab) = self.active_tab().filter(|tab| tab.id == edit.tab_id) else {
            return false;
        };
        if !edit.draft.is_changed(cx) {
            self.prose_edit = None;
            cx.notify();
            return true;
        }
        let Some(content) = edit.draft.rewrite(&tab.content, cx) else {
            self.error = Some("Enter text that keeps the current Markdown block intact.".into());
            cx.notify();
            return false;
        };
        let (Some(path), Some(fingerprint)) = (&tab.path, &tab.fingerprint) else {
            return false;
        };
        let saved = match save_text_file(
            path,
            &content,
            Some(fingerprint),
            tab.line_ending,
            tab.has_bom,
            false,
        ) {
            Ok(saved) => saved,
            Err(error) => {
                self.error = Some(format!("Could not save text: {error}"));
                cx.notify();
                return false;
            }
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.saved_content.clone_from(&content);
            tab.content = content;
            tab.fingerprint = Some(saved.fingerprint);
            tab.external_conflict = false;
        }
        self.prose_edit = None;
        self.error = None;
        self.refresh_active_tab_artifacts(true, cx);
        self.set_status_notice("Text saved", cx);
        true
    }

    fn toggle_checkbox(&mut self, tab_id: &str, marker_start: usize, cx: &mut Context<Self>) {
        let Some(tab) = self
            .active_tab_mut()
            .filter(|tab| tab.id == tab_id && !tab.dirty)
        else {
            return;
        };
        let (Some(path), Some(fingerprint)) = (&tab.path, &tab.fingerprint) else {
            return;
        };
        let Some(updated) = toggle_task_marker(&tab.content, marker_start) else {
            return;
        };
        let checked = updated.as_bytes()[marker_start + 1] == b'x';
        match save_text_file(
            path,
            &updated,
            Some(fingerprint),
            tab.line_ending,
            tab.has_bom,
            false,
        ) {
            Ok(saved) => {
                tab.saved_content.clone_from(&updated);
                let content_hash = hash_content(&updated);
                tab.content = updated;
                tab.fingerprint = Some(saved.fingerprint);
                tab.external_conflict = false;
                self.error = None;
                if let Some(cache) = self.render_cache.as_mut() {
                    let cache = Arc::make_mut(cache);
                    cache.content_hash = content_hash;
                    update_task_marker(&mut cache.doc.blocks, marker_start, checked);
                }
            }
            Err(error) => {
                tab.external_conflict =
                    matches!(error.code(), "EXTERNAL_CONFLICT" | "FILE_NOT_FOUND");
                self.error = Some(format!("Could not save checkbox state: {error}"));
            }
        }
        cx.notify();
    }

    fn handle_trace_action(
        &mut self,
        block_start: usize,
        action: TraceAction,
        cx: &mut Context<Self>,
    ) {
        let Some(player) = self.trace_players.get_mut(&block_start) else {
            return;
        };
        match action {
            TraceAction::First => player.reset(),
            TraceAction::Prev => {
                player.playing = false;
                player.step_backward();
            }
            TraceAction::Next => {
                player.playing = false;
                player.step_forward();
            }
            TraceAction::Last => player.jump_last(),
            TraceAction::CycleSpeed => player.cycle_speed(),
            TraceAction::SetStep(ix) => {
                player.playing = false;
                if ix < player.steps.len() {
                    player.current_index = ix;
                }
            }
            TraceAction::PlayPause => {
                player.playing = !player.playing;
                if player.playing {
                    self.trace_play_gen = self.trace_play_gen.wrapping_add(1);
                    let generation = self.trace_play_gen;
                    let delay_ms = (600.0 / player.speed.max(0.25)) as u64;
                    cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(delay_ms))
                                .await;
                            let keep_going = this.update(cx, |ws, cx| {
                                if ws.trace_play_gen != generation {
                                    return false;
                                }
                                if let Some(p) = ws.trace_players.get_mut(&block_start)
                                    && p.playing
                                {
                                    p.step_forward();
                                    cx.notify();
                                    return p.playing;
                                }
                                false
                            });
                            if !matches!(keep_going, Ok(true)) {
                                break;
                            }
                        }
                    })
                    .detach();
                }
            }
        }
        cx.notify();
    }

    fn jump_to_heading_slug(&mut self, slug: &str, cx: &mut Context<Self>) {
        let Some(cache) = self.render_cache.as_ref() else {
            return;
        };
        if let Some(ix) = cache
            .doc
            .blocks
            .iter()
            .position(|b| matches!(b, Block::Heading { slug: s, .. } if s == slug))
        {
            self.outline.active_slug = Some(slug.to_string());
            self.list_state.scroll_to_reveal_item(ix);
            cx.notify();
        }
    }

    fn launch_file_externally(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let preferred_editor = self
            .state
            .storage
            .settings
            .get()
            .unwrap_or_default()
            .preferred_editor_path;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { open_file_externally(&path, preferred_editor.as_deref()) })
                .await;
            if let Err(error) = result {
                let _ = this.update(cx, |workspace, cx| {
                    workspace.error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn launch_external_url(&mut self, url: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { open_external_url(&url) })
                .await;
            if let Err(error) = result {
                let _ = this.update(cx, |workspace, cx| {
                    workspace.error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn handle_reader_link(&mut self, href: &str, cx: &mut Context<Self>) {
        match classify_link(href) {
            LinkClassification::Anchor => {
                let slug = href.trim().trim_start_matches('#');
                self.jump_to_heading_slug(slug, cx);
            }
            LinkClassification::LocalRelative => {
                let Some(base_path) = self.active_tab().and_then(|t| t.path.clone()) else {
                    return;
                };
                match open_relative_file(&base_path, href) {
                    Ok(target) => self.open_file_path(Path::new(&target.path), cx),
                    Err(err) => {
                        self.error = Some(err.to_string());
                        cx.notify();
                    }
                }
            }
            LinkClassification::ExternalHttp | LinkClassification::Mailto => {
                self.launch_external_url(href.to_string(), cx);
            }
            LinkClassification::Blocked => {}
        }
    }

    fn request_pdf_visible_pages(&mut self) {
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        if pdf.page_count == 0 {
            return;
        }
        let current = pdf.current_page;
        let pages = [
            Some(current),
            current.checked_sub(1),
            (current + 1 < pdf.page_count).then_some(current + 1),
        ];
        for page_index in pages.into_iter().flatten() {
            Self::request_pdf_page(&self.pdf_worker, pdf, page_index);
        }
    }

    fn request_pdf_page(worker: &PdfWorkerHandle, pdf: &mut PdfViewerState, page_index: usize) {
        let key = pdf.page_key(page_index);
        if pdf.queue_page(key)
            && !worker.send(PdfWorkerRequest::RenderPage {
                key,
                target_width_px: (PDF_BASE_RASTER_WIDTH * pdf.zoom).clamp(240.0, 2400.0) as i32,
            })
        {
            pdf.finish_page_request(key);
            pdf.error = Some("The PDF renderer is unavailable.".into());
        }
    }

    fn change_pdf_page(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        if pdf.page_count == 0 {
            return;
        }
        pdf.current_page =
            (pdf.current_page as isize + delta).clamp(0, pdf.page_count as isize - 1) as usize;
        let page_num_str = format!("{}", pdf.current_page + 1);
        self.pdf_page_input
            .update(cx, |input, cx| input.set_text(page_num_str, cx));
        self.request_pdf_visible_pages();
        cx.notify();
    }

    fn jump_pdf_page(&mut self, target_zero_based: usize, cx: &mut Context<Self>) {
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        if pdf.page_count == 0 {
            return;
        }
        pdf.current_page = target_zero_based.min(pdf.page_count - 1);
        let page_num_str = format!("{}", pdf.current_page + 1);
        self.pdf_page_input
            .update(cx, |input, cx| input.set_text(page_num_str, cx));
        self.request_pdf_visible_pages();
        cx.notify();
    }

    fn set_pdf_zoom(&mut self, next_zoom: f32, cx: &mut Context<Self>) {
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        pdf.zoom = next_zoom.clamp(0.4, 3.0);
        self.request_pdf_visible_pages();
        cx.notify();
    }

    fn rotate_pdf_cw(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        pdf.rotate_cw();
        self.request_pdf_visible_pages();
        cx.notify();
    }

    fn search_pdf_text(&mut self, cx: &mut Context<Self>) {
        let query = self.pdf_search_input.read(cx).text().trim().to_string();
        let Some(pdf) = &mut self.pdf_state else {
            return;
        };
        pdf.search_query = query.clone();
        pdf.search_hits.clear();
        self.pdf_search_hit_index = 0;
        pdf.search_pending = !query.is_empty();
        if pdf.search_pending
            && !self.pdf_worker.send(PdfWorkerRequest::SearchText {
                generation: pdf.generation,
                query,
            })
        {
            pdf.search_pending = false;
            pdf.error = Some("The PDF renderer is unavailable.".into());
        }
        cx.notify();
    }

    fn cycle_pdf_search_hit(&mut self, delta: isize, cx: &mut Context<Self>) {
        let hits = self
            .pdf_state
            .as_ref()
            .map(|p| p.search_hits.clone())
            .unwrap_or_default();
        if hits.is_empty() {
            return;
        }
        let next =
            (self.pdf_search_hit_index as isize + delta).rem_euclid(hits.len() as isize) as usize;
        self.pdf_search_hit_index = next;
        let target_page = hits[next];
        self.jump_pdf_page(target_page, cx);
    }

    fn drain_pdf_worker(&mut self, cx: &mut Context<Self>) {
        while let Ok(msg) = self.pdf_worker.rx.try_recv() {
            match msg {
                PdfWorkerResponse::Opened {
                    generation,
                    page_count,
                    outline,
                } => {
                    if let Some(pdf) = &mut self.pdf_state
                        && pdf.generation == generation
                    {
                        pdf.page_count = page_count;
                        pdf.outline = outline;
                        if page_count > 0 {
                            Self::request_pdf_page(&self.pdf_worker, pdf, pdf.current_page);
                        }
                        cx.notify();
                    }
                }
                PdfWorkerResponse::PageRendered { key, result } => {
                    if let Some(pdf) = &mut self.pdf_state
                        && pdf.generation == key.generation
                    {
                        pdf.finish_page_request(key);
                        let is_current = key == pdf.page_key(pdf.current_page);
                        match result {
                            Ok(bitmap) => {
                                pdf.insert_cached_page(key, bitmap);
                                if is_current {
                                    pdf.error = None;
                                }
                            }
                            Err(message) if is_current => pdf.error = Some(message),
                            Err(_) => {}
                        }
                        cx.notify();
                    }
                }
                PdfWorkerResponse::SearchResults {
                    generation,
                    query,
                    pages,
                } => {
                    if let Some(pdf) = &mut self.pdf_state
                        && pdf.generation == generation
                        && pdf.accept_search_results(&query, pages)
                    {
                        if let Some(&first_page) = pdf.search_hits.first() {
                            self.jump_pdf_page(first_page, cx);
                        } else {
                            cx.notify();
                        }
                    }
                }
                PdfWorkerResponse::Error {
                    generation,
                    message,
                } => {
                    if let Some(pdf) = &mut self.pdf_state
                        && pdf.generation == generation
                    {
                        pdf.error = Some(message);
                        cx.notify();
                    }
                }
            }
        }
    }
}

impl Render for TypesetWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drain_pdf_worker(cx);
        let mut theme = GraphiteTheme::default();
        theme.text_primary = gpui::rgb(0xd8dee9).into();
        let prefs = self.state.storage.ui_preferences.get().unwrap_or_default();
        let ui_scale = prefs.ui_scale;
        let viewport_width = f32::from(window.viewport_size().width).max(320.0);

        if let Some(cache) = self.render_cache.as_ref()
            && self.active_tab().is_some_and(|t| t.is_markdown())
        {
            let top_ix = self.list_state.logical_scroll_top().item_ix;
            let mut active_heading = None;
            for (ix, block) in cache.doc.blocks.iter().enumerate() {
                if ix > top_ix {
                    break;
                }
                if let Block::Heading { slug, .. } = block {
                    active_heading = Some(slug.clone());
                }
            }
            if active_heading.is_some() {
                self.outline.active_slug = active_heading;
            }
        }

        let this_open = cx.entity().clone();
        let this_outline = cx.entity().clone();

        let tab_bar = div()
            .w_full()
            .h(scale_px(36.0, ui_scale))
            .px(scale_px(10.0, ui_scale))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border_subtle)
            .flex()
            .items_center()
            .justify_between()
            .gap(scale_px(8.0, ui_scale))
            .child(
                div()
                    .id("typeset-tab-strip")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .children(self.tabs.iter().map(|tab| {
                        let active = self.active_tab_id.as_deref() == Some(tab.id.as_str());
                        let tid_sel = tab.id.clone();
                        let tid_mid = tab.id.clone();
                        let tid_ctx = tab.id.clone();
                        let tid_drop = tab.id.clone();
                        let tid_pin = tab.id.clone();
                        let tid_close = tab.id.clone();
                        let h_sel = cx.entity().clone();
                        let h_mid = cx.entity().clone();
                        let h_ctx = cx.entity().clone();
                        let h_drop = cx.entity().clone();
                        let h_pin = cx.entity().clone();
                        let h_close = cx.entity().clone();
                        div()
                            .id(gpui::SharedString::from(format!("ts-tab-{}", tab.id)))
                            .h(scale_px(26.0, ui_scale))
                            .px(scale_px(8.0, ui_scale))
                            .rounded(px(4.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(scale_px(5.0, ui_scale))
                            .cursor_pointer()
                            .when(active, |el| {
                                el.bg(theme.bg_elevated)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .text_color(theme.text_primary)
                            })
                            .when(!active, |el| {
                                el.text_color(theme.text_secondary)
                                    .hover(|s| s.bg(theme.bg_subtle))
                            })
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                h_sel.update(cx, |ts, cx| {
                                    ts.dragging_tab_id = Some(tid_sel.clone());
                                    ts.select_tab(&tid_sel, cx);
                                });
                            })
                            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                                h_drop.update(cx, |ts, cx| {
                                    if let Some(dragged) = ts.dragging_tab_id.take() {
                                        ts.reorder_tab_to(&dragged, &tid_drop, cx);
                                    }
                                });
                            })
                            .on_mouse_down(MouseButton::Middle, move |_, _, cx| {
                                h_mid.update(cx, |ts, cx| ts.close_tab(&tid_mid, cx));
                            })
                            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                                h_ctx.update(cx, |ts, cx| {
                                    ts.tab_context_menu_id = Some(tid_ctx.clone());
                                    cx.notify();
                                });
                            })
                            .when(tab.pinned, |el| {
                                el.child(
                                    div()
                                        .id(gpui::SharedString::from(format!("ts-pin-{}", tab.id)))
                                        .p(px(2.0))
                                        .rounded(px(3.0))
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            h_pin.update(cx, |ts, cx| {
                                                ts.toggle_pin_tab(&tid_pin, cx);
                                            });
                                        })
                                        .child(render_icon(
                                            IconKind::Pin,
                                            scale_px(11.0, ui_scale),
                                            theme.accent,
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .max_w(px(180.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .child(if tab.dirty {
                                        format!("{} •", tab.title)
                                    } else {
                                        tab.title.clone()
                                    }),
                            )
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!("ts-close-{}", tab.id)))
                                    .w(scale_px(16.0, ui_scale))
                                    .h(scale_px(16.0, ui_scale))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(3.0))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        cx.stop_propagation();
                                        h_close.update(cx, |ts, cx| ts.close_tab(&tid_close, cx));
                                    })
                                    .child(render_icon(
                                        IconKind::Close,
                                        scale_px(10.0, ui_scale),
                                        theme.text_muted,
                                    )),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(6.0, ui_scale))
                    .child(
                        action_button(
                            "ts-open-btn",
                            "Open…",
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                this_open.update(cx, |ts, cx| ts.open_file_dialog(cx));
                            },
                        ),
                    )
                    .child(
                        action_button(
                            "ts-outline-btn",
                            "Outline",
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                this_outline.update(cx, |ts, cx| {
                                    ts.outline.open = !ts.outline.open;
                                    cx.notify();
                                });
                            },
                        ),
                    ),
            );

        enum BodyKind {
            Pdf {
                error: Option<String>,
                image: Option<(Arc<gpui::RenderImage>, f32, f32)>,
                page: usize,
                count: usize,
                zoom: f32,
                outline: Vec<crate::typeset::pdf::PdfOutlineItem>,
                search_hits: Vec<usize>,
                search_feedback: Option<&'static str>,
            },
            Markdown {
                tab_id: String,
            },
            Loading,
            PlainText(String, bool),
            Empty,
        }

        let body_kind = if let Some(tab) = self.active_tab() {
            if tab.is_pdf() {
                let (error, image, page, count, zoom, outline, search_hits, search_feedback) = self
                    .pdf_state
                    .as_ref()
                    .map(|pdf| {
                        let key = pdf.page_key(pdf.current_page);
                        let image = pdf.cache.get(&key).map(|bitmap| {
                            (
                                Arc::clone(&bitmap.image),
                                bitmap.width as f32,
                                bitmap.height as f32,
                            )
                        });
                        (
                            pdf.error.clone(),
                            image,
                            pdf.current_page,
                            pdf.page_count,
                            pdf.zoom,
                            pdf.outline.clone(),
                            pdf.search_hits.clone(),
                            if pdf.search_pending {
                                Some("Searching…")
                            } else if !pdf.search_query.is_empty() && pdf.search_hits.is_empty() {
                                Some("No matching pages")
                            } else {
                                None
                            },
                        )
                    })
                    .unwrap_or((None, None, 0, 0, 1.0, Vec::new(), Vec::new(), None));
                BodyKind::Pdf {
                    error,
                    image,
                    page,
                    count,
                    zoom,
                    outline,
                    search_hits,
                    search_feedback,
                }
            } else if tab.is_markdown() {
                if self
                    .render_cache
                    .as_ref()
                    .is_some_and(|cache| cache.tab_id == tab.id)
                {
                    BodyKind::Markdown {
                        tab_id: tab.id.clone(),
                    }
                } else {
                    BodyKind::Loading
                }
            } else {
                BodyKind::PlainText(tab.content.clone(), tab.kind == DocumentKind::Json)
            }
        } else if !self.pending_opens.is_empty() {
            BodyKind::Loading
        } else {
            BodyKind::Empty
        };

        let body = match body_kind {
            BodyKind::Pdf {
                error: pdf_error,
                image: pdf_image,
                page,
                count,
                zoom,
                outline: pdf_outline,
                search_hits,
                search_feedback,
            } => {
                let page_padding = scale_px(20.0, ui_scale);
                let outline_width = if self.pdf_outline_open && !pdf_outline.is_empty() {
                    f32::from(scale_px(240.0, ui_scale))
                } else {
                    0.0
                };
                let page_width = viewport_width - outline_width - 2.0 * f32::from(page_padding);
                let fit_zoom = (page_width / PDF_BASE_RASTER_WIDTH).clamp(0.4, 3.0);
                let h_ext = cx.entity().clone();
                let h_jump_page = cx.entity().clone();
                let h_zout = cx.entity().clone();
                let h_zin = cx.entity().clone();
                let h_zfit = cx.entity().clone();
                let h_rot = cx.entity().clone();
                let h_out = cx.entity().clone();
                let h_srch = cx.entity().clone();
                let h_find = cx.entity().clone();
                let h_hit_prev = cx.entity().clone();
                let h_hit_next = cx.entity().clone();
                let h_out_jump = cx.entity().clone();

                div()
                        .size_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .px(scale_px(12.0, ui_scale))
                                .py(scale_px(6.0, ui_scale))
                                .bg(theme.bg_surface)
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .gap(scale_px(8.0, ui_scale))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .child(
                                            action_button(
                                                "pdf-previous",
                                                "Prev",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                page == 0,
                                                &theme,
                                                ui_scale,
                                            )
                                            .when(page > 0, |el| {
                                                el.on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|ws, _, _, cx| {
                                                        ws.change_pdf_page(-1, cx)
                                                    }),
                                                )
                                            }),
                                        )
                                        .child(div().w(px(56.0)).child(render_input_box(
                                            &self.pdf_page_input,
                                            &theme,
                                        )))
                                        .child(
                                            action_button(
                                                "pdf-go-page",
                                                format!("/ {}", count.max(1)),
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_jump_page.update(cx, |ws, cx| {
                                                    if let Ok(n) = ws
                                                        .pdf_page_input
                                                        .read(cx)
                                                        .text()
                                                        .trim()
                                                        .parse::<usize>()
                                                        && n >= 1
                                                    {
                                                        ws.jump_pdf_page(n - 1, cx);
                                                    }
                                                });
                                            }),
                                        )
                                        .child(
                                            action_button(
                                                "pdf-next",
                                                "Next",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                page + 1 >= count,
                                                &theme,
                                                ui_scale,
                                            )
                                            .when(page + 1 < count, |el| {
                                                el.on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|ws, _, _, cx| {
                                                        ws.change_pdf_page(1, cx)
                                                    }),
                                                )
                                            }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .child(
                                            icon_button(
                                                "pdf-zoom-out",
                                                render_icon(IconKind::ZoomOut, scale_px(14.0, ui_scale), theme.text_secondary),
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_zout.update(cx, |ws, cx| {
                                                    ws.set_pdf_zoom(zoom - 0.15, cx)
                                                });
                                            }),
                                        )
                                        .child(
                                            div()
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(theme.text_secondary)
                                                .child(format!("{:.0}%", zoom * 100.0)),
                                        )
                                        .child(
                                            icon_button(
                                                "pdf-zoom-in",
                                                render_icon(IconKind::ZoomIn, scale_px(14.0, ui_scale), theme.text_secondary),
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_zin.update(cx, |ws, cx| {
                                                    ws.set_pdf_zoom(zoom + 0.15, cx)
                                                });
                                            }),
                                        )
                                        .child(
                                            action_button(
                                                "pdf-fit-width",
                                                "Fit Width",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_zfit.update(cx, |ws, cx| {
                                                    ws.set_pdf_zoom(fit_zoom, cx)
                                                });
                                            }),
                                        )
                                        .child(
                                            action_button(
                                                "pdf-rotate",
                                                "Rotate 90°",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_rot.update(cx, |ws, cx| ws.rotate_pdf_cw(cx));
                                            }),
                                        )
                                        .when(!pdf_outline.is_empty(), |bar| {
                                            bar.child(
                                                action_button(
                                                    "pdf-outline-btn",
                                                    "PDF Outline",
                                                    if self.pdf_outline_open {
                                                        ButtonVariant::Secondary
                                                    } else {
                                                        ButtonVariant::Ghost
                                                    },
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                    h_out.update(cx, |ws, cx| {
                                                        ws.pdf_outline_open = !ws.pdf_outline_open;
                                                        cx.notify();
                                                    });
                                                }),
                                            )
                                        })
                                        .child(
                                            action_button(
                                                "pdf-search-btn",
                                                "Find",
                                                if self.pdf_search_open {
                                                    ButtonVariant::Secondary
                                                } else {
                                                    ButtonVariant::Ghost
                                                },
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_srch.update(cx, |ws, cx| {
                                                    ws.pdf_search_open = !ws.pdf_search_open;
                                                    cx.notify();
                                                });
                                            }),
                                        ),
                                ),
                        )
                        .when(self.pdf_search_open, |el| {
                            el.child(
                                div()
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(6.0, ui_scale))
                                    .bg(theme.bg_elevated)
                                    .border_b_1()
                                    .border_color(theme.border_subtle)
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ui_scale))
                                    .child(
                                        div()
                                            .w(px(240.0))
                                            .child(render_input_box(&self.pdf_search_input, &theme)),
                                    )
                                    .child(
                                        action_button(
                                            "pdf-find-run",
                                            "Search",
                                            ButtonVariant::Secondary,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            h_find.update(cx, |ws, cx| ws.search_pdf_text(cx));
                                        }),
                                    )
                                    .when_some(search_feedback, |bar, message| {
                                        bar.child(
                                            div()
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(theme.text_secondary)
                                                .child(message),
                                        )
                                    })
                                    .when(!search_hits.is_empty(), |bar| {
                                        let total_hits = search_hits.len();
                                        let cur_hit = self.pdf_search_hit_index + 1;
                                        bar.child(
                                            div()
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(theme.text_secondary)
                                                .child(format!("{cur_hit} / {total_hits} pages")),
                                        )
                                        .child(
                                            action_button(
                                                "pdf-hit-prev",
                                                "Prev",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_hit_prev.update(cx, |ws, cx| {
                                                    ws.cycle_pdf_search_hit(-1, cx)
                                                });
                                            }),
                                        )
                                        .child(
                                            action_button(
                                                "pdf-hit-next",
                                                "Next",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_hit_next.update(cx, |ws, cx| {
                                                    ws.cycle_pdf_search_hit(1, cx)
                                                });
                                            }),
                                        )
                                    }),
                            )
                        })
                        .when_some(pdf_error, |el, err| {
                            let is_dll = err.to_ascii_lowercase().contains("pdfium");
                            el.child(
                                div()
                                    .p(scale_px(16.0, ui_scale))
                                    .flex()
                                    .flex_col()
                                    .gap(scale_px(8.0, ui_scale))
                                    .child(error_banner("PDF error", &err, &theme, ui_scale))
                                    .when(is_dll, |box_el| {
                                        box_el.child(
                                            div()
                                                .p(scale_px(10.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_surface)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(scale_px(12.0, ui_scale))
                                                        .text_color(theme.text_secondary)
                                                        .child("Place pdfium.dll next to graphite.exe or under packaging/windows/runtime/pdfium.dll."),
                                                )
                                                .child(
                                                    action_button(
                                                        "pdf-open-ext",
                                                        "Open externally",
                                                        ButtonVariant::Secondary,
                                                        ButtonSize::Sm,
                                                        false,
                                                        &theme,
                                                        ui_scale,
                                                    )
                                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                        h_ext.update(cx, |ws, cx| {
                                                            if let Some(p) = ws.active_tab().and_then(|t| t.path.clone()) {
                                                                ws.launch_file_externally(p, cx);
                                                            }
                                                        });
                                                    }),
                                                ),
                                        )
                                    }),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .min_w_0()
                                .flex()
                                .when(self.pdf_outline_open && !pdf_outline.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .id("pdf-outline-drawer")
                                            .w(scale_px(240.0, ui_scale))
                                            .flex_shrink_0()
                                            .h_full()
                                            .overflow_y_scroll()
                                            .p(scale_px(10.0, ui_scale))
                                            .bg(theme.bg_surface)
                                            .border_r_1()
                                            .border_color(theme.border_subtle)
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.0))
                                            .children(pdf_outline.into_iter().enumerate().map(|(ix, item)| {
                                                let h = h_out_jump.clone();
                                                let p_target = item.page_index;
                                                div()
                                                    .id(gpui::SharedString::from(format!("pdf-out-{ix}")))
                                                    .px(px(6.0))
                                                    .py(px(4.0))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .text_size(scale_px(12.0, ui_scale))
                                                    .text_color(theme.text_secondary)
                                                    .when_some(p_target, |el, pg| {
                                                        el.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                            h.update(cx, |ws, cx| ws.jump_pdf_page(pg, cx));
                                                        })
                                                    })
                                                    .child(item.title)
                                            })),
                                    )
                                })
                                .child(
                                    div()
                                        .id("pdf-page-scroll")
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .overflow_y_scroll()
                                        .overflow_x_scroll()
                                        .p(page_padding)
                                        .flex()
                                        .children(pdf_image.map(|(image, width, height)| {
                                            img(image).flex_shrink_0().mx_auto().w(px(width)).h(px(height))
                                        })),
                                ),
                        )
                        .into_any_element()
            }
            BodyKind::Loading => div()
                .p(scale_px(24.0, ui_scale))
                .text_color(theme.text_secondary)
                .child("Loading document…")
                .into_any_element(),
            BodyKind::Markdown { tab_id } => {
                let cache_valid = self
                    .render_cache
                    .as_ref()
                    .is_some_and(|c| c.tab_id == tab_id);
                if !cache_valid {
                    self.sync_active_tab_artifacts(cx);
                }
                let layout_key = (
                    prefs.document_width,
                    prefs.typeset_typography.font_family.clone(),
                    prefs.typeset_typography.font_size.to_bits(),
                    prefs.typeset_typography.line_height.to_bits(),
                    ui_scale,
                    viewport_width.round() as u32,
                );
                if self.last_layout_key != Some(layout_key.clone()) {
                    self.last_layout_key = Some(layout_key);
                    self.list_state.remeasure();
                }
                let cache = Arc::clone(self.render_cache.as_ref().unwrap());
                let list_state = self.list_state.clone();
                let doc_width = prefs.document_width;
                let typography = prefs.typeset_typography.clone();
                let ws_copy = cx.entity().clone();
                let ws_lines = cx.entity().clone();
                let ws_wrap = cx.entity().clone();
                let ws_expand = cx.entity().clone();
                let ws_mzoom = cx.entity().clone();
                let ws_msrc = cx.entity().clone();
                let ws_mfull = cx.entity().clone();
                let ws_link = cx.entity().clone();
                let ws_img = cx.entity().clone();
                let ws_jump = cx.entity().clone();
                let ws_trace = cx.entity().clone();
                let ws_checkbox = cx.entity().clone();
                let prose_owner = cx.entity().downgrade();
                let prose_mode = self.prose_mode;
                let checkbox_tab = self
                    .active_tab()
                    .filter(|tab| {
                        !prose_mode && tab.path.is_some() && tab.fingerprint.is_some() && !tab.dirty
                    })
                    .map(|tab| tab.id.clone());
                let callbacks = ReaderCallbacks {
                    viewport_width,
                    copied_code_start: self.copied_code_start,
                    code_line_numbers_off: self.code_line_numbers_off.clone(),
                    code_wrap: self.code_wrap.clone(),
                    code_expanded: self.code_expanded.clone(),
                    mermaid_zoom: self.mermaid_zoom.clone(),
                    mermaid_show_source: self.mermaid_show_source.clone(),
                    trace_players: self.trace_players.clone(),
                    on_copy_code: Some(Arc::new(move |block_start, _window, cx| {
                        ws_copy.update(cx, |ws, cx| {
                            ws.copied_code_gen = ws.copied_code_gen.wrapping_add(1);
                            let gen_id = ws.copied_code_gen;
                            ws.copied_code_start = Some(block_start);
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_secs(2))
                                    .await;
                                let _ = this.update(cx, |ws, cx| {
                                    if ws.copied_code_gen == gen_id {
                                        ws.copied_code_start = None;
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        });
                    })),
                    on_toggle_code_lines: Some(Arc::new(move |block_start, _window, cx| {
                        ws_lines.update(cx, |ws, cx| {
                            if !ws.code_line_numbers_off.remove(&block_start) {
                                ws.code_line_numbers_off.insert(block_start);
                            }
                            cx.notify();
                        });
                    })),
                    on_toggle_code_wrap: Some(Arc::new(move |block_start, _window, cx| {
                        ws_wrap.update(cx, |ws, cx| {
                            if !ws.code_wrap.remove(&block_start) {
                                ws.code_wrap.insert(block_start);
                            }
                            cx.notify();
                        });
                    })),
                    on_toggle_code_expand: Some(Arc::new(move |block_start, _window, cx| {
                        ws_expand.update(cx, |ws, cx| {
                            if !ws.code_expanded.remove(&block_start) {
                                ws.code_expanded.insert(block_start);
                            }
                            ws.list_state.remeasure();
                            cx.notify();
                        });
                    })),
                    on_mermaid_zoom: Some(Arc::new(move |block_start, zoom, _window, cx| {
                        ws_mzoom.update(cx, |ws, cx| {
                            ws.mermaid_zoom.insert(block_start, zoom);
                            ws.list_state.remeasure();
                            cx.notify();
                        });
                    })),
                    on_mermaid_source: Some(Arc::new(move |block_start, _window, cx| {
                        ws_msrc.update(cx, |ws, cx| {
                            if !ws.mermaid_show_source.remove(&block_start) {
                                ws.mermaid_show_source.insert(block_start);
                            }
                            ws.list_state.remeasure();
                            cx.notify();
                        });
                    })),
                    on_mermaid_fullscreen: Some(Arc::new(move |ri, w, h, _window, cx| {
                        ws_mfull.update(cx, |ws, cx| {
                            ws.lightbox_image = Some(("Mermaid Diagram".to_string(), ri, w, h));
                            cx.notify();
                        });
                    })),
                    on_open_link: Some(Arc::new(move |href, _window, cx| {
                        ws_link.update(cx, |ws, cx| ws.handle_reader_link(&href, cx));
                    })),
                    on_open_image: Some(Arc::new(move |alt, ri, w, h, _window, cx| {
                        ws_img.update(cx, |ws, cx| {
                            ws.lightbox_image = Some((alt, ri, w, h));
                            cx.notify();
                        });
                    })),
                    on_jump_block: Some(Arc::new(move |block_ix, _window, cx| {
                        ws_jump.update(cx, |ws, cx| {
                            ws.list_state.scroll_to_reveal_item(block_ix);
                            cx.notify();
                        });
                    })),
                    on_trace_action: Some(Arc::new(move |block_start, action, _window, cx| {
                        ws_trace.update(cx, |ws, cx| {
                            ws.handle_trace_action(block_start, action, cx);
                        });
                    })),
                    on_toggle_checkbox: checkbox_tab.map(|id| {
                        Arc::new(move |task_ix, _window: &mut Window, cx: &mut gpui::App| {
                            ws_checkbox.update(cx, |ws, cx| {
                                ws.toggle_checkbox(&id, task_ix, cx);
                            });
                        }) as _
                    }),
                    prose_input: self.prose_edit.as_ref().map(|edit| {
                        (
                            edit.draft.target.block.clone(),
                            edit.draft.target.context,
                            edit.draft.target.run,
                            edit.draft.input.clone(),
                        )
                    }),
                    on_begin_prose_edit: self.prose_mode.then(|| {
                        Arc::new(move |hit, window: &mut Window, cx: &mut gpui::App| {
                            let _ = prose_owner
                                .update(cx, |ws, cx| ws.begin_prose_edit(hit, window, cx));
                        }) as _
                    }),
                };
                let list_el = list(list_state.clone(), move |ix, _window, _cx| {
                    cache.render_block_item(
                        ix,
                        doc_width,
                        &typography,
                        ui_scale,
                        &theme,
                        &callbacks,
                    )
                })
                .size_full();

                let target = SmoothScrollTarget::List(list_state);
                let scroll_view = smooth_scroll_container(
                    "typeset-smooth-scroll",
                    self.smooth_scroll.clone(),
                    target.clone(),
                    list_el,
                );
                div()
                    .size_full()
                    .relative()
                    .bg(theme.bg_canvas)
                    .child(scroll_view)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .child(vertical_scrollbar(
                                "typeset-scrollbar-md",
                                target,
                                self.smooth_scroll.clone(),
                                theme,
                            )),
                    )
                    .into_any_element()
            }
            BodyKind::PlainText(content, is_json) => {
                let scroll_handle = self.text_scroll_handle.clone();
                let max_w = document_max_width_px(prefs.document_width, viewport_width);
                let font_size = scale_px(prefs.typeset_typography.font_size as f32, ui_scale);
                let lh = gpui::relative(prefs.typeset_typography.line_height as f32);
                let (display_text, json_err): (String, Option<String>) = if is_json {
                    match serde_json::from_str::<serde_json::Value>(&content) {
                        Ok(val) => (serde_json::to_string_pretty(&val).unwrap_or(content), None),
                        Err(err) => (
                            content,
                            Some(format!("Invalid JSON ({err}) — showing raw text")),
                        ),
                    }
                } else {
                    (content, None)
                };
                let text_el = div()
                    .id("typeset-scroll-body")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll_handle)
                    .p(scale_px(24.0, ui_scale))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(max_w))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(scale_px(10.0, ui_scale))
                            .when_some(json_err, |el, msg| {
                                el.child(error_banner("Invalid JSON", &msg, &theme, ui_scale))
                            })
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(font_size)
                                    .line_height(lh)
                                    .text_color(theme.text_primary)
                                    .child(display_text),
                            ),
                    );

                let target = SmoothScrollTarget::Div(scroll_handle);
                let scroll_view = smooth_scroll_container(
                    "typeset-smooth-scroll-text",
                    self.smooth_scroll.clone(),
                    target.clone(),
                    text_el,
                );
                div()
                    .size_full()
                    .relative()
                    .child(scroll_view)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .child(vertical_scrollbar(
                                "typeset-scrollbar-txt",
                                target,
                                self.smooth_scroll.clone(),
                                theme,
                            )),
                    )
                    .into_any_element()
            }
            BodyKind::Empty => {
                let recents = recent_document_paths(&self.state.storage.db);
                let h_recent = cx.entity().clone();
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(scale_px(12.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(18.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Typeset Reader"),
                    )
                    .child(
                        div()
                            .text_size(scale_px(13.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Open an MDX, Markdown, text, or PDF document."),
                    )
                    .when(!recents.is_empty(), |el| {
                        el.child(
                            div()
                                .w(px(420.0))
                                .p(scale_px(10.0, ui_scale))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.bg_surface)
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .children(recents.into_iter().take(6).map(|(p, title)| {
                                    let h = h_recent.clone();
                                    let pb = std::path::PathBuf::from(&p);
                                    div()
                                        .id(gpui::SharedString::from(format!("ts-recent-{p}")))
                                        .px(scale_px(8.0, ui_scale))
                                        .py(scale_px(5.0, ui_scale))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            h.update(cx, |ts, cx| ts.open_file_path(&pb, cx));
                                        })
                                        .child(title)
                                })),
                        )
                    })
                    .into_any_element()
            }
        };

        let palette_overlay = if self.palette_open {
            let entries = self.palette_entries(cx);
            let palette_index = self.palette_index;
            let this_exec = cx.entity().clone();
            Some(modal_backdrop(
                "typeset-command-palette",
                div()
                    .key_context("CommandPalette")
                    .flex()
                    .flex_col()
                    .gap(scale_px(8.0, ui_scale))
                    .child(render_input_box(&self.palette_search, &theme))
                    .child(
                        div()
                            .max_h(px(320.0))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(entries.into_iter().enumerate().map(|(index, entry)| {
                                let entry_clone = entry.clone();
                                let h = this_exec.clone();
                                div()
                                    .id(gpui::SharedString::from(format!("ts-pal-{}", entry.id)))
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(6.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .when(index == palette_index, |el| el.bg(theme.accent_subtle))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        h.update(cx, |ws, cx| {
                                            ws.execute_palette_entry(
                                                entry_clone.clone(),
                                                window,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(
                                        div()
                                            .text_size(scale_px(12.5, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(entry.label),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(10.5, ui_scale))
                                            .text_color(theme.text_muted)
                                            .child(entry.detail),
                                    )
                            })),
                    )
                    .into_any_element(),
                &theme,
            ))
        } else {
            None
        };

        let file_menu = if self.file_menu_open {
            let has_path = self.active_tab().is_some_and(|tab| tab.path.is_some());
            let can_open_window = self
                .active_tab()
                .is_some_and(|tab| tab.path.is_some() && !tab.is_pdf());
            let entries = [
                ("open", "Open files…", Some("Ctrl+O"), true),
                (
                    "reopen",
                    "Reopen closed tab",
                    Some("Ctrl+Shift+T"),
                    !self.recently_closed.is_empty(),
                ),
                ("reload", "Reload from disk", None, has_path),
                ("rename", "Rename file…", None, has_path),
                ("reveal", "Reveal in file manager", None, has_path),
                ("copy", "Copy file path", None, has_path),
                ("external", "Open in external editor", None, has_path),
                (
                    "standalone",
                    "Open in standalone window",
                    None,
                    can_open_window,
                ),
            ];
            let handle = cx.entity();
            let rows = entries
                .into_iter()
                .filter(|entry| entry.3)
                .map(|(id, label, shortcut, _)| {
                    let handle = handle.clone();
                    menu_row(
                        format!("typeset-menu-{id}"),
                        label,
                        shortcut,
                        &theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        handle.update(cx, |ws, cx| {
                            ws.file_menu_open = false;
                            match id {
                                "open" => ws.open_file_dialog(cx),
                                "reopen" => ws.reopen_last_closed(cx),
                                "reload" => ws.reload_active(cx),
                                "rename" => ws.begin_rename_active_tab(Some(window), cx),
                                "reveal" | "copy" | "external" | "standalone" => {
                                    if let Some(tab) = ws.active_tab().cloned()
                                        && let Some(path) = tab.path
                                    {
                                        let result = match id {
                                            "reveal" => reveal_file(&path),
                                            "copy" => write_text(&path.display().to_string()),
                                            "external" => {
                                                ws.launch_file_externally(path.clone(), cx);
                                                Ok(())
                                            }
                                            _ => match build_and_record_standalone_viewer(
                                                &ws.state.storage.db,
                                                &path,
                                                &tab.title,
                                            ) {
                                                Ok(record) => {
                                                    open_standalone_viewer_window(
                                                        ws.state.clone(),
                                                        record,
                                                        cx,
                                                    );
                                                    Ok(())
                                                }
                                                Err(err) => Err(err),
                                            },
                                        };
                                        if let Err(err) = result {
                                            ws.error = Some(err.to_string());
                                        }
                                    }
                                }
                                _ => {}
                            }
                            cx.notify();
                        });
                    })
                    .into_any_element()
                })
                .collect::<Vec<_>>();
            Some(modal_backdrop(
                "typeset-file-menu-overlay",
                div().flex().flex_col().children(rows).into_any_element(),
                &theme,
            ))
        } else {
            None
        };

        let tab_ctx_menu = self.tab_context_menu_id.as_ref().and_then(|ctx_id| {
            let tab = self.tabs.iter().find(|t| &t.id == ctx_id)?.clone();
            let has_path = tab.path.is_some();
            let pin_label = if tab.pinned { "Unpin tab" } else { "Pin tab" };
            let items: [(&str, &str, bool); 6] = [
                ("pin", pin_label, true),
                ("copy", "Copy file path", has_path),
                ("reveal", "Reveal in Explorer", has_path),
                ("close", "Close tab", true),
                ("close_others", "Close other tabs", self.tabs.len() > 1),
                ("close_right", "Close tabs to right", true),
            ];
            let handle = cx.entity();
            let rows = items
                .into_iter()
                .filter(|(_, _, enabled)| *enabled)
                .map(|(action_id, label, _)| {
                    let h = handle.clone();
                    let tid = ctx_id.clone();
                    let tpath = tab.path.clone();
                    menu_row(
                        format!("ts-tab-ctx-{action_id}"),
                        label,
                        None,
                        &theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        h.update(cx, |ws, cx| {
                            ws.tab_context_menu_id = None;
                            match action_id {
                                "pin" => ws.toggle_pin_tab(&tid, cx),
                                "copy" => {
                                    if let Some(p) = &tpath {
                                        if let Err(err) = write_text(&p.display().to_string()) {
                                            ws.error = Some(err.to_string());
                                        } else {
                                            ws.set_status_notice("Path copied", cx);
                                        }
                                    }
                                }
                                "reveal" => {
                                    if let Some(p) = &tpath
                                        && let Err(err) = reveal_file(p)
                                    {
                                        ws.error = Some(err.to_string());
                                    }
                                }
                                "close" => ws.close_tab(&tid, cx),
                                "close_others" => ws.close_other_tabs(&tid, cx),
                                "close_right" => ws.close_tabs_to_right(&tid, cx),
                                _ => {}
                            }
                            cx.notify();
                        });
                    })
                    .into_any_element()
                })
                .collect::<Vec<_>>();
            Some(modal_backdrop(
                "typeset-tab-ctx-overlay",
                div().flex().flex_col().children(rows).into_any_element(),
                &theme,
            ))
        });

        let rename_modal = if self.rename_tab_id.is_some() {
            let h_cancel = cx.entity().clone();
            let h_ok = cx.entity().clone();
            Some(modal_backdrop(
                "typeset-rename-modal",
                div()
                    .w(scale_px(360.0, ui_scale))
                    .p(scale_px(14.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(14.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Rename file"),
                    )
                    .child(render_input_box(&self.rename_input, &theme))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                action_button(
                                    "ts-rename-cancel",
                                    "Cancel",
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, _, cx| {
                                        h_cancel.update(cx, |ws, cx| {
                                            ws.rename_tab_id = None;
                                            cx.notify();
                                        });
                                    },
                                ),
                            )
                            .child(
                                action_button(
                                    "ts-rename-confirm",
                                    "Rename",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, _, cx| {
                                        h_ok.update(cx, |ws, cx| ws.confirm_rename_tab(cx));
                                    },
                                ),
                            ),
                    )
                    .into_any_element(),
                &theme,
            ))
        } else {
            None
        };

        let fm_fields = self
            .render_cache
            .as_ref()
            .and_then(|c| c.doc.frontmatter.as_ref())
            .map(|fm| fm.fields.clone())
            .unwrap_or_default();
        let meta_count = fm_fields.len();

        let status = self.active_tab().map(|tab| {
            let path = tab
                .path
                .as_ref()
                .map(|path| {
                    path.display()
                        .to_string()
                        .trim_start_matches(r"\\?\")
                        .to_string()
                })
                .unwrap_or_else(|| "Recovery draft".to_string());
            let kind = match tab.kind {
                DocumentKind::Markdown => "Markdown",
                DocumentKind::Pdf => "PDF",
                DocumentKind::Json => "JSON",
                DocumentKind::PlainText => "Text",
            };
            let words = tab.content.split_whitespace().count();
            let copy_content = tab.content.clone();
            let h_copy_txt = cx.entity().clone();
            let h_meta = cx.entity().clone();
            let h_edit = cx.entity().clone();
            let can_edit = tab.path.is_some();
            div()
                .id("typeset-status")
                .px(scale_px(12.0, ui_scale))
                .py(scale_px(5.0, ui_scale))
                .border_t_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .gap(scale_px(10.0, ui_scale))
                .text_size(scale_px(11.0, ui_scale))
                .text_color(theme.text_secondary)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(path),
                )
                .when_some(self.status_notice.as_ref(), |bar, notice| {
                    bar.child(div().text_color(theme.status_success).child(notice.clone()))
                })
                .when(meta_count > 0, |bar| {
                    bar.child(
                        action_button(
                            "ts-meta-btn",
                            format!("Metadata ({meta_count})"),
                            if self.metadata_popover_open {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            },
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                h_meta.update(cx, |ws, cx| {
                                    ws.metadata_popover_open = !ws.metadata_popover_open;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                })
                .when(tab.kind != DocumentKind::Pdf, |bar| {
                    bar.child(
                        action_button(
                            "ts-copy-doc-text",
                            "Copy text",
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                h_copy_txt.update(cx, |ws, cx| {
                                    if let Err(err) = write_text(&copy_content) {
                                        ws.error = Some(err.to_string());
                                    } else {
                                        ws.set_status_notice("Document text copied", cx);
                                    }
                                });
                            },
                        ),
                    )
                })
                .when(
                    tab.is_markdown()
                        && tab.path.is_some()
                        && tab.fingerprint.is_some()
                        && !tab.dirty,
                    |bar| {
                        bar.child(
                            action_button(
                                "typeset-edit-prose",
                                "Edit text",
                                if self.prose_mode {
                                    ButtonVariant::Secondary
                                } else {
                                    ButtonVariant::Ghost
                                },
                                ButtonSize::Sm,
                                false,
                                &theme,
                                ui_scale,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_prose_mode(cx))),
                        )
                    },
                )
                .child(kind)
                .when(tab.kind != DocumentKind::Pdf, |bar| {
                    bar.child(format!("{words} words"))
                })
                .child(
                    div()
                        .id("typeset-open-external-status")
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_elevated)
                        .when(can_edit, |el| {
                            el.cursor_pointer()
                                .hover(|s| {
                                    s.bg(theme.bg_subtle)
                                        .border_color(theme.border_strong)
                                        .text_color(theme.text_primary)
                                })
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    h_edit.update(cx, |ws, cx| {
                                        if let Some(path) =
                                            ws.active_tab().and_then(|tab| tab.path.clone())
                                        {
                                            ws.launch_file_externally(path, cx);
                                        }
                                    });
                                })
                        })
                        .child(if tab.external_conflict {
                            "Changed on disk"
                        } else if can_edit {
                            "Open externally"
                        } else {
                            "Read-only"
                        }),
                )
        });

        let external_change_banner = self
            .active_tab()
            .filter(|t| t.external_conflict)
            .map(|t| t.id.clone());

        let metadata_popover = if self.metadata_popover_open && !fm_fields.is_empty() {
            Some(
                div()
                    .id("typeset-metadata-popover")
                    .absolute()
                    .right(scale_px(16.0, ui_scale))
                    .bottom(scale_px(36.0, ui_scale))
                    .w(scale_px(320.0, ui_scale))
                    .max_h(scale_px(260.0, ui_scale))
                    .overflow_y_scroll()
                    .p(scale_px(10.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.border_strong)
                    .bg(theme.bg_elevated)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(fm_fields.into_iter().map(|(k, v)| {
                        div()
                            .flex()
                            .justify_between()
                            .gap(scale_px(8.0, ui_scale))
                            .text_size(scale_px(11.5, ui_scale))
                            .child(div().text_color(theme.text_muted).child(k))
                            .child(div().text_color(theme.text_primary).child(v))
                    })),
            )
        } else {
            None
        };

        let lightbox_modal = self.lightbox_image.as_ref().map(|(alt, r_img, w, h)| {
            let max_w = (viewport_width * 0.82).max(240.0);
            let scale = if *w > max_w { max_w / *w } else { 1.0 };
            let disp_w = (*w * scale).max(64.0);
            let disp_h = (*h * scale).max(64.0);
            let h_close = cx.entity().clone();
            modal_backdrop(
                "typeset-lightbox-modal",
                div()
                    .p(scale_px(12.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(8.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(scale_px(12.5, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(if alt.is_empty() {
                                        "Image preview".to_string()
                                    } else {
                                        alt.clone()
                                    }),
                            )
                            .child(
                                action_button(
                                    "ts-lightbox-close",
                                    "Close",
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, _, cx| {
                                        h_close.update(cx, |ws, cx| {
                                            ws.lightbox_image = None;
                                            cx.notify();
                                        });
                                    },
                                ),
                            ),
                    )
                    .child(img(Arc::clone(r_img)).w(px(disp_w)).h(px(disp_h)))
                    .into_any_element(),
                &theme,
            )
        });

        let active_outline_slug = self.outline.active_slug.clone();
        let h_outline_jump = cx.entity().clone();

        div()
            .id("typeset-workspace")
            .on_drop::<gpui::ExternalPaths>(cx.listener(
                |this: &mut Self, paths: &gpui::ExternalPaths, _window, cx| {
                    for path in paths
                        .paths()
                        .iter()
                        .filter(|path| is_accepted_document_path(path))
                    {
                        this.open_file_path(path, cx);
                    }
                },
            ))
            .key_context("Typeset")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_canvas)
            .child(crate::ui::background::dotted_background(theme.bg_canvas))
            .child(tab_bar)
            .when_some(self.error.as_ref(), |el, msg| {
                el.child(
                    div()
                        .px(scale_px(16.0, ui_scale))
                        .pt(scale_px(10.0, ui_scale))
                        .child(error_banner("Document error", msg, &theme, ui_scale)),
                )
            })
            .when_some(external_change_banner, |el, tid| {
                let h_rel = cx.entity().clone();
                let h_dis = cx.entity().clone();
                el.child(
                    div()
                        .px(scale_px(16.0, ui_scale))
                        .py(scale_px(6.0, ui_scale))
                        .bg(theme.status_warning_bg)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(scale_px(12.0, ui_scale))
                                .text_color(theme.status_warning)
                                .child("File changed on disk."),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(scale_px(6.0, ui_scale))
                                .child(
                                    action_button(
                                        "ts-ext-reload",
                                        "Reload from disk",
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        false,
                                        &theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h_rel.update(cx, |ws, cx| ws.reload_active(cx));
                                        },
                                    ),
                                )
                                .child(
                                    action_button(
                                        "ts-ext-dismiss",
                                        "Dismiss",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        false,
                                        &theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h_dis.update(cx, |ws, cx| {
                                                if let Some(t) =
                                                    ws.tabs.iter_mut().find(|t| t.id == tid)
                                                {
                                                    t.external_conflict = false;
                                                }
                                                cx.notify();
                                            });
                                        },
                                    ),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("typeset-body-slot")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .child(body),
                    )
                    .when(
                        self.outline.open && !self.outline.headings.is_empty(),
                        |el| {
                            el.child(
                                div()
                                    .id("typeset-outline")
                                    .absolute()
                                    .top(scale_px(12.0, ui_scale))
                                    .right(scale_px(16.0, ui_scale))
                                    .bottom(scale_px(12.0, ui_scale))
                                    .w(scale_px(270.0, ui_scale))
                                    .overflow_y_scroll()
                                    .p(scale_px(12.0, ui_scale))
                                    .rounded(px(6.0))
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border_strong)
                                    .shadow_lg()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .pb(scale_px(4.0, ui_scale))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_muted)
                                            .child("OUTLINE"),
                                    )
                                    .children(self.outline.headings.iter().map(|h| {
                                        let is_active =
                                            active_outline_slug.as_deref() == Some(h.slug.as_str());
                                        let slug = h.slug.clone();
                                        let h_jump = h_outline_jump.clone();
                                        div()
                                            .id(gpui::SharedString::from(format!(
                                                "ts-out-{}",
                                                h.slug
                                            )))
                                            .pl(px(
                                                ((h.level.saturating_sub(1)) as f32) * 10.0 + 6.0
                                            ))
                                            .pr(px(6.0))
                                            .py(px(3.0))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .when(is_active, |row| row.bg(theme.accent_subtle))
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .text_size(scale_px(12.0, ui_scale))
                                            .text_color(if is_active {
                                                theme.text_primary
                                            } else {
                                                theme.text_secondary
                                            })
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                h_jump.update(cx, |ws, cx| {
                                                    ws.jump_to_heading_slug(&slug, cx);
                                                });
                                            })
                                            .child(h.text.clone())
                                    })),
                            )
                        },
                    ),
            )
            .when_some(status, |el, status| el.child(status))
            .when_some(metadata_popover, |el, pop| el.child(pop))
            .when_some(tab_ctx_menu, |el, menu| el.child(menu))
            .when_some(file_menu, |el, menu| el.child(menu))
            .when_some(rename_modal, |el, modal| el.child(modal))
            .when_some(lightbox_modal, |el, modal| el.child(modal))
            .when_some(palette_overlay, |el, modal| el.child(modal))
            .into_any_element()
    }
}
