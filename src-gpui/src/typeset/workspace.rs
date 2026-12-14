use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Weak};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ListAlignment,
    ListState, MouseButton, ParentElement, Render, ScrollHandle, StatefulInteractiveElement,
    Styled, Window, div, img, list, px,
};
use graphite_core::document_edits::Splice;
use graphite_core::documents::{
    DocumentFileData, LineEnding, PdfBytesData, check_document_status, record_recent_document,
    rename_document_file,
};
use graphite_core::error::AppError;
use graphite_core::state::AppState;
use graphite_core::ui_preferences::DocumentWidth;

use crate::app::aux_windows::open_standalone_viewer_window;
use crate::app::theme::{GraphiteTheme, RAIL_WIDTH_PX, scale_px};
use crate::platform::clipboard::write_text;
use crate::platform::dialogs::{DialogOutcome, FileFilterSpec, pick_open_files, pick_save_file};
use crate::platform::open::{open_external_url, open_file_externally, reveal_file};
use crate::typeset::document_model::{
    Block, InlineMark, InlineMarkId, InlineSourceMap, MappedDocument, SourceByte, TableAlignment,
    VisibleByte, update_task_marker,
};
use crate::typeset::editor::{
    Anchor, EditKind, EditorTransaction, InkEditor, LeafId, Selection, leaf_id_for_source_range,
    source_map_for_leaf,
};
use crate::typeset::files::{
    canonicalize_for_open, is_accepted_document_path, open_pdf_file, open_relative_file,
    open_text_file, save_text_file,
};
use crate::typeset::layout::document_max_width_px;
use crate::typeset::link_policy::{LinkClassification, classify_link};
use crate::typeset::markdown::{
    inject_virtual_blank_blocks, inject_virtual_blank_leaves, join_adjacent_list_items,
    join_adjacent_paragraphs, mapped_cross_paragraph_splice,
    mapped_cross_paragraph_styles_preserved, mapped_empty_list_enter_splice, mapped_format_matches,
    mapped_list_indent_splice, mapped_list_split_splice, mapped_list_split_splices,
    mapped_multiline_insert, mapped_multiline_inserted_styles_match, mapped_replacement_matches,
    mapped_source_splices, mapped_split_splice, mapped_style_range_preserved,
    mapped_toggle_mark_splices, parse_markdown_to_document_mapped, prepare_local_paragraph_patch,
    reconcile_inline_source_maps, reparse_local_paragraph, split_multiline_paste,
    toggle_task_marker,
};
use crate::typeset::outline::OutlineState;
use crate::typeset::palette::{
    TypesetCommand, TypesetPaletteEntry, TypesetPaletteKind, build_typeset_palette_entries,
};
use crate::typeset::pdf::{PDF_BASE_RASTER_WIDTH, PdfViewerState};
use crate::typeset::pdf_worker::{PdfWorkerHandle, PdfWorkerRequest, PdfWorkerResponse};
use crate::typeset::playback::TracePlayer;
use crate::typeset::prose::ink_input_surface;
use crate::typeset::reader::{
    ReaderCallbacks, TableDragPreview, TableEditAction, TableSliceAxis, TableSliceSelection,
    TraceAction, TypesetDocumentCache,
};
use crate::typeset::session::{load_persisted_tabs, persist_tabs, recent_document_paths};
use crate::typeset::smooth_scroll::{
    SmoothScrollController, SmoothScrollTarget, smooth_scroll_container, vertical_scrollbar,
};
use crate::typeset::standalone::build_and_record_standalone_viewer;
use crate::typeset::tabs::{
    DocumentKind, TypesetTab, classify_document_kind, collect_group_names, cycle_tab_index,
    filter_tabs, normalize_group_name, normalize_pin_order, reopen_insert_index,
};
use crate::typeset::viz::{ParsedVizSpec, parse_viz_block_with_dir};
use crate::ui::controls::{ButtonSize, ButtonVariant, action_button, error_banner, icon_button};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::overlays::{menu_row, modal_backdrop};
use crate::ui::text_input::{TextInput, render_input_box};

#[derive(Clone)]
pub enum GroupEditMode {
    Create { assign_tab_id: Option<String> },
    Rename { old_name: String },
}

#[derive(Clone)]
struct LinkEditTarget {
    tab_id: String,
    leaf: LeafId,
    syntax_id: InlineMarkId,
    source_range: std::ops::Range<SourceByte>,
    original_destination: String,
}

struct InkToolbarTooltip(&'static str);

impl Render for InkToolbarTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .text_size(px(11.0))
            .text_color(theme.text_primary)
            .child(self.0)
    }
}

fn compute_block_insert_splice(content: &str, insert_at: usize, snippet: &str) -> (Splice, usize) {
    let at = insert_at.min(content.len());
    let before = &content[..at];
    let after = &content[at..];
    let prefix = if at == 0 || before.ends_with("\n\n") || before.ends_with("\r\n\r\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let suffix = if after.is_empty() {
        "\n"
    } else if after.starts_with("\n\n") || after.starts_with("\r\n\r\n") {
        ""
    } else if after.starts_with('\n') || after.starts_with("\r\n") {
        "\n"
    } else {
        "\n\n"
    };
    let snippet_start = at + prefix.len();
    let splice = Splice {
        range: graphite_core::document_edits::source_range(at..at),
        expected: String::new(),
        insert: format!("{prefix}{snippet}{suffix}"),
    };
    (splice, snippet_start)
}

struct AutosaveSnapshot {
    tab_id: String,
    path_key: PathBuf,
    path: PathBuf,
    content: String,
    fingerprint: String,
    line_ending: LineEnding,
    has_bom: bool,
}

struct FencedCodeEdit<'a> {
    tab: &'a TypesetTab,
    editor: &'a Entity<InkEditor>,
    mapped: &'a crate::typeset::document_model::MappedDocument,
    block_index: usize,
    leaf: LeafId,
    caret_start: usize,
    insert: &'a str,
    updated_code: &'a str,
}

static DOCUMENT_SAVE_LOCKS: LazyLock<Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn document_save_lock(path: &Path) -> Arc<Mutex<()>> {
    let path_key = canonicalize_for_open(path);
    let mut locks = DOCUMENT_SAVE_LOCKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(&path_key).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(path_key, Arc::downgrade(&lock));
    lock
}

fn lock_document_cache(
    cache: &Mutex<TypesetDocumentCache>,
) -> MutexGuard<'_, TypesetDocumentCache> {
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn pending_save_writes(
    save_as: &HashSet<String>,
    save_as_paths: &HashSet<PathBuf>,
    autosave_paths: &HashSet<PathBuf>,
    autosave_queued: &HashSet<String>,
    recovery: &HashSet<String>,
    recovery_queued: &HashMap<String, RecoveryRequest>,
) -> bool {
    !save_as.is_empty()
        || !save_as_paths.is_empty()
        || !autosave_paths.is_empty()
        || !autosave_queued.is_empty()
        || !recovery.is_empty()
        || !recovery_queued.is_empty()
}

fn block_range_contains_cell(block: &Block, cell: &InlineSourceMap) -> bool {
    let range = block.source_range();
    cell.leaf_source.start.get() >= range.start && cell.leaf_source.end.get() <= range.end
}

fn preserves_edit_container(before: &Block, after: &Block) -> bool {
    match (before, after) {
        (
            Block::BlockQuote {
                callout: old_kind,
                blocks: old,
                ..
            },
            Block::BlockQuote {
                callout: new_kind,
                blocks: new,
                ..
            },
        ) => {
            old_kind == new_kind
                && old.len() == new.len()
                && old
                    .iter()
                    .zip(new)
                    .all(|(old, new)| preserves_edit_container(old, new))
        }
        (
            Block::Table {
                headers: old_headers,
                rows: old_rows,
                alignments: old_alignments,
                ..
            },
            Block::Table {
                headers: new_headers,
                rows: new_rows,
                alignments: new_alignments,
                ..
            },
        ) => {
            old_alignments == new_alignments
                && old_headers.len() == new_headers.len()
                && old_rows
                    .iter()
                    .map(Vec::len)
                    .eq(new_rows.iter().map(Vec::len))
        }
        _ => std::mem::discriminant(before) == std::mem::discriminant(after),
    }
}

fn parse_rectangular_table_paste(text: &str) -> Option<Vec<Vec<String>>> {
    let mut normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.ends_with('\n') {
        normalized.pop();
    }
    let rows: Vec<Vec<String>> = normalized
        .split('\n')
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect();
    let width = rows.first()?.len();
    (width > 0 && rows.iter().all(|row| row.len() == width)).then_some(rows)
}

fn encode_markdown_literal(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_punctuation() || ch == ' ' {
                format!("&#{};", ch as u32)
            } else {
                ch.to_string()
            }
        })
        .collect()
}

fn closing_fence_run(line: &str, marker: char) -> usize {
    let trimmed = line.trim_start_matches([' ', '\t']);
    if line.len() - trimmed.len() > 3 || !trimmed.starts_with(marker) {
        return 0;
    }
    let run = trimmed.chars().take_while(|ch| *ch == marker).count();
    if run >= 3 && trimmed[run..].trim().is_empty() {
        run
    } else {
        0
    }
}

fn rewrite_fenced_code_block(
    source: &str,
    block_range: std::ops::Range<usize>,
    expected_code: &str,
    updated_code: &str,
) -> Option<Splice> {
    let raw = source.get(block_range.clone())?;
    let lines: Vec<_> = raw.split_inclusive('\n').collect();
    let opening = *lines.first()?;
    let opening_line = opening.trim_end_matches(['\r', '\n']);
    let prefix = opening_line.trim_start_matches(' ');
    let indent = opening_line.len() - prefix.len();
    if indent > 3 {
        return None;
    }
    let marker = prefix.chars().next()?;
    if !matches!(marker, '`' | '~') {
        return None;
    }
    let fence_len = prefix.chars().take_while(|ch| *ch == marker).count();
    if fence_len < 3 {
        return None;
    }
    let opening_end = opening.len();
    let mut offset = opening_end;
    let mut closing = None;
    for line in lines.iter().skip(1) {
        let content = line.trim_end_matches(['\r', '\n']);
        let run = closing_fence_run(content, marker);
        if run >= fence_len {
            closing = Some((offset, offset + content.len(), run));
        }
        offset += line.len();
    }
    let (closing_start, _, _) = closing?;
    let body_start = block_range.start + opening_end;
    let body_end = block_range.start + closing_start;
    if source.get(body_start..body_end)? != expected_code {
        return None;
    }
    let max_conflicting_run = updated_code
        .lines()
        .map(|line| closing_fence_run(line, marker))
        .max()
        .unwrap_or(0);
    let required_len = if max_conflicting_run >= fence_len {
        max_conflicting_run + 1
    } else {
        fence_len
    };
    let opening_fence_start = indent;
    let opening_fence_end = opening_fence_start + fence_len;
    let mut new_opening = opening.to_owned();
    new_opening.replace_range(
        opening_fence_start..opening_fence_end,
        &marker.to_string().repeat(required_len),
    );
    let close_line = &raw[closing_start..];
    let closing_prefix = close_line.trim_start_matches(' ');
    let closing_indent = close_line.len() - closing_prefix.len();
    let mut new_closing = close_line.to_owned();
    new_closing.replace_range(
        closing_indent..closing_indent + fence_len,
        &marker.to_string().repeat(required_len),
    );
    let mut replacement = new_opening;
    replacement.push_str(updated_code);
    replacement.push_str(&new_closing);
    let expected = source.get(block_range.clone())?.to_owned();
    Some(Splice {
        range: graphite_core::document_edits::source_range(block_range),
        expected,
        insert: replacement,
    })
}

fn code_contains_closing_fence(code: &str, block_source: &str) -> bool {
    let Some(opening) = block_source.split_inclusive('\n').next() else {
        return false;
    };
    let opening = opening
        .trim_end_matches(['\r', '\n'])
        .trim_start_matches(' ');
    let marker = opening.chars().next().unwrap_or('\0');
    if !matches!(marker, '`' | '~') {
        return false;
    }
    let fence_len = opening.chars().take_while(|ch| *ch == marker).count();
    fence_len >= 3
        && code
            .lines()
            .any(|line| closing_fence_run(line, marker) >= fence_len)
}

fn append_virtual_editor_leaf(source: &str, maps: &mut Vec<InlineSourceMap>) {
    if !(source.is_empty() || source.ends_with('\n')) {
        return;
    }
    let offset = source.len();
    if maps.last().is_some_and(|map| {
        map.leaf_source_range() == (offset..offset) && map.visible_text.is_empty()
    }) {
        return;
    }
    maps.push(InlineSourceMap {
        leaf_id: 0,
        leaf_source: SourceByte::new(offset)..SourceByte::new(offset),
        visible_text: String::new(),
        segments: Vec::new(),
        syntax: Vec::new(),
    });
}

fn append_virtual_editor_block(
    source: &str,
    document: &mut crate::typeset::document_model::Document,
) {
    inject_virtual_blank_blocks(source, document);
}

fn parse_editor_mapped(content: &str, title: &str) -> MappedDocument {
    let mut mapped = parse_markdown_to_document_mapped(content, title);
    inject_virtual_blank_leaves(
        content,
        &mapped.document.blocks,
        &mut mapped.inline_source_maps,
    );
    append_virtual_editor_leaf(content, &mut mapped.inline_source_maps);
    append_virtual_editor_block(content, &mut mapped.document);
    mapped
}

enum RecoveryRequest {
    Save {
        path: Option<String>,
        title: String,
        content: String,
        line_ending: LineEnding,
        has_bom: bool,
    },
    Delete,
}

#[derive(Clone)]
enum PendingTabClose {
    One(String),
    Others(String),
    Right(String),
    Rename { tab_id: String, new_name: String },
    Reload(String),
}

enum PendingTabClosePoll {
    Waiting,
    Done,
    Failed,
    Cancelled,
}

enum OpenedDocument {
    Pdf(PdfBytesData),
    Text(DocumentKind, DocumentFileData),
}

fn update_external_conflict_status(
    tab: &mut TypesetTab,
    changed: bool,
    dismissed_tabs: &mut HashSet<String>,
) -> bool {
    if tab.external_conflict == changed {
        return false;
    }
    tab.external_conflict = changed;
    dismissed_tabs.remove(&tab.id);
    true
}

fn can_retry_tab_save(tab: &TypesetTab) -> bool {
    tab.is_markdown()
        && tab.dirty
        && !tab.external_conflict
        && !tab.mixed_line_endings
        && tab.path.is_some()
        && tab.fingerprint.is_some()
}

fn external_conflict_notice_visible(tab: &TypesetTab, dismissed_tabs: &HashSet<String>) -> bool {
    tab.external_conflict && !dismissed_tabs.contains(&tab.id)
}

fn task_toggle_available(tab: &TypesetTab) -> bool {
    tab.is_markdown() && tab.path.is_some() && tab.fingerprint.is_some() && !tab.external_conflict
}

fn shift_source_keyed_cache<T>(cache: &mut HashMap<usize, T>, at: usize, delta: isize) {
    if delta == 0 {
        return;
    }
    let previous = std::mem::take(cache);
    *cache = previous
        .into_iter()
        .map(|(source_start, value)| {
            let next_start = if source_start >= at {
                source_start.saturating_add_signed(delta)
            } else {
                source_start
            };
            (next_start, value)
        })
        .collect();
}

pub struct TypesetWorkspace {
    pub state: Arc<AppState>,
    pub tabs: Vec<TypesetTab>,
    pending_opens: VecDeque<PathBuf>,
    pub active_tab_id: Option<String>,
    editing: bool,
    document_focus: gpui::FocusHandle,
    pub outline: OutlineState,
    pub pdf_worker: PdfWorkerHandle,
    pub pdf_state: Option<PdfViewerState>,
    pub pdf_generation: u64,
    pub error: Option<String>,
    pub render_cache: Option<Arc<Mutex<TypesetDocumentCache>>>,
    pub ink_editors: HashMap<String, Entity<InkEditor>>,
    render_generation: u64,
    reload_generation: u64,
    editor_subscriptions: Vec<gpui::Subscription>,
    autosave_generations: HashMap<String, u64>,
    autosave_paths_in_flight: HashSet<PathBuf>,
    autosave_queued_tabs: HashSet<String>,
    autosave_blocked_tabs: HashSet<String>,
    dismissed_conflict_tabs: HashSet<String>,
    save_as_in_flight: HashSet<String>,
    save_as_paths_in_flight: HashSet<PathBuf>,
    pending_tab_close: Option<PendingTabClose>,
    pending_tab_close_generation: u64,
    recovery_generations: HashMap<String, u64>,
    recovery_in_flight: HashSet<String>,
    recovery_queued: HashMap<String, RecoveryRequest>,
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
    reload_confirmation_tab: Option<String>,
    pub link_edit_input: Entity<TextInput>,
    link_edit_target: Option<LinkEditTarget>,
    pub tab_context_menu_id: Option<String>,
    pub link_context_menu: Option<(String, f32, f32)>,
    pub dragging_tab_id: Option<String>,
    pub metadata_popover_open: bool,
    pub table_selection: Option<TableSliceSelection>,
    pub table_drag: Option<(TableDragPreview, gpui::Point<gpui::Pixels>)>,
    pub status_notice: Option<String>,
    pub status_notice_gen: u64,
    pub palette_search: Entity<TextInput>,
    pub palette_index: usize,
    pub recently_closed: Vec<(usize, TypesetTab)>,
    pub rail_open: bool,
    pub rail_pinned: bool,
    pub rail_progress: f32,
    pub rail_search: Entity<TextInput>,
    pub collapsed_rail_groups: HashSet<String>,
    pub empty_groups: Vec<String>,
    pub group_edit: Option<GroupEditMode>,
    pub group_edit_input: Entity<TextInput>,
    pub group_context_menu: Option<String>,
}

impl TypesetWorkspace {
    fn reconcile_editor_maps(
        editor: &Entity<InkEditor>,
        maps: &mut Vec<InlineSourceMap>,
        edits: &[Splice],
        source: &str,
        cx: &mut Context<Self>,
    ) {
        append_virtual_editor_leaf(source, maps);
        editor.update(cx, |editor, _| editor.reconcile_leaf_maps(maps, edits));
    }

    pub fn new(state: Arc<AppState>, cx: &mut Context<Self>) -> Self {
        let (tabs, restored_active_id) = load_persisted_tabs(&state.storage.db);
        let active_tab_id = restored_active_id.or_else(|| tabs.first().map(|t| t.id.clone()));
        let pdf_worker = PdfWorkerHandle::spawn();
        let palette_search = cx.new(|cx| TextInput::new(cx, "Search commands and open documents…"));
        let rename_input = cx.new(|cx| TextInput::new(cx, "New filename.md"));
        let link_edit_input = cx.new(|cx| TextInput::new(cx, "Link destination"));
        let pdf_search_input = cx.new(|cx| TextInput::new(cx, "Search in PDF…"));
        let pdf_page_input = cx.new(|cx| TextInput::new(cx, "Page"));
        let rail_search = cx.new(|cx| TextInput::new(cx, "Filter open files…"));
        let group_edit_input = cx.new(|cx| TextInput::new(cx, "Group name"));
        let ink_editors: HashMap<String, Entity<InkEditor>> = tabs
            .iter()
            .filter(|tab| tab.is_markdown())
            .map(|tab| {
                let tab_id = tab.id.clone();
                (
                    tab.id.clone(),
                    cx.new(move |cx| {
                        let mut editor = InkEditor::new(tab_id);
                        editor.initialize_focus_handle(cx);
                        editor
                    }),
                )
            })
            .collect();

        let mut ws = Self {
            state,
            tabs,
            pending_opens: VecDeque::new(),
            active_tab_id,
            editing: false,
            document_focus: cx.focus_handle(),
            outline: OutlineState::default(),
            pdf_worker,
            pdf_state: None,
            pdf_generation: 0,
            error: None,
            render_cache: None,
            ink_editors,
            editor_subscriptions: Vec::new(),
            autosave_generations: HashMap::new(),
            autosave_paths_in_flight: HashSet::new(),
            autosave_queued_tabs: HashSet::new(),
            autosave_blocked_tabs: HashSet::new(),
            dismissed_conflict_tabs: HashSet::new(),
            save_as_in_flight: HashSet::new(),
            save_as_paths_in_flight: HashSet::new(),
            pending_tab_close: None,
            pending_tab_close_generation: 0,
            recovery_generations: HashMap::new(),
            recovery_in_flight: HashSet::new(),
            recovery_queued: HashMap::new(),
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
            reload_confirmation_tab: None,
            link_edit_input,
            link_edit_target: None,
            tab_context_menu_id: None,
            link_context_menu: None,
            dragging_tab_id: None,
            metadata_popover_open: false,
            table_selection: None,
            table_drag: None,
            status_notice: None,
            status_notice_gen: 0,
            palette_search,
            palette_index: 0,
            recently_closed: Vec::new(),
            rail_open: true,
            rail_pinned: true,
            rail_progress: 1.0,
            rail_search,
            collapsed_rail_groups: HashSet::new(),
            empty_groups: Vec::new(),
            group_edit: None,
            group_edit_input,
            group_context_menu: None,
        };
        for editor in ws.ink_editors.values().cloned().collect::<Vec<_>>() {
            ws.observe_ink_editor(editor, cx);
        }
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

    fn observe_ink_editor(&mut self, editor: Entity<InkEditor>, cx: &mut Context<Self>) {
        let mut last_selection = None;
        let subscription = cx.observe(&editor, move |workspace, editor, cx| {
            let state = editor.read(cx);
            let location = (
                state.selection,
                state.is_selection_dragging(),
                state.revision,
            );
            if last_selection.replace(location) != Some(location) && !location.1 {
                cx.notify();
            }
            let tab_id = editor.read(cx).tab_id.clone();
            let pending = editor.update(cx, |editor, _| editor.take_pending_input_commit());
            if let Some(pending) = pending {
                workspace.commit_editor_input(&tab_id, pending, cx);
            }
        });
        self.editor_subscriptions.push(subscription);
    }

    fn commit_editor_input(
        &mut self,
        tab_id: &str,
        pending: crate::typeset::editor::PendingInputCommit,
        cx: &mut Context<Self>,
    ) {
        if self.active_tab_id.as_deref() != Some(tab_id) {
            if let Some(editor) = self.ink_editors.get(tab_id).cloned() {
                editor.update(cx, |editor, _| editor.restore_pending_input_commit(pending));
            }
            self.set_status_notice("Finish text composition before switching tabs.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(tab_id).cloned() else {
            return;
        };
        let revision_before = editor.read(cx).revision;
        editor.update(cx, |editor, cx| {
            editor.set_selection(pending.selection);
            cx.notify();
        });
        if pending.selection.anchor.leaf != pending.selection.head.leaf
            && let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id)
        {
            let mut mapped = parse_editor_mapped(&tab.content, &tab.title);
            Self::reconcile_editor_maps(
                &editor,
                &mut mapped.inline_source_maps,
                &[],
                &tab.content,
                cx,
            );
            if let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, pending.leaf) {
                let projection = map.visible_text.clone();
                editor.update(cx, |editor, cx| {
                    editor.set_input_projection(pending.leaf, projection);
                    cx.notify();
                });
            }
        }
        self.replace_editor_selection(pending.leaf, pending.text, pending.kind, cx);
        if editor.read(cx).revision == revision_before {
            let tab_content = self
                .tabs
                .iter()
                .find(|tab| tab.id == tab_id)
                .map(|tab| tab.content.clone());
            let maps = self.render_cache.as_ref().and_then(|shared| {
                let cache = lock_document_cache(shared);
                (cache.tab_id == tab_id).then(|| cache.inline_source_maps.clone())
            });
            editor.update(cx, |editor, cx| {
                let head_leaf = editor.selection.head.leaf;
                if let Some(text) = editor.visible_text_for_leaf(head_leaf).map(str::to_owned) {
                    editor.set_input_projection(head_leaf, text);
                }
                if let (Some(content), Some(maps)) = (tab_content.as_deref(), maps.as_deref()) {
                    editor.sync_reveal(content, maps, true, None);
                }
                cx.notify();
            });
        }
    }

    fn begin_edit_link(&mut self, leaf: LeafId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        editor.update(cx, |editor, _| editor.conceal());
        let mut mapped = parse_editor_mapped(&tab.content, &tab.title);
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &[],
            &tab.content,
            cx,
        );
        let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            return;
        };
        let selection = editor.read(cx).selection;
        let lo = selection
            .anchor
            .visible_byte
            .get()
            .min(selection.head.visible_byte.get());
        let hi = selection
            .anchor
            .visible_byte
            .get()
            .max(selection.head.visible_byte.get());
        let Some(syntax_id) = map
            .segments
            .iter()
            .filter(|segment| {
                if lo == hi {
                    lo >= segment.visible.start && lo <= segment.visible.end
                } else {
                    segment.visible.start < hi && segment.visible.end > lo
                }
            })
            .flat_map(|segment| segment.marks.iter())
            .find(|id| {
                map.syntax
                    .iter()
                    .any(|span| span.id == **id && span.mark == InlineMark::Link)
            })
            .copied()
        else {
            self.set_status_notice("Place the caret in a link or select its text first.", cx);
            return;
        };
        let Some(syntax) = map.syntax.iter().find(|span| span.id == syntax_id) else {
            return;
        };
        let Some(source_range) = syntax.destination.clone() else {
            self.set_status_notice(
                "Reference link destinations are defined at their label.",
                cx,
            );
            return;
        };
        let Some(original_destination) = tab
            .content
            .get(source_range.start.get()..source_range.end.get())
            .map(str::to_owned)
        else {
            return;
        };
        self.link_edit_input.update(cx, |input, cx| {
            input.set_text(original_destination.clone(), cx)
        });
        self.link_edit_target = Some(LinkEditTarget {
            tab_id: tab.id,
            leaf,
            syntax_id,
            source_range,
            original_destination,
        });
        let focus = self.link_edit_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn confirm_link_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.link_edit_target.clone() else {
            return;
        };
        let destination = self.link_edit_input.read(cx).text().trim().to_owned();
        if destination.is_empty()
            || destination.chars().any(char::is_whitespace)
            || destination.contains(['<', '>'])
            || classify_link(&destination) == LinkClassification::Blocked
        {
            self.set_status_notice("Enter a permitted link destination.", cx);
            return;
        }
        let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| tab.id == target.tab_id)
            .cloned()
        else {
            self.link_edit_target = None;
            return;
        };
        if tab.external_conflict || self.active_tab_id.as_deref() != Some(&target.tab_id) {
            self.set_status_notice("The active document changed. Reopen the link editor.", cx);
            self.link_edit_target = None;
            return;
        }
        if tab
            .content
            .get(target.source_range.start.get()..target.source_range.end.get())
            != Some(target.original_destination.as_str())
        {
            self.set_status_notice("The link changed. Reopen the link editor.", cx);
            self.link_edit_target = None;
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        editor.update(cx, |editor, _| editor.conceal());
        let before = editor.read(cx).selection;
        let splice = Splice {
            range: graphite_core::document_edits::source_range(
                target.source_range.start.get()..target.source_range.end.get(),
            ),
            expected: target.original_destination.clone(),
            insert: destination.clone(),
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("Could not update this link safely.", cx);
            return;
        };
        let mut cache =
            TypesetDocumentCache::build(&tab.id, &applied.content, &tab.title, tab.path.as_deref());
        let rendered_text_changed = self.render_cache.as_ref().is_some_and(|shared| {
            let previous = lock_document_cache(shared);
            previous.tab_id == tab.id
                && (previous.inline_source_maps.len() != cache.inline_source_maps.len()
                    || previous
                        .inline_source_maps
                        .iter()
                        .zip(&cache.inline_source_maps)
                        .any(|(old, new)| old.visible_text != new.visible_text))
        });
        if rendered_text_changed {
            self.set_status_notice("This link edit changes rendered text and was rejected.", cx);
            return;
        }
        let mut reparsed = parse_editor_mapped(&applied.content, &tab.title);
        let valid = reparsed.inline_source_maps.iter().any(|map| {
            map.syntax.iter().any(|span| {
                span.id == target.syntax_id
                    && span.mark == InlineMark::Link
                    && span.destination.as_ref().is_some_and(|range| {
                        applied.content.get(range.start.get()..range.end.get())
                            == Some(destination.as_str())
                    })
            })
        });
        if !valid
            || reparsed
                .inline_source_maps
                .iter()
                .any(|map| !map.is_valid_for(&applied.content))
        {
            self.set_status_notice("This link edit could not be validated.", cx);
            return;
        }
        Self::reconcile_editor_maps(
            &editor,
            &mut reparsed.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        cache.replace_inline_source_maps(reparsed.inline_source_maps.clone());
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before,
            after: before,
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(
                &mut content,
                transaction,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default(),
            );
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Reopen the link editor.", cx);
            return;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == target.tab_id) {
            tab.content = content;
            tab.dirty = tab.content != tab.saved_content;
        }
        editor.update(cx, |editor, cx| {
            if let Some(map) = source_map_for_leaf(&cache.inline_source_maps, target.leaf) {
                editor.set_input_projection(target.leaf, map.visible_text.clone());
            }
            cx.notify();
        });
        self.outline.headings = cache.doc.outline.clone();
        self.render_cache = Some(Arc::new(Mutex::new(cache)));
        self.list_state.remeasure();
        self.link_edit_target = None;
        self.schedule_autosave(&target.tab_id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&target.tab_id, std::time::Duration::from_millis(300), cx);
        if let Some(focus) = editor.read(cx).focus_handle() {
            window.focus(&focus, cx);
            window.notify_text_selection_changed(&focus);
            window.notify_text_input_changed(&focus);
        }
        cx.notify();
    }

    pub fn active_tab(&self) -> Option<&TypesetTab> {
        let id = self.active_tab_id.as_deref()?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn toggle_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()) else {
            return;
        };
        if !self.editing && tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        if let Some(editor) = self.ink_editors.get(&tab.id).cloned() {
            if editor.read(cx).has_uncommitted_input() {
                self.set_status_notice("Finish text composition before switching modes.", cx);
                return;
            }
            if self.editing {
                editor.update(cx, |editor, _| {
                    editor.end_selection_drag();
                    editor.stop_caret_blink();
                    editor.conceal();
                });
            }
        }
        self.editing = !self.editing;
        window.focus(&self.document_focus, cx);
        self.list_state.remeasure();
        cx.notify();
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
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id.clone();
        if tab.dirty {
            self.reload_confirmation_tab = Some(tab_id);
            cx.notify();
            return;
        }
        if self.has_pending_save_writes() && !self.flush_document_edits(cx) {
            if self.has_pending_save_writes() {
                self.defer_tab_close(PendingTabClose::Reload(tab_id), cx);
            }
            return;
        }
        self.reload_tab(&tab_id, false, cx);
    }

    fn confirm_discard_reload(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.reload_confirmation_tab.clone() else {
            return;
        };
        if self.has_pending_save_writes() {
            self.set_status_notice("Wait for pending saves to finish, then confirm reload.", cx);
            return;
        }
        if self
            .ink_editors
            .get(&tab_id)
            .is_some_and(|editor| editor.read(cx).has_uncommitted_input())
        {
            self.set_status_notice("Finish text composition before reloading.", cx);
            return;
        }
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else {
            self.reload_confirmation_tab = None;
            return;
        };
        if !tab.dirty {
            self.reload_confirmation_tab = None;
            self.reload_tab(&tab_id, false, cx);
            return;
        }
        if let Err(error) = graphite_core::documents::save_recovery_draft(
            &self.state.storage.db,
            &tab.id,
            tab.path
                .as_ref()
                .map(|path| path.display().to_string())
                .as_deref(),
            &tab.title,
            &tab.content,
            tab.line_ending,
            tab.has_bom,
        ) {
            self.error = Some(format!(
                "Could not preserve recovery before reload: {error}"
            ));
            cx.notify();
            return;
        }
        self.autosave_generations
            .entry(tab_id.clone())
            .and_modify(|generation| *generation = generation.wrapping_add(1));
        self.autosave_queued_tabs.remove(&tab_id);
        self.recovery_generations
            .entry(tab_id.clone())
            .and_modify(|generation| *generation = generation.wrapping_add(1));
        self.recovery_queued.remove(&tab_id);
        self.reload_confirmation_tab = None;
        self.reload_tab(&tab_id, true, cx);
    }

    fn reload_tab(&mut self, tab_id: &str, allow_discard: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else {
            return;
        };
        if tab.dirty && !allow_discard {
            self.set_status_notice(
                "Reload kept the unsaved draft. Save or explicitly discard it first.",
                cx,
            );
            return;
        }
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
        let expected_content = tab.content.clone();
        let expected_dirty = tab.dirty;
        let expected_path = path.clone();
        self.reload_generation = self.reload_generation.wrapping_add(1);
        let generation = self.reload_generation;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { open_text_file(&path) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if generation != ws.reload_generation {
                    return;
                }
                let Some(tab_index) = ws.tabs.iter().position(|tab| {
                    tab.id == tab_id
                        && tab.fingerprint == fingerprint
                        && tab.path.as_ref() == Some(&expected_path)
                        && tab.dirty == expected_dirty
                        && tab.content == expected_content
                }) else {
                    ws.set_status_notice(
                        "Reload canceled because the document changed while it was loading.",
                        cx,
                    );
                    return;
                };
                match result {
                    Ok(doc) => {
                        if ws
                            .ink_editors
                            .get(&tab_id)
                            .is_some_and(|editor| editor.read(cx).has_uncommitted_input())
                        {
                            ws.set_status_notice(
                                "Reload canceled because text composition is active.",
                                cx,
                            );
                            return;
                        }
                        if allow_discard
                            && let Err(error) = graphite_core::documents::delete_recovery_draft(
                                &ws.state.storage.db,
                                &tab_id,
                            )
                        {
                            ws.error =
                                Some(format!("Could not clear discarded recovery draft: {error}"));
                            cx.notify();
                            return;
                        }
                        let tab = &mut ws.tabs[tab_index];
                        tab.content = doc.content.clone();
                        tab.saved_content = doc.content;
                        tab.fingerprint = Some(doc.fingerprint);
                        tab.line_ending = doc.line_ending;
                        tab.mixed_line_endings = doc.mixed_line_endings;
                        tab.has_bom = doc.has_bom;
                        tab.external_conflict = false;
                        tab.dirty = false;
                        ws.error = None;
                        ws.autosave_blocked_tabs.remove(&tab_id);
                        ws.dismissed_conflict_tabs.remove(&tab_id);
                        if let Some(editor) = ws.ink_editors.get(&tab_id) {
                            editor.update(cx, |editor, _| editor.reset_after_reload());
                        }
                        if ws.active_tab_id.as_deref() == Some(&tab_id) {
                            ws.sync_active_tab_artifacts(cx);
                            ws.check_active_tab_disk_status(cx);
                        }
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
        if !self.tabs.iter().any(|tab| tab.id == tab_id) {
            return;
        }
        if let Some(active_id) = self.active_tab_id.as_deref()
            && let Some(editor) = self.ink_editors.get(active_id)
            && editor.read(cx).has_uncommitted_input()
        {
            self.set_status_notice("Finish text composition before switching tabs.", cx);
            return;
        }
        if let Some(active) = self
            .active_tab()
            .filter(|tab| tab.is_markdown() && tab.dirty)
        {
            let active_id = active.id.clone();
            self.schedule_autosave(&active_id, std::time::Duration::ZERO, cx);
            self.schedule_recovery_draft(&active_id, std::time::Duration::ZERO, cx);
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

    fn flush_document_edits(&mut self, cx: &mut Context<Self>) -> bool {
        self.flush_pending_saves(cx)
    }

    fn defer_tab_close(&mut self, action: PendingTabClose, cx: &mut Context<Self>) {
        if self.pending_tab_close.is_some() {
            return;
        }
        self.pending_tab_close = Some(action);
        self.pending_tab_close_generation = self.pending_tab_close_generation.wrapping_add(1);
        let generation = self.pending_tab_close_generation;
        self.set_status_notice("Finishing document save…", cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let outcome = this.update(cx, |workspace, cx| {
                    if workspace.pending_tab_close_generation != generation {
                        return PendingTabClosePoll::Cancelled;
                    }
                    if workspace.has_pending_save_writes() {
                        return PendingTabClosePoll::Waiting;
                    }
                    let Some(action) = workspace.pending_tab_close.clone() else {
                        return PendingTabClosePoll::Cancelled;
                    };
                    if !workspace.flush_document_edits(cx) {
                        if workspace.has_pending_save_writes() {
                            return PendingTabClosePoll::Waiting;
                        }
                        workspace.pending_tab_close = None;
                        return PendingTabClosePoll::Failed;
                    }
                    workspace.pending_tab_close = None;
                    match action {
                        PendingTabClose::One(tab_id) => workspace.close_tab(&tab_id, cx),
                        PendingTabClose::Others(keep_id) => {
                            workspace.close_other_tabs(&keep_id, cx)
                        }
                        PendingTabClose::Right(anchor_id) => {
                            workspace.close_tabs_to_right(&anchor_id, cx)
                        }
                        PendingTabClose::Rename { tab_id, new_name } => {
                            workspace.rename_tab(&tab_id, &new_name, cx)
                        }
                        PendingTabClose::Reload(tab_id) => workspace.reload_tab(&tab_id, false, cx),
                    }
                    PendingTabClosePoll::Done
                });
                match outcome {
                    Ok(PendingTabClosePoll::Waiting) => continue,
                    Ok(PendingTabClosePoll::Done | PendingTabClosePoll::Failed)
                    | Ok(PendingTabClosePoll::Cancelled)
                    | Err(_) => return,
                }
            }
        })
        .detach();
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
        let path_key = canonicalize_for_open(&path);
        if self.autosave_paths_in_flight.contains(&path_key)
            || self.save_as_in_flight.contains(&tab_id)
        {
            return;
        }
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
                // Atomic replacement can precede delivery of the new fingerprint.
                if ws.autosave_paths_in_flight.contains(&path_key)
                    || ws.save_as_in_flight.contains(&tab_id)
                {
                    return;
                }
                if let Some(tab) = ws.tabs.iter_mut().find(|tab| {
                    tab.id == tab_id
                        && tab.path.as_ref() == Some(&path)
                        && tab.fingerprint == known_fp
                }) && update_external_conflict_status(
                    tab,
                    changed,
                    &mut ws.dismissed_conflict_tabs,
                ) {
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
        if !self.flush_document_edits(cx) {
            if self.has_pending_save_writes() {
                self.defer_tab_close(PendingTabClose::Rename { tab_id, new_name }, cx);
            }
            return;
        }
        self.rename_tab(&tab_id, &new_name, cx);
    }

    fn rename_tab(&mut self, tab_id: &str, new_name: &str, cx: &mut Context<Self>) {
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
        let new_path = parent.join(new_name);
        match rename_document_file(
            &old_path.display().to_string(),
            &new_path.display().to_string(),
        ) {
            Ok(final_raw) => {
                let final_path = std::path::PathBuf::from(final_raw);
                let new_title = final_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(new_name)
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
        if (self.has_pending_save_writes()
            || self
                .tabs
                .iter()
                .any(|tab| tab.id != keep_id && !tab.pinned && tab.is_markdown() && tab.dirty))
            && !self.flush_document_edits(cx)
        {
            if self.has_pending_save_writes() {
                self.defer_tab_close(PendingTabClose::Others(keep_id.to_owned()), cx);
            }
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
        if (self.has_pending_save_writes()
            || self.tabs[pos + 1..]
                .iter()
                .any(|tab| !tab.pinned && tab.is_markdown() && tab.dirty))
            && !self.flush_document_edits(cx)
        {
            if self.has_pending_save_writes() {
                self.defer_tab_close(PendingTabClose::Right(anchor_id.to_owned()), cx);
            }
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
        let target_group = self.tabs[to_idx].group_name.clone();
        let mut tab = self.tabs.remove(from_idx);
        tab.group_name = target_group;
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

    pub fn toggle_rail(&mut self, cx: &mut Context<Self>) {
        self.rail_open = !self.rail_open;
        self.rail_pinned = self.rail_open;
        cx.notify();
    }

    pub fn set_tab_group(&mut self, tab_id: &str, group: Option<String>, cx: &mut Context<Self>) {
        let normalized = group.as_deref().and_then(normalize_group_name);
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.group_name = normalized.clone();
            if let Some(name) = normalized {
                self.empty_groups.retain(|g| g != &name);
            }
            persist_tabs(
                &self.state.storage.db,
                &self.tabs,
                self.active_tab_id.as_deref(),
            );
            cx.notify();
        }
    }

    pub fn begin_create_group(
        &mut self,
        assign_tab_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rail_open = true;
        self.group_context_menu = None;
        self.tab_context_menu_id = None;
        self.group_edit = Some(GroupEditMode::Create { assign_tab_id });
        self.group_edit_input
            .update(cx, |input, cx| input.set_text("", cx));
        let focus = self.group_edit_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn begin_rename_group(
        &mut self,
        group_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rail_open = true;
        self.group_context_menu = None;
        self.group_edit = Some(GroupEditMode::Rename {
            old_name: group_name.to_string(),
        });
        let initial = group_name.to_string();
        self.group_edit_input
            .update(cx, |input, cx| input.set_text(&initial, cx));
        let focus = self.group_edit_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn commit_group_edit(&mut self, cx: &mut Context<Self>) {
        let Some(mode) = self.group_edit.take() else {
            return;
        };
        let raw = self.group_edit_input.read(cx).text().to_string();
        let Some(new_name) = normalize_group_name(&raw) else {
            cx.notify();
            return;
        };
        match mode {
            GroupEditMode::Create { assign_tab_id } => {
                if let Some(tab_id) = assign_tab_id {
                    self.set_tab_group(&tab_id, Some(new_name), cx);
                } else {
                    if !self
                        .tabs
                        .iter()
                        .any(|t| t.group_name.as_deref() == Some(new_name.as_str()))
                        && !self.empty_groups.iter().any(|g| g == &new_name)
                    {
                        self.empty_groups.push(new_name);
                    }
                    cx.notify();
                }
            }
            GroupEditMode::Rename { old_name } => {
                if old_name != new_name {
                    for tab in &mut self.tabs {
                        if tab.group_name.as_deref() == Some(old_name.as_str()) {
                            tab.group_name = Some(new_name.clone());
                        }
                    }
                    for group in &mut self.empty_groups {
                        if group == &old_name {
                            *group = new_name.clone();
                        }
                    }
                    if self.collapsed_rail_groups.remove(&old_name) {
                        self.collapsed_rail_groups.insert(new_name);
                    }
                    persist_tabs(
                        &self.state.storage.db,
                        &self.tabs,
                        self.active_tab_id.as_deref(),
                    );
                }
                cx.notify();
            }
        }
    }

    pub fn cancel_group_edit(&mut self, cx: &mut Context<Self>) {
        if self.group_edit.take().is_some() {
            cx.notify();
        }
    }

    pub fn ungroup_all(&mut self, group_name: &str, cx: &mut Context<Self>) {
        self.group_context_menu = None;
        self.empty_groups.retain(|g| g != group_name);
        self.collapsed_rail_groups.remove(group_name);
        let mut changed = false;
        for tab in &mut self.tabs {
            if tab.group_name.as_deref() == Some(group_name) {
                tab.group_name = None;
                changed = true;
            }
        }
        if changed {
            persist_tabs(
                &self.state.storage.db,
                &self.tabs,
                self.active_tab_id.as_deref(),
            );
        }
        cx.notify();
    }

    pub fn close_group_tabs(&mut self, group_name: &str, cx: &mut Context<Self>) {
        self.group_context_menu = None;
        self.empty_groups.retain(|g| g != group_name);
        self.collapsed_rail_groups.remove(group_name);
        let ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| t.group_name.as_deref() == Some(group_name))
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.close_tab(&id, cx);
        }
        cx.notify();
    }

    fn render_rail_group_header(
        &self,
        id: String,
        title: String,
        count: usize,
        collapsed: bool,
        allow_context_menu: bool,
        drop_group: Option<String>,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group_key = title.clone();
        let ctx_group = title.clone();
        let h_toggle = cx.entity().clone();
        let h_ctx = cx.entity().clone();
        let h_drop = cx.entity().clone();

        div()
            .id(gpui::SharedString::from(id))
            .w_full()
            .h(scale_px(32.0, ui_scale))
            .px(scale_px(8.0, ui_scale))
            .rounded(px(4.0))
            .border_b_1()
            .border_color(theme.border_subtle)
            .cursor_pointer()
            .hover(|s| s.bg(theme.bg_subtle))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .text_size(scale_px(10.0, ui_scale))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                h_toggle.update(cx, |ws, cx| {
                    if !ws.collapsed_rail_groups.remove(&group_key) {
                        ws.collapsed_rail_groups.insert(group_key.clone());
                    }
                    cx.notify();
                });
            })
            .when(allow_context_menu, |el| {
                el.on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    cx.stop_propagation();
                    h_ctx.update(cx, |ws, cx| {
                        ws.tab_context_menu_id = None;
                        ws.group_context_menu = Some(ctx_group.clone());
                        cx.notify();
                    });
                })
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                h_drop.update(cx, |ws, cx| {
                    if let Some(dragged) = ws.dragging_tab_id.take() {
                        ws.set_tab_group(&dragged, drop_group.clone(), cx);
                    }
                });
            })
            .child(render_icon(
                if collapsed {
                    IconKind::ChevronRight
                } else {
                    IconKind::ChevronDown
                },
                scale_px(12.0, ui_scale),
                theme.text_muted,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(title),
            )
            .child(
                div()
                    .min_w(px(20.0))
                    .px(px(5.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(theme.bg_subtle)
                    .text_size(scale_px(9.0, ui_scale))
                    .text_color(theme.text_secondary)
                    .flex()
                    .justify_center()
                    .child(format!("{count}")),
            )
            .into_any_element()
    }

    fn render_rail_tab_row(
        &self,
        tab: &TypesetTab,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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

        let badge = match tab.kind {
            DocumentKind::Markdown => "MD",
            DocumentKind::Pdf => "PDF",
            DocumentKind::Json => "JSON",
            DocumentKind::PlainText => "TXT",
        };
        let detail = tab
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Unsaved".to_string());
        let title_text = if tab.dirty {
            format!("{} •", tab.title)
        } else {
            tab.title.clone()
        };
        let bar_color = if active {
            theme.accent
        } else {
            theme.border_strong
        };

        div()
            .id(gpui::SharedString::from(format!("ts-rail-tab-{}", tab.id)))
            .w_full()
            .min_w_0()
            .h(scale_px(44.0, ui_scale))
            .px(scale_px(8.0, ui_scale))
            .py(scale_px(3.0, ui_scale))
            .rounded(px(4.0))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(active, |el| el.bg(theme.accent_subtle))
            .when(!active, |s| s.hover(|el| el.bg(theme.bg_subtle)))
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
                cx.stop_propagation();
                h_ctx.update(cx, |ts, cx| {
                    ts.group_context_menu = None;
                    ts.tab_context_menu_id = Some(tid_ctx.clone());
                    cx.notify();
                });
            })
            .child(div().w(px(3.0)).h(px(20.0)).rounded(px(2.0)).bg(bar_color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(if active {
                                        theme.text_primary
                                    } else {
                                        theme.text_secondary
                                    })
                                    .child(title_text),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(theme.bg_canvas)
                                    .text_size(scale_px(9.0, ui_scale))
                                    .text_color(if active {
                                        theme.accent
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(badge),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(scale_px(10.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child(detail),
                    ),
            )
            .when(tab.pinned, |el| {
                el.child(
                    div()
                        .id(gpui::SharedString::from(format!("ts-rail-pin-{}", tab.id)))
                        .p(px(2.0))
                        .rounded(px(3.0))
                        .hover(|s| s.bg(theme.bg_subtle))
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            h_pin.update(cx, |ts, cx| ts.toggle_pin_tab(&tid_pin, cx));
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
                    .id(gpui::SharedString::from(format!(
                        "ts-rail-close-{}",
                        tab.id
                    )))
                    .w(scale_px(18.0, ui_scale))
                    .h(scale_px(18.0, ui_scale))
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
            .into_any_element()
    }

    fn render_left_rail(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.rail_progress <= 0.01 {
            return div()
                .id("typeset-left-rail-trigger")
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(16.0))
                .h_full()
                .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                    if *hovered {
                        this.rail_open = true;
                        cx.notify();
                    }
                }))
                .into_any_element();
        }

        let rail_w_px = f32::from(scale_px(RAIL_WIDTH_PX, ui_scale));
        let slide_x = -rail_w_px * (1.0 - self.rail_progress);
        let rail_query = self.rail_search.read(cx).text().to_string();
        let filtered = filter_tabs(&self.tabs, &rail_query);
        let groups = collect_group_names(&self.tabs, &self.empty_groups);

        let mut rows: Vec<AnyElement> = Vec::new();
        for group_name in &groups {
            let members: Vec<&TypesetTab> = filtered
                .iter()
                .copied()
                .filter(|t| t.group_name.as_deref() == Some(group_name.as_str()))
                .collect();
            if !rail_query.trim().is_empty() && members.is_empty() {
                continue;
            }
            let collapsed = self.collapsed_rail_groups.contains(group_name);
            rows.push(self.render_rail_group_header(
                format!("ts-rail-group-{group_name}"),
                group_name.clone(),
                members.len(),
                collapsed,
                true,
                Some(group_name.clone()),
                ui_scale,
                theme,
                cx,
            ));
            if !collapsed {
                if members.is_empty() {
                    rows.push(
                        div()
                            .px(scale_px(14.0, ui_scale))
                            .py(scale_px(6.0, ui_scale))
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child("Drop or right-click files to add")
                            .into_any_element(),
                    );
                } else {
                    for tab in members {
                        rows.push(self.render_rail_tab_row(tab, ui_scale, theme, cx));
                    }
                }
            }
        }

        let ungrouped: Vec<&TypesetTab> = filtered
            .iter()
            .copied()
            .filter(|t| t.group_name.is_none())
            .collect();
        if !ungrouped.is_empty() {
            if !groups.is_empty() {
                let collapsed = self.collapsed_rail_groups.contains("UNGROUPED");
                rows.push(self.render_rail_group_header(
                    "ts-rail-group-UNGROUPED".to_string(),
                    "UNGROUPED".to_string(),
                    ungrouped.len(),
                    collapsed,
                    false,
                    None,
                    ui_scale,
                    theme,
                    cx,
                ));
                if !collapsed {
                    for tab in ungrouped {
                        rows.push(self.render_rail_tab_row(tab, ui_scale, theme, cx));
                    }
                }
            } else {
                for tab in ungrouped {
                    rows.push(self.render_rail_tab_row(tab, ui_scale, theme, cx));
                }
            }
        }

        let h_open = cx.entity().clone();
        let h_new_group = cx.entity().clone();
        let h_outline = cx.entity().clone();
        let h_pin_rail = cx.entity().clone();
        let h_edit_commit = cx.entity().clone();
        let h_edit_cancel = cx.entity().clone();

        div()
            .id("typeset-left-rail")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(slide_x))
            .w(px(rail_w_px))
            .h_full()
            .bg(theme.bg_surface)
            .border_r_1()
            .border_color(theme.border_subtle)
            .cursor(gpui::CursorStyle::Arrow)
            .occlude()
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                if !*hovered
                    && !this.rail_pinned
                    && this.group_edit.is_none()
                    && this.tab_context_menu_id.is_none()
                    && this.group_context_menu.is_none()
                    && !this.rail_search.read(cx).focus_handle.is_focused(window)
                {
                    this.rail_open = false;
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .p(scale_px(12.0, ui_scale))
            .gap(scale_px(10.0, ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(scale_px(14.0, ui_scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Opened Files"),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(self.tabs.len().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .id("ts-rail-open-btn")
                                    .w(scale_px(24.0, ui_scale))
                                    .h(scale_px(24.0, ui_scale))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        h_open.update(cx, |ts, cx| ts.open_file_dialog(cx));
                                    })
                                    .child(render_icon(
                                        IconKind::Plus,
                                        scale_px(13.0, ui_scale),
                                        theme.text_secondary,
                                    )),
                            )
                            .child(
                                div()
                                    .id("ts-rail-new-group-btn")
                                    .w(scale_px(24.0, ui_scale))
                                    .h(scale_px(24.0, ui_scale))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        h_new_group.update(cx, |ts, cx| {
                                            ts.begin_create_group(None, window, cx);
                                        });
                                    })
                                    .child(render_icon(
                                        IconKind::Folder,
                                        scale_px(13.0, ui_scale),
                                        theme.text_secondary,
                                    )),
                            )
                            .child(
                                div()
                                    .id("ts-rail-outline-btn")
                                    .w(scale_px(24.0, ui_scale))
                                    .h(scale_px(24.0, ui_scale))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .when(self.outline.open, |el| el.bg(theme.bg_elevated))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        h_outline.update(cx, |ts, cx| {
                                            ts.outline.open = !ts.outline.open;
                                            cx.notify();
                                        });
                                    })
                                    .child(render_icon(
                                        IconKind::Layers,
                                        scale_px(13.0, ui_scale),
                                        if self.outline.open {
                                            theme.accent
                                        } else {
                                            theme.text_secondary
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("ts-rail-pin-btn")
                                    .w(scale_px(24.0, ui_scale))
                                    .h(scale_px(24.0, ui_scale))
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .when(self.rail_pinned, |el| el.bg(theme.bg_elevated))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        h_pin_rail.update(cx, |ts, cx| {
                                            ts.rail_pinned = !ts.rail_pinned;
                                            if !ts.rail_pinned {
                                                ts.rail_open = false;
                                            }
                                            cx.notify();
                                        });
                                    })
                                    .child(render_icon(
                                        IconKind::Pin,
                                        scale_px(13.0, ui_scale),
                                        if self.rail_pinned {
                                            theme.accent
                                        } else {
                                            theme.text_secondary
                                        },
                                    )),
                            ),
                    ),
            )
            .child(render_input_box(&self.rail_search, theme))
            .when_some(self.group_edit.as_ref(), |el, mode| {
                let title = match mode {
                    GroupEditMode::Create { .. } => "New group",
                    GroupEditMode::Rename { .. } => "Rename group",
                };
                el.child(
                    div()
                        .p(scale_px(8.0, ui_scale))
                        .rounded(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(scale_px(6.0, ui_scale))
                        .child(
                            div()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.text_secondary)
                                .child(title),
                        )
                        .child(render_input_box(&self.group_edit_input, theme))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(scale_px(6.0, ui_scale))
                                .child(
                                    action_button(
                                        "ts-group-edit-cancel",
                                        "Cancel",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        false,
                                        theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h_edit_cancel
                                                .update(cx, |ws, cx| ws.cancel_group_edit(cx));
                                        },
                                    ),
                                )
                                .child(
                                    action_button(
                                        "ts-group-edit-save",
                                        "Save",
                                        ButtonVariant::Primary,
                                        ButtonSize::Sm,
                                        false,
                                        theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h_edit_commit
                                                .update(cx, |ws, cx| ws.commit_group_edit(cx));
                                        },
                                    ),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .id("typeset-rail-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(scale_px(4.0, ui_scale))
                    .when(rows.is_empty(), |el| {
                        el.child(
                            div()
                                .p(scale_px(8.0, ui_scale))
                                .text_size(scale_px(12.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child(if self.tabs.is_empty() {
                                    "No opened files"
                                } else {
                                    "No matching files"
                                }),
                        )
                    })
                    .children(rows),
            )
            .into_any_element()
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
        if !self.recently_closed.is_empty() && !self.flush_document_edits(cx) {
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
        if self.palette_open {
            self.palette_open = false;
            self.palette_index = 0;
            cx.notify();
        }
    }

    pub fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dismissed_overlay = if self.palette_open {
            self.close_palette(cx);
            return true;
        } else if self.file_menu_open {
            self.file_menu_open = false;
            true
        } else if self.tab_context_menu_id.take().is_some() {
            true
        } else if self.group_context_menu.take().is_some() {
            true
        } else if self.group_edit.take().is_some() {
            true
        } else if self.rename_tab_id.take().is_some() {
            true
        } else if self.reload_confirmation_tab.take().is_some() {
            true
        } else if self.link_edit_target.take().is_some() {
            true
        } else if self.metadata_popover_open {
            self.metadata_popover_open = false;
            true
        } else if self.lightbox_image.take().is_some() {
            true
        } else {
            false
        };
        if dismissed_overlay {
            cx.notify();
            return true;
        }
        let Some(editor) = self
            .active_tab()
            .filter(|tab| tab.is_markdown())
            .and_then(|tab| self.ink_editors.get(&tab.id))
            .cloned()
        else {
            return false;
        };
        let focus = editor.read(cx).focus_handle();
        let cancelled = editor.update(cx, |editor, cx| {
            let cancelled = editor.cancel_composition().is_ok();
            if cancelled {
                cx.notify();
            }
            cancelled
        });
        if cancelled {
            if let Some(focus) = focus {
                window.notify_text_input_changed(&focus);
                window.notify_text_selection_changed(&focus);
            }
            cx.notify();
            return true;
        }
        let selection = editor.read(cx).selection;
        if selection.anchor == selection.head {
            if editor.read(cx).reveal.is_some() && focus.is_some_and(|f| f.is_focused(window)) {
                window.blur(cx);
                cx.notify();
                return true;
            }
            return false;
        }
        editor.update(cx, |editor, cx| {
            editor.set_selection(Selection {
                anchor: selection.head,
                head: selection.head,
            });
            cx.notify();
        });
        if let Some(focus) = focus {
            window.notify_text_selection_changed(&focus);
        }
        true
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
                TypesetCommand::SaveAs => self.save_active_as(cx),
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

    pub fn save_active(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()) else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("The file changed on disk. Save a copy or reload.", cx);
        } else if tab.path.is_none() {
            self.save_active_as(cx);
        } else if tab.mixed_line_endings && tab.dirty {
            self.set_status_notice("Mixed line endings. Use Save As to save a copy.", cx);
        } else if tab.dirty && !self.save_as_in_flight.contains(&tab.id) {
            self.retry_active_save(cx);
        }
    }

    pub fn save_active_as(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if self.save_as_in_flight.contains(&tab.id) {
            self.set_status_notice("Save As is already in progress for this document.", cx);
            return;
        }
        if self
            .ink_editors
            .get(&tab.id)
            .is_some_and(|editor| editor.read(cx).has_uncommitted_input())
        {
            self.set_status_notice("Finish text composition before saving a copy.", cx);
            return;
        }
        let suggested_name = tab
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or(&tab.title)
            .to_owned();
        let initial_dir = tab
            .path
            .as_ref()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf);
        self.save_as_in_flight.insert(tab.id.clone());
        let tab_id = tab.id.clone();
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    let filters = [FileFilterSpec::from_extensions(
                        "Markdown Documents",
                        &["mdx", "md", "markdown"],
                    )];
                    pick_save_file(
                        "Save Markdown Document As",
                        Some(suggested_name.as_str()),
                        initial_dir.as_deref(),
                        &filters,
                    )
                })
                .await;
            let _ = this.update(cx, |workspace, cx| {
                workspace.continue_save_active_as(&tab_id, picked, cx);
            });
        })
        .detach();
    }

    fn continue_save_active_as(
        &mut self,
        tab_id: &str,
        picked: Result<DialogOutcome<PathBuf>, AppError>,
        cx: &mut Context<Self>,
    ) {
        let destination = match picked {
            Ok(DialogOutcome::Selected(path)) => path,
            Ok(DialogOutcome::Cancelled) => {
                self.save_as_in_flight.remove(tab_id);
                return;
            }
            Err(error) => {
                self.save_as_in_flight.remove(tab_id);
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id && tab.is_markdown())
            .cloned()
        else {
            self.save_as_in_flight.remove(tab_id);
            return;
        };
        let destination = canonicalize_for_open(&destination);
        if self.save_as_paths_in_flight.contains(&destination) {
            self.save_as_in_flight.remove(tab_id);
            self.set_status_notice("Another Save As is writing to that path.", cx);
            return;
        }
        if self.tabs.iter().any(|other| {
            other.id != tab.id
                && other
                    .path
                    .as_deref()
                    .is_some_and(|path| canonicalize_for_open(path) == destination)
        }) {
            self.save_as_in_flight.remove(tab_id);
            self.set_status_notice("That document is already open in another tab.", cx);
            return;
        }
        let same_path = tab
            .path
            .as_deref()
            .is_some_and(|path| canonicalize_for_open(path) == destination);
        if same_path && tab.mixed_line_endings {
            self.save_as_in_flight.remove(tab_id);
            self.set_status_notice(
                "Choose a different path to keep the mixed-ending source untouched.",
                cx,
            );
            return;
        }
        if tab.path.as_ref().is_some_and(|path| {
            self.autosave_paths_in_flight
                .contains(&canonicalize_for_open(path))
        }) {
            self.save_as_in_flight.remove(tab_id);
            self.set_status_notice("Autosave is finishing. Try Save As again shortly.", cx);
            return;
        }
        let expected_fingerprint = if same_path {
            tab.fingerprint.clone()
        } else {
            None
        };
        if same_path && expected_fingerprint.is_none() {
            self.save_as_in_flight.remove(tab_id);
            self.set_status_notice("This document has no saved fingerprint.", cx);
            return;
        }
        self.autosave_generations
            .entry(tab.id.clone())
            .and_modify(|generation| *generation = generation.wrapping_add(1));
        self.save_as_paths_in_flight.insert(destination.clone());
        let tab_id = tab.id.clone();
        let content = tab.content.clone();
        let line_ending = tab.line_ending;
        let has_bom = tab.has_bom;
        let destination_for_write = destination.clone();
        let path_lock = document_save_lock(&destination_for_write);
        let snapshot = content.clone();
        let allow_overwrite = !same_path;
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let _guard = path_lock
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    save_text_file(
                        &destination_for_write,
                        &content,
                        expected_fingerprint.as_deref(),
                        line_ending,
                        has_bom,
                        allow_overwrite,
                    )
                })
                .await;
            let _ = this.update(cx, |workspace, cx| {
                workspace.finish_save_as(tab_id, destination, snapshot, saved, cx);
            });
        })
        .detach();
    }

    fn finish_save_as(
        &mut self,
        tab_id: String,
        destination: PathBuf,
        snapshot: String,
        result: Result<graphite_core::documents::SavedDocumentMeta, AppError>,
        cx: &mut Context<Self>,
    ) {
        self.save_as_in_flight.remove(&tab_id);
        self.save_as_paths_in_flight.remove(&destination);
        match result {
            Ok(saved) => {
                let title = destination
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Untitled.mdx")
                    .to_owned();
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
                    tab.path = Some(destination.clone());
                    tab.title = title.clone();
                    tab.saved_content.clone_from(&snapshot);
                    tab.fingerprint = Some(saved.fingerprint);
                    tab.line_ending = saved.line_ending;
                    tab.has_bom = saved.has_bom;
                    tab.mixed_line_endings = false;
                    tab.dirty = tab.content != snapshot;
                    tab.external_conflict = false;
                } else {
                    return;
                }
                self.autosave_blocked_tabs.remove(&tab_id);
                self.dismissed_conflict_tabs.remove(&tab_id);
                let _ = record_recent_document(
                    &self.state.storage.db,
                    &destination.display().to_string(),
                    &title,
                );
                persist_tabs(
                    &self.state.storage.db,
                    &self.tabs,
                    self.active_tab_id.as_deref(),
                );
                self.refresh_active_tab_artifacts(true, cx);
                let dirty = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == tab_id)
                    .is_some_and(|tab| tab.dirty);
                if dirty {
                    self.schedule_autosave(&tab_id, std::time::Duration::from_millis(750), cx);
                    self.schedule_recovery_draft(
                        &tab_id,
                        std::time::Duration::from_millis(300),
                        cx,
                    );
                } else {
                    self.request_recovery_delete(&tab_id, cx);
                }
                self.error = None;
                self.set_status_notice("Saved document copy.", cx);
            }
            Err(error) => {
                if matches!(error.code(), "EXTERNAL_CONFLICT" | "FILE_NOT_FOUND")
                    && let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id)
                    && tab
                        .path
                        .as_deref()
                        .is_some_and(|path| canonicalize_for_open(path) == destination)
                {
                    tab.external_conflict = true;
                }
                self.error = Some(format!("Could not save document copy: {error}"));
                if self.tabs.iter().any(|tab| tab.id == tab_id && tab.dirty) {
                    self.schedule_autosave(&tab_id, std::time::Duration::from_millis(750), cx);
                }
            }
        }
        cx.notify();
    }

    pub fn open_file_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.flush_document_edits(cx) {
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
        let (
            kind,
            original_path,
            title,
            content,
            fingerprint,
            line_ending,
            mixed_line_endings,
            has_bom,
            pdf_bytes,
        ) = match opened {
            OpenedDocument::Pdf(pdf) => (
                DocumentKind::Pdf,
                pdf.path,
                pdf.title,
                String::new(),
                pdf.fingerprint,
                LineEnding::Lf,
                false,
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
                file.mixed_line_endings,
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
            mixed_line_endings,
            has_bom,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: None,
        });
        if kind == DocumentKind::Markdown {
            let editor_tab_id = tab_id.clone();
            let editor = cx.new(move |cx| {
                let mut editor = InkEditor::new(editor_tab_id);
                editor.initialize_focus_handle(cx);
                editor
            });
            self.ink_editors.insert(tab_id.clone(), editor.clone());
            self.observe_ink_editor(editor, cx);
        }
        normalize_pin_order(&mut self.tabs);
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
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
    }

    pub fn open_markdown_content(
        &mut self,
        title: String,
        content: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing) = self
            .tabs
            .iter()
            .find(|t| t.path.is_none() && t.title == title && t.kind == DocumentKind::Markdown)
        {
            let id = existing.id.clone();
            self.select_tab(&id, cx);
            return;
        }
        let tab_id = self.allocate_tab_id(&format!("tab-{}", self.tabs.len() + 1));
        self.tabs.push(TypesetTab {
            id: tab_id.clone(),
            path: None,
            title,
            kind: DocumentKind::Markdown,
            pinned: false,
            dirty: false,
            saved_content: content.clone(),
            content,
            fingerprint: None,
            line_ending: LineEnding::Lf,
            mixed_line_endings: false,
            has_bom: false,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: None,
        });
        let editor_tab_id = tab_id.clone();
        let editor = cx.new(move |cx| {
            let mut editor = InkEditor::new(editor_tab_id);
            editor.initialize_focus_handle(cx);
            editor
        });
        self.ink_editors.insert(tab_id.clone(), editor.clone());
        self.observe_ink_editor(editor, cx);
        normalize_pin_order(&mut self.tabs);
        self.active_tab_id = Some(tab_id);
        self.sync_active_tab_artifacts(cx);
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        cx.notify();
    }

    pub fn close_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if (self.has_pending_save_writes()
            || self
                .tabs
                .iter()
                .find(|tab| tab.id == tab_id)
                .is_some_and(|tab| tab.is_markdown() && tab.dirty))
            && !self.flush_document_edits(cx)
        {
            if self.has_pending_save_writes() {
                self.defer_tab_close(PendingTabClose::One(tab_id.to_owned()), cx);
            }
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

    pub fn flush_pending_saves(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.save_as_in_flight.is_empty() {
            self.set_status_notice("Save As is finishing. Try again shortly.", cx);
            return false;
        }
        if self
            .ink_editors
            .values()
            .any(|editor| editor.read(cx).has_uncommitted_input())
        {
            self.set_status_notice(
                "Text composition is still active. Finish it before closing.",
                cx,
            );
            return false;
        }
        let dirty_markdown: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.is_markdown() && tab.dirty)
            .cloned()
            .collect();
        for tab in dirty_markdown {
            if self.recovery_in_flight.contains(&tab.id) {
                self.set_status_notice(
                    "Recovery draft is finishing. Try closing again shortly.",
                    cx,
                );
                return false;
            }
            if let Some(generation) = self.recovery_generations.get_mut(&tab.id) {
                *generation = generation.wrapping_add(1);
            }
            self.recovery_queued.remove(&tab.id);
            let saved_draft = graphite_core::documents::save_recovery_draft(
                &self.state.storage.db,
                &tab.id,
                tab.path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .as_deref(),
                &tab.title,
                &tab.content,
                tab.line_ending,
                tab.has_bom,
            );
            if let Err(error) = saved_draft {
                self.error = Some(format!("Could not preserve recovery draft: {error}"));
                cx.notify();
                return false;
            }

            if tab.mixed_line_endings {
                self.set_status_notice(
                    "Mixed line endings left untouched. Recovery draft preserved; save a copy before closing.",
                    cx,
                );
                return false;
            }

            let Some(path) = tab.path.as_ref() else {
                continue;
            };
            let save_lock = document_save_lock(path);
            let Ok(_save_guard) = save_lock.try_lock() else {
                self.set_status_notice(
                    "Another Ink view is saving this file. Try closing again shortly.",
                    cx,
                );
                return false;
            };
            if tab.external_conflict {
                self.set_status_notice("Resolve the external file conflict before closing.", cx);
                return false;
            }
            let path_key = canonicalize_for_open(path);
            if self.autosave_paths_in_flight.contains(&path_key) {
                self.set_status_notice("Autosave is finishing. Try closing again shortly.", cx);
                return false;
            }
            if let Some(generation) = self.autosave_generations.get_mut(&tab.id) {
                *generation = generation.wrapping_add(1);
            }
            let Some(fingerprint) = tab.fingerprint.as_deref() else {
                self.set_status_notice("Document has no saved fingerprint. Save a copy first.", cx);
                return false;
            };
            let saved = match save_text_file(
                path,
                &tab.content,
                Some(fingerprint),
                tab.line_ending,
                tab.has_bom,
                false,
            ) {
                Ok(saved) => saved,
                Err(error) => {
                    if matches!(error.code(), "EXTERNAL_CONFLICT" | "FILE_NOT_FOUND")
                        && let Some(current) =
                            self.tabs.iter_mut().find(|current| current.id == tab.id)
                    {
                        current.external_conflict = true;
                    }
                    self.error = Some(format!("Could not save document: {error}"));
                    cx.notify();
                    return false;
                }
            };
            drop(_save_guard);
            if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
                current.saved_content.clone_from(&tab.content);
                current.fingerprint = Some(saved.fingerprint);
                current.dirty = current.content != current.saved_content;
                current.external_conflict = false;
            }
            self.autosave_blocked_tabs.remove(&tab.id);
            self.dismissed_conflict_tabs.remove(&tab.id);
            if let Err(error) =
                graphite_core::documents::delete_recovery_draft(&self.state.storage.db, &tab.id)
            {
                self.error = Some(format!("Could not clear saved recovery draft: {error}"));
                cx.notify();
                return false;
            }
        }
        let clean_markdown: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.is_markdown() && !tab.dirty)
            .map(|tab| tab.id.clone())
            .collect();
        for tab_id in clean_markdown {
            if self.recovery_in_flight.contains(&tab_id) {
                self.set_status_notice(
                    "Recovery draft is finishing. Try closing again shortly.",
                    cx,
                );
                return false;
            }
            if let Some(generation) = self.recovery_generations.get_mut(&tab_id) {
                *generation = generation.wrapping_add(1);
            }
            self.recovery_queued.remove(&tab_id);
            if let Err(error) =
                graphite_core::documents::delete_recovery_draft(&self.state.storage.db, &tab_id)
            {
                self.error = Some(format!("Could not clear stale recovery draft: {error}"));
                cx.notify();
                return false;
            }
        }
        persist_tabs(
            &self.state.storage.db,
            &self.tabs,
            self.active_tab_id.as_deref(),
        );
        true
    }

    pub fn has_pending_save_writes(&self) -> bool {
        pending_save_writes(
            &self.save_as_in_flight,
            &self.save_as_paths_in_flight,
            &self.autosave_paths_in_flight,
            &self.autosave_queued_tabs,
            &self.recovery_in_flight,
            &self.recovery_queued,
        )
    }

    pub fn active_save_is_retryable(&self) -> bool {
        self.active_tab().is_some_and(can_retry_tab_save)
    }

    pub fn retry_active_save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.active_tab().cloned() else {
            return false;
        };
        if !can_retry_tab_save(&tab) {
            return false;
        }
        self.autosave_blocked_tabs.remove(&tab.id);
        if self.error.as_deref().is_some_and(|error| {
            error.starts_with("Could not save") || error.starts_with("Could not autosave")
        }) {
            self.error = None;
        }
        self.schedule_autosave(&tab.id, std::time::Duration::ZERO, cx);
        cx.notify();
        true
    }

    fn schedule_autosave(
        &mut self,
        tab_id: &str,
        delay: std::time::Duration,
        cx: &mut Context<Self>,
    ) {
        let generation = self
            .autosave_generations
            .entry(tab_id.to_owned())
            .or_default();
        *generation = generation.wrapping_add(1);
        let generation = *generation;
        let tab_id = tab_id.to_owned();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let snapshot = this.update(cx, |workspace, _| {
                workspace.begin_autosave(&tab_id, generation)
            });
            let Ok(Some(snapshot)) = snapshot else {
                return;
            };
            let path = snapshot.path.clone();
            let path_lock = document_save_lock(&path);
            let content = snapshot.content.clone();
            let fingerprint = snapshot.fingerprint.clone();
            let line_ending = snapshot.line_ending;
            let has_bom = snapshot.has_bom;
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _guard = path_lock
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    save_text_file(
                        &path,
                        &content,
                        Some(&fingerprint),
                        line_ending,
                        has_bom,
                        false,
                    )
                })
                .await;
            let _ = this.update(cx, |workspace, cx| {
                workspace.finish_autosave(snapshot, result, cx);
            });
        })
        .detach();
    }

    fn begin_autosave(&mut self, tab_id: &str, generation: u64) -> Option<AutosaveSnapshot> {
        if self.save_as_in_flight.contains(tab_id) {
            return None;
        }
        if self.autosave_generations.get(tab_id).copied() != Some(generation) {
            return None;
        }
        let tab = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id && tab.is_markdown() && tab.dirty)?;
        if tab.external_conflict {
            return None;
        }
        if self.autosave_blocked_tabs.contains(tab_id) {
            return None;
        }
        if tab.mixed_line_endings {
            return None;
        }
        let (path, fingerprint) = (tab.path.as_ref()?, tab.fingerprint.as_ref()?);
        let path_key = canonicalize_for_open(path);
        if !self.autosave_paths_in_flight.insert(path_key.clone()) {
            self.autosave_queued_tabs.insert(tab_id.to_owned());
            return None;
        }
        Some(AutosaveSnapshot {
            tab_id: tab.id.clone(),
            path_key,
            path: path.clone(),
            content: tab.content.clone(),
            fingerprint: fingerprint.clone(),
            line_ending: tab.line_ending,
            has_bom: tab.has_bom,
        })
    }

    fn finish_autosave(
        &mut self,
        snapshot: AutosaveSnapshot,
        result: Result<graphite_core::documents::SavedDocumentMeta, AppError>,
        cx: &mut Context<Self>,
    ) {
        self.autosave_paths_in_flight.remove(&snapshot.path_key);
        let mut next_tabs = Vec::new();
        let mut clean_tab = None;
        match result {
            Ok(saved) => {
                self.autosave_blocked_tabs.remove(&snapshot.tab_id);
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == snapshot.tab_id) {
                    tab.saved_content.clone_from(&snapshot.content);
                    tab.fingerprint = Some(saved.fingerprint);
                    tab.dirty = tab.content != snapshot.content;
                    tab.external_conflict = false;
                    if tab.dirty {
                        next_tabs.push(tab.id.clone());
                    } else {
                        clean_tab = Some(tab.id.clone());
                    }
                }
                self.dismissed_conflict_tabs.remove(&snapshot.tab_id);
            }
            Err(error) => {
                self.autosave_blocked_tabs.insert(snapshot.tab_id.clone());
                let conflict = matches!(error.code(), "EXTERNAL_CONFLICT" | "FILE_NOT_FOUND");
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == snapshot.tab_id) {
                    tab.external_conflict = conflict;
                }
                self.error = Some(format!("Could not autosave document: {error}"));
            }
        }
        if let Some(tab_id) = clean_tab {
            self.request_recovery_delete(&tab_id, cx);
        }
        let queued: Vec<_> = self.autosave_queued_tabs.iter().cloned().collect();
        for tab_id in queued {
            let matches_path = self
                .tabs
                .iter()
                .find(|tab| tab.id == tab_id)
                .and_then(|tab| tab.path.as_ref())
                .is_some_and(|path| canonicalize_for_open(path) == snapshot.path_key);
            if matches_path {
                self.autosave_queued_tabs.remove(&tab_id);
                next_tabs.push(tab_id);
            }
        }
        next_tabs.sort();
        next_tabs.dedup();
        for tab_id in next_tabs {
            self.schedule_autosave(&tab_id, std::time::Duration::ZERO, cx);
        }
        cx.notify();
    }

    fn schedule_recovery_draft(
        &mut self,
        tab_id: &str,
        delay: std::time::Duration,
        cx: &mut Context<Self>,
    ) {
        let generation = self
            .recovery_generations
            .entry(tab_id.to_owned())
            .or_default();
        *generation = generation.wrapping_add(1);
        let generation = *generation;
        let tab_id = tab_id.to_owned();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |workspace, cx| {
                if workspace.recovery_generations.get(&tab_id).copied() != Some(generation) {
                    return;
                }
                let request = workspace
                    .tabs
                    .iter()
                    .find(|tab| tab.id == tab_id)
                    .map(|tab| {
                        if tab.dirty {
                            RecoveryRequest::Save {
                                path: tab.path.as_ref().map(|path| path.display().to_string()),
                                title: tab.title.clone(),
                                content: tab.content.clone(),
                                line_ending: tab.line_ending,
                                has_bom: tab.has_bom,
                            }
                        } else {
                            RecoveryRequest::Delete
                        }
                    });
                if let Some(request) = request {
                    workspace.enqueue_recovery(&tab_id, request, cx);
                }
            });
        })
        .detach();
    }

    fn enqueue_recovery(&mut self, tab_id: &str, request: RecoveryRequest, cx: &mut Context<Self>) {
        self.recovery_queued.insert(tab_id.to_owned(), request);
        self.start_recovery_write(tab_id, cx);
    }

    fn request_recovery_delete(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        let generation = self
            .recovery_generations
            .entry(tab_id.to_owned())
            .or_default();
        *generation = generation.wrapping_add(1);
        self.enqueue_recovery(tab_id, RecoveryRequest::Delete, cx);
    }

    fn start_recovery_write(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if !self.recovery_in_flight.insert(tab_id.to_owned()) {
            return;
        }
        let Some(request) = self.recovery_queued.remove(tab_id) else {
            self.recovery_in_flight.remove(tab_id);
            return;
        };
        let tab_id = tab_id.to_owned();
        let write_tab_id = tab_id.clone();
        let state = Arc::clone(&self.state);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match request {
                        RecoveryRequest::Save {
                            path,
                            title,
                            content,
                            line_ending,
                            has_bom,
                        } => graphite_core::documents::save_recovery_draft(
                            &state.storage.db,
                            &write_tab_id,
                            path.as_deref(),
                            &title,
                            &content,
                            line_ending,
                            has_bom,
                        ),
                        RecoveryRequest::Delete => graphite_core::documents::delete_recovery_draft(
                            &state.storage.db,
                            &write_tab_id,
                        ),
                    }
                })
                .await;
            let _ = this.update(cx, |workspace, cx| {
                workspace.finish_recovery_write(&tab_id, result, cx);
            });
        })
        .detach();
    }

    fn finish_recovery_write(
        &mut self,
        tab_id: &str,
        result: Result<(), AppError>,
        cx: &mut Context<Self>,
    ) {
        self.recovery_in_flight.remove(tab_id);
        if let Err(error) = result {
            self.error = Some(format!("Could not persist recovery draft: {error}"));
        }
        if self.recovery_queued.contains_key(tab_id) {
            self.start_recovery_write(tab_id, cx);
        }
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
            let reconcile_source = content.clone();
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
                    let mut cache = cache;
                    if let Some(editor) = ws.ink_editors.get(&cache.tab_id).cloned() {
                        Self::reconcile_editor_maps(
                            &editor,
                            &mut cache.inline_source_maps,
                            &[],
                            &reconcile_source,
                            cx,
                        );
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
                    ws.render_cache = Some(Arc::new(Mutex::new(cache)));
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

    fn replace_cross_paragraph_selection(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &MappedDocument,
        insert: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> bool {
        let selection = editor.read(cx).selection;
        let Some(anchor_index) = editor.read(cx).leaf_index(selection.anchor.leaf) else {
            return false;
        };
        let Some(head_index) = editor.read(cx).leaf_index(selection.head.leaf) else {
            return false;
        };
        if anchor_index == head_index {
            return false;
        }
        let (first_leaf, first_offset, first_affinity, last_leaf, last_offset, last_affinity) =
            if anchor_index < head_index {
                (
                    selection.anchor.leaf,
                    selection.anchor.visible_byte.get(),
                    selection.anchor.affinity,
                    selection.head.leaf,
                    selection.head.visible_byte.get(),
                    selection.head.affinity,
                )
            } else {
                (
                    selection.head.leaf,
                    selection.head.visible_byte.get(),
                    selection.head.affinity,
                    selection.anchor.leaf,
                    selection.anchor.visible_byte.get(),
                    selection.anchor.affinity,
                )
            };
        let Some(first_map_index) = mapped
            .inline_source_maps
            .iter()
            .position(|map| map.leaf_id == first_leaf.0)
        else {
            return false;
        };
        let Some(last_map_index) = mapped
            .inline_source_maps
            .iter()
            .position(|map| map.leaf_id == last_leaf.0)
        else {
            return false;
        };
        let Ok(cross) = mapped_cross_paragraph_splice(
            &tab.content,
            &mapped.document,
            &mapped.inline_source_maps,
            first_map_index,
            last_map_index,
            first_offset,
            first_affinity,
            last_offset,
            last_affinity,
            insert,
        ) else {
            return false;
        };
        let expected_visible = cross.expected_visible;
        let first_block_index = cross.first_block_index;
        let last_block_index = cross.last_block_index;
        let splices = cross.splices;
        let Some(first_before) = mapped.inline_source_maps.get(first_map_index) else {
            return false;
        };
        let Some(last_before) = mapped.inline_source_maps.get(last_map_index) else {
            return false;
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &splices)
        else {
            return false;
        };
        let mut next = parse_editor_mapped(&applied.content, &tab.title);
        if next.document.blocks.len()
            != mapped.document.blocks.len() - (last_block_index - first_block_index)
            || next.inline_source_maps.len() + (last_map_index - first_map_index)
                != mapped.inline_source_maps.len()
            || next
                .inline_source_maps
                .get(first_map_index)
                .is_none_or(|map| {
                    map.visible_text != expected_visible
                        || !mapped_cross_paragraph_styles_preserved(
                            first_before,
                            last_before,
                            map,
                            &tab.content,
                            &applied.content,
                            first_offset,
                            last_offset,
                            first_offset + insert.len(),
                        )
                })
        {
            return false;
        }
        Self::reconcile_editor_maps(
            editor,
            &mut next.inline_source_maps,
            &splices,
            &applied.content,
            cx,
        );
        let Some(target_map) = next.inline_source_maps.get(first_map_index) else {
            return false;
        };
        let target_leaf = LeafId(target_map.leaf_id);
        let after = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(first_offset + insert.len()),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: splices,
            before: selection,
            after: Selection {
                anchor: after,
                head: after,
            },
            kind,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(&mut content, transaction, 0);
            if matches!(result, Ok(true)) {
                editor.set_input_projection(target_leaf, target_map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            return false;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next.document;
            cache.replace_inline_source_maps(next.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
        }
        self.list_state
            .remeasure_items(first_block_index..last_block_index + 1);
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
        true
    }

    fn paste_multiline_paragraph(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &MappedDocument,
        map_index: usize,
        insert: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(map) = mapped.inline_source_maps.get(map_index) else {
            return false;
        };
        if !matches!(
            mapped.document.blocks.iter().find(|block| {
                matches!(block, Block::Paragraph { .. })
                    && block.source_range().contains(&map.leaf_source.start.get())
            }),
            Some(Block::Paragraph { .. })
        ) {
            return false;
        }
        let owned_parts = split_multiline_paste(insert);
        let parts: Vec<_> = owned_parts.iter().map(String::as_str).collect();
        if parts.len() < 2 {
            return false;
        }
        let selection = editor.read(cx).selection;
        if selection.anchor.leaf != selection.head.leaf || selection.head.leaf.0 != map.leaf_id {
            return false;
        }
        let (visible, affinity) =
            if selection.anchor.visible_byte.get() <= selection.head.visible_byte.get() {
                (
                    selection.anchor.visible_byte.get()..selection.head.visible_byte.get(),
                    selection.anchor.affinity,
                )
            } else {
                (
                    selection.head.visible_byte.get()..selection.anchor.visible_byte.get(),
                    selection.head.affinity,
                )
            };
        let Ok(multiline_insert) =
            mapped_multiline_insert(&tab.content, map, visible.start, affinity, &parts, true)
        else {
            return false;
        };
        if !visible.is_empty() && multiline_insert.inherits_marks {
            return false;
        }
        let Ok(splices) = mapped_source_splices(
            &tab.content,
            map,
            visible.clone(),
            &multiline_insert.source_text,
            affinity,
        ) else {
            return false;
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &splices)
        else {
            return false;
        };
        let mut next = parse_editor_mapped(&applied.content, &tab.title);
        let Some(prefix) = map.visible_text.get(..visible.start) else {
            return false;
        };
        let Some(suffix) = map.visible_text.get(visible.end..) else {
            return false;
        };
        let last = format!("{}{suffix}", parts[parts.len() - 1]);
        let expected_block_count = mapped.document.blocks.len() + parts.len() - 1;
        let expected_map_count = mapped.inline_source_maps.len() + parts.len() - 1;
        if next.document.blocks.len() != expected_block_count
            || next.inline_source_maps.len() != expected_map_count
            || next
                .inline_source_maps
                .get(map_index..map_index + parts.len())
                .is_none_or(|new_maps| {
                    new_maps
                        .iter()
                        .any(|map| !map.is_valid_for(&applied.content))
                        || new_maps[0].visible_text != format!("{prefix}{}", parts[0])
                        || new_maps[parts.len() - 1].visible_text != last
                        || new_maps[1..parts.len() - 1]
                            .iter()
                            .zip(&parts[1..parts.len() - 1])
                            .any(|(map, part)| map.visible_text != *part)
                        || !mapped_style_range_preserved(
                            map,
                            &new_maps[0],
                            &tab.content,
                            &applied.content,
                            0..visible.start,
                            0,
                        )
                        || !mapped_style_range_preserved(
                            map,
                            &new_maps[parts.len() - 1],
                            &tab.content,
                            &applied.content,
                            visible.end..map.visible_text.len(),
                            parts[parts.len() - 1].len(),
                        )
                        || !mapped_multiline_inserted_styles_match(
                            map,
                            new_maps,
                            &tab.content,
                            &applied.content,
                            visible.start,
                            affinity,
                            prefix.len(),
                            &parts,
                            multiline_insert.inherits_marks,
                        )
                })
        {
            return false;
        }
        let Some(block) = mapped
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
        else {
            return false;
        };
        Self::reconcile_editor_maps(
            editor,
            &mut next.inline_source_maps,
            &splices,
            &applied.content,
            cx,
        );
        let Some(last_map) = next.inline_source_maps.get(map_index + parts.len() - 1) else {
            return false;
        };
        let target_leaf = LeafId(last_map.leaf_id);
        let after = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(parts[parts.len() - 1].len()),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: splices,
            before: selection,
            after: Selection {
                anchor: after,
                head: after,
            },
            kind: EditKind::Paste,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(&mut content, transaction, 0);
            if matches!(result, Ok(true)) {
                for map in next
                    .inline_source_maps
                    .iter()
                    .skip(map_index)
                    .take(parts.len())
                {
                    editor.set_input_projection(LeafId(map.leaf_id), map.visible_text.clone());
                }
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            return false;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next.document;
            cache.replace_inline_source_maps(next.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
        }
        self.list_state.remeasure_items(block..block + parts.len());
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
        true
    }

    fn paste_multiline_list(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &MappedDocument,
        map_index: usize,
        insert: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(map) = mapped.inline_source_maps.get(map_index) else {
            return false;
        };
        if !mapped.document.blocks.iter().any(|block| {
            matches!(block, Block::List { .. })
                && block.source_range().contains(&map.leaf_source.start.get())
        }) {
            return false;
        }
        let selection = editor.read(cx).selection;
        let Some(anchor_index) = editor.read(cx).leaf_index(selection.anchor.leaf) else {
            return false;
        };
        if selection.anchor.leaf != selection.head.leaf || anchor_index != map_index {
            return false;
        }
        let (visible, affinity) =
            if selection.anchor.visible_byte.get() <= selection.head.visible_byte.get() {
                (
                    selection.anchor.visible_byte.get()..selection.head.visible_byte.get(),
                    selection.anchor.affinity,
                )
            } else {
                (
                    selection.head.visible_byte.get()..selection.anchor.visible_byte.get(),
                    selection.head.affinity,
                )
            };
        let parts = split_multiline_paste(insert);
        if parts.len() < 2 {
            return false;
        }
        let Ok(first_edits) =
            mapped_source_splices(&tab.content, map, visible.clone(), &parts[0], affinity)
        else {
            return false;
        };
        let Ok(mut content) =
            graphite_core::document_edits::apply_splices(&tab.content, &first_edits)
                .map(|result| result.content)
        else {
            return false;
        };
        let mut current = parse_editor_mapped(&content, &tab.title);
        let Some(prefix) = map.visible_text.get(..visible.start) else {
            return false;
        };
        let Some(suffix) = map.visible_text.get(visible.end..) else {
            return false;
        };
        let mut expected_items = vec![format!("{prefix}{}{suffix}", parts[0])];
        for (part_index, part) in parts.iter().enumerate().skip(1) {
            let current_map_index = map_index + part_index - 1;
            let Some(current_map) = current.inline_source_maps.get(current_map_index) else {
                return false;
            };
            let caret = if part_index == 1 {
                prefix.len() + parts[0].len()
            } else {
                parts[part_index - 1].len()
            };
            let Some(expected_left) = current_map.visible_text.get(..caret).map(str::to_owned)
            else {
                return false;
            };
            let Some(expected_suffix) = current_map.visible_text.get(caret..).map(str::to_owned)
            else {
                return false;
            };
            let Ok((split, split_suffix)) = mapped_list_split_splice(
                &content,
                current_map,
                caret,
                crate::typeset::document_model::SourceAffinity::Downstream,
            ) else {
                return false;
            };
            if split_suffix != expected_suffix {
                return false;
            }
            let Some(last_expected) = expected_items.last_mut() else {
                return false;
            };
            *last_expected = expected_left.clone();
            let Ok(applied) = graphite_core::document_edits::apply_splices(
                &content,
                std::slice::from_ref(&split),
            ) else {
                return false;
            };
            content = applied.content;
            current = parse_editor_mapped(&content, &tab.title);
            if current
                .inline_source_maps
                .get(current_map_index)
                .is_none_or(|map| map.visible_text != expected_left)
                || current
                    .inline_source_maps
                    .get(current_map_index + 1)
                    .is_none_or(|map| map.visible_text != split_suffix)
            {
                return false;
            }
            let Some(right_map) = current.inline_source_maps.get(current_map_index + 1) else {
                return false;
            };
            let Ok(insert_edits) = mapped_source_splices(
                &content,
                right_map,
                0..0,
                part,
                crate::typeset::document_model::SourceAffinity::Downstream,
            ) else {
                return false;
            };
            let Ok(applied) = graphite_core::document_edits::apply_splices(&content, &insert_edits)
            else {
                return false;
            };
            content = applied.content;
            current = parse_editor_mapped(&content, &tab.title);
            if current
                .inline_source_maps
                .get(current_map_index + 1)
                .is_none_or(|map| map.visible_text != format!("{part}{split_suffix}"))
            {
                return false;
            }
            expected_items.push(format!("{part}{split_suffix}"));
        }
        if current.inline_source_maps.len() != mapped.inline_source_maps.len() + parts.len() - 1 {
            return false;
        }
        let Some(changed_maps) = current
            .inline_source_maps
            .get(map_index..map_index + parts.len())
        else {
            return false;
        };
        if changed_maps
            .iter()
            .zip(&expected_items)
            .any(|(map, expected)| map.visible_text != *expected)
        {
            return false;
        }
        let Some((range, replacement)) = single_text_diff(&tab.content, &content) else {
            return false;
        };
        let Some(expected_source) = tab.content.get(range.clone()) else {
            return false;
        };
        let transaction_splice = Splice {
            range: graphite_core::document_edits::source_range(range),
            expected: expected_source.to_owned(),
            insert: replacement,
        };
        Self::reconcile_editor_maps(
            editor,
            &mut current.inline_source_maps,
            std::slice::from_ref(&transaction_splice),
            &content,
            cx,
        );
        let Some(last_map) = current.inline_source_maps.get(map_index + parts.len() - 1) else {
            return false;
        };
        let target_leaf = LeafId(last_map.leaf_id);
        let after = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(parts.last().map_or(0, String::len)),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![transaction_splice],
            before: selection,
            after: Selection {
                anchor: after,
                head: after,
            },
            kind: EditKind::Paste,
            style_key: Vec::new(),
        };
        let mut verified_content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(&mut verified_content, transaction, 0);
            if matches!(result, Ok(true)) {
                for map in current
                    .inline_source_maps
                    .iter()
                    .skip(map_index)
                    .take(parts.len())
                {
                    editor.set_input_projection(LeafId(map.leaf_id), map.visible_text.clone());
                }
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || verified_content != content {
            return false;
        }
        if let Some(current_tab) = self.tabs.iter_mut().find(|item| item.id == tab.id) {
            current_tab.content = content;
            current_tab.dirty = current_tab.content != current_tab.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = current.document;
            cache.replace_inline_source_maps(current.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
        }
        if let Some(block) = mapped.document.blocks.iter().position(|block| {
            matches!(block, Block::List { .. })
                && block.source_range().contains(&map.leaf_source.start.get())
        }) {
            self.list_state.remeasure_items(block..block + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
        true
    }

    fn replace_editor_selection(
        &mut self,
        leaf: LeafId,
        insert: String,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let raw_range = self
            .active_tab()
            .filter(|tab| !tab.external_conflict)
            .and_then(|tab| self.ink_editors.get(&tab.id))
            .cloned()
            .and_then(|editor| {
                editor.update(cx, |editor, _| {
                    let selection = editor.selection;
                    let line = editor.reveal.as_ref()?;
                    let range = if line.leaf == leaf
                        && selection.anchor.leaf == leaf
                        && selection.head.leaf == leaf
                        && (!insert.contains(['\r', '\n', '\t']) || line.math)
                    {
                        line.source_selection(
                            selection.anchor.visible_byte.get(),
                            selection.head.visible_byte.get(),
                        )
                    } else {
                        None
                    };
                    editor.conceal();
                    range
                })
            });
        if raw_range.is_none() && self.try_replace_simple_paragraph(leaf, &insert, kind, cx) {
            return;
        }
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        let selection = editor.read(cx).selection;
        let mut mapped = self
            .render_cache
            .as_ref()
            .and_then(|shared| {
                let cache = lock_document_cache(shared);
                (cache.tab_id == tab.id).then(|| MappedDocument {
                    document: cache.doc.clone(),
                    inline_source_maps: cache.inline_source_maps.clone(),
                })
            })
            .unwrap_or_else(|| parse_editor_mapped(&tab.content, &tab.title));
        inject_virtual_blank_leaves(
            &tab.content,
            &mapped.document.blocks,
            &mut mapped.inline_source_maps,
        );
        append_virtual_editor_block(&tab.content, &mut mapped.document);
        if selection.anchor.leaf != selection.head.leaf {
            Self::reconcile_editor_maps(
                &editor,
                &mut mapped.inline_source_maps,
                &[],
                &tab.content,
                cx,
            );
            if self.replace_cross_paragraph_selection(&tab, &editor, &mapped, &insert, kind, cx) {
                return;
            }
            self.set_status_notice(
                "This cross-block selection includes unsupported structure. No edit was applied.",
                cx,
            );
            return;
        }
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &[],
            &tab.content,
            cx,
        );
        if source_map_for_leaf(&mapped.inline_source_maps, leaf).is_some_and(|map| {
            map.visible_text.is_empty() && map.leaf_source.start == map.leaf_source.end
        }) {
            self.materialize_virtual_input(&tab, &editor, &mapped, leaf, insert, kind, cx);
            return;
        }
        let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            self.set_status_notice(
                "This text no longer maps to the source. Reopen the document.",
                cx,
            );
            return;
        };
        if !map.is_valid_for(&tab.content) {
            self.set_status_notice(
                "This text map is stale. Wait for the document view to refresh, then retry.",
                cx,
            );
            return;
        }
        if let Some(block_index) = mapped.document.blocks.iter().position(|block| {
            matches!(block, Block::CodeFence { .. })
                && block.source_range().contains(&map.leaf_source.start.get())
        }) {
            let (visible, _) =
                if selection.anchor.visible_byte.get() <= selection.head.visible_byte.get() {
                    (
                        selection.anchor.visible_byte.get()..selection.head.visible_byte.get(),
                        selection.anchor.affinity,
                    )
                } else {
                    (
                        selection.head.visible_byte.get()..selection.anchor.visible_byte.get(),
                        selection.head.affinity,
                    )
                };
            let normalized_code_insert = insert.replace("\r\n", "\n").replace('\r', "\n");
            let mut updated_code = map.visible_text.clone();
            if updated_code.get(visible.clone()).is_none() {
                self.set_status_notice("The code selection is stale. Click the text again.", cx);
                return;
            }
            updated_code.replace_range(visible.clone(), &normalized_code_insert);
            let Some(block_source) = tab
                .content
                .get(mapped.document.blocks[block_index].source_range().clone())
            else {
                self.set_status_notice("The code fence no longer maps to source.", cx);
                return;
            };
            if normalized_code_insert.contains('\n')
                || code_contains_closing_fence(&updated_code, block_source)
            {
                self.edit_fenced_code(
                    FencedCodeEdit {
                        tab: &tab,
                        editor: &editor,
                        mapped: &mapped,
                        block_index,
                        leaf,
                        caret_start: visible.start,
                        insert: &normalized_code_insert,
                        updated_code: &updated_code,
                    },
                    cx,
                );
                return;
            }
        }
        if kind == EditKind::Paste
            && insert.contains(['\n', '\t'])
            && let Some(block_index) = mapped.document.blocks.iter().position(|block| {
                matches!(block, Block::Table { .. })
                    && block.source_range().contains(&map.leaf_source.start.get())
            })
        {
            self.paste_table_rectangle(&tab, &editor, &mapped, (block_index, leaf), &insert, cx);
            return;
        }
        if raw_range.is_none() && kind == EditKind::Paste && insert.contains(['\n', '\r']) {
            let map_index = mapped
                .inline_source_maps
                .iter()
                .position(|candidate| candidate.leaf_id == leaf.0);
            if let Some(map_index) = map_index {
                if self.paste_multiline_list(&tab, &editor, &mapped, map_index, &insert, cx)
                    || self
                        .paste_multiline_paragraph(&tab, &editor, &mapped, map_index, &insert, cx)
                {
                    return;
                }
            }
            self.set_status_notice(
                "Multiline paste could not be mapped safely for this selection.",
                cx,
            );
            return;
        }
        if raw_range.is_none() && kind == EditKind::Structural && insert.contains(['\n', '\r']) {
            let hard_break = insert == "\r";
            let selection = editor.read(cx).selection;
            if selection.anchor != selection.head {
                let revision_before = editor.read(cx).revision;
                self.replace_editor_selection(leaf, String::new(), EditKind::Typing, cx);
                let after_delete = editor.read(cx);
                if after_delete.revision != revision_before
                    && after_delete.selection.anchor == after_delete.selection.head
                {
                    let next_leaf = after_delete.selection.head.leaf;
                    self.replace_editor_selection(next_leaf, insert, kind, cx);
                }
                return;
            }
            let Some(block_index) = mapped
                .document
                .blocks
                .iter()
                .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
            else {
                self.set_status_notice("This Markdown block cannot be split here.", cx);
                return;
            };
            let block = mapped.document.blocks.get(block_index);
            if matches!(block, Some(Block::Table { .. })) {
                if hard_break {
                    self.insert_table_cell_line_break(
                        &tab,
                        &editor,
                        &mapped,
                        block_index,
                        leaf,
                        cx,
                    );
                }
                return;
            }
            let caret = selection.head.visible_byte.get();
            let Some((prefix, _)) = map.visible_text.split_at_checked(caret) else {
                self.set_status_notice("Caret position is stale. Click the text again.", cx);
                return;
            };
            let quote_split = matches!(block, Some(Block::BlockQuote { .. }));
            let quote_exit = quote_split && !hard_break && caret == map.visible_text.len();
            let at_end = caret == map.visible_text.len();
            let followed_by_blank = at_end
                && tab
                    .content
                    .get(map.leaf_source.end.get()..)
                    .is_some_and(|rest| rest.starts_with('\n') || rest.starts_with("\r\n"));
            let split_text = match (block, hard_break) {
                (Some(Block::Paragraph { .. }), true) => Some("  \n".to_owned()),
                (Some(Block::Paragraph { .. }), false) => {
                    Some(if followed_by_blank { "\n" } else { "\n\n" }.to_owned())
                }
                (Some(Block::Heading { .. }), false) => Some(
                    if at_end && !followed_by_blank {
                        "\n\n"
                    } else {
                        "\n"
                    }
                    .to_owned(),
                ),
                (Some(Block::BlockQuote { .. }), true) => Some("  \n> ".to_owned()),
                (Some(Block::BlockQuote { .. }), false) => {
                    if quote_exit {
                        Some("\n\n".to_owned())
                    } else {
                        Some("\n>\n> ".to_owned())
                    }
                }
                (Some(Block::List { .. }), false) => None,
                _ => {
                    self.set_status_notice(
                        if hard_break {
                            "Shift+Enter inserts a hard break in paragraphs and quotes."
                        } else {
                            "Split is available in paragraphs, headings, lists, and quotes."
                        },
                        cx,
                    );
                    return;
                }
            };
            if !hard_break
                && matches!(block, Some(Block::List { .. }))
                && map.visible_text.is_empty()
                && let Ok(Some(_)) = mapped_empty_list_enter_splice(&tab.content, map)
            {
                self.exit_empty_list_item(&tab, &editor, &mapped, block_index, leaf, cx);
                return;
            }
            let split = if let Some(split_text) = split_text {
                mapped_split_splice(
                    &tab.content,
                    map,
                    caret,
                    &split_text,
                    selection.head.affinity,
                )
                .map(|(splice, suffix)| (vec![splice], suffix))
            } else {
                mapped_list_split_splices(
                    &tab.content,
                    &mapped.document.blocks,
                    block_index,
                    map,
                    caret,
                    selection.head.affinity,
                )
            };
            let (splices, suffix) = match split {
                Ok(result) => result,
                Err(_) => {
                    self.set_status_notice("This split crosses unsupported Markdown syntax.", cx);
                    return;
                }
            };
            let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &splices)
            else {
                self.set_status_notice("The document changed. Click the text again.", cx);
                return;
            };
            let mut next_mapped = parse_editor_mapped(&applied.content, &tab.title);
            let Some(left_map_index) = editor.read(cx).leaf_index(leaf) else {
                return;
            };
            let Some(left_map) = next_mapped.inline_source_maps.get(left_map_index) else {
                self.set_status_notice("Markdown split could not be mapped safely.", cx);
                return;
            };
            let expected_left_kind = std::mem::discriminant(&mapped.document.blocks[block_index]);
            let list_split = matches!(
                mapped.document.blocks.get(block_index),
                Some(Block::List { .. })
            );
            let prefix_trimmed = prefix.trim_end_matches([' ', '\t']);
            let old_block_len = mapped.document.blocks.len();
            let new_block_len = next_mapped.document.blocks.len();
            let same_block_count = new_block_len == old_block_len;
            let added_one_block = new_block_len == old_block_len + 1;
            let added_blocks = new_block_len.saturating_sub(old_block_len);
            let split_is_valid = if hard_break {
                same_block_count
                    && next_mapped.inline_source_maps.len() == mapped.inline_source_maps.len()
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && left_map.visible_text == format!("{prefix_trimmed}\n{suffix}")
            } else if list_split {
                same_block_count
                    && next_mapped.inline_source_maps.len() == mapped.inline_source_maps.len() + 1
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && left_map.visible_text == prefix_trimmed
                    && next_mapped
                        .inline_source_maps
                        .get(left_map_index + 1)
                        .is_some_and(|right_map| right_map.visible_text == suffix)
            } else if quote_split && !quote_exit {
                same_block_count
                    && next_mapped.inline_source_maps.len() == mapped.inline_source_maps.len() + 1
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && left_map.visible_text == prefix_trimmed
                    && next_mapped
                        .inline_source_maps
                        .get(left_map_index + 1)
                        .is_some_and(|right_map| right_map.visible_text == suffix)
            } else if suffix.is_empty() {
                (same_block_count || added_one_block || added_blocks == 2)
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && left_map.visible_text == prefix_trimmed
            } else if prefix_trimmed.is_empty() {
                (same_block_count
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && left_map.visible_text == suffix)
                    || (added_blocks >= 1
                        && added_blocks <= 2
                        && next_mapped
                            .inline_source_maps
                            .get(left_map_index + added_blocks)
                            .is_some_and(|right_map| right_map.visible_text == suffix))
            } else {
                added_one_block
                    && std::mem::discriminant(&next_mapped.document.blocks[block_index])
                        == expected_left_kind
                    && matches!(
                        next_mapped.document.blocks.get(block_index + 1),
                        Some(Block::Paragraph { .. })
                    )
                    && left_map.visible_text == prefix_trimmed
                    && next_mapped
                        .inline_source_maps
                        .get(left_map_index + 1)
                        .is_some_and(|right_map| right_map.visible_text == suffix)
            };
            if !split_is_valid {
                self.set_status_notice("This split would change Markdown structure.", cx);
                return;
            }
            Self::reconcile_editor_maps(
                &editor,
                &mut next_mapped.inline_source_maps,
                &splices,
                &applied.content,
                cx,
            );
            let Some(left_map) = next_mapped.inline_source_maps.get(left_map_index) else {
                return;
            };
            let (target_leaf, target_visible, caret_offset) = if hard_break {
                (
                    LeafId(left_map.leaf_id),
                    left_map.visible_text.clone(),
                    prefix_trimmed.len() + 1,
                )
            } else if !list_split && prefix_trimmed.is_empty() && !suffix.is_empty() {
                let target_index = if same_block_count {
                    left_map_index
                } else {
                    left_map_index + added_blocks
                };
                if let Some(target_map) = next_mapped.inline_source_maps.get(target_index) {
                    (
                        LeafId(target_map.leaf_id),
                        target_map.visible_text.clone(),
                        0,
                    )
                } else {
                    (LeafId(left_map.leaf_id), left_map.visible_text.clone(), 0)
                }
            } else if let Some(right_map) = next_mapped.inline_source_maps.get(left_map_index + 1) {
                (LeafId(right_map.leaf_id), right_map.visible_text.clone(), 0)
            } else {
                (
                    LeafId(left_map.leaf_id),
                    left_map.visible_text.clone(),
                    left_map.visible_text.len(),
                )
            };
            let caret_after = Anchor {
                leaf: target_leaf,
                visible_byte: VisibleByte::new(caret_offset),
                affinity: crate::typeset::document_model::SourceAffinity::Downstream,
            };
            let transaction = EditorTransaction {
                base_revision: editor.read(cx).revision,
                edits: splices,
                before: selection,
                after: Selection {
                    anchor: caret_after,
                    head: caret_after,
                },
                kind: EditKind::Structural,
                style_key: Vec::new(),
            };
            let mut content = tab.content.clone();
            let result = editor.update(cx, |editor, cx| {
                let timestamp_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default();
                let result = editor.apply(&mut content, transaction, timestamp_ms);
                if matches!(result, Ok(true)) {
                    editor.set_input_projection(target_leaf, target_visible);
                    editor.sync_reveal(&content, &next_mapped.inline_source_maps, true, None);
                }
                cx.notify();
                result
            });
            if !matches!(result, Ok(true)) || content != applied.content {
                self.set_status_notice("The document changed. Click the text again.", cx);
                return;
            }
            if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
                current.content.clone_from(&content);
                current.dirty = current.content != current.saved_content;
            }
            if let Some(cache) = self.render_cache.as_ref() {
                let mut cache = lock_document_cache(cache);
                for (before, after) in cache.doc.blocks.iter().zip(&next_mapped.document.blocks) {
                    let old_start = before.source_range().start;
                    let new_start = after.source_range().start;
                    if old_start != new_start
                        && let Some(player) = self.trace_players.remove(&old_start)
                    {
                        self.trace_players.insert(new_start, player);
                    }
                }
                let old_len = cache.doc.blocks.len();
                cache.doc = next_mapped.document;
                let new_len = cache.doc.blocks.len();
                cache.replace_inline_source_maps(next_mapped.inline_source_maps);
                cache.refresh_missing_block_assets();
                self.outline.headings = cache.doc.outline.clone();
                if old_len != new_len {
                    self.list_state.reset(new_len);
                } else {
                    let end =
                        (block_index + if hard_break || list_split { 1 } else { 2 }).min(new_len);
                    self.list_state.remeasure_items(block_index..end);
                }
            }
            self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
            self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
            cx.notify();
            return;
        }
        let (visible, affinity) =
            if selection.anchor.visible_byte.get() <= selection.head.visible_byte.get() {
                (
                    selection.anchor.visible_byte.get()..selection.head.visible_byte.get(),
                    selection.anchor.affinity,
                )
            } else {
                (
                    selection.head.visible_byte.get()..selection.anchor.visible_byte.get(),
                    selection.head.affinity,
                )
            };
        if map.visible_text.get(visible.clone()).is_none() {
            self.set_status_notice("The selection is stale. Click the text again.", cx);
            return;
        }
        // Completing Markdown on a previously plain line should activate the
        // same projection as clicking existing markup.
        let plain_source = map.leaf_source_range();
        let plain_text = tab
            .content
            .get(plain_source.clone())
            .unwrap_or_default()
            .trim_end_matches(['\n', '\r']);
        let raw_range = raw_range.or_else(|| {
            (kind == EditKind::Typing
                && visible.is_empty()
                && plain_text == map.visible_text
                && (insert.contains(['*', '_', '~', '`', ')'])
                    || (insert == " "
                        && (visible.start == plain_text.len()
                            || ((1..=6).contains(&visible.start)
                                && plain_text[..visible.start].bytes().all(|b| b == b'#'))
                            || (visible.start >= 1
                                && plain_text[..visible.start]
                                    .bytes()
                                    .all(|b| matches!(b, b'>' | b' ')))
                            || matches!(&plain_text[..visible.start], "-" | "*" | "+")
                            || plain_text[..visible.start]
                                .strip_suffix(['.', ')'])
                                .is_some_and(|digits| {
                                    (1..=9).contains(&digits.len())
                                        && digits.bytes().all(|b| b.is_ascii_digit())
                                })))))
            .then(|| {
                let pos = plain_source.start + visible.start;
                pos..pos
            })
        });
        let raw_caret = raw_range.as_ref().map(|range| range.start + insert.len());
        let mut splices = if let Some(range) = raw_range {
            let Some(expected) = tab.content.get(range.clone()) else {
                return;
            };
            vec![Splice {
                range: graphite_core::document_edits::source_range(range),
                expected: expected.to_owned(),
                insert: insert.clone(),
            }]
        } else if let Ok(edits) =
            mapped_source_splices(&tab.content, map, visible.clone(), &insert, affinity)
        {
            edits
        } else {
            self.set_status_notice("This edit crosses unsupported Markdown syntax.", cx);
            return;
        };
        let Ok(mut applied) = graphite_core::document_edits::apply_splices(&tab.content, &splices)
        else {
            self.set_status_notice("The document changed. Click the text again.", cx);
            return;
        };
        let Some(map_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        if map.visible_text.get(visible.clone()).is_none() {
            self.set_status_notice("The selection is stale. Click the text again.", cx);
            return;
        }
        let block_index = mapped
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()));
        let old_block_count = mapped.document.blocks.len();
        let was_prose = block_index.is_some_and(|i| {
            matches!(
                mapped.document.blocks[i],
                Block::Heading { .. } | Block::Paragraph { .. }
            )
        });
        let old_block = block_index
            .and_then(|index| mapped.document.blocks.get(index))
            .cloned();
        let map_snapshot = map.clone();
        let expected_visible = format!(
            "{}{}{}",
            &map.visible_text[..visible.start],
            insert,
            &map.visible_text[visible.end..]
        );
        let old_leaf_count = mapped.inline_source_maps.len();
        let local_parse = if raw_caret.is_none() && splices.len() == 1 {
            block_index.and_then(|block_index| {
                reparse_local_paragraph(
                    &tab.content,
                    &applied.content,
                    &tab.title,
                    mapped,
                    block_index,
                    map_index,
                    &splices[0],
                    &expected_visible,
                )
            })
        } else {
            None
        };
        let mut next_mapped =
            local_parse.unwrap_or_else(|| parse_editor_mapped(&applied.content, &tab.title));
        let matches_edit = |parsed: &MappedDocument, content: &str| {
            parsed
                .inline_source_maps
                .get(map_index)
                .is_some_and(|next| {
                    mapped_replacement_matches(
                        &tab.content,
                        content,
                        &map_snapshot,
                        next,
                        visible.clone(),
                        &insert,
                        affinity,
                    )
                })
        };
        let mut valid = matches_edit(&next_mapped, &applied.content);
        let emptied_to_virtual_blank = insert.is_empty()
            && expected_visible.is_empty()
            && next_mapped
                .inline_source_maps
                .get(map_index)
                .is_some_and(|next| {
                    next.visible_text.is_empty() && next.leaf_source.start == next.leaf_source.end
                });
        if emptied_to_virtual_blank {
            valid = true;
        }
        if let Some(raw_caret) = raw_caret {
            valid = (next_mapped.inline_source_maps.len() == old_leaf_count
                || emptied_to_virtual_blank)
                && next_mapped
                    .inline_source_maps
                    .get(map_index)
                    .is_some_and(|next| {
                        use super::document_model::InlineSourceKind;
                        let range = next.leaf_source_range();
                        let block_range = block_index
                            .and_then(|i| next_mapped.document.blocks.get(i))
                            .map(Block::source_range);
                        let caret_in_bounds = (raw_caret >= range.start && raw_caret <= range.end)
                            || block_range
                                .is_some_and(|br| raw_caret >= br.start && raw_caret <= br.end);
                        next.is_valid_for(&applied.content)
                            && caret_in_bounds
                            && (emptied_to_virtual_blank
                                || next
                                    .segments
                                    .iter()
                                    .filter(|s| {
                                        matches!(
                                            s.kind,
                                            InlineSourceKind::Math | InlineSourceKind::Object
                                        )
                                    })
                                    .map(|s| s.kind)
                                    .eq(map_snapshot
                                        .segments
                                        .iter()
                                        .filter(|s| {
                                            matches!(
                                                s.kind,
                                                InlineSourceKind::Math | InlineSourceKind::Object
                                            )
                                        })
                                        .map(|s| s.kind)))
                    });
        }
        if !valid
            && raw_caret.is_none()
            && let Some(retry) = crate::typeset::markdown::literal_retry_splices(
                &tab.content,
                &map_snapshot,
                visible.clone(),
                &splices,
            )
            && let Ok(candidate) =
                graphite_core::document_edits::apply_splices(&tab.content, &retry)
        {
            let parsed = parse_editor_mapped(&candidate.content, &tab.title);
            if matches_edit(&parsed, &candidate.content) {
                valid = true;
                next_mapped = parsed;
                splices = retry;
                applied = candidate;
            }
        }
        let Some(next_map) = next_mapped.inline_source_maps.get(map_index) else {
            self.set_status_notice("This edit changes unsupported Markdown structure.", cx);
            return;
        };
        let same_block_kind = block_index.is_some_and(|index| {
            old_block
                .as_ref()
                .zip(next_mapped.document.blocks.get(index))
                .is_some_and(|(old, new)| preserves_edit_container(old, new))
        });
        let raw_after = raw_caret.map(|pos| {
            next_map
                .segments
                .iter()
                .take_while(|s| s.source.end.get() <= pos)
                .last()
                .map_or(0, |s| s.visible.end)
        });
        let next_visible_text = next_map.visible_text.clone();
        if old_block_count != next_mapped.document.blocks.len() && !emptied_to_virtual_blank {
            self.set_status_notice(
                "This edit would add or remove a Markdown block. Use Enter for block changes.",
                cx,
            );
            return;
        }
        let heading_change = raw_caret.is_some()
            && was_prose
            && block_index.is_some_and(|i| {
                matches!(
                    next_mapped.document.blocks[i],
                    Block::Heading { .. } | Block::Paragraph { .. }
                )
            });
        let callout_change = raw_caret.is_some()
            && block_index.is_some_and(|i| {
                matches!(
                    (old_block.as_ref(), next_mapped.document.blocks.get(i)),
                    (
                        Some(Block::BlockQuote { blocks: old, .. }),
                        Some(Block::BlockQuote { blocks: new, .. })
                    ) if old.len() == new.len()
                        && old
                            .iter()
                            .zip(new)
                            .all(|(old, new)| preserves_edit_container(old, new))
                )
            });
        let quote_change = raw_caret.is_some()
            && block_index.is_some_and(|i| {
                matches!(
                    (old_block.as_ref(), next_mapped.document.blocks.get(i)),
                    (
                        Some(Block::BlockQuote { .. }),
                        Some(Block::Paragraph { .. })
                    ) | (
                        Some(Block::Paragraph { .. }),
                        Some(Block::BlockQuote { .. })
                    )
                )
            });
        let list_change = raw_caret.is_some()
            && block_index.is_some_and(|i| {
                matches!(
                    (old_block.as_ref(), next_mapped.document.blocks.get(i)),
                    (
                        Some(Block::Heading { .. } | Block::Paragraph { .. }),
                        Some(Block::List { .. })
                    ) | (Some(Block::List { .. }), Some(Block::Paragraph { .. }))
                )
            });
        if !same_block_kind
            && !heading_change
            && !callout_change
            && !quote_change
            && !list_change
            && !emptied_to_virtual_blank
        {
            self.set_status_notice("This edit would change the containing Markdown block.", cx);
            return;
        }
        if !valid {
            if raw_caret.is_some() && next_mapped.inline_source_maps.len() != old_leaf_count {
                self.set_status_notice(
                    "Keep the list marker intact, or use Enter/Backspace at the start of the item.",
                    cx,
                );
            } else {
                self.set_status_notice(
                    "Couldn't preserve formatting here. Try editing inside one text span.",
                    cx,
                );
            }
            return;
        }
        Self::reconcile_editor_maps(
            &editor,
            &mut next_mapped.inline_source_maps,
            &splices,
            &applied.content,
            cx,
        );
        let result = if let Some(current) = self
            .tabs
            .iter_mut()
            .find(|candidate| candidate.id == tab.id)
        {
            let result = editor.update(cx, |editor, cx| {
                let result = editor.replace_visible_selection(
                    &mut current.content,
                    &map_snapshot,
                    leaf,
                    &insert,
                    kind,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                        .unwrap_or_default(),
                    Some((&splices, raw_after)),
                );
                if matches!(result, Ok(true)) {
                    editor.set_input_projection(leaf, next_visible_text.clone());
                    editor.sync_reveal(
                        &current.content,
                        &next_mapped.inline_source_maps,
                        true,
                        raw_caret,
                    );
                }
                cx.notify();
                result
            });
            if matches!(&result, Ok(true)) {
                current.dirty = current.content != current.saved_content;
            }
            Some(result)
        } else {
            None
        };
        if !matches!(&result, Some(Ok(true))) {
            self.set_status_notice("The document changed. Click the text again.", cx);
            return;
        }
        if let (Some(block_index), Some(cache)) = (block_index, self.render_cache.as_ref()) {
            let mut cache = lock_document_cache(cache);
            if splices.len() == 1 {
                let splice = &splices[0];
                let delta = splice.insert.len() as isize - splice.expected.len() as isize;
                shift_source_keyed_cache(&mut cache.code_blocks, splice.range.end.get(), delta);
                shift_source_keyed_cache(&mut cache.mermaid_images, splice.range.end.get(), delta);
            }
            for (before, after) in cache.doc.blocks.iter().zip(&next_mapped.document.blocks) {
                let old_start = before.source_range().start;
                let new_start = after.source_range().start;
                if old_start != new_start
                    && let Some(player) = self.trace_players.remove(&old_start)
                {
                    self.trace_players.insert(new_start, player);
                }
            }
            if (raw_caret.is_some()
                && map_snapshot
                    .segments
                    .iter()
                    .any(|s| s.kind == super::document_model::InlineSourceKind::Math))
                || matches!(
                    next_mapped.document.blocks[block_index],
                    Block::CodeFence { .. }
                )
            {
                cache.refresh_block_assets(&next_mapped.document.blocks[block_index]);
            }
            let old_len = cache.doc.blocks.len();
            cache.doc = next_mapped.document;
            let new_len = cache.doc.blocks.len();
            cache.replace_inline_source_maps(next_mapped.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
            if old_len != new_len {
                self.list_state.reset(new_len);
            } else {
                self.list_state
                    .remeasure_items(block_index..block_index + 1);
            }
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn insert_markdown_snippet(
        &mut self,
        snippet: &str,
        caret_in_snippet: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .active_tab()
            .filter(|tab| tab.is_markdown() && self.editing && !tab.external_conflict)
            .cloned()
        else {
            return;
        };
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        editor.update(cx, |editor, _| editor.conceal());
        let selection = editor.read(cx).selection;
        let insert_at = self
            .render_cache
            .as_ref()
            .and_then(|shared| {
                let cache = lock_document_cache(shared);
                if cache.tab_id != tab.id {
                    return None;
                }
                let map = source_map_for_leaf(&cache.inline_source_maps, selection.head.leaf)?;
                let start = map.leaf_source.start.get();
                cache
                    .doc
                    .blocks
                    .iter()
                    .find(|block| block.source_range().contains(&start))
                    .map(|block| block.source_range().end.min(tab.content.len()))
            })
            .unwrap_or(tab.content.len());
        let (splice, snippet_start) = compute_block_insert_splice(&tab.content, insert_at, snippet);
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            return;
        };
        let mut next_mapped = parse_markdown_to_document_mapped(&applied.content, &tab.title);
        inject_virtual_blank_leaves(
            &applied.content,
            &next_mapped.document.blocks,
            &mut next_mapped.inline_source_maps,
        );
        append_virtual_editor_block(&applied.content, &mut next_mapped.document);
        Self::reconcile_editor_maps(
            &editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let target_source = (snippet_start + caret_in_snippet).min(applied.content.len());
        let target_map = next_mapped
            .inline_source_maps
            .iter()
            .find(|map| {
                let range = map.leaf_source_range();
                !range.is_empty() && target_source >= range.start && target_source <= range.end
            })
            .or_else(|| {
                next_mapped
                    .inline_source_maps
                    .iter()
                    .find(|map| map.leaf_source.start.get() >= snippet_start)
            })
            .or_else(|| next_mapped.inline_source_maps.last());
        let (caret_after, target_visible_text) = if let Some(map) = target_map {
            let visible_byte = map
                .segments
                .iter()
                .find(|seg| {
                    target_source >= seg.source.start.get() && target_source <= seg.source.end.get()
                })
                .map(|seg| {
                    let offset = target_source.saturating_sub(seg.source.start.get());
                    (seg.visible.start + offset).min(seg.visible.end)
                })
                .unwrap_or(0);
            (
                Anchor {
                    leaf: LeafId(map.leaf_id),
                    visible_byte: VisibleByte::new(visible_byte),
                    affinity: crate::typeset::document_model::SourceAffinity::Downstream,
                },
                Some((LeafId(map.leaf_id), map.visible_text.clone())),
            )
        } else {
            (selection.head, None)
        };
        let inserted_block_index = next_mapped
            .document
            .blocks
            .iter()
            .position(|block| {
                let range = block.source_range();
                target_source >= range.start && target_source <= range.end
            })
            .or_else(|| {
                next_mapped
                    .document
                    .blocks
                    .iter()
                    .position(|block| block.source_range().start >= snippet_start)
            });
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: caret_after,
                head: caret_after,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true)) {
                if let Some((leaf, text)) = target_visible_text {
                    editor.set_input_projection(leaf, text);
                }
                editor.sync_reveal(
                    &content,
                    &next_mapped.inline_source_maps,
                    true,
                    Some(target_source),
                );
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        let block_count = next_mapped.document.blocks.len();
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document;
            cache.replace_inline_source_maps(next_mapped.inline_source_maps);
            cache.refresh_missing_block_assets();
            self.outline.headings = cache.doc.outline.clone();
            self.list_state.reset(block_count);
            if let Some(index) = inserted_block_index {
                self.list_state.scroll_to_reveal_item(index);
            }
        }
        if let Some(focus) = editor.read(cx).focus_handle() {
            focus.focus(window, cx);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn render_insert_toolbar(
        &self,
        theme: GraphiteTheme,
        ui_scale: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        struct InsertItem {
            id: &'static str,
            glyph: &'static str,
            label: &'static str,
            tooltip: &'static str,
            snippet: &'static str,
            caret_offset: usize,
        }

        const PRIMARY_ITEMS: &[InsertItem] = &[
            InsertItem {
                id: "ink-insert-math",
                glyph: "∑",
                label: "Math",
                tooltip: "Insert display math equation ($$)",
                snippet: "$$\nx^2 + y^2 = z^2\n$$",
                caret_offset: 3,
            },
            InsertItem {
                id: "ink-insert-table",
                glyph: "⊞",
                label: "Table",
                tooltip: "Insert Markdown table",
                snippet: "| Column 1 | Column 2 |\n| --- | --- |\n| Cell 1 | Cell 2 |",
                caret_offset: 2,
            },
            InsertItem {
                id: "ink-insert-code",
                glyph: "</>",
                label: "Code",
                tooltip: "Insert fenced code block",
                snippet: "```text\n// code\n```",
                caret_offset: 8,
            },
            InsertItem {
                id: "ink-insert-diagram",
                glyph: "◇",
                label: "Diagram",
                tooltip: "Insert Mermaid diagram",
                snippet: "```mermaid\nflowchart LR\n    A[Start] --> B[End]\n```",
                caret_offset: 11,
            },
        ];

        const SECONDARY_ITEMS: &[InsertItem] = &[
            InsertItem {
                id: "ink-insert-tip",
                glyph: "!",
                label: "Tip",
                tooltip: "Insert tip callout",
                snippet: "> [!TIP]\n> Helpful note here.",
                caret_offset: 11,
            },
            InsertItem {
                id: "ink-insert-checklist",
                glyph: "☑",
                label: "Tasks",
                tooltip: "Insert task checklist",
                snippet: "- [ ] First task\n- [ ] Second task",
                caret_offset: 6,
            },
            InsertItem {
                id: "ink-insert-numbered",
                glyph: "1.",
                label: "List",
                tooltip: "Insert numbered list",
                snippet: "1. First item\n2. Second item",
                caret_offset: 3,
            },
            InsertItem {
                id: "ink-insert-divider",
                glyph: "—",
                label: "Divider",
                tooltip: "Insert horizontal divider",
                snippet: "---",
                caret_offset: 3,
            },
        ];

        let build_btn = |item: &'static InsertItem, cx: &mut Context<Self>| {
            div()
                .id(item.id)
                .h(scale_px(28.0, ui_scale))
                .px(scale_px(8.0, ui_scale))
                .rounded(px(4.0))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(scale_px(5.0, ui_scale))
                .text_size(scale_px(11.5, ui_scale))
                .text_color(theme.text_secondary)
                .hover(move |s| s.bg(theme.bg_elevated).text_color(theme.text_primary))
                .tooltip(move |_, cx| cx.new(|_| InkToolbarTooltip(item.tooltip)).into())
                .tooltip_show_delay(std::time::Duration::ZERO)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.insert_markdown_snippet(item.snippet, item.caret_offset, window, cx);
                    }),
                )
                .child(
                    div()
                        .text_size(scale_px(11.0, ui_scale))
                        .text_color(theme.text_muted)
                        .child(item.glyph),
                )
                .child(item.label)
        };

        let dock = div()
            .occlude()
            .cursor(gpui::CursorStyle::Arrow)
            .p(scale_px(6.0, ui_scale))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(4.0), gpui::hsla(0.0, 0.0, 0.0, 0.35))
                    .blur_radius(px(12.0)),
            ])
            .flex()
            .items_center()
            .gap(scale_px(2.0, ui_scale))
            .children(PRIMARY_ITEMS.iter().map(|item| build_btn(item, cx)))
            .child(
                div()
                    .w(px(1.0))
                    .h(scale_px(16.0, ui_scale))
                    .mx(scale_px(4.0, ui_scale))
                    .bg(theme.border_subtle),
            )
            .children(SECONDARY_ITEMS.iter().map(|item| build_btn(item, cx)));

        div()
            .absolute()
            .bottom(scale_px(16.0, ui_scale))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(dock)
            .into_any_element()
    }

    /// Handles ordinary in-paragraph text edits without cloning the whole document or its maps.
    fn try_replace_simple_paragraph(
        &mut self,
        leaf: LeafId,
        insert: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(kind, EditKind::Typing | EditKind::Paste)
            || insert.contains([
                '\n', '\r', '*', '_', '`', '~', '$', '[', ']', '!', '\\', '<', '>', '|', '{', '}',
            ])
        {
            return false;
        }
        let Some(editor) = self
            .active_tab()
            .filter(|tab| tab.is_markdown() && !tab.external_conflict)
            .and_then(|tab| self.ink_editors.get(&tab.id))
            .cloned()
        else {
            return false;
        };
        let selection = editor.read(cx).selection;
        if selection.anchor.leaf != leaf || selection.head.leaf != leaf {
            return false;
        }

        let prepared = {
            let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()) else {
                return false;
            };
            let Some(shared_cache) = self.render_cache.as_ref() else {
                return false;
            };
            let cache = lock_document_cache(shared_cache);
            if cache.tab_id != tab.id {
                return false;
            }
            let Some(map_index) = cache
                .inline_source_maps
                .iter()
                .position(|map| map.leaf_id == leaf.0)
            else {
                return false;
            };
            let map = &cache.inline_source_maps[map_index];
            if !map.is_valid_for(&tab.content) {
                return false;
            }
            let (visible, affinity) =
                if selection.anchor.visible_byte.get() <= selection.head.visible_byte.get() {
                    (
                        selection.anchor.visible_byte.get()..selection.head.visible_byte.get(),
                        selection.anchor.affinity,
                    )
                } else {
                    (
                        selection.head.visible_byte.get()..selection.anchor.visible_byte.get(),
                        selection.head.affinity,
                    )
                };
            if map.visible_text.get(visible.clone()).is_none() {
                return false;
            }
            let Some(before) = map.visible_text.get(..visible.start) else {
                return false;
            };
            let Some(after) = map.visible_text.get(visible.end..) else {
                return false;
            };
            let mut expected_visible =
                String::with_capacity(before.len() + insert.len() + after.len());
            expected_visible.push_str(before);
            expected_visible.push_str(insert);
            expected_visible.push_str(after);
            let Ok(splices) = mapped_source_splices(&tab.content, map, visible, insert, affinity)
            else {
                return false;
            };
            if splices.len() != 1 {
                return false;
            }
            let Some(block_index) = cache.doc.blocks.iter().position(|block| {
                matches!(block, Block::Paragraph { .. })
                    && block.source_range().contains(&map.leaf_source.start.get())
            }) else {
                return false;
            };
            let Some(patch) = prepare_local_paragraph_patch(
                &tab.content,
                &tab.title,
                &cache.doc,
                &cache.inline_source_maps,
                block_index,
                map_index,
                &splices[0],
                &expected_visible,
            ) else {
                return false;
            };
            let Some(splice) = splices.into_iter().next() else {
                return false;
            };
            (tab.id.clone(), patch, map.clone(), splice, expected_visible)
        };

        let (tab_id, patch, old_map, splice, expected_visible) = prepared;
        let result = if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            let result = editor.update(cx, |editor, cx| {
                let applied = editor.replace_visible_selection(
                    &mut tab.content,
                    &old_map,
                    leaf,
                    insert,
                    kind,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                        .unwrap_or_default(),
                    Some((std::slice::from_ref(&splice), None)),
                );
                if matches!(applied, Ok(true)) {
                    let _ = editor.reconcile_simple_leaf_splice(
                        leaf,
                        &splice,
                        expected_visible.clone(),
                    );
                    editor.set_input_projection(leaf, expected_visible.clone());
                    tab.dirty = tab.content != tab.saved_content;
                }
                cx.notify();
                applied
            });
            matches!(result, Ok(true))
        } else {
            false
        };
        if !result {
            return false;
        }

        let delta = splice.insert.len() as isize - splice.expected.len() as isize;
        let changed_at = splice.range.end.get();
        let block_index = patch.block_index;
        let mut patched_cache = false;
        {
            if let Some(shared_cache) = self.render_cache.as_ref() {
                let mut cache = lock_document_cache(shared_cache);
                if cache.tab_id != tab_id {
                    return true;
                }
                shift_source_keyed_cache(&mut cache.code_blocks, changed_at, delta);
                shift_source_keyed_cache(&mut cache.mermaid_images, changed_at, delta);
                let TypesetDocumentCache {
                    doc,
                    inline_source_maps,
                    ..
                } = &mut *cache;
                patched_cache = patch.apply_to(doc, inline_source_maps);
                self.outline.headings = cache.doc.outline.clone();
                self.list_state
                    .remeasure_items(block_index..block_index + 1);
            }
        }
        if !patched_cache {
            self.set_status_notice("The document map changed. Reopen the document.", cx);
            return true;
        }
        shift_source_keyed_cache(&mut self.trace_players, changed_at, delta);
        self.schedule_autosave(&tab_id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab_id, std::time::Duration::from_millis(300), cx);
        cx.notify();
        true
    }

    fn exit_empty_list_item(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &crate::typeset::document_model::MappedDocument,
        block_index: usize,
        leaf: LeafId,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            mapped.document.blocks.get(block_index),
            Some(Block::List { .. })
        ) {
            return;
        }
        let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            return;
        };
        let Ok(Some((splice, outdented))) = mapped_empty_list_enter_splice(&tab.content, map)
        else {
            return;
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("The empty list item changed. Click it again.", cx);
            return;
        };
        let mut next_mapped = parse_editor_mapped(&applied.content, &tab.title);
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        if outdented
            && !source_map_for_leaf(&next_mapped.inline_source_maps, leaf)
                .is_some_and(|candidate| candidate.visible_text.is_empty())
        {
            self.set_status_notice("This list item could not be outdented safely.", cx);
            return;
        }
        let mut cache =
            TypesetDocumentCache::build(&tab.id, &applied.content, &tab.title, tab.path.as_deref());
        cache.doc = next_mapped.document;
        cache.replace_inline_source_maps(next_mapped.inline_source_maps);
        let old_index = editor.read(cx).leaf_index(leaf).unwrap_or(0);
        let target_leaf = if source_map_for_leaf(&cache.inline_source_maps, leaf).is_some() {
            leaf
        } else {
            editor
                .read(cx)
                .leaf_at_order(old_index.min(cache.inline_source_maps.len().saturating_sub(1)))
                .unwrap_or(leaf)
        };
        let target_text = source_map_for_leaf(&cache.inline_source_maps, target_leaf)
            .map(|map| map.visible_text.clone())
            .unwrap_or_default();
        let target_byte = 0;
        let caret = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_byte),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let selection = editor.read(cx).selection;
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: caret,
                head: caret,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(
                &mut content,
                transaction,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default(),
            );
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice(
                "The document changed. Click the list item and try again.",
                cx,
            );
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        editor.update(cx, |editor, cx| {
            editor.set_input_projection(target_leaf, target_text);
            cx.notify();
        });
        self.outline.headings = cache.doc.outline.clone();
        if self.list_state.item_count() == cache.block_count() {
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        } else {
            let scroll_top = self.list_state.logical_scroll_top();
            self.list_state.reset(cache.block_count());
            self.list_state.scroll_to(scroll_top);
        }
        self.render_cache = Some(Arc::new(Mutex::new(cache)));
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn materialize_virtual_input(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &crate::typeset::document_model::MappedDocument,
        leaf: LeafId,
        insert: String,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let selection = editor.read(cx).selection;
        if selection.anchor != selection.head
            || selection.head.leaf != leaf
            || selection.head.visible_byte.get() != 0
            || insert.is_empty()
        {
            return;
        }
        let Some(leaf_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        let Some(virtual_map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            return;
        };
        let pos = virtual_map.leaf_source.start.get().min(tab.content.len());
        let is_line_break =
            kind == EditKind::Structural && matches!(insert.as_str(), "\n" | "\r" | "\r\n");
        let is_multiline_paste = !is_line_break && insert.contains(['\n', '\r']);
        let (splice, applied, mut next_mapped) = if is_line_break {
            let needs_double = pos == tab.content.len()
                && !tab.content.is_empty()
                && tab.content.ends_with('\n')
                && !tab.content.ends_with("\n\n")
                && !tab
                    .content
                    .bytes()
                    .all(|byte| matches!(byte, b'\r' | b'\n'));
            let splice = Splice {
                range: graphite_core::document_edits::source_range(pos..pos),
                expected: String::new(),
                insert: if needs_double { "\n\n" } else { "\n" }.to_owned(),
            };
            let Ok(applied) = graphite_core::document_edits::apply_splices(
                &tab.content,
                std::slice::from_ref(&splice),
            ) else {
                self.set_status_notice("Could not insert a blank line here.", cx);
                return;
            };
            let next_mapped = parse_editor_mapped(&applied.content, &tab.title);
            (splice, applied, next_mapped)
        } else if is_multiline_paste {
            let normalized = insert.replace("\r\n", "\n").replace('\r', "\n");
            let needs_trailing_nl = pos < tab.content.len()
                && tab.content.as_bytes()[pos] == b'\n'
                && tab.content.as_bytes().get(pos + 1) != Some(&b'\n')
                && !normalized.ends_with('\n');
            let source_insert = if needs_trailing_nl {
                format!("{normalized}\n")
            } else {
                normalized
            };
            let splice = Splice {
                range: graphite_core::document_edits::source_range(pos..pos),
                expected: String::new(),
                insert: source_insert,
            };
            let Ok(applied) = graphite_core::document_edits::apply_splices(
                &tab.content,
                std::slice::from_ref(&splice),
            ) else {
                self.set_status_notice("Could not paste text here.", cx);
                return;
            };
            let next_mapped = parse_editor_mapped(&applied.content, &tab.title);
            (splice, applied, next_mapped)
        } else {
            let needs_trailing_nl = pos < tab.content.len()
                && tab.content.as_bytes()[pos] == b'\n'
                && tab.content.as_bytes().get(pos + 1) != Some(&b'\n');
            let literal_insert = if needs_trailing_nl {
                format!("{insert}\n")
            } else {
                insert.clone()
            };
            let encoded_insert = if needs_trailing_nl {
                format!("{}\n", encode_markdown_literal(&insert))
            } else {
                encode_markdown_literal(&insert)
            };
            let try_insert = |source_insert: String| {
                let splice = Splice {
                    range: graphite_core::document_edits::source_range(pos..pos),
                    expected: String::new(),
                    insert: source_insert,
                };
                let applied = graphite_core::document_edits::apply_splices(
                    &tab.content,
                    std::slice::from_ref(&splice),
                )
                .ok()?;
                let next_mapped = parse_editor_mapped(&applied.content, &tab.title);
                let visible_ok = next_mapped
                    .inline_source_maps
                    .get(leaf_index)
                    .is_some_and(|map| map.visible_text.ends_with(&insert));
                visible_ok.then_some((splice, applied, next_mapped))
            };
            let Some(result) = try_insert(literal_insert).or_else(|| try_insert(encoded_insert))
            else {
                self.set_status_notice("This input would not remain visible in Markdown.", cx);
                return;
            };
            result
        };
        let inserted_end = pos + splice.insert.len();
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let (target_leaf, target_byte) = if is_line_break {
            let target_index =
                (leaf_index + 1).min(next_mapped.inline_source_maps.len().saturating_sub(1));
            let Some(target_map) = next_mapped.inline_source_maps.get(target_index) else {
                return;
            };
            (LeafId(target_map.leaf_id), 0)
        } else if is_multiline_paste {
            let target_map = next_mapped
                .inline_source_maps
                .iter()
                .rev()
                .find(|map| map.leaf_source.start.get() <= inserted_end)
                .or_else(|| next_mapped.inline_source_maps.get(leaf_index));
            let Some(target_map) = target_map else {
                return;
            };
            (LeafId(target_map.leaf_id), target_map.visible_text.len())
        } else if let Some(map) = next_mapped.inline_source_maps.get(leaf_index) {
            (LeafId(map.leaf_id), map.visible_text.len())
        } else {
            self.set_status_notice("This input would create hidden Markdown syntax.", cx);
            return;
        };
        let caret = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_byte),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: caret,
                head: caret,
            },
            kind,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(
                &mut content,
                transaction,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default(),
            );
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the empty paragraph again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        let mut cache =
            TypesetDocumentCache::build(&tab.id, &content, &tab.title, tab.path.as_deref());
        cache.replace_inline_source_maps(next_mapped.inline_source_maps.clone());
        if let Some(map) = source_map_for_leaf(&cache.inline_source_maps, target_leaf) {
            editor.update(cx, |editor, cx| {
                editor.set_input_projection(target_leaf, map.visible_text.clone());
                editor.sync_reveal(&content, &cache.inline_source_maps, true, None);
                cx.notify();
            });
        }
        self.outline.headings = cache.doc.outline.clone();
        self.list_state.reset(cache.block_count());
        self.render_cache = Some(Arc::new(Mutex::new(cache)));
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn edit_fenced_code(&mut self, edit: FencedCodeEdit<'_>, cx: &mut Context<Self>) {
        let FencedCodeEdit {
            tab,
            editor,
            mapped,
            block_index,
            leaf,
            caret_start,
            insert,
            updated_code,
        } = edit;
        let block = &mapped.document.blocks[block_index];
        let source_range = block.source_range().clone();
        let Some(splice) = rewrite_fenced_code_block(
            &tab.content,
            source_range,
            match block {
                Block::CodeFence { code, .. } => code,
                _ => return,
            },
            updated_code,
        ) else {
            self.set_status_notice("This edit cannot preserve the code fence safely.", cx);
            return;
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("The document changed. Click the code and try again.", cx);
            return;
        };
        let mut next_mapped = parse_editor_mapped(&applied.content, &tab.title);
        if mapped.document.blocks.len() != next_mapped.document.blocks.len()
            || !matches!(
                next_mapped.document.blocks.get(block_index),
                Some(Block::CodeFence { code, .. }) if code == updated_code
            )
        {
            self.set_status_notice(
                "This edit would change the surrounding Markdown structure.",
                cx,
            );
            return;
        }
        let Some(map_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        let Some(candidate_map) = next_mapped.inline_source_maps.get(map_index) else {
            self.set_status_notice("The edited code could not be mapped safely.", cx);
            return;
        };
        if candidate_map.visible_text != updated_code {
            self.set_status_notice("The edited code did not round-trip through Markdown.", cx);
            return;
        }
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let Some(next_map) = source_map_for_leaf(&next_mapped.inline_source_maps, leaf) else {
            return;
        };
        let selection = editor.read(cx).selection;
        let caret = Anchor {
            leaf,
            visible_byte: VisibleByte::new(caret_start + insert.len()),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: caret,
                head: caret,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(
                &mut content,
                transaction,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default(),
            );
            if matches!(result, Ok(true)) {
                editor.set_input_projection(leaf, next_map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the code and try again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document.clone();
            cache.replace_inline_source_maps(next_mapped.inline_source_maps.clone());
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn paste_table_rectangle(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &crate::typeset::document_model::MappedDocument,
        target: (usize, LeafId),
        pasted: &str,
        cx: &mut Context<Self>,
    ) {
        let (block_index, start_leaf) = target;
        let selection = editor.read(cx).selection;
        if selection.anchor != selection.head {
            self.set_status_notice("Select one table cell before pasting a rectangle.", cx);
            return;
        }
        let Some(Block::Table { headers, rows, .. }) = mapped.document.blocks.get(block_index)
        else {
            return;
        };
        let width = headers.len();
        let height = rows.len() + 1;
        if width == 0 {
            self.set_status_notice("This table has no editable cells.", cx);
            return;
        }
        let Some(matrix) = parse_rectangular_table_paste(pasted) else {
            self.set_status_notice("Paste data must form a rectangular table.", cx);
            return;
        };
        let columns = matrix.first().map_or(0, Vec::len);
        let first_map_index = mapped
            .inline_source_maps
            .iter()
            .position(|cell| block_range_contains_cell(&mapped.document.blocks[block_index], cell));
        let Some(first_map_index) = first_map_index else {
            self.set_status_notice(
                "Table cells no longer map to source. Reopen the document.",
                cx,
            );
            return;
        };
        let cell_maps: Vec<_> = mapped
            .inline_source_maps
            .iter()
            .enumerate()
            .filter(|(_, cell)| {
                block_range_contains_cell(&mapped.document.blocks[block_index], cell)
            })
            .collect();
        if cell_maps.len() != width * height
            || cell_maps.first().map(|(index, _)| *index) != Some(first_map_index)
        {
            self.set_status_notice("This table has an unsupported row shape.", cx);
            return;
        }
        let Some(start_index) = editor.read(cx).leaf_index(start_leaf) else {
            return;
        };
        let Some(start_position) = cell_maps
            .iter()
            .position(|(index, _)| *index == start_index)
        else {
            self.set_status_notice("Paste target is not a table cell.", cx);
            return;
        };
        let start_row = start_position / width;
        let start_col = start_position % width;
        if start_row + matrix.len() > height || start_col + columns > width {
            self.paste_table_rectangle_expanding(
                tab,
                editor,
                mapped,
                block_index,
                start_row,
                start_col,
                &matrix,
                cx,
            );
            return;
        }
        let mut edits = Vec::new();
        let mut target_leaf = start_leaf;
        let mut target_caret = 0;
        for (row_offset, values) in matrix.iter().enumerate() {
            for (column_offset, value) in values.iter().enumerate() {
                let position = (start_row + row_offset) * width + start_col + column_offset;
                let (_map_index, cell) = cell_maps[position];
                let leaf = LeafId(cell_maps[position].1.leaf_id);
                let Ok(mut cell_edits) = mapped_source_splices(
                    &tab.content,
                    cell,
                    0..cell.visible_text.len(),
                    &encode_markdown_literal(value),
                    crate::typeset::document_model::SourceAffinity::Downstream,
                ) else {
                    self.set_status_notice(
                        "A table cell contains syntax this paste cannot replace safely.",
                        cx,
                    );
                    return;
                };
                edits.append(&mut cell_edits);
                target_leaf = leaf;
                target_caret = value.len();
            }
        }
        let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &edits) else {
            self.set_status_notice("Table paste overlaps unsupported Markdown syntax.", cx);
            return;
        };
        let mut next_mapped = parse_editor_mapped(&applied.content, &tab.title);
        let Some(Block::Table {
            headers: next_headers,
            rows: next_rows,
            ..
        }) = next_mapped.document.blocks.get(block_index)
        else {
            self.set_status_notice("Table paste would change document structure.", cx);
            return;
        };
        if next_headers.len() != headers.len()
            || next_rows.len() != rows.len()
            || next_rows.iter().any(|row| row.len() != width)
        {
            self.set_status_notice("Table paste would change table dimensions.", cx);
            return;
        }
        for (row_offset, values) in matrix.iter().enumerate() {
            for (column_offset, value) in values.iter().enumerate() {
                let position = (start_row + row_offset) * width + start_col + column_offset;
                let Some((map_index, next_cell)) = next_mapped
                    .inline_source_maps
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| {
                        block_range_contains_cell(&next_mapped.document.blocks[block_index], cell)
                    })
                    .nth(position)
                else {
                    self.set_status_notice("Table paste could not be mapped safely.", cx);
                    return;
                };
                let expected_leaf = cell_maps[position].0;
                if map_index != expected_leaf || next_cell.visible_text != *value {
                    self.set_status_notice("Table paste did not round-trip through Markdown.", cx);
                    return;
                }
            }
        }
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            &edits,
            &applied.content,
            cx,
        );
        let after = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_caret),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits,
            before: selection,
            after: Selection {
                anchor: after,
                head: after,
            },
            kind: EditKind::Paste,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let result = editor.apply(
                &mut content,
                transaction,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                    .unwrap_or_default(),
            );
            if matches!(result, Ok(true))
                && let Some(target_map) = next_mapped
                    .inline_source_maps
                    .iter()
                    .find(|map| map.leaf_id == target_leaf.0)
            {
                editor.set_input_projection(target_leaf, target_map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the table and paste again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document.clone();
            cache.replace_inline_source_maps(next_mapped.inline_source_maps.clone());
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn toggle_editor_mark(&mut self, leaf: LeafId, mark: InlineMark, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        editor.update(cx, |editor, _| editor.conceal());
        let selection = editor.read(cx).selection;
        if selection.anchor.leaf != leaf || selection.head.leaf != leaf {
            self.set_status_notice("Formatting cannot cross this document boundary.", cx);
            return;
        }
        let visible = selection
            .anchor
            .visible_byte
            .get()
            .min(selection.head.visible_byte.get())
            ..selection
                .anchor
                .visible_byte
                .get()
                .max(selection.head.visible_byte.get());
        if visible.is_empty() {
            self.set_status_notice("Select text to apply formatting.", cx);
            return;
        }
        let mut mapped = parse_editor_mapped(&tab.content, &tab.title);
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &[],
            &tab.content,
            cx,
        );
        let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            self.set_status_notice(
                "This text no longer maps to the source. Click it again.",
                cx,
            );
            return;
        };
        let visible = if mark != InlineMark::Code
            && let Some(selected_slice) = map.visible_text.get(visible.clone())
        {
            let lead = selected_slice.len() - selected_slice.trim_start_matches([' ', '\t']).len();
            let trail = selected_slice.len() - selected_slice.trim_end_matches([' ', '\t']).len();
            let start = visible.start + lead;
            let end = visible.end.saturating_sub(trail);
            if start >= end {
                self.set_status_notice("Select text to apply formatting.", cx);
                return;
            }
            start..end
        } else {
            visible
        };
        let before_marked = mapped_range_has_mark(map, visible.clone(), mark);
        let edits = match mapped_toggle_mark_splices(
            &tab.content,
            map,
            visible.clone(),
            mark,
            selection.head.affinity,
        ) {
            Ok(edits) => edits,
            Err(_) => {
                self.set_status_notice(
                    "Selection crosses an object, line break, or unsupported formatting boundary.",
                    cx,
                );
                return;
            }
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &edits) else {
            self.set_status_notice("The document changed. Select the text again.", cx);
            return;
        };
        let mut next = parse_editor_mapped(&applied.content, &tab.title);
        let Some(map_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        let Some(candidate_map) = next.inline_source_maps.get(map_index) else {
            self.set_status_notice("Formatting changed the document structure.", cx);
            return;
        };
        if candidate_map.visible_text != map.visible_text
            || mapped_range_has_mark(candidate_map, visible.clone(), mark) == before_marked
            || !mapped_format_matches(
                &tab.content,
                &applied.content,
                map,
                candidate_map,
                visible,
                mark,
                !before_marked,
            )
        {
            self.set_status_notice(
                "Formatting could not preserve the surrounding Markdown.",
                cx,
            );
            return;
        }
        let Some(block_index) = mapped
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
        else {
            self.set_status_notice("This text cannot be formatted here.", cx);
            return;
        };
        Self::reconcile_editor_maps(
            &editor,
            &mut next.inline_source_maps,
            &edits,
            &applied.content,
            cx,
        );
        let Some(next_map) = source_map_for_leaf(&next.inline_source_maps, leaf) else {
            return;
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits,
            before: selection,
            after: selection,
            kind: EditKind::Formatting,
            style_key: vec![mark],
        };
        let mut content = tab.content.clone();
        let next_text = next_map.visible_text.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true)) {
                editor.set_input_projection(leaf, next_text);
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Select the text again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next.document;
            cache.replace_inline_source_maps(next.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn join_editor_boundary(&mut self, leaf: LeafId, forward: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        let selection = editor.read(cx).selection;
        if selection.anchor != selection.head || selection.head.leaf != leaf {
            return;
        }
        let mut mapped = parse_markdown_to_document_mapped(&tab.content, &tab.title);
        inject_virtual_blank_leaves(
            &tab.content,
            &mapped.document.blocks,
            &mut mapped.inline_source_maps,
        );
        append_virtual_editor_block(&tab.content, &mut mapped.document);
        let Some(current_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        let (left_index, right_index) = if forward {
            (current_index, current_index + 1)
        } else if let Some(left_index) = current_index.checked_sub(1) {
            (left_index, current_index)
        } else {
            return;
        };
        let (Some(left), Some(right)) = (
            mapped.inline_source_maps.get(left_index),
            mapped.inline_source_maps.get(right_index),
        ) else {
            return;
        };
        if left.visible_text.is_empty() && left.leaf_source.start == left.leaf_source.end {
            let pos = left.leaf_source.start.get();
            let mut candidates = Vec::new();
            if pos < tab.content.len() && tab.content.as_bytes()[pos] == b'\n' {
                candidates.push(pos..pos + 1);
            }
            if pos + 1 < tab.content.len()
                && tab.content.as_bytes()[pos] == b'\r'
                && tab.content.as_bytes()[pos + 1] == b'\n'
            {
                candidates.push(pos..pos + 2);
            }
            if pos > 0 && tab.content.as_bytes()[pos - 1] == b'\n' {
                let start = if pos >= 2 && tab.content.as_bytes()[pos - 2] == b'\r' {
                    pos - 2
                } else {
                    pos - 1
                };
                candidates.push(start..pos);
            }
            let old_leaf_count = mapped.inline_source_maps.len();
            for range in candidates {
                let Some(expected) = tab.content.get(range.clone()) else {
                    continue;
                };
                let splice = Splice {
                    range: graphite_core::document_edits::source_range(range),
                    expected: expected.to_owned(),
                    insert: String::new(),
                };
                let Ok(applied) = graphite_core::document_edits::apply_splices(
                    &tab.content,
                    std::slice::from_ref(&splice),
                ) else {
                    continue;
                };
                let mut next_mapped = parse_editor_mapped(&applied.content, &tab.title);
                if next_mapped.inline_source_maps.len() + 1 != old_leaf_count {
                    continue;
                }
                Self::reconcile_editor_maps(
                    &editor,
                    &mut next_mapped.inline_source_maps,
                    std::slice::from_ref(&splice),
                    &applied.content,
                    cx,
                );
                let Some(next_map) = next_mapped.inline_source_maps.get(left_index) else {
                    return;
                };
                let joined_leaf = LeafId(next_map.leaf_id);
                let after_anchor = Anchor {
                    leaf: joined_leaf,
                    visible_byte: VisibleByte::new(0),
                    affinity: crate::typeset::document_model::SourceAffinity::Downstream,
                };
                let transaction = EditorTransaction {
                    base_revision: editor.read(cx).revision,
                    edits: vec![splice],
                    before: selection,
                    after: Selection {
                        anchor: after_anchor,
                        head: after_anchor,
                    },
                    kind: EditKind::Structural,
                    style_key: Vec::new(),
                };
                let mut content = tab.content.clone();
                let result = editor.update(cx, |editor, cx| {
                    let timestamp_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                        .unwrap_or_default();
                    let result = editor.apply(&mut content, transaction, timestamp_ms);
                    if matches!(result, Ok(true)) {
                        editor.set_input_projection(joined_leaf, next_map.visible_text.clone());
                        editor.sync_reveal(&content, &next_mapped.inline_source_maps, true, None);
                    }
                    cx.notify();
                    result
                });
                if !matches!(result, Ok(true)) || content != applied.content {
                    return;
                }
                if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
                    current.content.clone_from(&content);
                    current.dirty = current.content != current.saved_content;
                }
                if let Some(cache) = self.render_cache.as_ref() {
                    let mut cache = lock_document_cache(cache);
                    cache.doc = next_mapped.document;
                    let new_len = cache.doc.blocks.len();
                    cache.replace_inline_source_maps(next_mapped.inline_source_maps);
                    self.outline.headings = cache.doc.outline.clone();
                    self.list_state.reset(new_len);
                }
                self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
                self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
                cx.notify();
                return;
            }
            return;
        }
        if right.visible_text.is_empty() && right.leaf_source.start == right.leaf_source.end {
            let pos = right.leaf_source.start.get();
            let mut candidates = Vec::new();
            if pos > 0 && tab.content.as_bytes()[pos - 1] == b'\n' {
                let start = if pos >= 2 && tab.content.as_bytes()[pos - 2] == b'\r' {
                    pos - 2
                } else {
                    pos - 1
                };
                candidates.push(start..pos);
            }
            let left_end = left.leaf_source.start.get()
                + tab
                    .content
                    .get(left.leaf_source_range())
                    .map_or(0, |s| s.trim_end_matches(['\r', '\n']).len());
            if left_end < pos
                && tab
                    .content
                    .get(left_end..pos)
                    .is_some_and(|gap| gap.bytes().all(|b| matches!(b, b'\r' | b'\n')))
            {
                candidates.push(left_end..pos);
            }
            let old_leaf_count = mapped.inline_source_maps.len();
            for range in candidates {
                let Some(expected) = tab.content.get(range.clone()) else {
                    continue;
                };
                let splice = Splice {
                    range: graphite_core::document_edits::source_range(range),
                    expected: expected.to_owned(),
                    insert: String::new(),
                };
                let Ok(applied) = graphite_core::document_edits::apply_splices(
                    &tab.content,
                    std::slice::from_ref(&splice),
                ) else {
                    continue;
                };
                let mut next_mapped =
                    parse_markdown_to_document_mapped(&applied.content, &tab.title);
                inject_virtual_blank_leaves(
                    &applied.content,
                    &next_mapped.document.blocks,
                    &mut next_mapped.inline_source_maps,
                );
                append_virtual_editor_block(&applied.content, &mut next_mapped.document);
                if next_mapped.inline_source_maps.len() + 1 != old_leaf_count {
                    continue;
                }
                Self::reconcile_editor_maps(
                    &editor,
                    &mut next_mapped.inline_source_maps,
                    std::slice::from_ref(&splice),
                    &applied.content,
                    cx,
                );
                let Some(next_map) = next_mapped.inline_source_maps.get(left_index) else {
                    return;
                };
                let joined_leaf = LeafId(next_map.leaf_id);
                let after_anchor = Anchor {
                    leaf: joined_leaf,
                    visible_byte: VisibleByte::new(next_map.visible_text.len()),
                    affinity: crate::typeset::document_model::SourceAffinity::Downstream,
                };
                let transaction = EditorTransaction {
                    base_revision: editor.read(cx).revision,
                    edits: vec![splice],
                    before: selection,
                    after: Selection {
                        anchor: after_anchor,
                        head: after_anchor,
                    },
                    kind: EditKind::Structural,
                    style_key: Vec::new(),
                };
                let mut content = tab.content.clone();
                let result = editor.update(cx, |editor, cx| {
                    let timestamp_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                        .unwrap_or_default();
                    let result = editor.apply(&mut content, transaction, timestamp_ms);
                    if matches!(result, Ok(true)) {
                        editor.set_input_projection(joined_leaf, next_map.visible_text.clone());
                        editor.sync_reveal(&content, &next_mapped.inline_source_maps, true, None);
                    }
                    cx.notify();
                    result
                });
                if !matches!(result, Ok(true)) || content != applied.content {
                    return;
                }
                if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
                    current.content.clone_from(&content);
                    current.dirty = current.content != current.saved_content;
                }
                if let Some(cache) = self.render_cache.as_ref() {
                    let mut cache = lock_document_cache(cache);
                    cache.doc = next_mapped.document;
                    let new_len = cache.doc.blocks.len();
                    cache.replace_inline_source_maps(next_mapped.inline_source_maps);
                    self.outline.headings = cache.doc.outline.clone();
                    self.list_state.reset(new_len);
                }
                self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
                self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
                cx.notify();
                return;
            }
            return;
        }
        let Some((splices, joined_source, mut next_mapped, affected, inserted_space)) =
            join_adjacent_list_items(
                &tab.content,
                &tab.title,
                &mapped.document.blocks,
                left,
                right,
            )
            .map(|joined| {
                (
                    joined.splices,
                    joined.content,
                    joined.parsed,
                    joined.affected,
                    joined.inserted_space,
                )
            })
            .or_else(|| {
                join_adjacent_paragraphs(
                    &tab.content,
                    &tab.title,
                    &mapped.document.blocks,
                    left,
                    right,
                )
                .map(|(splice, content, parsed, affected)| {
                    (vec![splice], content, parsed, affected, true)
                })
            })
        else {
            return;
        };
        inject_virtual_blank_leaves(
            &joined_source,
            &next_mapped.document.blocks,
            &mut next_mapped.inline_source_maps,
        );
        append_virtual_editor_block(&joined_source, &mut next_mapped.document);
        let Some(candidate_map) = next_mapped.inline_source_maps.get(left_index) else {
            self.set_status_notice("Paragraph join could not be mapped safely.", cx);
            return;
        };
        let mut expected_marks: Vec<_> = left
            .syntax
            .iter()
            .chain(&right.syntax)
            .map(|span| span.mark as u8)
            .collect();
        let mut actual_marks: Vec<_> = candidate_map
            .syntax
            .iter()
            .map(|span| span.mark as u8)
            .collect();
        expected_marks.sort_unstable();
        actual_marks.sort_unstable();
        let expected_visible = if inserted_space {
            format!("{} {}", left.visible_text, right.visible_text)
        } else {
            format!("{}{}", left.visible_text, right.visible_text)
        };
        if next_mapped.inline_source_maps.len() + 1 != mapped.inline_source_maps.len()
            || candidate_map.visible_text != expected_visible
            || expected_marks != actual_marks
        {
            self.set_status_notice("This join would change Markdown structure.", cx);
            return;
        }
        Self::reconcile_editor_maps(
            &editor,
            &mut next_mapped.inline_source_maps,
            &splices,
            &joined_source,
            cx,
        );
        let Some(next_map) = next_mapped.inline_source_maps.get(left_index) else {
            return;
        };
        let selection = editor.read(cx).selection;
        let joined_leaf = LeafId(next_map.leaf_id);
        let joined_offset = left.visible_text.len() + usize::from(inserted_space && !forward);
        let changed_at = splices.first().map_or(0, |splice| splice.range.end.get());
        let source_delta: isize = splices
            .iter()
            .map(|splice| splice.insert.len() as isize - splice.expected.len() as isize)
            .sum();
        let after_anchor = Anchor {
            leaf: joined_leaf,
            visible_byte: VisibleByte::new(joined_offset),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: splices,
            before: selection,
            after: Selection {
                anchor: after_anchor,
                head: after_anchor,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true)) {
                editor.set_input_projection(joined_leaf, next_map.visible_text.clone());
                editor.sync_reveal(&content, &next_mapped.inline_source_maps, true, None);
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != joined_source {
            self.set_status_notice("The document changed. Click the text again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            shift_source_keyed_cache(&mut cache.code_blocks, changed_at, source_delta);
            shift_source_keyed_cache(&mut cache.mermaid_images, changed_at, source_delta);
            shift_source_keyed_cache(&mut self.trace_players, changed_at, source_delta);
            if let Some(block) = next_mapped.document.blocks.get(affected.start) {
                cache.refresh_block_assets(block);
            }
            cache.doc = next_mapped.document;
            cache.replace_inline_source_maps(next_mapped.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
            self.list_state.splice(affected, 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn insert_table_cell_line_break(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &MappedDocument,
        block_index: usize,
        leaf: LeafId,
        cx: &mut Context<Self>,
    ) {
        let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, leaf) else {
            return;
        };
        let selection = editor.read(cx).selection;
        let caret = selection
            .head
            .visible_byte
            .get()
            .min(map.visible_text.len());
        let Ok(edits) = mapped_source_splices(
            &tab.content,
            map,
            caret..caret,
            "<br>",
            selection.head.affinity,
        ) else {
            self.set_status_notice("Could not insert a line break here.", cx);
            return;
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(&tab.content, &edits) else {
            self.set_status_notice("The document changed. Click the cell again.", cx);
            return;
        };
        let mut next_mapped = parse_markdown_to_document_mapped(&applied.content, &tab.title);
        inject_virtual_blank_leaves(
            &applied.content,
            &next_mapped.document.blocks,
            &mut next_mapped.inline_source_maps,
        );
        append_virtual_editor_block(&applied.content, &mut next_mapped.document);
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            &edits,
            &applied.content,
            cx,
        );
        let after_anchor = Anchor {
            leaf,
            visible_byte: VisibleByte::new(caret + 1),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits,
            before: selection,
            after: Selection {
                anchor: after_anchor,
                head: after_anchor,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true))
                && let Some(next_map) = source_map_for_leaf(&next_mapped.inline_source_maps, leaf)
            {
                editor.set_input_projection(leaf, next_map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the cell again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document;
            cache.replace_inline_source_maps(next_mapped.inline_source_maps);
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn try_remove_table_row_on_backspace(
        &mut self,
        leaf: LeafId,
        force_ctrl: bool,
        cell_text: &str,
        selection: Selection,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self
            .active_tab()
            .filter(|tab| self.editing && tab.is_markdown() && !tab.external_conflict)
            .cloned()
        else {
            return false;
        };
        let Some(shared_cache) = self.render_cache.as_ref() else {
            return false;
        };
        let (table_start, body_row_idx, is_trailing, row_becomes_empty) = {
            let cache = lock_document_cache(shared_cache);
            if cache.tab_id != tab.id {
                return false;
            }
            let Some(current_map) = source_map_for_leaf(&cache.inline_source_maps, leaf) else {
                return false;
            };
            let pos = current_map.leaf_source.start.get();
            let Some(Block::Table {
                rows, source_range, ..
            }) = cache
                .doc
                .blocks
                .iter()
                .find(|block| block.source_range().contains(&pos))
            else {
                return false;
            };
            if rows.len() <= 1 {
                return false;
            }
            let mut found = None;
            for (r_idx, row) in rows.iter().enumerate() {
                for (c_idx, cell) in row.iter().enumerate() {
                    if cell.source_range.contains(&pos) || cell.source_range.start == pos {
                        found = Some((r_idx, c_idx));
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            let Some((r_idx, c_idx)) = found else {
                return false;
            };
            let is_trailing = r_idx + 1 == rows.len();
            let others_empty = rows[r_idx].iter().enumerate().all(|(ci, cell)| {
                ci == c_idx
                    || crate::typeset::markdown::inlines_plain_text(&cell.inlines)
                        .trim()
                        .is_empty()
            });
            let sel_lo = selection
                .anchor
                .visible_byte
                .get()
                .min(selection.head.visible_byte.get());
            let sel_hi = selection
                .anchor
                .visible_byte
                .get()
                .max(selection.head.visible_byte.get());
            let at_start_empty = cell_text.is_empty() && sel_lo == 0 && sel_hi == 0;
            let deleting_last_char = !cell_text.is_empty()
                && ((sel_lo == 0 && sel_hi == cell_text.len())
                    || (sel_lo == sel_hi
                        && sel_lo == cell_text.len()
                        && cell_text.chars().count() == 1));
            (
                source_range.start,
                r_idx,
                is_trailing,
                others_empty && (at_start_empty || deleting_last_char),
            )
        };
        if force_ctrl || (is_trailing && row_becomes_empty) {
            self.apply_table_edit_action(
                table_start,
                TableEditAction::RemoveRow(Some(body_row_idx)),
                cx,
            );
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn paste_table_rectangle_expanding(
        &mut self,
        tab: &TypesetTab,
        editor: &Entity<InkEditor>,
        mapped: &crate::typeset::document_model::MappedDocument,
        block_index: usize,
        start_row: usize,
        start_col: usize,
        matrix: &[Vec<String>],
        cx: &mut Context<Self>,
    ) {
        let Some(Block::Table {
            alignments,
            headers,
            rows,
            source_range,
        }) = mapped.document.blocks.get(block_index)
        else {
            return;
        };
        let raw_cell = |range: &std::ops::Range<usize>| -> String {
            tab.content
                .get(range.clone())
                .unwrap_or_default()
                .trim()
                .trim_matches('|')
                .trim()
                .replace(['\r', '\n'], " ")
        };
        let old_cols = headers.len();
        let paste_cols = matrix.first().map_or(0, Vec::len);
        let new_cols = old_cols.max(start_col + paste_cols);
        let new_total_rows = (rows.len() + 1).max(start_row + matrix.len());
        let new_body_rows = new_total_rows.saturating_sub(1);

        let mut header_cells: Vec<String> =
            headers.iter().map(|c| raw_cell(&c.source_range)).collect();
        while header_cells.len() < new_cols {
            header_cells.push(format!("Column {}", header_cells.len() + 1));
        }
        let mut next_alignments = alignments.clone();
        next_alignments.resize(new_cols, TableAlignment::None);

        let mut body_rows: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                let mut cells: Vec<String> =
                    row.iter().map(|c| raw_cell(&c.source_range)).collect();
                cells.resize(new_cols, String::new());
                cells
            })
            .collect();
        while body_rows.len() < new_body_rows {
            body_rows.push(vec![String::new(); new_cols]);
        }

        let mut last_target = (start_row, start_col);
        for (r_off, values) in matrix.iter().enumerate() {
            for (c_off, value) in values.iter().enumerate() {
                let r = start_row + r_off;
                let c = start_col + c_off;
                let sanitized = value
                    .replace('|', "&#124;")
                    .replace("\r\n", "<br>")
                    .replace(['\r', '\n'], "<br>");
                if r == 0 {
                    if let Some(slot) = header_cells.get_mut(c) {
                        *slot = sanitized;
                    }
                } else if let Some(slot) = body_rows.get_mut(r - 1).and_then(|row| row.get_mut(c)) {
                    *slot = sanitized;
                }
                last_target = (r, c);
            }
        }

        let format_row = |cells: &[String]| -> String {
            let mut line = String::from("|");
            for cell in cells {
                line.push(' ');
                if cell.is_empty() {
                    line.push(' ');
                } else {
                    line.push_str(cell);
                }
                line.push_str(" |");
            }
            line
        };
        let mut lines = Vec::with_capacity(body_rows.len() + 2);
        lines.push(format_row(&header_cells));
        let sep: Vec<String> = next_alignments
            .iter()
            .map(|align| match align {
                TableAlignment::None => "---".to_string(),
                TableAlignment::Left => ":---".to_string(),
                TableAlignment::Center => ":---:".to_string(),
                TableAlignment::Right => "---:".to_string(),
            })
            .collect();
        lines.push(format_row(&sep));
        for row in &body_rows {
            lines.push(format_row(row));
        }
        let Some(expected) = tab.content.get(source_range.clone()) else {
            return;
        };
        let mut replacement = lines.join("\n");
        if expected.ends_with("\r\n") {
            replacement = replacement.replace('\n', "\r\n");
            replacement.push_str("\r\n");
        } else if expected.ends_with('\n') {
            replacement.push('\n');
        }
        let splice = Splice {
            range: graphite_core::document_edits::source_range(source_range.clone()),
            expected: expected.to_owned(),
            insert: replacement,
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("Table paste overlaps unsupported Markdown syntax.", cx);
            return;
        };
        let mut next_mapped = parse_markdown_to_document_mapped(&applied.content, &tab.title);
        inject_virtual_blank_leaves(
            &applied.content,
            &next_mapped.document.blocks,
            &mut next_mapped.inline_source_maps,
        );
        append_virtual_editor_block(&applied.content, &mut next_mapped.document);
        Self::reconcile_editor_maps(
            editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let selection = editor.read(cx).selection;
        let target_leaf = next_mapped
            .document
            .blocks
            .get(block_index)
            .and_then(|block| match block {
                Block::Table { headers, rows, .. } => {
                    let (tr, tc) = last_target;
                    let cell = if tr == 0 {
                        headers.get(tc).or_else(|| headers.first())
                    } else {
                        rows.get(tr - 1)
                            .and_then(|row| row.get(tc).or_else(|| row.first()))
                            .or_else(|| headers.first())
                    };
                    cell.and_then(|c| {
                        leaf_id_for_source_range(&next_mapped.inline_source_maps, &c.source_range)
                    })
                }
                _ => None,
            })
            .unwrap_or(selection.head.leaf);
        let target_caret = source_map_for_leaf(&next_mapped.inline_source_maps, target_leaf)
            .map_or(0, |m| m.visible_text.len());
        let after_anchor = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_caret),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: after_anchor,
                head: after_anchor,
            },
            kind: EditKind::Paste,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true))
                && let Some(target_map) =
                    source_map_for_leaf(&next_mapped.inline_source_maps, target_leaf)
            {
                editor.set_input_projection(target_leaf, target_map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the table and paste again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document.clone();
            cache.replace_inline_source_maps(next_mapped.inline_source_maps.clone());
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn apply_table_edit_action(
        &mut self,
        table_start: usize,
        action: TableEditAction,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .active_tab()
            .filter(|tab| self.editing && tab.is_markdown() && !tab.external_conflict)
            .cloned()
        else {
            return;
        };
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        let mut mapped = self
            .render_cache
            .as_ref()
            .and_then(|cache| {
                let cache = lock_document_cache(cache);
                (cache.tab_id == tab.id).then(|| MappedDocument {
                    document: cache.doc.clone(),
                    inline_source_maps: cache.inline_source_maps.clone(),
                })
            })
            .unwrap_or_else(|| parse_markdown_to_document_mapped(&tab.content, &tab.title));
        inject_virtual_blank_leaves(
            &tab.content,
            &mapped.document.blocks,
            &mut mapped.inline_source_maps,
        );
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &[],
            &tab.content,
            cx,
        );
        let Some((block_index, alignments, headers, rows, table_range)) = mapped
            .document
            .blocks
            .iter()
            .enumerate()
            .find_map(|(ix, block)| match block {
                Block::Table {
                    alignments,
                    headers,
                    rows,
                    source_range,
                } if source_range.start == table_start => Some((
                    ix,
                    alignments.clone(),
                    headers.clone(),
                    rows.clone(),
                    source_range.clone(),
                )),
                _ => None,
            })
        else {
            return;
        };
        if headers.is_empty() {
            return;
        }
        let col_count = headers.len();
        let selection = editor.read(cx).selection;
        let active_leaf = selection.head.leaf;
        let active_map = source_map_for_leaf(&mapped.inline_source_maps, active_leaf);
        let mut active_row: Option<usize> = None; // 0 = header, 1.. = body row
        let mut active_col: usize = col_count - 1;
        if let Some(active_map) = active_map {
            let pos = active_map.leaf_source.start.get();
            for (c, cell) in headers.iter().enumerate() {
                if cell.source_range.contains(&pos) || cell.source_range.start == pos {
                    active_row = Some(0);
                    active_col = c;
                }
            }
            for (r, row) in rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    if cell.source_range.contains(&pos) || cell.source_range.start == pos {
                        active_row = Some(r + 1);
                        active_col = c;
                    }
                }
            }
        }
        let raw_cell = |range: &std::ops::Range<usize>| -> String {
            tab.content
                .get(range.clone())
                .unwrap_or_default()
                .trim()
                .trim_matches('|')
                .trim()
                .replace(['\r', '\n'], " ")
        };
        let mut header_cells: Vec<String> =
            headers.iter().map(|c| raw_cell(&c.source_range)).collect();
        let mut body_rows: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                let mut cells: Vec<String> =
                    row.iter().map(|c| raw_cell(&c.source_range)).collect();
                cells.resize(col_count, String::new());
                cells
            })
            .collect();
        let mut next_alignments = alignments;
        next_alignments.resize(col_count, TableAlignment::None);
        let mut target_cell: (usize, usize) = (active_row.unwrap_or(0), active_col);

        match action {
            TableEditAction::AppendRow => {
                let insert_at = body_rows.len();
                body_rows.push(vec![String::new(); col_count]);
                target_cell = (insert_at + 1, 0);
            }
            TableEditAction::InsertRowBefore(row_idx) => {
                let insert_at = row_idx.min(body_rows.len());
                body_rows.insert(insert_at, vec![String::new(); col_count]);
                target_cell = (insert_at + 1, 0);
            }
            TableEditAction::InsertRowAfter(row_idx) => {
                let insert_at = (row_idx + 1).min(body_rows.len());
                body_rows.insert(insert_at, vec![String::new(); col_count]);
                target_cell = (insert_at + 1, 0);
            }
            TableEditAction::DuplicateRow(row_idx) => {
                if let Some(row) = body_rows.get(row_idx).cloned() {
                    let insert_at = (row_idx + 1).min(body_rows.len());
                    body_rows.insert(insert_at, row);
                    target_cell = (insert_at + 1, 0);
                }
            }
            TableEditAction::RemoveRow(row_opt) => {
                if body_rows.len() <= 1 {
                    self.set_status_notice("A table needs at least one data row.", cx);
                    return;
                }
                let remove_at = match row_opt {
                    Some(r) if r < body_rows.len() => r,
                    _ => match active_row {
                        Some(r) if r > 0 && r - 1 < body_rows.len() => r - 1,
                        _ => body_rows.len() - 1,
                    },
                };
                body_rows.remove(remove_at);
                let next_body = remove_at.min(body_rows.len().saturating_sub(1));
                target_cell = (next_body + 1, active_col.min(col_count.saturating_sub(1)));
            }
            TableEditAction::MoveRow { from, to } => {
                if from < body_rows.len() && to < body_rows.len() && from != to {
                    let row = body_rows.remove(from);
                    body_rows.insert(to, row);
                    target_cell = (to + 1, active_col.min(col_count.saturating_sub(1)));
                } else {
                    return;
                }
            }
            TableEditAction::AppendColumn => {
                let insert_at = header_cells.len();
                let new_label = format!("Column {}", header_cells.len() + 1);
                header_cells.push(new_label);
                next_alignments.push(TableAlignment::None);
                for row in &mut body_rows {
                    row.push(String::new());
                }
                target_cell = (0, insert_at);
            }
            TableEditAction::InsertColumnBefore(col_idx) => {
                let insert_at = col_idx.min(header_cells.len());
                let new_label = format!("Column {}", header_cells.len() + 1);
                header_cells.insert(insert_at, new_label);
                next_alignments.insert(insert_at, TableAlignment::None);
                for row in &mut body_rows {
                    row.insert(insert_at, String::new());
                }
                target_cell = (0, insert_at);
            }
            TableEditAction::InsertColumnAfter(col_idx) => {
                let insert_at = (col_idx + 1).min(header_cells.len());
                let new_label = format!("Column {}", header_cells.len() + 1);
                header_cells.insert(insert_at, new_label);
                next_alignments.insert(insert_at, TableAlignment::None);
                for row in &mut body_rows {
                    row.insert(insert_at, String::new());
                }
                target_cell = (0, insert_at);
            }
            TableEditAction::DuplicateColumn(col_idx) => {
                if col_idx < header_cells.len() {
                    let insert_at = (col_idx + 1).min(header_cells.len());
                    let dup_header = header_cells[col_idx].clone();
                    let dup_align = next_alignments
                        .get(col_idx)
                        .copied()
                        .unwrap_or(TableAlignment::None);
                    header_cells.insert(insert_at, dup_header);
                    next_alignments.insert(insert_at, dup_align);
                    for row in &mut body_rows {
                        let cell = row.get(col_idx).cloned().unwrap_or_default();
                        row.insert(insert_at, cell);
                    }
                    target_cell = (0, insert_at);
                }
            }
            TableEditAction::RemoveColumn(col_opt) => {
                if header_cells.len() <= 1 {
                    self.set_status_notice("A table needs at least one column.", cx);
                    return;
                }
                let remove_at = col_opt.unwrap_or(active_col).min(header_cells.len() - 1);
                header_cells.remove(remove_at);
                next_alignments.remove(remove_at);
                for row in &mut body_rows {
                    if remove_at < row.len() {
                        row.remove(remove_at);
                    }
                }
                target_cell = (
                    active_row.unwrap_or(0),
                    remove_at.min(header_cells.len().saturating_sub(1)),
                );
            }
            TableEditAction::MoveColumn { from, to } => {
                if from < header_cells.len() && to < header_cells.len() && from != to {
                    let h = header_cells.remove(from);
                    header_cells.insert(to, h);
                    let a = next_alignments.remove(from);
                    next_alignments.insert(to, a);
                    for row in &mut body_rows {
                        if from < row.len() {
                            let c = row.remove(from);
                            let idx = to.min(row.len());
                            row.insert(idx, c);
                        }
                    }
                    target_cell = (active_row.unwrap_or(0), to);
                } else {
                    return;
                }
            }
            TableEditAction::AlignColumn(col_idx, align) => {
                if let Some(slot) = next_alignments.get_mut(col_idx) {
                    *slot = align;
                }
                target_cell = (active_row.unwrap_or(0), col_idx.min(col_count - 1));
            }
        }
        self.table_selection = None;

        let format_row = |cells: &[String]| -> String {
            let mut line = String::from("|");
            for cell in cells {
                line.push(' ');
                if cell.is_empty() {
                    line.push(' ');
                } else {
                    line.push_str(cell);
                }
                line.push_str(" |");
            }
            line
        };
        let mut lines = Vec::with_capacity(body_rows.len() + 2);
        lines.push(format_row(&header_cells));
        let sep: Vec<String> = next_alignments
            .iter()
            .map(|align| match align {
                TableAlignment::None => "---".to_string(),
                TableAlignment::Left => ":---".to_string(),
                TableAlignment::Center => ":---:".to_string(),
                TableAlignment::Right => "---:".to_string(),
            })
            .collect();
        lines.push(format_row(&sep));
        for row in &body_rows {
            lines.push(format_row(row));
        }
        let Some(expected) = tab.content.get(table_range.clone()) else {
            return;
        };
        let mut replacement = lines.join("\n");
        if expected.ends_with("\r\n") {
            replacement = replacement.replace('\n', "\r\n");
            replacement.push_str("\r\n");
        } else if expected.ends_with('\n') {
            replacement.push('\n');
        }
        let splice = Splice {
            range: graphite_core::document_edits::source_range(table_range),
            expected: expected.to_owned(),
            insert: replacement,
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("The document changed. Click the table again.", cx);
            return;
        };
        let mut next_mapped = parse_markdown_to_document_mapped(&applied.content, &tab.title);
        inject_virtual_blank_leaves(
            &applied.content,
            &next_mapped.document.blocks,
            &mut next_mapped.inline_source_maps,
        );
        append_virtual_editor_block(&applied.content, &mut next_mapped.document);
        Self::reconcile_editor_maps(
            &editor,
            &mut next_mapped.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let first_table_leaf = next_mapped
            .document
            .blocks
            .get(block_index)
            .and_then(|block| match block {
                Block::Table { headers, rows, .. } => {
                    let (tr, tc) = target_cell;
                    let cell = if tr == 0 {
                        headers.get(tc).or_else(|| headers.first())
                    } else {
                        rows.get(tr - 1)
                            .and_then(|row| row.get(tc).or_else(|| row.first()))
                            .or_else(|| headers.first())
                    };
                    cell.and_then(|c| {
                        leaf_id_for_source_range(&next_mapped.inline_source_maps, &c.source_range)
                    })
                }
                _ => None,
            })
            .unwrap_or(active_leaf);
        let after_anchor = Anchor {
            leaf: first_table_leaf,
            visible_byte: VisibleByte::new(0),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: Selection {
                anchor: after_anchor,
                head: after_anchor,
            },
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true))
                && let Some(map) =
                    source_map_for_leaf(&next_mapped.inline_source_maps, first_table_leaf)
            {
                editor.set_input_projection(first_table_leaf, map.visible_text.clone());
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Click the table again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next_mapped.document;
            cache.replace_inline_source_maps(next_mapped.inline_source_maps);
            cache.refresh_missing_block_assets();
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn navigate_editor_table_cell(
        &mut self,
        leaf: LeafId,
        reverse: bool,
        vertical: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return false;
        };
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return false;
        };
        let (table_start, target_range_opt, append_row_on_tab) = {
            let Some(shared_cache) = self.render_cache.as_ref() else {
                return false;
            };
            let cache = lock_document_cache(shared_cache);
            if cache.tab_id != tab.id {
                return false;
            }
            let Some(current_map) = source_map_for_leaf(&cache.inline_source_maps, leaf) else {
                return false;
            };
            let Some(Block::Table {
                headers,
                rows,
                source_range,
                ..
            }) = cache.doc.blocks.iter().find(|block| {
                block
                    .source_range()
                    .contains(&current_map.leaf_source.start.get())
            })
            else {
                return false;
            };

            let mut cells: Vec<(usize, usize, std::ops::Range<usize>)> = Vec::new();
            for (column, cell) in headers.iter().enumerate() {
                cells.push((0, column, cell.source_range.clone()));
            }
            for (row_index, row) in rows.iter().enumerate() {
                for (column, cell) in row.iter().enumerate() {
                    cells.push((row_index + 1, column, cell.source_range.clone()));
                }
            }
            let Some((current_row, current_column, _)) = cells
                .iter()
                .find(|(_, _, range)| *range == current_map.leaf_source_range())
            else {
                return false;
            };
            if vertical {
                let target_row = if reverse {
                    current_row.checked_sub(1)
                } else {
                    Some(current_row + 1)
                };
                let target = target_row.and_then(|tr| {
                    cells
                        .iter()
                        .find(|(row, column, _)| *row == tr && *column == *current_column)
                        .map(|(_, _, r)| r.clone())
                });
                (source_range.start, target, false)
            } else {
                let Some(index) = cells
                    .iter()
                    .position(|(_, _, range)| *range == current_map.leaf_source_range())
                else {
                    return false;
                };
                if reverse {
                    let target = index
                        .checked_sub(1)
                        .and_then(|i| cells.get(i))
                        .map(|(_, _, r)| r.clone());
                    (source_range.start, target, false)
                } else if index + 1 >= cells.len() {
                    (source_range.start, None, true)
                } else {
                    (
                        source_range.start,
                        cells.get(index + 1).map(|(_, _, r)| r.clone()),
                        false,
                    )
                }
            }
        };
        if append_row_on_tab {
            self.apply_table_edit_action(table_start, TableEditAction::AppendRow, cx);
            if let Some(focus) = editor.read(cx).focus_handle() {
                window.notify_text_selection_changed(&focus);
                window.notify_text_input_changed(&focus);
            }
            return true;
        }
        let Some(target_range) = target_range_opt else {
            return !vertical;
        };
        let Some(shared_cache) = self.render_cache.as_ref() else {
            return false;
        };
        let cache = lock_document_cache(shared_cache);
        let Some(target_leaf) = leaf_id_for_source_range(&cache.inline_source_maps, &target_range)
        else {
            return true;
        };
        let Some(target_map) = source_map_for_leaf(&cache.inline_source_maps, target_leaf) else {
            return true;
        };
        let visible_text = target_map.visible_text.clone();
        drop(cache);
        let offset = if reverse && !vertical {
            visible_text.len()
        } else {
            0
        };
        let anchor = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(offset),
            affinity: crate::typeset::document_model::SourceAffinity::Downstream,
        };
        editor.update(cx, |editor, cx| {
            editor.set_input_projection(target_leaf, visible_text);
            editor.set_selection(Selection {
                anchor,
                head: anchor,
            });
            cx.notify();
        });
        if let Some(focus) = editor.read(cx).focus_handle() {
            window.notify_text_selection_changed(&focus);
            window.notify_text_input_changed(&focus);
        }
        true
    }

    fn adjust_editor_list_depth(&mut self, leaf: LeafId, outdent: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        if tab.external_conflict {
            self.set_status_notice("Resolve the external file conflict before editing.", cx);
            return;
        }
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        editor.update(cx, |editor, _| editor.conceal());
        let selection = editor.read(cx).selection;
        if selection.anchor.leaf != leaf || selection.head.leaf != leaf {
            self.set_status_notice("List indentation cannot cross this document boundary.", cx);
            return;
        }
        let mut mapped = parse_editor_mapped(&tab.content, &tab.title);
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &[],
            &tab.content,
            cx,
        );
        let Some(map_index) = editor.read(cx).leaf_index(leaf) else {
            return;
        };
        let Some(map) = mapped.inline_source_maps.get(map_index) else {
            return;
        };
        let Some((block_index, item_index, item)) = mapped
            .document
            .blocks
            .iter()
            .enumerate()
            .find_map(|(block_index, block)| {
                let Block::List { items, .. } = block else {
                    return None;
                };
                items
                    .iter()
                    .enumerate()
                    .find(|(_, item)| item.source_range == map.leaf_source_range())
                    .map(|(item_index, item)| (block_index, item_index, item))
            })
        else {
            self.set_status_notice("Tab indentation applies to list items.", cx);
            return;
        };
        let Block::List { items, .. } = &mapped.document.blocks[block_index] else {
            return;
        };
        if outdent && item.depth == 0 {
            self.set_status_notice("This item is already at the outer list level.", cx);
            return;
        }
        if !outdent && (item_index == 0 || items[item_index - 1].depth < item.depth) {
            self.set_status_notice("Nest an item under a preceding list item.", cx);
            return;
        }
        let splice = match mapped_list_indent_splice(&tab.content, map, !outdent) {
            Ok(splice) => splice,
            Err(_) => {
                self.set_status_notice(
                    "This multi-line list item cannot be indented safely yet.",
                    cx,
                );
                return;
            }
        };
        let Ok(applied) = graphite_core::document_edits::apply_splices(
            &tab.content,
            std::slice::from_ref(&splice),
        ) else {
            self.set_status_notice("The document changed. Select the list item again.", cx);
            return;
        };
        let mut next = parse_editor_mapped(&applied.content, &tab.title);
        if !reconcile_inline_source_maps(
            &mapped.inline_source_maps,
            &mut next.inline_source_maps,
            &splice,
        ) {
            self.set_status_notice("List indentation could not preserve text anchors.", cx);
            return;
        }
        let Some(candidate_map) = next.inline_source_maps.get(map_index) else {
            self.set_status_notice("List indentation changed the document structure.", cx);
            return;
        };
        let expected_depth = if outdent {
            item.depth.saturating_sub(1)
        } else {
            item.depth + 1
        };
        let old_item_count = items.len();
        let valid = next.inline_source_maps.len() == mapped.inline_source_maps.len()
            && mapped
                .inline_source_maps
                .iter()
                .zip(&next.inline_source_maps)
                .all(|(before, after)| before.visible_text == after.visible_text)
            && match next.document.blocks.get(block_index) {
                Some(Block::List { items, .. }) => {
                    items.len() == old_item_count
                        && items
                            .get(item_index)
                            .is_some_and(|item| item.depth == expected_depth)
                }
                _ => false,
            };
        if !valid || candidate_map.visible_text != map.visible_text {
            self.set_status_notice("That indentation would change Markdown structure.", cx);
            return;
        }
        Self::reconcile_editor_maps(
            &editor,
            &mut next.inline_source_maps,
            std::slice::from_ref(&splice),
            &applied.content,
            cx,
        );
        let Some(next_map) = source_map_for_leaf(&next.inline_source_maps, leaf) else {
            return;
        };
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![splice],
            before: selection,
            after: selection,
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        let mut content = tab.content.clone();
        let projection = next_map.visible_text.clone();
        let result = editor.update(cx, |editor, cx| {
            let timestamp_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or_default();
            let result = editor.apply(&mut content, transaction, timestamp_ms);
            if matches!(result, Ok(true)) {
                editor.set_input_projection(leaf, projection);
            }
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) || content != applied.content {
            self.set_status_notice("The document changed. Select the list item again.", cx);
            return;
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            cache.doc = next.document;
            cache.replace_inline_source_maps(next.inline_source_maps);
            self.outline.headings = cache.doc.outline.clone();
            self.list_state
                .remeasure_items(block_index..block_index + 1);
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn apply_editor_history(&mut self, redo: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().filter(|tab| tab.is_markdown()).cloned() else {
            return;
        };
        let Some(editor) = self.ink_editors.get(&tab.id).cloned() else {
            return;
        };
        let Some(history_edits) = editor.read(cx).next_history_splices(redo) else {
            return;
        };
        let mut content = tab.content.clone();
        let result = editor.update(cx, |editor, cx| {
            editor.conceal();
            let result = if redo {
                editor.redo(&mut content)
            } else {
                editor.undo(&mut content)
            };
            cx.notify();
            result
        });
        if !matches!(result, Ok(true)) {
            return;
        }
        let mut mapped = parse_markdown_to_document_mapped(&content, &tab.title);
        inject_virtual_blank_leaves(
            &content,
            &mapped.document.blocks,
            &mut mapped.inline_source_maps,
        );
        append_virtual_editor_block(&content, &mut mapped.document);
        Self::reconcile_editor_maps(
            &editor,
            &mut mapped.inline_source_maps,
            &history_edits,
            &content,
            cx,
        );
        let selected_leaf = editor.read(cx).selection.head.leaf;
        if let Some(map) = source_map_for_leaf(&mapped.inline_source_maps, selected_leaf) {
            let projection = map.visible_text.clone();
            editor.update(cx, |editor, cx| {
                editor.set_input_projection(selected_leaf, projection);
                editor.sync_reveal(&content, &mapped.inline_source_maps, true, None);
                cx.notify();
            });
        }
        if let Some(current) = self.tabs.iter_mut().find(|current| current.id == tab.id) {
            current.content.clone_from(&content);
            current.dirty = current.content != current.saved_content;
        }
        let new_block_count = mapped.document.blocks.len();
        let mut block_count_changed = false;
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            block_count_changed = cache.doc.blocks.len() != new_block_count;
            for (before, after) in cache.doc.blocks.iter().zip(&mapped.document.blocks) {
                let old_start = before.source_range().start;
                let new_start = after.source_range().start;
                if old_start != new_start
                    && let Some(player) = self.trace_players.remove(&old_start)
                {
                    self.trace_players.insert(new_start, player);
                }
            }
            cache.doc = mapped.document;
            cache.replace_inline_source_maps(mapped.inline_source_maps);
            cache.refresh_missing_block_assets();
            self.outline.headings = cache.doc.outline.clone();
        }
        if block_count_changed {
            self.list_state.reset(new_block_count);
        } else {
            self.list_state.remeasure();
        }
        self.schedule_autosave(&tab.id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(&tab.id, std::time::Duration::from_millis(300), cx);
        cx.notify();
    }

    fn toggle_checkbox(&mut self, tab_id: &str, marker_start: usize, cx: &mut Context<Self>) {
        let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id && !tab.external_conflict)
        else {
            return;
        };
        let tab_content = tab.content.clone();
        let Some(expected_content) = toggle_task_marker(&tab_content, marker_start) else {
            return;
        };
        let checked = expected_content.as_bytes()[marker_start + 1] == b'x';
        let Some(current_marker) = tab_content.as_bytes().get(marker_start + 1).copied() else {
            return;
        };
        let Some(editor) = self.ink_editors.get(tab_id).cloned() else {
            return;
        };
        if editor.read(cx).has_uncommitted_input() {
            self.set_status_notice("Finish text composition before toggling a task.", cx);
            return;
        }
        editor.update(cx, |editor, _| editor.conceal());
        let before = editor.read(cx).selection;
        let transaction = EditorTransaction {
            base_revision: editor.read(cx).revision,
            edits: vec![Splice {
                range: graphite_core::document_edits::source_range(
                    marker_start + 1..marker_start + 2,
                ),
                expected: char::from(current_marker).to_string(),
                insert: if checked { "x" } else { " " }.to_owned(),
            }],
            before,
            after: before,
            kind: EditKind::Checkbox,
            style_key: Vec::new(),
        };
        let mut updated = tab_content.clone();
        let applied = editor.update(cx, |editor, cx| {
            let result = editor.apply(&mut updated, transaction, 0);
            cx.notify();
            result
        });
        if !matches!(applied, Ok(true)) || updated != expected_content {
            return;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.content = updated.clone();
            tab.dirty = tab.content != tab.saved_content;
        }
        self.error = None;
        if let Some(cache) = self.render_cache.as_ref() {
            let mut cache = lock_document_cache(cache);
            update_task_marker(&mut cache.doc.blocks, marker_start, checked);
        }
        self.schedule_autosave(tab_id, std::time::Duration::from_millis(750), cx);
        self.schedule_recovery_draft(tab_id, std::time::Duration::from_millis(300), cx);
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
        let ix = self.render_cache.as_ref().and_then(|shared| {
            lock_document_cache(shared)
                .doc
                .blocks
                .iter()
                .position(|b| matches!(b, Block::Heading { slug: s, .. } if s == slug))
        });
        if let Some(ix) = ix {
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

fn mapped_range_has_mark(
    map: &InlineSourceMap,
    visible: std::ops::Range<usize>,
    mark: InlineMark,
) -> bool {
    let selected: Vec<_> = map
        .segments
        .iter()
        .filter(|segment| {
            segment.visible.start < visible.end && visible.start < segment.visible.end
        })
        .collect();
    !selected.is_empty()
        && selected.iter().all(|segment| {
            segment.marks.iter().any(|id| {
                map.syntax
                    .iter()
                    .any(|syntax| syntax.id == *id && syntax.mark == mark)
            })
        })
}

fn single_text_diff(previous: &str, next: &str) -> Option<(std::ops::Range<usize>, String)> {
    let prefix = previous
        .chars()
        .zip(next.chars())
        .take_while(|(before, after)| before == after)
        .map(|(character, _)| character.len_utf8())
        .sum::<usize>();
    let suffix = previous[prefix..]
        .chars()
        .rev()
        .zip(next[prefix..].chars().rev())
        .take_while(|(before, after)| before == after)
        .map(|(character, _)| character.len_utf8())
        .sum::<usize>();
    let previous_end = previous.len().checked_sub(suffix)?;
    let next_end = next.len().checked_sub(suffix)?;
    Some((prefix..previous_end, next[prefix..next_end].to_owned()))
}

impl Render for TypesetWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drain_pdf_worker(cx);
        if window.focused(cx).is_none() {
            let focus = self.document_focus.clone();
            window.on_next_frame(move |window, cx| {
                if window.focused(cx).is_none() {
                    window.focus(&focus, cx);
                }
            });
        }
        let theme = GraphiteTheme::typeset();
        let prefs = self.state.storage.ui_preferences.get().unwrap_or_default();
        let ui_scale = prefs.ui_scale;
        let viewport_width = f32::from(window.viewport_size().width).max(320.0);

        if let Some(shared_cache) = self.render_cache.as_ref()
            && self.active_tab().is_some_and(|t| t.is_markdown())
        {
            let cache = lock_document_cache(shared_cache);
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

        let target_rail = if self.rail_open { 1.0_f32 } else { 0.0_f32 };
        if (self.rail_progress - target_rail).abs() > 0.005 {
            let this_anim = cx.entity().clone();
            window.on_next_frame(move |_, cx| {
                this_anim.update(cx, |ws, cx| {
                    let t = if ws.rail_open { 1.0_f32 } else { 0.0_f32 };
                    ws.rail_progress += (t - ws.rail_progress) * 0.28;
                    if (ws.rail_progress - t).abs() <= 0.005 {
                        ws.rail_progress = t;
                    }
                    cx.notify();
                });
            });
        } else {
            self.rail_progress = target_rail;
        }
        let rail_w_px = f32::from(scale_px(RAIL_WIDTH_PX, ui_scale));
        let left_rail_overlay = self.render_left_rail(ui_scale, &theme, cx);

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
                    .is_some_and(|shared| lock_document_cache(shared).tab_id == tab.id)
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
                    .is_some_and(|c| lock_document_cache(c).tab_id == tab_id);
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
                let ws_table = cx.entity().clone();
                let ws_table_sel = cx.entity().clone();
                let ws_table_down = cx.entity().clone();
                let ws_table_target = cx.entity().clone();
                let ws_checkbox = cx.entity().clone();
                let prose_owner = cx.entity().downgrade();
                let editor_owner = prose_owner.clone();
                let history_owner = prose_owner.clone();
                let reveal_owner = prose_owner.clone();
                let table_owner = prose_owner.clone();
                let format_owner = prose_owner.clone();
                let link_owner = prose_owner.clone();
                let link_context_owner = prose_owner.clone();
                let ink_editor = self
                    .active_tab()
                    .filter(|tab| self.editing && !tab.external_conflict)
                    .and_then(|tab| self.ink_editors.get(&tab.id))
                    .cloned()
                    .map(|editor| {
                        let revision = editor.read(cx).revision;
                        editor.update(cx, |editor, _| {
                            let focused = editor
                                .focus_handle()
                                .is_some_and(|focus| focus.is_focused(window));
                            if let Some(tab) = self.active_tab() {
                                let cached = lock_document_cache(&cache);
                                if cached.tab_id == tab.id
                                    && editor.sync_reveal(
                                        &tab.content,
                                        &cached.inline_source_maps,
                                        focused,
                                        None,
                                    )
                                {
                                    list_state.remeasure();
                                }
                            }
                            editor.geometry.begin_frame(revision);
                        });
                        (editor, revision)
                    });
                let input_surface = ink_editor.clone();
                let checkbox_tab = self
                    .active_tab()
                    .filter(|tab| self.editing && task_toggle_available(tab))
                    .map(|tab| tab.id.clone());
                let source_reveal = ink_editor
                    .as_ref()
                    .and_then(|(editor, _)| editor.read(cx).reveal.clone());
                let active_editor_leaf = ink_editor
                    .as_ref()
                    .map(|(editor, _)| editor.read(cx).selection.head.leaf)
                    .filter(|leaf| leaf.0 != 0);
                let callbacks = ReaderCallbacks {
                    ink_editor,
                    active_editor_leaf,
                    source_reveal,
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
                    on_table_action: self
                        .active_tab()
                        .filter(|tab| self.editing && tab.is_markdown() && !tab.external_conflict)
                        .map(|_| {
                            Arc::new(
                                move |table_start,
                                      action,
                                      _window: &mut Window,
                                      cx: &mut gpui::App| {
                                    ws_table.update(cx, |ws, cx| {
                                        ws.apply_table_edit_action(table_start, action, cx);
                                    });
                                },
                            ) as _
                        }),
                    table_selection: self.table_selection,
                    table_drag: self.table_drag.map(|(preview, _)| preview),
                    on_table_select: Some(Arc::new(move |selection, _window, cx| {
                        ws_table_sel.update(cx, |ws, cx| {
                            ws.table_selection = selection;
                            cx.notify();
                        });
                    })),
                    on_table_handle_mouse_down: Some(Arc::new(
                        move |table_start, axis, pos, _window, cx| {
                            ws_table_down.update(cx, |ws, cx| {
                                let target_index = match axis {
                                    TableSliceAxis::Row(r) => r,
                                    TableSliceAxis::Column(c) => c,
                                };
                                ws.table_drag = Some((
                                    TableDragPreview {
                                        table_start,
                                        axis,
                                        target_index,
                                        dragging: false,
                                    },
                                    pos,
                                ));
                                cx.notify();
                            });
                        },
                    )),
                    on_table_drag_target: Some(Arc::new(move |table_start, axis, _window, cx| {
                        ws_table_target.update(cx, |ws, cx| {
                            if let Some((ref mut drag, _)) = ws.table_drag
                                && drag.table_start == table_start
                                && drag.dragging
                            {
                                let next_target = match (drag.axis, axis) {
                                    (TableSliceAxis::Row(_), TableSliceAxis::Row(r)) => Some(r),
                                    (TableSliceAxis::Column(_), TableSliceAxis::Column(c)) => {
                                        Some(c)
                                    }
                                    _ => None,
                                };
                                if let Some(target) = next_target
                                    && drag.target_index != target
                                {
                                    drag.target_index = target;
                                    cx.notify();
                                }
                            }
                        });
                    })),
                    on_toggle_checkbox: checkbox_tab.map(|id| {
                        Arc::new(move |task_ix, _window: &mut Window, cx: &mut gpui::App| {
                            ws_checkbox.update(cx, |ws, cx| {
                                ws.toggle_checkbox(&id, task_ix, cx);
                            });
                        }) as _
                    }),
                    on_editor_replace: Some(Arc::new(
                        move |leaf, insert, kind, _window: &mut Window, cx: &mut gpui::App| {
                            let _ = editor_owner.update(cx, |ws, cx| {
                                ws.replace_editor_selection(leaf, insert, kind, cx);
                            });
                        },
                    )),
                    on_editor_history: Some(Arc::new(
                        move |redo, _window: &mut Window, cx: &mut gpui::App| {
                            let _ = history_owner.update(cx, |ws, cx| {
                                ws.apply_editor_history(redo, cx);
                            });
                        },
                    )),
                    on_editor_reveal_leaf: Some(Arc::new(
                        move |leaf, target_byte, _window: &mut Window, cx: &mut gpui::App| {
                            let _ = reveal_owner.update(cx, |ws, cx| {
                                let block_index = ws.render_cache.as_ref().and_then(|shared| {
                                    let cache = lock_document_cache(shared);
                                    let source_start = cache
                                        .inline_source_maps
                                        .iter()
                                        .find(|map| map.leaf_id == leaf.0)?
                                        .leaf_source
                                        .start
                                        .get();
                                    cache.doc.blocks.iter().position(|block| {
                                        block.source_range().contains(&source_start)
                                    })
                                });
                                let reveal_delta = target_byte.and_then(|byte| {
                                    ws.active_tab()
                                        .and_then(|tab| ws.ink_editors.get(&tab.id))
                                        .and_then(|editor| {
                                            let editor = editor.read(cx);
                                            editor.geometry.reveal_delta(
                                                leaf,
                                                byte,
                                                editor.revision,
                                            )
                                        })
                                });
                                if let Some(delta) = reveal_delta.filter(|delta| *delta != px(0.0))
                                {
                                    ws.list_state.scroll_by(delta);
                                } else if let Some(block_index) = block_index {
                                    ws.list_state.scroll_to_reveal_item(block_index);
                                }
                                if block_index.is_some() {
                                    cx.notify();
                                }
                            });
                        },
                    )),
                    on_editor_table_navigate: Some(Arc::new(
                        move |leaf, reverse, vertical, window: &mut Window, cx: &mut gpui::App| {
                            table_owner
                                .update(cx, |ws, cx| {
                                    let table = ws.navigate_editor_table_cell(
                                        leaf, reverse, vertical, window, cx,
                                    );
                                    if table || vertical {
                                        table
                                    } else {
                                        ws.adjust_editor_list_depth(leaf, reverse, cx);
                                        true
                                    }
                                })
                                .unwrap_or(false)
                        },
                    )),
                    on_editor_format: Some(Arc::new(
                        move |leaf, mark, _window: &mut Window, cx: &mut gpui::App| {
                            let _ = link_owner.update(cx, |ws, cx| {
                                ws.toggle_editor_mark(leaf, mark, cx);
                            });
                        },
                    )),
                    on_editor_link_edit: Some(Arc::new(
                        move |leaf, window: &mut Window, cx: &mut gpui::App| {
                            let _ = format_owner.update(cx, |ws, cx| {
                                ws.begin_edit_link(leaf, window, cx);
                            });
                        },
                    )),
                    on_link_context_menu: Some(Arc::new(
                        move |href, position, _window: &mut Window, cx: &mut gpui::App| {
                            let _ = link_context_owner.update(cx, |ws, cx| {
                                ws.link_context_menu =
                                    Some((href, f32::from(position.x), f32::from(position.y)));
                                cx.notify();
                            });
                        },
                    )),
                    prose_input: None,
                    on_begin_prose_edit: None,
                };
                let editor_body = crate::typeset::reader::bind_editor_keys(div(), &callbacks);
                let list_el = list(list_state.clone(), move |ix, _window, _cx| {
                    lock_document_cache(&cache).render_block_item(
                        ix,
                        doc_width,
                        &typography,
                        ui_scale,
                        &theme,
                        &callbacks,
                    )
                })
                .size_full();

                let target = SmoothScrollTarget::List(list_state.clone());
                let scroll_view = smooth_scroll_container(
                    "typeset-smooth-scroll",
                    self.smooth_scroll.clone(),
                    target.clone(),
                    list_el,
                );
                let mut body = editor_body
                    .size_full()
                    .relative()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|ws, _, _, cx| {
                            if ws.table_selection.is_some() {
                                ws.table_selection = None;
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|ws, event: &gpui::MouseMoveEvent, _, cx| {
                        if let Some((ref mut drag, start_pos)) = ws.table_drag
                            && !drag.dragging
                            && ((event.position.x - start_pos.x).abs() > px(4.0)
                                || (event.position.y - start_pos.y).abs() > px(4.0))
                        {
                            drag.dragging = true;
                            ws.table_selection = None;
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|ws, _, _, cx| {
                            let Some((drag, _)) = ws.table_drag.take() else {
                                return;
                            };
                            if drag.dragging {
                                match drag.axis {
                                    TableSliceAxis::Row(from) if from != drag.target_index => {
                                        ws.apply_table_edit_action(
                                            drag.table_start,
                                            TableEditAction::MoveRow {
                                                from,
                                                to: drag.target_index,
                                            },
                                            cx,
                                        );
                                    }
                                    TableSliceAxis::Column(from) if from != drag.target_index => {
                                        ws.apply_table_edit_action(
                                            drag.table_start,
                                            TableEditAction::MoveColumn {
                                                from,
                                                to: drag.target_index,
                                            },
                                            cx,
                                        );
                                    }
                                    _ => cx.notify(),
                                }
                            } else {
                                let already_open = ws.table_selection.is_some_and(|sel| {
                                    sel.table_start == drag.table_start
                                        && sel.axis == drag.axis
                                        && sel.popover_open
                                });
                                ws.table_selection = if already_open {
                                    None
                                } else {
                                    Some(TableSliceSelection {
                                        table_start: drag.table_start,
                                        axis: drag.axis,
                                        popover_open: true,
                                    })
                                };
                                cx.notify();
                            }
                        }),
                    )
                    .child(scroll_view);
                let show_insert_toolbar = input_surface.is_some();
                if let Some((editor, revision)) = input_surface {
                    // The platform input surface and virtual rows are siblings. Handle
                    // deletion on their common ancestor, regardless of which owns focus.
                    let keys = editor.clone();
                    body = body
                        .on_key_down(cx.listener(
                            move |ws, event: &gpui::KeyDownEvent, window, cx| {
                                let key = event.keystroke.key.as_str();
                                let modifiers = event.keystroke.modifiers;
                                let is_history =
                                    modifiers.control && !modifiers.alt && matches!(key, "z" | "y");
                                let is_delete =
                                    matches!(key, "backspace" | "delete") && !modifiers.alt;
                                if !is_history && !is_delete {
                                    return;
                                }
                                let Some(focus) = keys.read(cx).focus_handle() else {
                                    return;
                                };
                                if !focus.is_focused(window)
                                    || keys.read(cx).has_uncommitted_input()
                                {
                                    return;
                                }
                                cx.stop_propagation();
                                if is_history {
                                    ws.apply_editor_history(key == "y" || modifiers.shift, cx);
                                    window.notify_text_selection_changed(&focus);
                                    window.notify_text_input_changed(&focus);
                                    return;
                                }
                                let forward = key == "delete";
                                let selection = keys.read(cx).selection;
                                let leaf = selection.head.leaf;
                                let Some(text) =
                                    keys.read(cx).visible_text_for_leaf(leaf).map(str::to_owned)
                                else {
                                    return;
                                };
                                if !forward
                                    && ws.try_remove_table_row_on_backspace(
                                        leaf,
                                        modifiers.control || modifiers.platform,
                                        &text,
                                        selection,
                                        cx,
                                    )
                                {
                                    window.notify_text_selection_changed(&focus);
                                    window.notify_text_input_changed(&focus);
                                    return;
                                }
                                let at_revealed_ordered_start = !forward
                                    && !modifiers.control
                                    && selection.anchor == selection.head
                                    && keys.read(cx).reveal.as_ref().is_some_and(|line| {
                                        line.leaf == leaf
                                            && line.ordered_marker_end().is_some_and(|marker_end| {
                                                let pos = selection.head.visible_byte.get();
                                                pos == 0 || pos == marker_end
                                            })
                                    });
                                if at_revealed_ordered_start {
                                    let revision = keys.read(cx).revision;
                                    keys.update(cx, |editor, _| editor.conceal());
                                    ws.join_editor_boundary(leaf, false, cx);
                                    if keys.read(cx).revision == revision {
                                        keys.update(cx, |editor, cx| {
                                            if let Some(tab) = ws.active_tab()
                                                && let Some(shared) = &ws.render_cache
                                            {
                                                let cache = lock_document_cache(shared);
                                                editor.sync_reveal(
                                                    &tab.content,
                                                    &cache.inline_source_maps,
                                                    true,
                                                    None,
                                                );
                                            }
                                            editor.set_selection(selection);
                                            cx.notify();
                                        });
                                    }
                                } else if selection.anchor.leaf != leaf
                                    || keys.update(cx, |editor, _| {
                                        editor.prepare_delete(&text, forward, modifiers.control)
                                    })
                                {
                                    let revision = keys.read(cx).revision;
                                    ws.replace_editor_selection(
                                        leaf,
                                        String::new(),
                                        EditKind::Typing,
                                        cx,
                                    );
                                    if keys.read(cx).revision == revision {
                                        keys.update(cx, |editor, cx| {
                                            if let Some(tab) = ws.active_tab()
                                                && let Some(shared) = &ws.render_cache
                                            {
                                                let cache = lock_document_cache(shared);
                                                editor.sync_reveal(
                                                    &tab.content,
                                                    &cache.inline_source_maps,
                                                    true,
                                                    None,
                                                );
                                            }
                                            editor.set_selection(selection);
                                            cx.notify();
                                        });
                                    }
                                } else if selection.head.visible_byte.get()
                                    == if forward { text.len() } else { 0 }
                                {
                                    let revision = keys.read(cx).revision;
                                    keys.update(cx, |editor, _| editor.conceal());
                                    ws.join_editor_boundary(leaf, forward, cx);
                                    if keys.read(cx).revision == revision {
                                        keys.update(cx, |editor, cx| {
                                            if let Some(tab) = ws.active_tab()
                                                && let Some(shared) = &ws.render_cache
                                            {
                                                let cache = lock_document_cache(shared);
                                                editor.sync_reveal(
                                                    &tab.content,
                                                    &cache.inline_source_maps,
                                                    true,
                                                    None,
                                                );
                                            }
                                            editor.set_selection(selection);
                                            cx.notify();
                                        });
                                    }
                                }
                                window.notify_text_selection_changed(&focus);
                                window.notify_text_input_changed(&focus);
                            },
                        ))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .child(ink_input_surface(
                                    editor.clone(),
                                    revision,
                                    list_state.clone(),
                                    editor.read(cx).focus_handle(),
                                    editor.read(cx).accessibility_text_selection(),
                                )),
                        );
                }
                body.when(show_insert_toolbar, |el| {
                    el.child(self.render_insert_toolbar(theme, ui_scale, cx))
                })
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
                                    .font_family(crate::app::theme::mono_font_family())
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
                    .child(crate::ui::brand::render_ink_icon(scale_px(56.0, ui_scale)))
                    .child(
                        div()
                            .font_family(crate::app::theme::display_font_family())
                            .text_size(scale_px(18.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Ink Reader"),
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

        let link_context_menu = self.link_context_menu.as_ref().map(|(href, x, y)| {
            let href = href.clone();
            let h_open = cx.entity().clone();
            div()
                .absolute()
                .left(px(*x))
                .top(px(*y))
                .p(px(4.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.border_strong)
                .bg(theme.bg_elevated)
                .shadow_lg()
                .child(
                    action_button(
                        "ts-link-context-open",
                        "Open link",
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        false,
                        &theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        h_open.update(cx, |ws, cx| {
                            ws.link_context_menu = None;
                            ws.handle_reader_link(&href, cx);
                            cx.notify();
                        });
                    }),
                )
                .into_any_element()
        });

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
            let mut rows = items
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

            let h_new_group = handle.clone();
            let tid_new_group = ctx_id.clone();
            rows.push(
                menu_row(
                    "ts-tab-ctx-new-group",
                    "Move to new group…",
                    None,
                    &theme,
                    ui_scale,
                )
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    h_new_group.update(cx, |ws, cx| {
                        ws.begin_create_group(Some(tid_new_group.clone()), window, cx);
                    });
                })
                .into_any_element(),
            );

            for group_name in collect_group_names(&self.tabs, &self.empty_groups) {
                if tab.group_name.as_deref() == Some(group_name.as_str()) {
                    continue;
                }
                let h_move = handle.clone();
                let tid_move = ctx_id.clone();
                let g_move = group_name.clone();
                rows.push(
                    menu_row(
                        format!("ts-tab-ctx-group-{group_name}"),
                        &format!("Move to \"{group_name}\""),
                        None,
                        &theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        h_move.update(cx, |ws, cx| {
                            ws.tab_context_menu_id = None;
                            ws.set_tab_group(&tid_move, Some(g_move.clone()), cx);
                        });
                    })
                    .into_any_element(),
                );
            }

            if tab.group_name.is_some() {
                let h_ungroup = handle;
                let tid_ungroup = ctx_id.clone();
                rows.push(
                    menu_row(
                        "ts-tab-ctx-ungroup",
                        "Remove from group",
                        None,
                        &theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        h_ungroup.update(cx, |ws, cx| {
                            ws.tab_context_menu_id = None;
                            ws.set_tab_group(&tid_ungroup, None, cx);
                        });
                    })
                    .into_any_element(),
                );
            }

            Some(modal_backdrop(
                "typeset-tab-ctx-overlay",
                div().flex().flex_col().children(rows).into_any_element(),
                &theme,
            ))
        });

        let group_ctx_menu = self.group_context_menu.as_ref().map(|group_name| {
            let h_rename = cx.entity().clone();
            let h_ungroup = cx.entity().clone();
            let h_close = cx.entity().clone();
            let g_rename = group_name.clone();
            let g_ungroup = group_name.clone();
            let g_close = group_name.clone();
            let rows = vec![
                menu_row(
                    "ts-group-ctx-rename",
                    "Rename group",
                    None,
                    &theme,
                    ui_scale,
                )
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    h_rename.update(cx, |ws, cx| {
                        ws.begin_rename_group(&g_rename, window, cx);
                    });
                })
                .into_any_element(),
                menu_row(
                    "ts-group-ctx-ungroup",
                    "Ungroup all",
                    None,
                    &theme,
                    ui_scale,
                )
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    h_ungroup.update(cx, |ws, cx| ws.ungroup_all(&g_ungroup, cx));
                })
                .into_any_element(),
                menu_row(
                    "ts-group-ctx-close",
                    "Close group tabs",
                    None,
                    &theme,
                    ui_scale,
                )
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    h_close.update(cx, |ws, cx| ws.close_group_tabs(&g_close, cx));
                })
                .into_any_element(),
            ];
            modal_backdrop(
                "typeset-group-ctx-overlay",
                div().flex().flex_col().children(rows).into_any_element(),
                &theme,
            )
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

        let reload_confirm_modal = self.reload_confirmation_tab.as_ref().map(|_| {
            let h_cancel = cx.entity().clone();
            let h_confirm = cx.entity().clone();
            modal_backdrop(
                "typeset-reload-confirm-modal",
                div()
                    .w(scale_px(400.0, ui_scale))
                    .p(scale_px(14.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(14.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Discard unsaved changes?"),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Reload replaces this draft with the file on disk and removes its recovery draft."),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                action_button(
                                    "ts-reload-cancel",
                                    "Keep editing",
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    h_cancel.update(cx, |ws, cx| {
                                        ws.reload_confirmation_tab = None;
                                        cx.notify();
                                    });
                                }),
                            )
                            .child(
                                action_button(
                                    "ts-reload-confirm",
                                    "Discard and reload",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    h_confirm.update(cx, |ws, cx| {
                                        ws.confirm_discard_reload(cx)
                                    });
                                }),
                            ),
                    )
                    .into_any_element(),
                &theme,
            )
        });

        let link_edit_modal = if self.link_edit_target.is_some() {
            let h_cancel = cx.entity().clone();
            let h_ok = cx.entity().clone();
            Some(modal_backdrop(
                "typeset-link-edit-modal",
                div()
                    .w(scale_px(400.0, ui_scale))
                    .p(scale_px(14.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(14.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Edit link destination"),
                    )
                    .child(render_input_box(&self.link_edit_input, &theme))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                action_button(
                                    "ts-link-cancel",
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
                                            ws.link_edit_target = None;
                                            cx.notify();
                                        });
                                    },
                                ),
                            )
                            .child(
                                action_button(
                                    "ts-link-save",
                                    "Save",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, window, cx| {
                                        h_ok.update(cx, |ws, cx| ws.confirm_link_edit(window, cx));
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
            .and_then(|c| {
                lock_document_cache(c)
                    .doc
                    .frontmatter
                    .as_ref()
                    .map(|fm| fm.fields.clone())
            })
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
            let is_markdown = tab.is_markdown();
            let editing = self.editing && !tab.external_conflict;
            let mode_owner = cx.entity().clone();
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
                .when(is_markdown, |bar| {
                    bar.child(
                        action_button(
                            "ink-editing-mode",
                            if editing { "Done editing" } else { "Edit" },
                            if editing {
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
                            move |_, window, cx| {
                                mode_owner.update(cx, |ws, cx| ws.toggle_editing(window, cx));
                            },
                        ),
                    )
                })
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
            .filter(|tab| external_conflict_notice_visible(tab, &self.dismissed_conflict_tabs))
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
            .track_focus(&self.document_focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_canvas)
            .child(crate::ui::background::dotted_background(theme.bg_canvas))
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
                                                ws.dismissed_conflict_tabs.insert(tid.clone());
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
                            .when(self.rail_pinned && self.rail_progress > 0.01, |el| {
                                el.pl(px(rail_w_px * self.rail_progress))
                            })
                            .child(body),
                    )
                    .child(left_rail_overlay)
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
            .when_some(group_ctx_menu, |el, menu| el.child(menu))
            .when_some(link_context_menu, |el, menu| el.child(menu))
            .when_some(file_menu, |el, menu| el.child(menu))
            .when_some(rename_modal, |el, modal| el.child(modal))
            .when_some(reload_confirm_modal, |el, modal| el.child(modal))
            .when_some(link_edit_modal, |el, modal| el.child(modal))
            .when_some(lightbox_modal, |el, modal| el.child(modal))
            .when_some(palette_overlay, |el, modal| el.child(modal))
            .into_any_element()
    }
}

#[cfg(test)]
mod edit_diff_tests {
    use std::collections::HashSet;

    use super::{
        DocumentKind, TypesetTab, append_virtual_editor_block, can_retry_tab_save,
        document_save_lock, external_conflict_notice_visible, parse_rectangular_table_paste,
        rewrite_fenced_code_block, single_text_diff, task_toggle_available,
        update_external_conflict_status,
    };
    use crate::typeset::document_model::SourceAffinity;
    use crate::typeset::markdown::parse_markdown_to_document_mapped;
    use crate::typeset::markdown::{mapped_replacement_matches, mapped_source_splices};
    use graphite_core::documents::LineEnding;

    #[test]
    fn canonical_document_writes_share_one_lock_across_workspaces() {
        let path = std::env::temp_dir();
        let alias = path.join(".");
        let first = document_save_lock(&path);
        let second = document_save_lock(&alias);
        assert!(std::sync::Arc::ptr_eq(&first, &second));

        let _guard = first.lock().expect("lock is unpoisoned");
        assert!(matches!(
            second.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ));
    }
    use std::path::PathBuf;

    #[test]
    fn mapped_edit_reparse_keeps_virtual_final_paragraph_in_block_count() {
        let source = "# Heading\n\n- prefix **boldword** and [link](https://example.com \"link title\") tail\n";
        let mut before = parse_markdown_to_document_mapped(source, "fixture.mdx");
        append_virtual_editor_block(source, &mut before.document);
        assert_eq!(before.document.blocks.len(), 3);
        let (map_index, map) = before
            .inline_source_maps
            .iter()
            .enumerate()
            .find(|(_, map)| map.visible_text.contains("boldword"))
            .expect("mapped list paragraph");
        let visible_byte = map.visible_text.find("boldword").unwrap() + 2;
        let visible = visible_byte..visible_byte;
        let splices = mapped_source_splices(
            source,
            map,
            visible.clone(),
            "🧪",
            SourceAffinity::Downstream,
        )
        .expect("emoji insertion maps into bold text");
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("source transaction applies");
        let mut after = parse_markdown_to_document_mapped(&applied.content, "fixture.mdx");
        append_virtual_editor_block(&applied.content, &mut after.document);
        assert_eq!(after.document.blocks.len(), before.document.blocks.len());
        assert!(matches!(
            after.document.blocks.get(1),
            Some(crate::typeset::document_model::Block::List { .. })
        ));
        assert!(mapped_replacement_matches(
            source,
            &applied.content,
            map,
            &after.inline_source_maps[map_index],
            visible,
            "🧪",
            SourceAffinity::Downstream,
        ));
        assert!(matches!(
            after.document.blocks.last(),
            Some(crate::typeset::document_model::Block::Paragraph {
                inlines,
                source_range
            }) if inlines.is_empty()
                && *source_range == (applied.content.len()..applied.content.len())
        ));
    }

    #[test]
    fn dismissing_conflict_notice_keeps_save_block_and_new_conflict_shows_again() {
        let mut tab = TypesetTab {
            id: "tab-1".into(),
            path: Some(PathBuf::from("document.md")),
            title: "document.md".into(),
            kind: DocumentKind::Markdown,
            pinned: false,
            dirty: true,
            content: "draft".into(),
            saved_content: "saved".into(),
            fingerprint: Some("saved-fingerprint".into()),
            line_ending: LineEnding::Lf,
            mixed_line_endings: false,
            has_bom: false,
            scroll_offset: 0.0,
            external_conflict: true,
            group_name: None,
        };
        let mut dismissed = HashSet::new();
        assert!(external_conflict_notice_visible(&tab, &dismissed));

        dismissed.insert(tab.id.clone());
        assert!(tab.external_conflict);
        assert!(!external_conflict_notice_visible(&tab, &dismissed));

        assert!(update_external_conflict_status(
            &mut tab,
            false,
            &mut dismissed
        ));
        assert!(!tab.external_conflict);
        assert!(!dismissed.contains(&tab.id));
        assert!(update_external_conflict_status(
            &mut tab,
            true,
            &mut dismissed
        ));
        assert!(tab.external_conflict);
        assert!(external_conflict_notice_visible(&tab, &dismissed));
    }

    #[test]
    fn dirty_markdown_keeps_task_toggles_available_but_conflicts_block_them() {
        let mut tab = TypesetTab {
            id: "tab-1".into(),
            path: Some(PathBuf::from("document.md")),
            title: "document.md".into(),
            kind: DocumentKind::Markdown,
            pinned: false,
            dirty: true,
            content: "draft".into(),
            saved_content: "saved".into(),
            fingerprint: Some("saved-fingerprint".into()),
            line_ending: LineEnding::Lf,
            mixed_line_endings: false,
            has_bom: false,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: None,
        };
        assert!(task_toggle_available(&tab));

        tab.external_conflict = true;
        assert!(!task_toggle_available(&tab));
    }

    #[test]
    fn retry_save_requires_a_dirty_writable_non_conflicted_file() {
        let mut tab = TypesetTab {
            id: "tab-1".into(),
            path: Some(PathBuf::from("document.md")),
            title: "document.md".into(),
            kind: DocumentKind::Markdown,
            pinned: false,
            dirty: true,
            content: "draft".into(),
            saved_content: "saved".into(),
            fingerprint: Some("saved-fingerprint".into()),
            line_ending: LineEnding::Lf,
            mixed_line_endings: false,
            has_bom: false,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: None,
        };
        assert!(can_retry_tab_save(&tab));

        tab.external_conflict = true;
        assert!(!can_retry_tab_save(&tab));
        tab.external_conflict = false;
        tab.mixed_line_endings = true;
        assert!(!can_retry_tab_save(&tab));
        tab.mixed_line_endings = false;
        tab.fingerprint = None;
        assert!(!can_retry_tab_save(&tab));
    }

    #[test]
    fn computes_utf8_safe_minimal_projection_diffs() {
        assert_eq!(
            single_text_diff("repeat repeat", "repeat repeat!"),
            Some((13..13, "!".into()))
        );
        assert_eq!(
            single_text_diff("a👨‍👩‍👧‍👦b", "ab"),
            Some((1..1 + "👨‍👩‍👧‍👦".len(), String::new()))
        );
        assert_eq!(
            single_text_diff("e\u{301}", "é"),
            Some((0.."e\u{301}".len(), "é".into()))
        );
    }

    #[test]
    fn parses_rectangular_table_paste_and_rejects_ragged_rows() {
        assert_eq!(
            parse_rectangular_table_paste("a\tb\r\nc\td\r\n"),
            Some(vec![
                vec!["a".into(), "b".into()],
                vec!["c".into(), "d".into()]
            ])
        );
        assert_eq!(
            parse_rectangular_table_paste("a\nb\n"),
            Some(vec![vec!["a".into()], vec!["b".into()]])
        );
        assert_eq!(parse_rectangular_table_paste("a\tb\nc\n"), None);
    }

    #[test]
    fn pasted_closing_fence_lengthens_both_markers_and_keeps_code_payload() {
        let source = "```rust\nlet value = 1;\n```\n";
        let mapped = super::parse_markdown_to_document_mapped(source, "test.md");
        let super::Block::CodeFence {
            code, source_range, ..
        } = &mapped.document.blocks[0]
        else {
            panic!("fenced code parses");
        };
        let updated = "let value = 1;\n```\n";
        let splice = rewrite_fenced_code_block(source, source_range.clone(), code, updated)
            .expect("closer collision can lengthen fence");
        let rewritten = graphite_core::document_edits::apply_splices(source, &[splice])
            .expect("fence splice applies")
            .content;
        assert!(rewritten.starts_with("````rust\n"));
        assert!(rewritten.ends_with("````\n"));
        let reparsed = super::parse_markdown_to_document_mapped(&rewritten, "test.md");
        assert!(matches!(
            &reparsed.document.blocks[0],
            super::Block::CodeFence { code, .. } if code == updated
        ));
    }
}
