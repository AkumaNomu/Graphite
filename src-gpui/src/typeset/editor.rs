use gpui::{
    App, Bounds, Context, EntityInputHandler, FocusHandle, Focusable, Pixels, Point,
    UTF16Selection, Window,
};
use graphite_core::document_edits::{AppliedEdits, EditError, Splice, apply_splices_in_place};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

use crate::typeset::document_model::{
    InlineMark, InlineSourceMap, PlatformUtf16, SourceAffinity, VisibleByte,
};
use crate::typeset::editor_element::LeafGeometryRegistry;
use crate::ui::text_input::{
    platform_utf16_range_to_visible, visible_range_to_platform_utf16, word_delete_range,
};

const DEFAULT_HISTORY_LIMIT: usize = 8 * 1024 * 1024;
const TYPING_GROUP_IDLE_MS: u64 = 750;
const INPUT_SURROUNDING_BYTES: usize = 8192;

fn platform_range_to_visible_bytes(text: &str, range: Range<usize>) -> Range<usize> {
    let visible = platform_utf16_range_to_visible(
        text,
        PlatformUtf16::new(range.start)..PlatformUtf16::new(range.end),
    );
    visible.start.get()..visible.end.get()
}

fn visible_range_to_platform_units(text: &str, range: Range<usize>) -> Range<usize> {
    let platform = visible_range_to_platform_utf16(
        text,
        VisibleByte::new(range.start)..VisibleByte::new(range.end),
    );
    platform.start.get()..platform.end.get()
}

fn insertion_style_key(
    map: &InlineSourceMap,
    visible_byte: usize,
    affinity: SourceAffinity,
) -> Vec<InlineMark> {
    let segment = map.segments.iter().find(|segment| match affinity {
        SourceAffinity::Upstream => {
            segment.visible.start < visible_byte && visible_byte <= segment.visible.end
        }
        SourceAffinity::Downstream => {
            segment.visible.start <= visible_byte && visible_byte < segment.visible.end
        }
    });
    let Some(segment) = segment else {
        return Vec::new();
    };
    map.syntax
        .iter()
        .filter(|syntax| segment.marks.contains(&syntax.id))
        .map(|syntax| syntax.mark)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LeafId(pub u64);

pub fn leaf_id_for_source_range(
    maps: &[InlineSourceMap],
    source_range: &std::ops::Range<usize>,
) -> Option<LeafId> {
    maps.iter()
        .find(|map| {
            map.leaf_source.start.get() == source_range.start
                && map.leaf_source.end.get() == source_range.end
        })
        .map(|map| LeafId(map.leaf_id))
}

pub fn source_map_for_leaf(maps: &[InlineSourceMap], leaf: LeafId) -> Option<&InlineSourceMap> {
    maps.iter().find(|map| map.leaf_id == leaf.0)
}

fn source_ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    if left.is_empty() || right.is_empty() {
        left.start == right.start
    } else {
        left.start < right.end && right.start < left.end
    }
}

fn copy_visible_text(text: &str) -> String {
    text.chars()
        .filter(|character| *character != '\u{fffc}')
        .collect()
}

fn transform_leaf_boundary(position: usize, edits: &[Splice]) -> usize {
    let mut delta = 0isize;
    for edit in edits {
        if edit.range.end.get() < position
            || (edit.range.end.get() == position && edit.range.start.get() < position)
        {
            delta += edit.insert.len() as isize
                - (edit.range.end.get() - edit.range.start.get()) as isize;
        } else if edit.range.start.get() < position && edit.range.end.get() > position {
            let mapped = edit.range.start.get() as isize + delta + edit.insert.len() as isize;
            return mapped.max(0) as usize;
        }
    }
    (position as isize + delta).max(0) as usize
}

fn pending_vertical_target(
    offscreen_target: Option<(LeafId, usize)>,
    adjacent_leaf: Option<LeafId>,
) -> Option<(LeafId, Option<usize>)> {
    offscreen_target
        .map(|(leaf, byte)| (leaf, Some(byte)))
        .or_else(|| adjacent_leaf.map(|leaf| (leaf, None)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub leaf: LeafId,
    pub visible_byte: VisibleByte,
    pub affinity: SourceAffinity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Anchor,
    pub head: Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Paste,
    Composition,
    Formatting,
    Structural,
    Checkbox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorTransaction {
    pub base_revision: u64,
    pub edits: Vec<Splice>,
    pub before: Selection,
    pub after: Selection,
    pub kind: EditKind,
    pub style_key: Vec<InlineMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HistoryEntry {
    forward: Vec<Splice>,
    inverse: Vec<Splice>,
    before: Selection,
    after: Selection,
    kind: EditKind,
    style_key: Vec<InlineMark>,
    timestamp_ms: u64,
    bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
    before: Selection,
    replaced_range: std::ops::Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingInputCommit {
    pub leaf: LeafId,
    pub selection: Selection,
    pub text: String,
    pub kind: EditKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PendingVerticalMove {
    target_leaf: LeafId,
    target_byte: Option<usize>,
    preferred_x: f32,
    down: bool,
    extend: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorError {
    Source(EditError),
    Mapped(crate::typeset::markdown::MappedEditError),
    StaleSelection,
    CompositionActive,
    NoComposition,
}

/// Per-tab editing state. Source stays owned by `TypesetTab::content`.
pub struct InkEditor {
    pub tab_id: String,
    pub revision: u64,
    pub selection: Selection,
    pub preferred_x: Option<f32>,
    pub composition: Option<Composition>,
    pub geometry: LeafGeometryRegistry,
    pub(super) reveal: Option<super::reveal::SourceLine>,
    focus_handle: Option<FocusHandle>,
    drag_anchor: Option<Anchor>,
    drag_position: Option<Point<Pixels>>,
    drag_autoscroll_epoch: u64,
    drag_autoscroll_active: bool,
    leaf_texts: Arc<Vec<String>>,
    leaf_order: Arc<Vec<LeafId>>,
    leaf_source_ranges: Vec<Range<usize>>,
    next_leaf_id: u64,
    input_leaf: Option<LeafId>,
    input_origin: usize,
    input_text: String,
    input_original_text: String,
    input_selection: std::ops::Range<usize>,
    input_selection_reversed: bool,
    input_marked_range: Option<std::ops::Range<usize>>,
    pending_input_commit: Option<PendingInputCommit>,
    caret_blink_epoch: u64,
    caret_blink_active: bool,
    caret_visible: bool,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    history_bytes: usize,
    history_limit: usize,
    typing_group: Option<(usize, String, Vec<InlineMark>, u64)>,
    pending_vertical_move: Option<PendingVerticalMove>,
}

impl InkEditor {
    pub fn accessibility_text_selection(&self) -> (String, Range<usize>) {
        let leaf = self.input_leaf.unwrap_or(self.selection.head.leaf);
        let text = if self.input_leaf == Some(leaf) {
            self.input_text.clone()
        } else {
            self.leaf_order
                .iter()
                .position(|candidate| *candidate == leaf)
                .and_then(|index| self.leaf_texts.get(index))
                .map(|text| text.as_str())
                .unwrap_or("")
                .to_owned()
        };
        let range = if self.input_leaf == Some(leaf) {
            self.input_selection.clone()
        } else if self.selection.anchor.leaf == leaf {
            self.selection
                .anchor
                .visible_byte
                .get()
                .min(self.selection.head.visible_byte.get())
                ..self
                    .selection
                    .anchor
                    .visible_byte
                    .get()
                    .max(self.selection.head.visible_byte.get())
        } else {
            self.selection.head.visible_byte.get()..self.selection.head.visible_byte.get()
        };
        let text_len = text.len();
        (text, range.start.min(text_len)..range.end.min(text_len))
    }

    pub fn new(tab_id: impl Into<String>) -> Self {
        let caret = Anchor {
            leaf: LeafId(0),
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        Self {
            tab_id: tab_id.into(),
            revision: 0,
            selection: Selection {
                anchor: caret,
                head: caret,
            },
            preferred_x: None,
            composition: None,
            geometry: LeafGeometryRegistry::default(),
            reveal: None,
            focus_handle: None,
            drag_anchor: None,
            drag_position: None,
            drag_autoscroll_epoch: 0,
            drag_autoscroll_active: false,
            leaf_texts: Arc::new(Vec::new()),
            leaf_order: Arc::new(Vec::new()),
            leaf_source_ranges: Vec::new(),
            next_leaf_id: 1,
            input_leaf: None,
            input_origin: 0,
            input_text: String::new(),
            input_original_text: String::new(),
            input_selection: 0..0,
            input_selection_reversed: false,
            input_marked_range: None,
            pending_input_commit: None,
            caret_blink_epoch: 0,
            caret_blink_active: false,
            caret_visible: true,
            undo: Vec::new(),
            redo: Vec::new(),
            history_bytes: 0,
            history_limit: DEFAULT_HISTORY_LIMIT,
            typing_group: None,
            pending_vertical_move: None,
        }
    }

    pub fn history_bytes(&self) -> usize {
        self.history_bytes
    }

    pub fn caret_visible(&self) -> bool {
        self.caret_visible
    }

    pub fn start_caret_blink(&mut self) -> Option<u64> {
        if self.caret_blink_active {
            return None;
        }
        self.caret_blink_epoch = self.caret_blink_epoch.wrapping_add(1);
        self.caret_blink_active = true;
        self.caret_visible = true;
        Some(self.caret_blink_epoch)
    }

    pub fn toggle_caret_blink(&mut self, epoch: u64) -> bool {
        if !self.caret_blink_active || self.caret_blink_epoch != epoch {
            return false;
        }
        self.caret_visible = !self.caret_visible;
        true
    }

    pub fn stop_caret_blink(&mut self) {
        self.caret_blink_active = false;
        self.caret_blink_epoch = self.caret_blink_epoch.wrapping_add(1);
        self.caret_visible = true;
    }

    fn show_caret(&mut self) {
        self.caret_visible = true;
    }

    pub fn reset_after_reload(&mut self) {
        self.stop_caret_blink();
        self.pending_vertical_move = None;
        self.revision = self.revision.wrapping_add(1);
        self.selection = Selection {
            anchor: Anchor {
                leaf: LeafId(1),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf: LeafId(1),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
        };
        self.preferred_x = None;
        self.composition = None;
        self.drag_anchor = None;
        self.drag_position = None;
        self.stop_drag_autoscroll();
        self.reveal = None;
        self.leaf_texts = Arc::new(Vec::new());
        self.leaf_order = Arc::new(Vec::new());
        self.leaf_source_ranges.clear();
        self.next_leaf_id = 1;
        self.input_leaf = None;
        self.input_origin = 0;
        self.input_text.clear();
        self.input_original_text.clear();
        self.input_selection = 0..0;
        self.input_selection_reversed = false;
        self.input_marked_range = None;
        self.pending_input_commit = None;
        self.undo.clear();
        self.redo.clear();
        self.history_bytes = 0;
        self.typing_group = None;
        self.geometry.begin_frame(self.revision);
    }

    pub fn next_history_splices(&self, redo: bool) -> Option<Vec<Splice>> {
        if redo {
            self.redo.last().map(|entry| entry.forward.clone())
        } else {
            self.undo.last().map(|entry| entry.inverse.clone())
        }
    }

    pub fn initialize_focus_handle(&mut self, cx: &mut Context<Self>) {
        if self.focus_handle.is_none() {
            self.focus_handle = Some(cx.focus_handle());
        }
    }

    pub fn focus_handle(&self) -> Option<FocusHandle> {
        self.focus_handle.clone()
    }

    pub fn set_history_limit(&mut self, bytes: usize) {
        self.history_limit = bytes;
        self.trim_history();
    }

    pub fn set_leaf_texts(&mut self, leaf_texts: Arc<Vec<String>>) {
        if !Arc::ptr_eq(&self.leaf_texts, &leaf_texts) {
            self.leaf_texts = leaf_texts;
            let old_len = self.leaf_order.len();
            let new_len = self.leaf_texts.len();
            let mut order = self.leaf_order.as_ref().clone();
            order.truncate(new_len);
            while order.len() < new_len {
                order.push(LeafId(self.next_leaf_id));
                self.next_leaf_id = self.next_leaf_id.saturating_add(1).max(1);
            }
            if old_len == 0 {
                for (index, leaf) in order.iter_mut().enumerate() {
                    *leaf = LeafId(index as u64 + 1);
                }
                self.next_leaf_id = new_len as u64 + 1;
            }
            self.leaf_order = Arc::new(order);
        }
    }

    pub fn leaf_index(&self, leaf: LeafId) -> Option<usize> {
        self.leaf_order
            .iter()
            .position(|candidate| *candidate == leaf)
    }

    pub fn leaf_at_order(&self, index: usize) -> Option<LeafId> {
        self.leaf_order.get(index).copied()
    }

    fn switch_projection(
        &mut self,
        line: &super::reveal::SourceLine,
        show: bool,
        source_caret: Option<usize>,
    ) {
        let Some(i) = self.leaf_index(line.leaf) else {
            return;
        };
        for point in [&mut self.selection.anchor, &mut self.selection.head]
            .into_iter()
            .chain(self.drag_anchor.iter_mut())
        {
            if point.leaf != line.leaf {
                continue;
            }
            let byte = point.visible_byte.get();
            point.visible_byte = VisibleByte::new(if show {
                source_caret
                    .filter(|p| *p >= line.source.start && *p <= line.source.end)
                    .map_or_else(
                        || line.project(byte, point.affinity),
                        |p| line.projected.start + (p - line.source.start),
                    )
            } else {
                line.unproject(byte)
            });
        }
        let text = if show { &line.display } else { &line.normal };
        Arc::make_mut(&mut self.leaf_texts)[i] = text.clone();
        if self.selection.head.leaf == line.leaf {
            self.set_input_projection(line.leaf, text.clone());
        }
    }

    pub(super) fn conceal(&mut self) {
        if let Some(line) = self.reveal.take() {
            self.switch_projection(&line, false, None);
        }
    }

    pub(super) fn sync_reveal(
        &mut self,
        source: &str,
        maps: &[InlineSourceMap],
        focused: bool,
        source_caret: Option<usize>,
    ) -> bool {
        if self.has_uncommitted_input() || self.is_selection_dragging() {
            return false;
        }
        let head = self.selection.head;
        if focused
            && self.reveal.as_ref().is_some_and(|line| {
                line.leaf == head.leaf
                    && line.projected.start <= head.visible_byte.get()
                    && head.visible_byte.get() <= line.projected.end
            })
        {
            return false;
        }
        let changed = self.reveal.is_some();
        self.conceal();
        if focused
            && let Some(map) = source_map_for_leaf(maps, head.leaf)
            && self.visible_text_for_leaf(head.leaf) == Some(map.visible_text.as_str())
            && let Some(line) =
                super::reveal::SourceLine::new(source, map, self.selection.head.visible_byte.get())
        {
            self.switch_projection(&line, true, source_caret);
            self.reveal = Some(line);
            return true;
        }
        changed
    }

    /// Reconcile parsed leaf ranges through a committed source transaction.
    /// A split keeps the old ID on its left half; a join keeps the leftmost ID.
    pub fn reconcile_leaf_maps(&mut self, maps: &mut [InlineSourceMap], edits: &[Splice]) {
        self.conceal();
        if self.leaf_order.is_empty() || self.leaf_source_ranges.is_empty() {
            let mut order = Vec::with_capacity(maps.len());
            for (index, map) in maps.iter_mut().enumerate() {
                let id = self.leaf_order.get(index).copied().unwrap_or_else(|| {
                    let id = LeafId(self.next_leaf_id);
                    self.next_leaf_id = self.next_leaf_id.saturating_add(1).max(1);
                    id
                });
                map.leaf_id = id.0;
                order.push(id);
            }
            if self.next_leaf_id == 1 {
                self.next_leaf_id = maps.len() as u64 + 1;
            }
            self.leaf_source_ranges = maps
                .iter()
                .map(|map| map.leaf_source.start.get()..map.leaf_source.end.get())
                .collect();
            self.leaf_texts = Arc::new(maps.iter().map(|map| map.visible_text.clone()).collect());
            self.leaf_order = Arc::new(order);
            return;
        }

        let mut prior_ranges = self.leaf_source_ranges.clone();
        if prior_ranges.len() != self.leaf_order.len() {
            prior_ranges.resize_with(self.leaf_order.len(), || 0..0);
        }
        let mut ordered_edits = edits.to_vec();
        ordered_edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
        let transformed: Vec<_> = prior_ranges
            .iter()
            .map(|range| {
                let start = transform_leaf_boundary(range.start, &ordered_edits);
                let end = transform_leaf_boundary(range.end, &ordered_edits);
                start.min(end)..start.max(end)
            })
            .collect();
        let mut used = vec![false; self.leaf_order.len()];
        let mut order = Vec::with_capacity(maps.len());
        for map in maps.iter_mut() {
            let candidate = transformed
                .iter()
                .enumerate()
                .filter(|(index, _)| !used[*index])
                .filter(|(_, old)| {
                    source_ranges_overlap(
                        old,
                        &(map.leaf_source.start.get()..map.leaf_source.end.get()),
                    )
                })
                .map(|(index, _)| index)
                .min();
            let leaf = if let Some(index) = candidate {
                used[index] = true;
                self.leaf_order[index]
            } else {
                let leaf = LeafId(self.next_leaf_id);
                self.next_leaf_id = self.next_leaf_id.saturating_add(1).max(1);
                leaf
            };
            map.leaf_id = leaf.0;
            order.push(leaf);
        }
        self.leaf_source_ranges = maps
            .iter()
            .map(|map| map.leaf_source.start.get()..map.leaf_source.end.get())
            .collect();
        self.leaf_texts = Arc::new(maps.iter().map(|map| map.visible_text.clone()).collect());
        self.leaf_order = Arc::new(order);
    }

    /// Updates one leaf and shifts source ranges after a validated in-leaf splice.
    /// Use for edits that cannot split or join document leaves.
    pub fn reconcile_simple_leaf_splice(
        &mut self,
        leaf: LeafId,
        splice: &Splice,
        visible_text: String,
    ) -> bool {
        let Some(index) = self.leaf_index(leaf) else {
            return false;
        };
        let Some(source_range) = self.leaf_source_ranges.get(index) else {
            return false;
        };
        if splice.range.start.get() < source_range.start
            || splice.range.end.get() > source_range.end
            || self.leaf_texts.get(index).is_none()
        {
            return false;
        }
        let target_end = source_range.end;
        for (range_index, range) in self.leaf_source_ranges.iter_mut().enumerate() {
            if splice.range.is_empty() && splice.range.start.get() == target_end {
                let delta = splice.insert.len();
                if range_index == index {
                    range.end = range.end.saturating_add(delta);
                } else if range_index > index && range.start >= target_end {
                    range.start = range.start.saturating_add(delta);
                    range.end = range.end.saturating_add(delta);
                }
                continue;
            }
            let start = transform_leaf_boundary(range.start, std::slice::from_ref(splice));
            let end = transform_leaf_boundary(range.end, std::slice::from_ref(splice));
            *range = start.min(end)..start.max(end);
        }
        let texts = Arc::make_mut(&mut self.leaf_texts)
            .get_mut(index)
            .expect("leaf text index validated before range updates");
        *texts = visible_text;
        true
    }

    pub fn visible_text_for_leaf(&self, leaf: LeafId) -> Option<&str> {
        self.leaf_texts
            .get(self.leaf_index(leaf)?)
            .map(String::as_str)
    }

    pub fn selected_text(&self) -> String {
        let anchor_index = self
            .leaf_index(self.selection.anchor.leaf)
            .unwrap_or(usize::MAX);
        let head_index = self
            .leaf_index(self.selection.head.leaf)
            .unwrap_or(usize::MAX);
        let (start, end, start_index, end_index) =
            if (anchor_index, self.selection.anchor.visible_byte.get())
                <= (head_index, self.selection.head.visible_byte.get())
            {
                (
                    self.selection.anchor,
                    self.selection.head,
                    anchor_index,
                    head_index,
                )
            } else {
                (
                    self.selection.head,
                    self.selection.anchor,
                    head_index,
                    anchor_index,
                )
            };
        if start.leaf == end.leaf {
            return self
                .visible_text_for_leaf(start.leaf)
                .and_then(|text| text.get(start.visible_byte.get()..end.visible_byte.get()))
                .map(copy_visible_text)
                .unwrap_or_default();
        }
        let mut selected = String::new();
        let mut first_leaf = true;
        for leaf_ix in start_index..=end_index {
            let Some(text) = self.leaf_texts.get(leaf_ix) else {
                continue;
            };
            if !first_leaf {
                selected.push('\n');
            }
            first_leaf = false;
            let range = if leaf_ix == start_index {
                start.visible_byte.get()..text.len()
            } else if leaf_ix == end_index {
                0..end.visible_byte.get()
            } else {
                0..text.len()
            };
            if let Some(slice) = text.get(range) {
                selected.push_str(slice);
            }
        }
        copy_visible_text(&selected)
    }

    pub fn select_all(&mut self) -> bool {
        let Some(last_text) = self.leaf_texts.last() else {
            return false;
        };
        let (Some(first_leaf), Some(last_leaf)) = (
            self.leaf_at_order(0),
            self.leaf_at_order(self.leaf_texts.len().saturating_sub(1)),
        ) else {
            return false;
        };
        let start = Anchor {
            leaf: first_leaf,
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        let end = Anchor {
            leaf: last_leaf,
            visible_byte: VisibleByte::new(last_text.len()),
            affinity: SourceAffinity::Upstream,
        };
        self.selection = Selection {
            anchor: start,
            head: end,
        };
        self.preferred_x = None;
        self.break_typing_group();
        if let Some(text) = self.visible_text_for_leaf(end.leaf).map(str::to_owned) {
            self.set_input_projection(end.leaf, text);
        }
        true
    }

    pub fn break_typing_group(&mut self) {
        self.typing_group = None;
    }

    pub fn set_selection(&mut self, selection: Selection) {
        self.show_caret();
        self.pending_vertical_move = None;
        self.selection = Selection {
            anchor: self.snap_anchor(selection.anchor),
            head: self.snap_anchor(selection.head),
        };
        self.sync_input_selection();
        self.preferred_x = None;
        self.break_typing_group();
    }

    pub fn set_transaction_selection(&mut self, selection: Selection) {
        self.show_caret();
        self.pending_vertical_move = None;
        self.selection = Selection {
            anchor: self.snap_anchor(selection.anchor),
            head: self.snap_anchor(selection.head),
        };
        self.sync_input_selection();
        self.preferred_x = None;
    }

    fn sync_input_selection(&mut self) {
        let Some(leaf) = self.input_leaf else {
            return;
        };
        let window_end = self.input_origin + self.input_text.len();
        let same_leaf = self.selection.anchor.leaf == leaf && self.selection.head.leaf == leaf;
        if same_leaf {
            self.input_selection = self
                .selection
                .anchor
                .visible_byte
                .get()
                .min(self.selection.head.visible_byte.get())
                .clamp(self.input_origin, window_end)
                - self.input_origin
                ..self
                    .selection
                    .anchor
                    .visible_byte
                    .get()
                    .max(self.selection.head.visible_byte.get())
                    .clamp(self.input_origin, window_end)
                    - self.input_origin;
            self.input_selection_reversed =
                self.selection.anchor.visible_byte.get() > self.selection.head.visible_byte.get();
        } else if self.selection.head.leaf == leaf {
            let cursor = self
                .selection
                .head
                .visible_byte
                .get()
                .clamp(self.input_origin, window_end)
                - self.input_origin;
            self.input_selection = cursor..cursor;
            self.input_selection_reversed = false;
        }
    }

    fn snap_anchor(&self, mut anchor: Anchor) -> Anchor {
        if let Some(text) = self.visible_text_for_leaf(anchor.leaf) {
            anchor.visible_byte = VisibleByte::new(snap_grapheme_boundary(
                text,
                anchor.visible_byte.get(),
                anchor.affinity,
            ));
        }
        anchor
    }

    pub fn set_input_projection(&mut self, leaf: LeafId, text: String) {
        self.show_caret();
        self.pending_vertical_move = None;
        if self.composition.is_some() {
            return;
        }
        if self.selection.anchor.leaf == leaf {
            self.selection.anchor.visible_byte = VisibleByte::new(snap_grapheme_boundary(
                &text,
                self.selection.anchor.visible_byte.get(),
                self.selection.anchor.affinity,
            ));
        }
        if self.selection.head.leaf == leaf {
            self.selection.head.visible_byte = VisibleByte::new(snap_grapheme_boundary(
                &text,
                self.selection.head.visible_byte.get(),
                self.selection.head.affinity,
            ));
        }
        let cursor = self.selection.head.visible_byte.get().min(text.len());
        let same_leaf_selection =
            self.selection.anchor.leaf == leaf && self.selection.head.leaf == leaf;
        let selected_range = if same_leaf_selection {
            self.selection
                .anchor
                .visible_byte
                .get()
                .min(self.selection.head.visible_byte.get())
                ..self
                    .selection
                    .anchor
                    .visible_byte
                    .get()
                    .max(self.selection.head.visible_byte.get())
        } else {
            cursor..cursor
        };
        let (origin, end) = input_window(&text, cursor, selected_range.clone());
        let range = text.get(origin..end).unwrap_or_default();
        let (start, finish) = if same_leaf_selection {
            (
                self.selection
                    .anchor
                    .visible_byte
                    .get()
                    .min(self.selection.head.visible_byte.get())
                    .clamp(origin, end)
                    - origin,
                self.selection
                    .anchor
                    .visible_byte
                    .get()
                    .max(self.selection.head.visible_byte.get())
                    .clamp(origin, end)
                    - origin,
            )
        } else {
            let cursor = cursor.clamp(origin, end) - origin;
            (cursor, cursor)
        };
        self.input_leaf = Some(leaf);
        self.input_origin = origin;
        self.input_original_text = range.to_owned();
        self.input_text = range.to_owned();
        self.input_selection = start..finish;
        self.input_selection_reversed = same_leaf_selection
            && self.selection.anchor.visible_byte.get() > self.selection.head.visible_byte.get();
    }

    pub fn take_pending_input_commit(&mut self) -> Option<PendingInputCommit> {
        self.pending_input_commit.take()
    }

    pub fn restore_pending_input_commit(&mut self, pending: PendingInputCommit) {
        if self.pending_input_commit.is_none() {
            self.pending_input_commit = Some(pending);
        }
    }

    pub fn has_uncommitted_input(&self) -> bool {
        self.composition.is_some() || self.pending_input_commit.is_some()
    }

    pub fn composition_preview(
        &self,
        leaf: LeafId,
    ) -> Option<(std::ops::Range<usize>, String, std::ops::Range<usize>)> {
        let composition = self.composition.as_ref()?;
        if composition.before.head.leaf != leaf {
            return None;
        }
        let old = self.input_origin + composition.replaced_range.start
            ..self.input_origin + composition.replaced_range.end;
        let preview = old.start..old.start + composition.text.len();
        Some((old, composition.text.clone(), preview))
    }

    fn selection_for_input_range(
        &self,
        range: std::ops::Range<usize>,
        reversed: bool,
    ) -> Selection {
        let leaf = self.input_leaf.unwrap_or(self.selection.head.leaf);
        let anchor_byte = self.input_origin + if reversed { range.end } else { range.start };
        let head_byte = self.input_origin + if reversed { range.start } else { range.end };
        Selection {
            anchor: Anchor {
                leaf,
                visible_byte: VisibleByte::new(anchor_byte),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf,
                visible_byte: VisibleByte::new(head_byte),
                affinity: SourceAffinity::Upstream,
            },
        }
    }

    pub fn begin_selection_drag(&mut self, anchor: Anchor) {
        self.show_caret();
        self.pending_vertical_move = None;
        self.set_selection(Selection {
            anchor,
            head: anchor,
        });
        self.drag_anchor = Some(self.selection.anchor);
        self.drag_position = None;
        self.stop_drag_autoscroll();
    }

    pub fn extend_selection_drag(&mut self, head: Anchor) {
        self.show_caret();
        if let Some(anchor) = self.drag_anchor {
            self.selection = Selection {
                anchor,
                head: self.snap_anchor(head),
            };
            self.preferred_x = None;
            if let Some(text) = self
                .visible_text_for_leaf(self.selection.head.leaf)
                .map(str::to_owned)
            {
                self.set_input_projection(self.selection.head.leaf, text);
            }
        }
    }

    pub fn end_selection_drag(&mut self) {
        self.drag_anchor = None;
        self.drag_position = None;
        self.stop_drag_autoscroll();
    }

    pub fn is_selection_dragging(&self) -> bool {
        self.drag_anchor.is_some()
    }

    pub fn update_drag_position(&mut self, position: Point<Pixels>) -> bool {
        if !self.is_selection_dragging() {
            return false;
        }
        self.drag_position = Some(position);
        true
    }

    pub fn start_drag_autoscroll(&mut self) -> Option<u64> {
        if !self.is_selection_dragging()
            || self.drag_position.is_none()
            || self.drag_autoscroll_active
        {
            return None;
        }
        self.drag_autoscroll_epoch = self.drag_autoscroll_epoch.wrapping_add(1);
        self.drag_autoscroll_active = true;
        Some(self.drag_autoscroll_epoch)
    }

    pub fn stop_drag_autoscroll(&mut self) {
        self.drag_autoscroll_active = false;
        self.drag_autoscroll_epoch = self.drag_autoscroll_epoch.wrapping_add(1);
    }

    pub fn drag_autoscroll_position(&self, epoch: u64) -> Option<Point<Pixels>> {
        (self.is_selection_dragging()
            && self.drag_autoscroll_active
            && self.drag_autoscroll_epoch == epoch)
            .then_some(self.drag_position)
            .flatten()
    }

    pub fn move_horizontal(&mut self, visible_text: &str, forward: bool, extend: bool) -> bool {
        self.show_caret();
        if self.composition.is_some() {
            return false;
        }
        let current = self.selection.head;
        let Some(current_index) = self
            .leaf_index(current.leaf)
            .or_else(|| self.leaf_texts.is_empty().then_some(0))
        else {
            return false;
        };
        let current_text = self
            .leaf_texts
            .get(current_index)
            .map(String::as_str)
            .unwrap_or(visible_text);
        let key = |anchor: Anchor| {
            (
                self.leaf_index(anchor.leaf).unwrap_or(usize::MAX),
                anchor.visible_byte.get(),
            )
        };
        let (low, high) = if key(self.selection.anchor) <= key(current) {
            (self.selection.anchor, current)
        } else {
            (current, self.selection.anchor)
        };
        let (target_leaf, target_byte) = if low != high && !extend {
            let target = if forward { high } else { low };
            (target.leaf, target.visible_byte.get())
        } else {
            let cursor = current.visible_byte.get().min(current_text.len());
            let local = if forward {
                current_text
                    .grapheme_indices(true)
                    .map(|(start, grapheme)| start + grapheme.len())
                    .find(|end| *end > cursor)
                    .map(|byte| (current.leaf, byte))
            } else {
                current_text
                    .grapheme_indices(true)
                    .map(|(start, _)| start)
                    .take_while(|start| *start < cursor)
                    .last()
                    .map(|byte| (current.leaf, byte))
            };
            local.unwrap_or_else(|| {
                let next_index = if forward {
                    current_index + 1
                } else {
                    current_index.saturating_sub(1)
                };
                self.leaf_texts
                    .get(next_index)
                    .map(|text| {
                        (
                            self.leaf_at_order(next_index).unwrap_or(current.leaf),
                            if forward { 0 } else { text.len() },
                        )
                    })
                    .unwrap_or((current.leaf, cursor))
            })
        };
        let head = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_byte),
            affinity: if forward {
                SourceAffinity::Downstream
            } else {
                SourceAffinity::Upstream
            },
            ..self.selection.head
        };
        self.selection = if extend {
            Selection {
                anchor: self.selection.anchor,
                head,
            }
        } else {
            Selection { anchor: head, head }
        };
        let target_text = self
            .leaf_texts
            .get(self.leaf_index(target_leaf).unwrap_or(usize::MAX))
            .cloned()
            .unwrap_or_else(|| visible_text.to_owned());
        self.set_input_projection(target_leaf, target_text);
        self.preferred_x = None;
        self.break_typing_group();
        true
    }

    pub fn move_vertical(&mut self, down: bool, extend: bool) -> bool {
        self.show_caret();
        self.pending_vertical_move = None;
        if self.composition.is_some() {
            return false;
        }
        let current = self.selection.head;
        let Some(current_position) =
            self.geometry
                .caret_position(current.leaf, current.visible_byte.get(), self.revision)
        else {
            return false;
        };
        let Some(line_height) = self.geometry.line_height(current.leaf, self.revision) else {
            return false;
        };
        let preferred_x = self.preferred_x.map(gpui::px).unwrap_or(current_position.x);
        let target_y = if down {
            current_position.y + line_height
        } else {
            current_position.y - line_height
        };
        let Some((target_leaf, target_byte, _)) = self.geometry.vertical_hit_test(
            gpui::point(preferred_x, target_y),
            current_position.y,
            down,
            self.revision,
        ) else {
            return false;
        };
        let Some(target_position) =
            self.geometry
                .caret_position(target_leaf, target_byte, self.revision)
        else {
            return false;
        };
        if !self.geometry.position_is_visible(target_position) {
            return false;
        }
        let head = Anchor {
            leaf: target_leaf,
            visible_byte: VisibleByte::new(target_byte),
            affinity: if down {
                SourceAffinity::Downstream
            } else {
                SourceAffinity::Upstream
            },
        };
        self.selection = if extend {
            Selection {
                anchor: self.selection.anchor,
                head,
            }
        } else {
            Selection { anchor: head, head }
        };
        let target_text = self
            .leaf_texts
            .get(self.leaf_index(target_leaf).unwrap_or(usize::MAX))
            .cloned()
            .unwrap_or_default();
        self.set_input_projection(target_leaf, target_text);
        self.preferred_x = Some(f32::from(preferred_x));
        self.break_typing_group();
        true
    }

    pub fn queue_vertical_move(
        &mut self,
        down: bool,
        extend: bool,
    ) -> Option<(LeafId, Option<usize>)> {
        if self.composition.is_some() {
            return None;
        }
        let current = self.selection.head;
        let current_index = self.leaf_index(current.leaf)?;
        let target_index = if down {
            current_index.checked_add(1)
        } else {
            current_index.checked_sub(1)
        };
        let preferred_x = self.preferred_x.or_else(|| {
            self.geometry
                .caret_position(current.leaf, current.visible_byte.get(), self.revision)
                .map(|position| f32::from(position.x))
        })?;
        let current_position = self.geometry.caret_position(
            current.leaf,
            current.visible_byte.get(),
            self.revision,
        )?;
        let line_height = self.geometry.line_height(current.leaf, self.revision)?;
        let target_y = if down {
            current_position.y + line_height
        } else {
            current_position.y - line_height
        };
        let visible_target = self.geometry.vertical_hit_test(
            gpui::point(gpui::px(preferred_x), target_y),
            current_position.y,
            down,
            self.revision,
        );
        let offscreen_target = visible_target.and_then(|(leaf, byte, position)| {
            (!self.geometry.position_is_visible(position)).then_some((leaf, byte))
        });
        let adjacent_leaf = target_index.and_then(|index| self.leaf_order.get(index).copied());
        let (target_leaf, target_byte) = pending_vertical_target(offscreen_target, adjacent_leaf)?;
        self.pending_vertical_move = Some(PendingVerticalMove {
            target_leaf,
            target_byte,
            preferred_x,
            down,
            extend,
        });
        Some((target_leaf, target_byte))
    }

    pub fn resolve_pending_vertical_move(&mut self) -> Option<LeafId> {
        let pending = self.pending_vertical_move?;
        let visible_byte = if let Some(byte) = pending.target_byte {
            let position =
                self.geometry
                    .caret_position(pending.target_leaf, byte, self.revision)?;
            self.geometry
                .position_is_visible(position)
                .then_some(byte)?
        } else {
            self.geometry.line_hit_at_x(
                pending.target_leaf,
                gpui::px(pending.preferred_x),
                !pending.down,
                self.revision,
            )?
        };
        self.pending_vertical_move = None;
        let head = Anchor {
            leaf: pending.target_leaf,
            visible_byte: VisibleByte::new(visible_byte),
            affinity: if pending.down {
                SourceAffinity::Downstream
            } else {
                SourceAffinity::Upstream
            },
        };
        self.selection = if pending.extend {
            Selection {
                anchor: self.selection.anchor,
                head,
            }
        } else {
            Selection { anchor: head, head }
        };
        if let Some(text) = self
            .visible_text_for_leaf(pending.target_leaf)
            .map(str::to_owned)
        {
            self.set_input_projection(pending.target_leaf, text);
        }
        self.preferred_x = Some(pending.preferred_x);
        self.break_typing_group();
        Some(pending.target_leaf)
    }

    pub fn move_line_edge(&mut self, to_end: bool, extend: bool) -> bool {
        self.show_caret();
        if self.composition.is_some() {
            return false;
        }
        let current = self.selection.head;
        let Some(target_byte) = self.geometry.line_edge_hit(
            current.leaf,
            current.visible_byte.get(),
            to_end,
            self.revision,
        ) else {
            return false;
        };
        let head = Anchor {
            visible_byte: VisibleByte::new(target_byte),
            affinity: if to_end {
                SourceAffinity::Upstream
            } else {
                SourceAffinity::Downstream
            },
            ..current
        };
        self.selection = if extend {
            Selection {
                anchor: self.selection.anchor,
                head,
            }
        } else {
            Selection { anchor: head, head }
        };
        if let Some(text) = self.visible_text_for_leaf(current.leaf).map(str::to_owned) {
            self.set_input_projection(current.leaf, text);
        }
        self.preferred_x = None;
        self.break_typing_group();
        true
    }

    pub fn prepare_delete(&mut self, visible_text: &str, forward: bool, by_word: bool) -> bool {
        if self.selection.anchor.leaf != self.selection.head.leaf {
            return false;
        }
        let anchor = self
            .selection
            .anchor
            .visible_byte
            .get()
            .min(visible_text.len());
        let head = self
            .selection
            .head
            .visible_byte
            .get()
            .min(visible_text.len());
        if anchor != head {
            return true;
        }
        let (start, end) = if by_word {
            word_delete_range(visible_text, head, forward)
        } else if forward {
            let end = visible_text
                .grapheme_indices(true)
                .map(|(start, grapheme)| start + grapheme.len())
                .find(|end| *end > head)
                .unwrap_or(head);
            (head, end)
        } else {
            let start = visible_text
                .grapheme_indices(true)
                .map(|(start, _)| start)
                .take_while(|start| *start < head)
                .last()
                .unwrap_or(head);
            (start, head)
        };
        if start == end {
            return false;
        }
        let leaf = self.selection.head.leaf;
        self.selection = Selection {
            anchor: Anchor {
                leaf,
                visible_byte: VisibleByte::new(start),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf,
                visible_byte: VisibleByte::new(end),
                affinity: SourceAffinity::Upstream,
            },
        };
        self.input_selection =
            start.saturating_sub(self.input_origin)..end.saturating_sub(self.input_origin);
        self.input_selection_reversed = false;
        self.break_typing_group();
        true
    }

    pub fn apply(
        &mut self,
        source: &mut String,
        transaction: EditorTransaction,
        timestamp_ms: u64,
    ) -> Result<bool, EditorError> {
        self.show_caret();
        self.pending_vertical_move = None;
        if self.composition.is_some() && transaction.kind != EditKind::Composition {
            return Err(EditorError::CompositionActive);
        }
        if transaction.base_revision != self.revision || transaction.before != self.selection {
            return Err(EditorError::StaleSelection);
        }
        let next_revision = if transaction.edits.is_empty() {
            self.revision
        } else {
            self.revision
                .checked_add(1)
                .ok_or(EditorError::Source(EditError::RevisionOverflow))?
        };
        let inverse =
            apply_splices_in_place(source, &transaction.edits).map_err(EditorError::Source)?;
        let changed = transaction
            .edits
            .iter()
            .any(|edit| edit.expected != edit.insert);
        if !changed {
            self.selection = transaction.after;
            self.break_typing_group();
            return Ok(false);
        }
        self.revision = next_revision;
        self.selection = transaction.after;
        self.preferred_x = None;

        let mut entry = HistoryEntry {
            forward: transaction.edits,
            inverse,
            before: transaction.before,
            after: transaction.after,
            kind: transaction.kind,
            style_key: transaction.style_key,
            timestamp_ms,
            bytes: 0,
        };
        entry.bytes = entry_cost(&entry);
        self.redo.clear();
        if !self.try_extend_typing_group(&mut entry, timestamp_ms) {
            self.undo.push(entry);
        }
        self.trim_history();
        if transaction.kind != EditKind::Typing {
            self.break_typing_group();
        }
        Ok(true)
    }

    /// Resolve current single-leaf selection into lossless Markdown source splices.
    pub fn replace_visible_selection(
        &mut self,
        source: &mut String,
        map: &InlineSourceMap,
        leaf: LeafId,
        insert: &str,
        kind: EditKind,
        timestamp_ms: u64,
        validated_edits: Option<(&[Splice], Option<usize>)>,
    ) -> Result<bool, EditorError> {
        if leaf.0 == 0 || self.selection.anchor.leaf != leaf || self.selection.head.leaf != leaf {
            return Err(EditorError::StaleSelection);
        }
        let (visible, affinity) = if self.selection.anchor.visible_byte.get()
            <= self.selection.head.visible_byte.get()
        {
            (
                self.selection.anchor.visible_byte.get()..self.selection.head.visible_byte.get(),
                self.selection.anchor.affinity,
            )
        } else {
            (
                self.selection.head.visible_byte.get()..self.selection.anchor.visible_byte.get(),
                self.selection.head.affinity,
            )
        };
        let edits = if let Some((edits, _)) = validated_edits {
            edits.to_vec()
        } else {
            crate::typeset::markdown::mapped_source_splices(
                source,
                map,
                visible.clone(),
                insert,
                affinity,
            )
            .map_err(EditorError::Mapped)?
        };
        let style_key = if kind == EditKind::Typing {
            insertion_style_key(map, visible.start, affinity)
        } else {
            Vec::new()
        };
        let after_byte = validated_edits
            .and_then(|(_, after)| after)
            .unwrap_or(visible.start + insert.len());
        let after_anchor = Anchor {
            leaf,
            visible_byte: VisibleByte::new(after_byte),
            affinity: SourceAffinity::Downstream,
        };
        let transaction = EditorTransaction {
            base_revision: self.revision,
            edits,
            before: self.selection,
            after: Selection {
                anchor: after_anchor,
                head: after_anchor,
            },
            kind,
            style_key,
        };
        if kind == EditKind::Composition {
            if self.composition.is_none() {
                self.begin_composition()?;
            }
            self.update_composition(insert.to_owned())?;
            self.commit_composition(source, transaction, timestamp_ms)
        } else {
            self.apply(source, transaction, timestamp_ms)
        }
    }

    fn try_extend_typing_group(&mut self, next: &mut HistoryEntry, timestamp_ms: u64) -> bool {
        if next.kind != EditKind::Typing || next.forward.len() != 1 {
            return false;
        }
        let next_splice = &next.forward[0];
        if !next_splice.range.is_empty() || !next_splice.expected.is_empty() {
            return false;
        }
        let Some((start, mut inserted, style, previous_ms)) = self.typing_group.take() else {
            if !next_splice.insert.is_empty() {
                self.typing_group = Some((
                    next_splice.range.start.get(),
                    next_splice.insert.clone(),
                    next.style_key.clone(),
                    timestamp_ms,
                ));
            }
            return false;
        };
        let eligible = timestamp_ms.saturating_sub(previous_ms) <= TYPING_GROUP_IDLE_MS
            && style == next.style_key
            && next_splice.range.start.get() == start + inserted.len()
            && !next_splice.insert.is_empty();
        if !eligible {
            if !next_splice.insert.is_empty() {
                self.typing_group = Some((
                    next_splice.range.start.get(),
                    next_splice.insert.clone(),
                    next.style_key.clone(),
                    timestamp_ms,
                ));
            }
            return false;
        }

        inserted.push_str(&next_splice.insert);
        if let Some(previous) = self.undo.last_mut() {
            if previous.kind == EditKind::Typing
                && previous.style_key == style
                && previous.forward.len() == 1
                && previous.forward[0].range.start.get() == start
                && previous.forward[0].expected.is_empty()
            {
                self.history_bytes = self.history_bytes.saturating_sub(previous.bytes);
                previous.forward[0].insert = inserted.clone();
                previous.inverse = vec![Splice {
                    range: graphite_core::document_edits::source_range(
                        start..start + inserted.len(),
                    ),
                    expected: inserted.clone(),
                    insert: String::new(),
                }];
                previous.after = next.after;
                previous.timestamp_ms = timestamp_ms;
                previous.bytes = entry_cost(previous);
                self.history_bytes += previous.bytes;
                self.typing_group = Some((start, inserted, style, timestamp_ms));
                return true;
            }
        }
        if !next_splice.insert.is_empty() {
            self.typing_group = Some((
                next_splice.range.start.get(),
                next_splice.insert.clone(),
                next.style_key.clone(),
                timestamp_ms,
            ));
        }
        false
    }

    pub fn undo(&mut self, source: &mut String) -> Result<bool, EditorError> {
        self.show_caret();
        self.pending_vertical_move = None;
        self.break_typing_group();
        if self.composition.is_some() {
            return Err(EditorError::CompositionActive);
        }
        let Some(entry) = self.undo.last().cloned() else {
            return Ok(false);
        };
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(EditorError::Source(EditError::RevisionOverflow))?;
        let result = self.apply_history_splices(source, &entry.inverse)?;
        self.undo.pop();
        *source = result.content;
        self.revision = revision;
        self.selection = entry.before;
        self.redo.push(HistoryEntry {
            forward: result.inverse,
            inverse: entry.inverse,
            before: entry.before,
            after: entry.after,
            kind: entry.kind,
            style_key: entry.style_key,
            timestamp_ms: 0,
            bytes: entry.bytes,
        });
        self.trim_history();
        Ok(true)
    }

    pub fn redo(&mut self, source: &mut String) -> Result<bool, EditorError> {
        self.show_caret();
        self.pending_vertical_move = None;
        self.break_typing_group();
        if self.composition.is_some() {
            return Err(EditorError::CompositionActive);
        }
        let Some(entry) = self.redo.last().cloned() else {
            return Ok(false);
        };
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(EditorError::Source(EditError::RevisionOverflow))?;
        let result = self.apply_history_splices(source, &entry.forward)?;
        self.redo.pop();
        *source = result.content;
        self.revision = revision;
        self.selection = entry.after;
        self.undo.push(HistoryEntry {
            forward: entry.forward,
            inverse: result.inverse,
            before: entry.before,
            after: entry.after,
            kind: entry.kind,
            style_key: entry.style_key,
            timestamp_ms: 0,
            bytes: entry.bytes,
        });
        self.trim_history();
        Ok(true)
    }

    fn apply_history_splices(
        &self,
        source: &str,
        edits: &[Splice],
    ) -> Result<AppliedEdits, EditorError> {
        graphite_core::document_edits::apply_splices(source, edits).map_err(EditorError::Source)
    }

    pub fn begin_composition(&mut self) -> Result<(), EditorError> {
        let range = self.input_selection.start.min(self.input_selection.end)
            ..self.input_selection.start.max(self.input_selection.end);
        self.begin_composition_for_range(range)
    }

    fn begin_composition_for_range(
        &mut self,
        range: std::ops::Range<usize>,
    ) -> Result<(), EditorError> {
        self.pending_vertical_move = None;
        if self.composition.is_some() {
            return Err(EditorError::CompositionActive);
        }
        self.break_typing_group();
        let replaced_range = snap_grapheme_range(&self.input_text, range);
        self.input_selection = replaced_range.clone();
        self.composition = Some(Composition {
            text: String::new(),
            before: self.selection,
            replaced_range,
        });
        Ok(())
    }

    pub fn update_composition(&mut self, text: String) -> Result<(), EditorError> {
        self.show_caret();
        let Some(composition) = &mut self.composition else {
            return Err(EditorError::NoComposition);
        };
        composition.text = text;
        Ok(())
    }

    pub fn cancel_composition(&mut self) -> Result<(), EditorError> {
        self.show_caret();
        let Some(composition) = self.composition.take() else {
            return Err(EditorError::NoComposition);
        };
        self.selection = composition.before;
        self.input_text.clone_from(&self.input_original_text);
        self.input_selection = composition.replaced_range.clone();
        self.input_marked_range = None;
        Ok(())
    }

    pub fn commit_composition(
        &mut self,
        source: &mut String,
        mut transaction: EditorTransaction,
        timestamp_ms: u64,
    ) -> Result<bool, EditorError> {
        self.show_caret();
        if self.composition.is_none() {
            return Err(EditorError::NoComposition);
        }
        transaction.kind = EditKind::Composition;
        let result = self.apply(source, transaction, timestamp_ms)?;
        self.composition = None;
        Ok(result)
    }

    fn trim_history(&mut self) {
        self.history_bytes = self
            .undo
            .iter()
            .chain(self.redo.iter())
            .map(|entry| entry.bytes)
            .sum();
        while self.history_bytes > self.history_limit {
            if !self.undo.is_empty() {
                self.undo.remove(0);
            } else if !self.redo.is_empty() {
                self.redo.remove(0);
            } else {
                break;
            }
            self.history_bytes = self
                .undo
                .iter()
                .chain(self.redo.iter())
                .map(|entry| entry.bytes)
                .sum();
        }
    }
}

impl Focusable for InkEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle
            .clone()
            .expect("InkEditor focus handle initialized when tab opens")
    }
}

impl EntityInputHandler for InkEditor {
    fn text_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = platform_range_to_visible_bytes(&self.input_text, range_utf16);
        *adjusted_range = Some(visible_range_to_platform_units(
            &self.input_text,
            range.clone(),
        ));
        self.input_text.get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: visible_range_to_platform_units(&self.input_text, self.input_selection.clone()),
            reversed: self.input_selection_reversed,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.input_marked_range
            .clone()
            .map(|range| visible_range_to_platform_units(&self.input_text, range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_caret();
        let Some(composition) = self.composition.take() else {
            self.input_marked_range = None;
            cx.notify();
            return;
        };
        self.selection = composition.before;
        self.input_text.clone_from(&self.input_original_text);
        self.input_selection = composition.replaced_range.clone();
        self.input_selection_reversed = false;
        self.input_marked_range = None;
        self.pending_input_commit = Some(PendingInputCommit {
            leaf: composition.before.head.leaf,
            selection: composition.before,
            text: composition.text,
            kind: EditKind::Composition,
        });
        if let Some(focus) = self.focus_handle.as_ref() {
            window.notify_text_input_changed(focus);
            window.notify_text_selection_changed(focus);
        }
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<std::ops::Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_caret();
        let range = range_utf16
            .map(|range| platform_range_to_visible_bytes(&self.input_text, range))
            .or_else(|| self.input_marked_range.clone())
            .unwrap_or_else(|| self.input_selection.clone());
        let range = snap_grapheme_range(&self.input_text, range);
        if self.composition.is_some() {
            let Some(composition) = &mut self.composition else {
                return;
            };
            let start = composition.replaced_range.start;
            let mut preview = self.input_original_text.clone();
            if let Some(target) = preview.get(composition.replaced_range.clone()) {
                let _ = target;
                preview.replace_range(composition.replaced_range.clone(), text);
            } else {
                return;
            }
            self.input_text = preview;
            composition.text = text.to_owned();
            self.input_marked_range = (!text.is_empty()).then_some(start..start + text.len());
            let caret = start + text.len();
            self.input_selection = caret..caret;
            if let Some(focus) = self.focus_handle.as_ref() {
                window.notify_text_input_changed(focus);
                window.notify_text_selection_changed(focus);
            }
            cx.notify();
            return;
        }
        if self.input_text.get(range.clone()).is_none() {
            return;
        }
        let target_selection = if self.selection.anchor.leaf != self.selection.head.leaf {
            self.selection
        } else {
            self.selection_for_input_range(range.clone(), self.input_selection_reversed)
        };
        self.input_text.replace_range(range.clone(), text);
        let caret = range.start + text.len();
        self.input_selection = caret..caret;
        self.input_selection_reversed = false;
        self.pending_input_commit = Some(PendingInputCommit {
            leaf: self.input_leaf.unwrap_or(target_selection.head.leaf),
            selection: target_selection,
            text: text.to_owned(),
            kind: if text.contains(['\n', '\r']) {
                EditKind::Structural
            } else {
                EditKind::Typing
            },
        });
        if let Some(focus) = self.focus_handle.as_ref() {
            window.notify_text_input_changed(focus);
            window.notify_text_selection_changed(focus);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<std::ops::Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_caret();
        if self.input_leaf.is_none() {
            return;
        }
        let range = if let Some(composition) = &self.composition {
            composition.replaced_range.clone()
        } else {
            let range = range_utf16
                .map(|range| platform_range_to_visible_bytes(&self.input_text, range))
                .or_else(|| self.input_marked_range.clone())
                .unwrap_or_else(|| self.input_selection.clone());
            let range = snap_grapheme_range(&self.input_text, range);
            if self.begin_composition_for_range(range.clone()).is_err() {
                return;
            }
            range
        };
        if let Some(composition) = &mut self.composition {
            composition.text = new_text.to_owned();
        }
        let mut preview = self.input_original_text.clone();
        let Some(_) = preview.get(range.clone()) else {
            return;
        };
        preview.replace_range(range.clone(), new_text);
        self.input_text = preview;
        let marked_end = range.start + new_text.len();
        self.input_marked_range = (!new_text.is_empty()).then_some(range.start..marked_end);
        if let Some(selected_utf16) = new_selected_range_utf16 {
            let selected = snap_grapheme_range(
                new_text,
                platform_range_to_visible_bytes(new_text, selected_utf16),
            );
            self.input_selection = range.start + selected.start..range.start + selected.end;
        } else {
            self.input_selection = marked_end..marked_end;
        }
        self.input_selection_reversed = false;
        if let Some(focus) = self.focus_handle.as_ref() {
            window.notify_text_input_changed(focus);
            window.notify_text_selection_changed(focus);
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let leaf = self.input_leaf?;
        let range = platform_range_to_visible_bytes(&self.input_text, range_utf16);
        self.geometry
            .caret_bounds(leaf, self.input_origin + range.start, self.revision)
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let Some(leaf) = self.input_leaf else {
            return Vec::new();
        };
        let range = platform_range_to_visible_bytes(&self.input_text, range_utf16);
        self.geometry.selection_bounds(
            leaf,
            self.input_origin + range.start..self.input_origin + range.end,
            self.revision,
        )
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let (leaf, byte) = self.geometry.hit_test(point, self.revision)?;
        if self.input_leaf != Some(leaf)
            || byte < self.input_origin
            || byte > self.input_origin + self.input_text.len()
        {
            return None;
        }
        Some(
            visible_range_to_platform_units(
                &self.input_text,
                byte - self.input_origin..byte - self.input_origin,
            )
            .start,
        )
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_caret();
        self.input_selection = snap_grapheme_range(
            &self.input_text,
            platform_range_to_visible_bytes(&self.input_text, range_utf16),
        );
        self.input_selection_reversed = false;
        if let Some(leaf) = self.input_leaf {
            let selection = self.selection_for_input_range(self.input_selection.clone(), false);
            self.selection = selection;
            self.selection.head.leaf = leaf;
        }
        if let Some(focus) = self.focus_handle.as_ref() {
            window.notify_text_selection_changed(focus);
        }
        cx.notify();
    }
}

fn entry_cost(entry: &HistoryEntry) -> usize {
    entry
        .forward
        .iter()
        .chain(entry.inverse.iter())
        .map(|edit| edit.expected.len() + edit.insert.len())
        .sum::<usize>()
        + std::mem::size_of::<Selection>() * 2
}

fn input_window(
    text: &str,
    cursor: usize,
    _selected_range: std::ops::Range<usize>,
) -> (usize, usize) {
    if text.len() <= INPUT_SURROUNDING_BYTES {
        return (0, text.len());
    }
    let cursor = snap_grapheme_boundary(text, cursor.min(text.len()), SourceAffinity::Downstream);
    let desired_start = cursor.saturating_sub(INPUT_SURROUNDING_BYTES / 2);
    let start = text
        .grapheme_indices(true)
        .take_while(|(index, _)| *index <= desired_start)
        .last()
        .map_or(0, |(index, _)| index);
    let desired_end = start
        .saturating_add(INPUT_SURROUNDING_BYTES)
        .min(text.len());
    let end = text
        .grapheme_indices(true)
        .find_map(|(index, grapheme)| (index + grapheme.len() > desired_end).then_some(index))
        .unwrap_or(text.len());
    let end = if end < cursor {
        text.grapheme_indices(true)
            .find_map(|(index, grapheme)| {
                (index + grapheme.len() >= cursor).then_some(index + grapheme.len())
            })
            .unwrap_or(cursor)
    } else {
        end
    };
    (start, end.max(cursor))
}

fn snap_grapheme_boundary(text: &str, offset: usize, affinity: SourceAffinity) -> usize {
    let offset = offset.min(text.len());
    let mut previous = 0;
    for (start, grapheme) in text.grapheme_indices(true) {
        if offset == start {
            return offset;
        }
        let end = start + grapheme.len();
        if offset == end {
            return offset;
        }
        if offset < end {
            return match affinity {
                SourceAffinity::Upstream => start,
                SourceAffinity::Downstream => end,
            };
        }
        previous = end;
    }
    previous.max(text.len())
}

fn snap_grapheme_range(text: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    if range.is_empty() {
        let caret = snap_grapheme_boundary(text, range.start, SourceAffinity::Downstream);
        caret..caret
    } else {
        snap_grapheme_boundary(text, range.start, SourceAffinity::Upstream)
            ..snap_grapheme_boundary(text, range.end, SourceAffinity::Downstream)
    }
}

pub fn word_range_at(text: &str, offset: usize) -> std::ops::Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let offset = snap_grapheme_boundary(text, offset, SourceAffinity::Downstream);
    if let Some((start, word)) = text.unicode_word_indices().find(|(start, word)| {
        let end = *start + word.trim_end().len();
        *start <= offset && offset <= end
    }) {
        return start..start + word.trim_end().len();
    }
    if let Some((start, word)) = text
        .unicode_word_indices()
        .take_while(|(start, word)| *start + word.len() <= offset)
        .last()
    {
        if start + word.len() == offset || offset == text.len() {
            return start..start + word.len();
        }
    }
    text.grapheme_indices(true)
        .find(|(start, grapheme)| *start <= offset && offset < *start + grapheme.len())
        .map(|(start, grapheme)| start..start + grapheme.len())
        .or_else(|| {
            text.grapheme_indices(true)
                .last()
                .map(|(start, grapheme)| start..start + grapheme.len())
        })
        .unwrap_or(0..text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_autoscroll_has_one_live_epoch_and_stops_on_release() {
        let anchor = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        let position = gpui::point(gpui::px(12.0), gpui::px(24.0));
        let mut editor = InkEditor::new("test");
        editor.begin_selection_drag(anchor);
        assert!(editor.update_drag_position(position));

        let first_epoch = editor.start_drag_autoscroll().expect("starts scrolling");
        assert_eq!(editor.start_drag_autoscroll(), None);
        assert_eq!(editor.drag_autoscroll_position(first_epoch), Some(position));

        editor.stop_drag_autoscroll();
        assert_eq!(editor.drag_autoscroll_position(first_epoch), None);
        let second_epoch = editor.start_drag_autoscroll().expect("restarts scrolling");
        assert_ne!(first_epoch, second_epoch);

        editor.end_selection_drag();
        assert_eq!(editor.drag_autoscroll_position(second_epoch), None);
    }

    #[test]
    fn leaf_identity_survives_split_join_and_source_shifts() {
        let source = "alpha\n\nbeta";
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(source, "test.md");
        let mut editor = InkEditor::new("test");
        let mut maps = mapped.inline_source_maps;
        editor.reconcile_leaf_maps(&mut maps, &[]);
        let alpha = maps[0].leaf_id;
        let beta = maps[1].leaf_id;

        let split = Splice {
            range: graphite_core::document_edits::source_range(2..2),
            expected: String::new(),
            insert: "\n\n".to_owned(),
        };
        let split_source = graphite_core::document_edits::apply_splices(source, &[split.clone()])
            .expect("split splice applies")
            .content;
        let mut split_maps =
            crate::typeset::markdown::parse_markdown_to_document_mapped(&split_source, "test.md")
                .inline_source_maps;
        editor.reconcile_leaf_maps(&mut split_maps, &[split]);
        assert_eq!(split_maps[0].leaf_id, alpha);
        assert_eq!(split_maps[2].leaf_id, beta);
        let new_leaf = split_maps[1].leaf_id;
        assert_ne!(new_leaf, alpha);
        assert_ne!(new_leaf, beta);

        let join = Splice {
            range: graphite_core::document_edits::source_range(2..4),
            expected: "\n\n".to_owned(),
            insert: String::new(),
        };
        let joined_source =
            graphite_core::document_edits::apply_splices(&split_source, &[join.clone()])
                .expect("join splice applies")
                .content;
        let mut joined_maps =
            crate::typeset::markdown::parse_markdown_to_document_mapped(&joined_source, "test.md")
                .inline_source_maps;
        editor.reconcile_leaf_maps(&mut joined_maps, &[join]);
        assert_eq!(joined_maps[0].leaf_id, alpha);
        assert_eq!(joined_maps[1].leaf_id, beta);
    }

    fn selection(offset: usize) -> Selection {
        let anchor = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(offset),
            affinity: SourceAffinity::Downstream,
        };
        Selection {
            anchor,
            head: anchor,
        }
    }

    #[test]
    fn accessibility_snapshot_reports_utf8_text_and_selected_range() {
        let leaf = LeafId(1);
        let mut editor = InkEditor::new("tab");
        editor.selection = Selection {
            anchor: Anchor {
                leaf,
                visible_byte: VisibleByte::new(1),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf,
                visible_byte: VisibleByte::new(5),
                affinity: SourceAffinity::Downstream,
            },
        };
        editor.set_input_projection(leaf, "a🧪bc".into());

        assert_eq!(
            editor.accessibility_text_selection(),
            ("a🧪bc".into(), 1..5)
        );
    }

    #[test]
    fn caret_blink_epoch_rejects_stale_timers_and_restores_visibility() {
        let mut editor = InkEditor::new("tab");
        let first = editor.start_caret_blink().expect("timer starts");
        assert!(editor.caret_visible());
        assert!(editor.toggle_caret_blink(first));
        assert!(!editor.caret_visible());

        editor.stop_caret_blink();
        let second = editor.start_caret_blink().expect("new timer starts");
        assert!(!editor.toggle_caret_blink(first));
        assert!(editor.caret_visible());
        assert!(editor.toggle_caret_blink(second));
        assert!(!editor.caret_visible());

        editor.set_selection(selection(0));
        assert!(editor.caret_visible());
    }

    fn typing(
        editor: &InkEditor,
        position: usize,
        insert: &str,
        before: Selection,
        after: Selection,
    ) -> EditorTransaction {
        EditorTransaction {
            base_revision: editor.revision,
            edits: vec![Splice {
                range: graphite_core::document_edits::source_range(position..position),
                expected: String::new(),
                insert: insert.to_owned(),
            }],
            before,
            after,
            kind: EditKind::Typing,
            style_key: vec![InlineMark::Strong],
        }
    }

    #[test]
    fn groups_adjacent_same_style_typing_and_keeps_one_undo_entry() {
        let mut editor = InkEditor::new("tab");
        let mut source = String::new();
        let s0 = selection(0);
        let s1 = selection(1);
        let s2 = selection(2);
        let s3 = selection(3);
        editor.set_selection(s0);
        editor
            .apply(&mut source, typing(&editor, 0, "a", s0, s1), 0)
            .unwrap();
        editor
            .apply(&mut source, typing(&editor, 1, "b", s1, s2), 100)
            .unwrap();
        editor
            .apply(&mut source, typing(&editor, 2, "c", s2, s3), 200)
            .unwrap();
        assert_eq!(source, "abc");
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "");
        assert_eq!(editor.selection, s0);
        assert!(editor.redo(&mut source).unwrap());
        assert_eq!(source, "abc");
        assert_eq!(editor.selection, s3);
    }

    #[test]
    fn typing_group_style_follows_format_boundary_affinity() {
        let mapped =
            crate::typeset::markdown::parse_markdown_to_document_mapped("a **b** c", "t.md");
        let map = &mapped.inline_source_maps[0];
        assert_eq!(map.visible_text, "a b c");
        assert_eq!(
            insertion_style_key(map, 2, SourceAffinity::Downstream),
            vec![InlineMark::Strong]
        );
        assert_eq!(
            insertion_style_key(map, 3, SourceAffinity::Upstream),
            vec![InlineMark::Strong]
        );
        assert!(insertion_style_key(map, 2, SourceAffinity::Upstream).is_empty());
        assert!(insertion_style_key(map, 3, SourceAffinity::Downstream).is_empty());
    }

    #[test]
    fn reload_reset_discards_old_history_and_restarts_leaf_identity() {
        let mut editor = InkEditor::new("tab");
        let mut source = String::new();
        let before = selection(0);
        let after = selection(1);
        editor.set_selection(before);
        editor
            .apply(&mut source, typing(&editor, 0, "x", before, after), 0)
            .unwrap();
        let previous_revision = editor.revision;

        editor.reset_after_reload();

        assert_eq!(editor.revision, previous_revision + 1);
        assert_eq!(editor.selection.anchor.leaf, LeafId(1));
        assert_eq!(editor.history_bytes(), 0);
        assert!(editor.undo.is_empty());
        assert!(editor.redo.is_empty());
        assert!(editor.leaf_order.is_empty());
    }

    #[test]
    fn paragraph_split_undo_redo_restores_formatted_source_and_leaf_caret() {
        let mut editor = InkEditor::new("tab");
        let mut source = "**Hello world**".to_owned();
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(&source, "t.md");
        let (split, _) = crate::typeset::markdown::mapped_split_splice(
            &source,
            &mapped.inline_source_maps[0],
            5,
            "\n\n",
            SourceAffinity::Downstream,
        )
        .unwrap();
        let before = selection(5);
        let after = Selection {
            anchor: Anchor {
                leaf: LeafId(2),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf: LeafId(2),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
        };
        editor.set_selection(before);
        let transaction = EditorTransaction {
            base_revision: editor.revision,
            edits: vec![split],
            before,
            after,
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        assert!(editor.apply(&mut source, transaction, 1).unwrap());
        assert_eq!(source, "**Hello**\n\n**world**");
        assert_eq!(editor.selection, after);
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "**Hello world**");
        assert_eq!(editor.selection, before);
        assert!(editor.redo(&mut source).unwrap());
        assert_eq!(source, "**Hello**\n\n**world**");
        assert_eq!(editor.selection, after);
    }

    #[test]
    fn paragraph_join_undo_redo_restores_the_original_boundary() {
        let mut editor = InkEditor::new("tab");
        let mut source = "First\n\nSecond".to_owned();
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(&source, "t.md");
        let splice = crate::typeset::markdown::mapped_paragraph_join_splice(
            &source,
            &mapped.inline_source_maps[0],
            &mapped.inline_source_maps[1],
        )
        .unwrap();
        let before = Selection {
            anchor: Anchor {
                leaf: LeafId(2),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf: LeafId(2),
                visible_byte: VisibleByte::new(0),
                affinity: SourceAffinity::Downstream,
            },
        };
        let after = selection("First ".len());
        editor.set_selection(before);
        let transaction = EditorTransaction {
            base_revision: 0,
            edits: vec![splice],
            before,
            after,
            kind: EditKind::Structural,
            style_key: Vec::new(),
        };
        assert!(editor.apply(&mut source, transaction, 1).unwrap());
        assert_eq!(source, "First\nSecond");
        assert_eq!(editor.selection, after);
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "First\n\nSecond");
        assert_eq!(editor.selection, before);
        assert!(editor.redo(&mut source).unwrap());
        assert_eq!(source, "First\nSecond");
        assert_eq!(editor.selection, after);
    }

    #[test]
    fn composition_commits_once_and_cancel_restores_selection() {
        let mut editor = InkEditor::new("tab");
        let before = selection(0);
        editor.set_selection(before);
        editor.begin_composition().unwrap();
        editor.update_composition("あ".into()).unwrap();
        let mut source = String::new();
        let transaction = EditorTransaction {
            base_revision: 0,
            edits: vec![Splice {
                range: graphite_core::document_edits::source_range(0..0),
                expected: String::new(),
                insert: "あ".into(),
            }],
            before,
            after: selection("あ".len()),
            kind: EditKind::Typing,
            style_key: Vec::new(),
        };
        editor
            .commit_composition(&mut source, transaction, 100)
            .unwrap();
        assert_eq!(source, "あ");
        assert!(editor.undo(&mut source).unwrap());
        assert!(source.is_empty());
        assert_eq!(editor.selection, before);

        editor.begin_composition().unwrap();
        editor.update_composition("partial".into()).unwrap();
        editor.cancel_composition().unwrap();
        assert_eq!(editor.selection, before);
        assert!(source.is_empty());
    }

    #[test]
    fn input_projection_is_bounded_and_maps_utf8_origin_back_to_leaf_offsets() {
        let text = format!("{}👩‍👩‍👧‍👧{}", "a".repeat(6000), "b".repeat(6000));
        let cursor = "a".repeat(6000).len() + "👩‍👩‍👧‍👧".len();
        let mut editor = InkEditor::new("tab");
        let anchor = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(cursor),
            affinity: SourceAffinity::Downstream,
        };
        editor.set_selection(Selection {
            anchor,
            head: anchor,
        });
        editor.set_input_projection(LeafId(1), text.clone());

        assert!(editor.input_text.len() <= INPUT_SURROUNDING_BYTES + 8);
        assert!(text.is_char_boundary(editor.input_origin));
        assert!(
            editor
                .input_text
                .is_char_boundary(cursor - editor.input_origin)
        );
        let local = cursor - editor.input_origin;
        assert_eq!(
            editor
                .selection_for_input_range(local..local, false)
                .head
                .visible_byte
                .get(),
            cursor
        );

        editor.begin_composition().unwrap();
        editor.update_composition("界".into()).unwrap();
        let (replaced, _, preview) = editor.composition_preview(LeafId(1)).unwrap();
        assert_eq!(replaced, cursor..cursor);
        assert_eq!(preview, cursor..cursor + "界".len());
    }

    #[test]
    fn oversized_input_selection_does_not_expand_the_surrounding_window() {
        let text = format!("{}👨‍👩‍👧‍👦{}", "a".repeat(12_000), "b".repeat(12_000));
        let cursor = 12_000;
        let (start, end) = input_window(&text, cursor, 0..text.len());

        assert!(end - start <= INPUT_SURROUNDING_BYTES + "👨‍👩‍👧‍👦".len());
        assert!(start <= cursor && cursor <= end);
        assert!(text.is_char_boundary(start));
        assert!(text.is_char_boundary(end));
    }

    #[test]
    fn caret_affinity_snaps_inside_combining_graphemes() {
        let text = "e\u{301}x";
        assert_eq!(snap_grapheme_boundary(text, 1, SourceAffinity::Upstream), 0);
        assert_eq!(
            snap_grapheme_boundary(text, 1, SourceAffinity::Downstream),
            3
        );
        assert_eq!(snap_grapheme_range(text, 1..1), 3..3);

        let mut editor = InkEditor::new("tab");
        editor.set_leaf_texts(Arc::new(vec![text.to_owned()]));
        let anchor = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(1),
            affinity: SourceAffinity::Downstream,
        };
        editor.set_selection(Selection {
            anchor,
            head: anchor,
        });
        assert_eq!(editor.selection.head.visible_byte.get(), 3);
    }

    #[test]
    fn composition_range_is_snapped_before_preview_and_commit_state() {
        let mut editor = InkEditor::new("tab");
        let caret = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        editor.set_selection(Selection {
            anchor: caret,
            head: caret,
        });
        editor.set_input_projection(LeafId(1), "e\u{301}x".into());

        editor.begin_composition_for_range(1..1).unwrap();
        editor.update_composition("界".into()).unwrap();

        let (replaced, _, preview) = editor.composition_preview(LeafId(1)).unwrap();
        assert_eq!(replaced, 3..3);
        assert_eq!(preview, 3..3 + "界".len());
        assert_eq!(editor.composition.as_ref().unwrap().replaced_range, 3..3);
    }

    #[test]
    fn simple_leaf_splice_updates_visible_text_and_following_source_ranges() {
        let source = "first\n\nA **bold** Z\n\nlast";
        let mut mapped =
            crate::typeset::markdown::parse_markdown_to_document_mapped(source, "t.md");
        let target_index = 1;
        let target = &mapped.inline_source_maps[target_index];
        let splice = crate::typeset::markdown::mapped_source_splices(
            source,
            target,
            3..3,
            "x",
            SourceAffinity::Downstream,
        )
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
        let leaf = LeafId(2);
        let mut editor = InkEditor::new("tab");
        editor.reconcile_leaf_maps(&mut mapped.inline_source_maps, &[]);
        let before_later = mapped.inline_source_maps[2].leaf_source.clone();
        assert!(editor.reconcile_simple_leaf_splice(leaf, &splice, "A boxld Z".to_owned(),));
        assert_eq!(editor.visible_text_for_leaf(leaf), Some("A boxld Z"));
        let delta = splice.insert.len() as isize - splice.expected.len() as isize;
        assert_eq!(
            editor.leaf_source_ranges[2],
            before_later.start.get().saturating_add_signed(delta)
                ..before_later.end.get().saturating_add_signed(delta)
        );
    }

    #[test]
    fn appending_at_leaf_end_grows_leaf_and_shifts_following_leaf() {
        let source = "left\n\nright";
        let mut mapped =
            crate::typeset::markdown::parse_markdown_to_document_mapped(source, "t.md");
        let first = mapped.inline_source_maps[0].clone();
        let second_start = mapped.inline_source_maps[1].leaf_source.start.get();
        let splice = crate::typeset::markdown::mapped_source_splices(
            source,
            &first,
            first.visible_text.len()..first.visible_text.len(),
            "!",
            SourceAffinity::Downstream,
        )
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
        let mut editor = InkEditor::new("tab");
        editor.reconcile_leaf_maps(&mut mapped.inline_source_maps, &[]);

        assert!(editor.reconcile_simple_leaf_splice(
            LeafId(first.leaf_id),
            &splice,
            "left!".to_owned(),
        ));

        assert_eq!(
            editor.leaf_source_ranges[0].end,
            first.leaf_source.end.get() + 1
        );
        assert_eq!(editor.leaf_source_ranges[1].start, second_start + 1);
    }

    #[test]
    fn word_deletion_respects_whitespace_unicode_and_selections() {
        for (text, forward, expected) in [
            ("one two", false, "two"),
            ("one two   ", false, "two   "),
            ("one café", false, "café"),
            ("one don't", false, "don't"),
            ("one word!", false, "!"),
            ("one 👩‍💻", false, "👩‍💻"),
            ("   two more", true, "   two"),
        ] {
            let (start, end) =
                word_delete_range(text, if forward { 0 } else { text.len() }, forward);
            assert_eq!(&text[start..end], expected);
        }
        let mut editor = InkEditor::new("tab");
        editor.selection = Selection {
            anchor: selection(1).head,
            head: selection(4).head,
        };
        let selected = editor.selection;
        assert!(editor.prepare_delete("one two", false, true));
        assert_eq!(editor.selection, selected);
    }

    #[test]
    fn word_selection_uses_unicode_words_and_graphemes() {
        assert_eq!(word_range_at("one two", 1), 0..3);
        assert_eq!(word_range_at("one two", 3), 0..3);
        assert_eq!(word_range_at("one two", 4), 4..7);
        assert_eq!(word_range_at("e\u{301}x", 1), 0..4);
        let family = "👨‍👩‍👧‍👦";
        assert_eq!(word_range_at(family, 2), 0..family.len());
    }

    #[test]
    fn select_all_and_copy_export_only_visible_leaf_text() {
        let mut editor = InkEditor::new("tab");
        editor.set_leaf_texts(Arc::new(vec![
            "Heading".to_owned(),
            "visible text".to_owned(),
            "End".to_owned(),
        ]));
        assert!(editor.select_all());
        assert_eq!(editor.selected_text(), "Heading\nvisible text\nEnd");

        editor.set_selection(Selection {
            anchor: Anchor {
                leaf: LeafId(3),
                visible_byte: VisibleByte::new(2),
                affinity: SourceAffinity::Upstream,
            },
            head: Anchor {
                leaf: LeafId(1),
                visible_byte: VisibleByte::new(2),
                affinity: SourceAffinity::Downstream,
            },
        });
        assert_eq!(editor.selected_text(), "ading\nvisible text\nEn");

        let projection = "before \u{fffc} after".to_owned();
        editor.set_leaf_texts(Arc::new(vec![projection.clone()]));
        let start = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        let end = Anchor {
            visible_byte: VisibleByte::new(projection.len()),
            ..start
        };
        editor.set_selection(Selection {
            anchor: start,
            head: end,
        });
        assert_eq!(editor.selected_text(), "before  after");
    }

    #[test]
    fn mapped_replacement_commits_source_patch_and_undo_restores_exact_markdown() {
        let mut source = "A **bold** Z".to_owned();
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(&source, "t.md");
        let map = &mapped.inline_source_maps[0];
        let leaf = LeafId(1);
        let mut editor = InkEditor::new("tab");
        let before = Selection {
            anchor: Anchor {
                leaf,
                visible_byte: VisibleByte::new(3),
                affinity: SourceAffinity::Downstream,
            },
            head: Anchor {
                leaf,
                visible_byte: VisibleByte::new(5),
                affinity: SourceAffinity::Upstream,
            },
        };
        editor.set_selection(before);
        editor
            .replace_visible_selection(&mut source, map, leaf, "xy", EditKind::Typing, 1, None)
            .unwrap();
        assert_eq!(source, "A **bxyd** Z");
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "A **bold** Z");
        assert_eq!(editor.selection, before);
    }

    #[test]
    fn leaf_identity_survives_source_offset_changes_in_prior_blocks() {
        let before =
            crate::typeset::markdown::parse_markdown_to_document_mapped("one\n\ntwo", "t.md");
        let after = crate::typeset::markdown::parse_markdown_to_document_mapped(
            "a longer first paragraph\n\ntwo",
            "t.md",
        );
        let before_second = leaf_id_for_source_range(
            &before.inline_source_maps,
            &before.inline_source_maps[1].leaf_source_range(),
        );
        let after_second = leaf_id_for_source_range(
            &after.inline_source_maps,
            &after.inline_source_maps[1].leaf_source_range(),
        );

        assert_eq!(before_second, Some(LeafId(2)));
        assert_eq!(after_second, before_second);
        assert_ne!(
            before.inline_source_maps[1].leaf_source.start.get(),
            after.inline_source_maps[1].leaf_source.start.get()
        );
    }

    #[test]
    fn horizontal_navigation_moves_by_extended_grapheme() {
        let text = "a👨‍👩‍👧‍👦e\u{301}z";
        let mut editor = InkEditor::new("tab");
        editor.set_selection(selection(0));
        assert!(editor.move_horizontal(text, true, false));
        assert_eq!(editor.selection.head.visible_byte.get(), 1);
        assert!(editor.move_horizontal(text, true, false));
        let family_end = "a👨‍👩‍👧‍👦".len();
        assert_eq!(editor.selection.head.visible_byte.get(), family_end);
        assert!(editor.move_horizontal(text, true, false));
        let accent_end = "a👨‍👩‍👧‍👦e\u{301}".len();
        assert_eq!(editor.selection.head.visible_byte.get(), accent_end);
        assert!(editor.move_horizontal(text, false, false));
        assert_eq!(editor.selection.head.visible_byte.get(), family_end);
    }

    #[test]
    fn horizontal_navigation_crosses_leaf_boundaries_by_grapheme() {
        let mut editor = InkEditor::new("tab");
        editor.set_leaf_texts(Arc::new(vec!["ab".into(), "e\u{301}x".into()]));
        editor.set_selection(selection(2));
        assert!(editor.move_horizontal("ab", true, false));
        assert_eq!(editor.selection.head.leaf, LeafId(2));
        assert_eq!(editor.selection.head.visible_byte.get(), 0);
        assert_eq!(editor.input_text, "e\u{301}x");
        assert!(editor.move_horizontal("e\u{301}x", true, false));
        assert_eq!(editor.selection.head.visible_byte.get(), "e\u{301}".len());
        assert!(editor.move_horizontal("e\u{301}x", false, false));
        assert_eq!(editor.selection.head.leaf, LeafId(2));
        assert_eq!(editor.selection.head.visible_byte.get(), 0);
        assert!(editor.move_horizontal("e\u{301}x", false, false));
        assert_eq!(editor.selection.head.leaf, LeafId(1));
        assert_eq!(editor.selection.head.visible_byte.get(), 2);

        editor.set_selection(selection(1));
        assert!(editor.move_horizontal("ab", true, true));
        assert!(editor.move_horizontal("ab", true, true));
        assert_eq!(editor.selection.anchor.leaf, LeafId(1));
        assert_eq!(editor.selection.anchor.visible_byte.get(), 1);
        assert_eq!(editor.selection.head.leaf, LeafId(2));
        assert_eq!(editor.selection.head.visible_byte.get(), 0);
    }

    #[test]
    fn backspace_applies_a_mapped_deletion_and_undo_restores_formatting() {
        let mut source = "A **b🙂ld** Z".to_owned();
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(&source, "t.mdx");
        let mut editor = InkEditor::new("tab");
        editor.set_selection(selection("A b🙂".len()));
        let map = &mapped.inline_source_maps[0];
        assert!(editor.prepare_delete(&map.visible_text, false, false));
        assert!(
            editor
                .replace_visible_selection(
                    &mut source,
                    map,
                    LeafId(1),
                    "",
                    EditKind::Typing,
                    1,
                    None
                )
                .unwrap()
        );
        assert_eq!(source, "A **bld** Z");
        assert_eq!(editor.selection.head.visible_byte.get(), 3);
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "A **b🙂ld** Z");
    }

    #[test]
    fn backspace_and_delete_select_whole_graphemes() {
        let text = "a👨‍👩‍👧‍👦e\u{301}z";
        let mut editor = InkEditor::new("tab");
        let family_end = "a👨‍👩‍👧‍👦".len();
        editor.set_selection(selection(family_end));
        assert!(editor.prepare_delete(text, false, false));
        assert_eq!(editor.selection.anchor.visible_byte.get(), 1);
        assert_eq!(editor.selection.head.visible_byte.get(), family_end);

        let accent_end = "a👨‍👩‍👧‍👦e\u{301}".len();
        editor.set_selection(selection(accent_end));
        assert!(editor.prepare_delete(text, true, false));
        assert_eq!(editor.selection.anchor.visible_byte.get(), accent_end);
        assert_eq!(editor.selection.head.visible_byte.get(), accent_end + 1);
    }

    #[test]
    fn offscreen_vertical_target_keeps_its_exact_byte_before_adjacent_leaf_fallback() {
        assert_eq!(
            pending_vertical_target(Some((LeafId(2), 17)), Some(LeafId(3))),
            Some((LeafId(2), Some(17)))
        );
        assert_eq!(
            pending_vertical_target(None, Some(LeafId(3))),
            Some((LeafId(3), None))
        );
        assert_eq!(pending_vertical_target(None, None), None);
    }

    #[test]
    fn explicit_selection_cancels_a_pending_vertical_reveal() {
        let mut editor = InkEditor::new("tab");
        editor.pending_vertical_move = Some(PendingVerticalMove {
            target_leaf: LeafId(2),
            target_byte: Some(4),
            preferred_x: 28.0,
            down: true,
            extend: false,
        });
        editor.set_selection(selection(0));
        assert_eq!(editor.pending_vertical_move, None);
    }

    #[test]
    fn checkbox_toggle_shares_ordered_history_with_dirty_text_edits() {
        let mut editor = InkEditor::new("tab");
        let mut source = "- [ ] task".to_owned();
        let before = selection(0);
        editor.set_selection(before);
        let text_edit = EditorTransaction {
            base_revision: editor.revision,
            edits: vec![Splice {
                range: graphite_core::document_edits::source_range(6..7),
                expected: "t".into(),
                insert: "T".into(),
            }],
            before,
            after: before,
            kind: EditKind::Typing,
            style_key: Vec::new(),
        };
        assert!(editor.apply(&mut source, text_edit, 1).unwrap());

        let checkbox_edit = EditorTransaction {
            base_revision: editor.revision,
            edits: vec![Splice {
                range: graphite_core::document_edits::source_range(3..4),
                expected: " ".into(),
                insert: "x".into(),
            }],
            before,
            after: before,
            kind: EditKind::Checkbox,
            style_key: Vec::new(),
        };
        assert!(editor.apply(&mut source, checkbox_edit, 2).unwrap());
        assert_eq!(source, "- [x] Task");

        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "- [ ] Task");
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, "- [ ] task");
        assert!(editor.redo(&mut source).unwrap());
        assert_eq!(source, "- [ ] Task");
        assert!(editor.redo(&mut source).unwrap());
        assert_eq!(source, "- [x] Task");
    }

    #[test]
    fn history_byte_limit_bounds_redo_entries_too() {
        let mut editor = InkEditor::new("tab");
        let mut source = String::new();
        let before = selection(0);
        editor.set_selection(before);
        editor
            .apply(
                &mut source,
                typing(&editor, 0, "long", before, selection(4)),
                0,
            )
            .unwrap();
        assert!(editor.undo(&mut source).unwrap());
        editor.set_history_limit(1);
        assert!(editor.history_bytes() <= 1);
        assert!(!editor.redo(&mut source).unwrap());
    }
}
