use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Element, ElementId, ElementInputHandler, Entity,
    FocusHandle, GlobalElementId, InspectorElementId, InteractiveElement, IntoElement, LayoutId,
    ListState, MouseButton, Pixels, Point, StatefulInteractiveElement, Styled, StyledText, Window,
    div, fill, hsla, point, px, size,
};
use pulldown_cmark::{Event, Parser};

use crate::typeset::document_model::{Block, Inline, InlineSourceMap, SourceAffinity, VisibleByte};
use crate::typeset::editor::{Anchor, InkEditor, LeafId, word_range_at};
use crate::typeset::markdown::{markdown_options, parse_markdown_to_document};
use crate::ui::text_input::TextInput;
use graphite_core::document_edits::{Splice, apply_splices};

gpui::actions!(typeset, [CommitProseEdit]);

#[derive(Clone)]
pub struct ProseTarget {
    pub block: Range<usize>,
    pub text: Range<usize>,
    pub visible_range: Range<usize>,
    pub run: usize,
    pub original_text: String,
    pub context: ProseContext,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProseContext {
    Block,
    TableCell,
}

impl ProseContext {
    fn parser_input(self, raw: &str) -> (Cow<'_, str>, usize) {
        match self {
            Self::Block => (Cow::Borrowed(raw), 0),
            Self::TableCell => (Cow::Owned(format!("|{raw}|\n|---|\n")), 1),
        }
    }
}

pub struct ProseDraft {
    pub target: ProseTarget,
    pub input: Entity<TextInput>,
    _subscription: gpui::Subscription,
}

impl ProseDraft {
    pub fn begin<T: 'static>(
        target: ProseTarget,
        cursor: usize,
        on_change: fn(&mut T, &mut Context<T>),
        on_submit: fn(&mut T, &mut Context<T>),
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        Self::begin_with_history(target, cursor, on_change, on_submit, None, window, cx)
    }

    pub fn begin_with_history<T: 'static>(
        target: ProseTarget,
        cursor: usize,
        on_change: fn(&mut T, &mut Context<T>),
        on_submit: fn(&mut T, &mut Context<T>),
        on_history: Option<fn(&mut T, bool, &mut Context<T>)>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let owner = cx.entity().downgrade();
        let history_owner = owner.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "");
            input.set_text(&target.original_text, cx);
            input.select_offset(cursor, false, cx);
            input.on_submit = Some(Box::new(move |_, _, cx| {
                let owner = owner.clone();
                cx.defer(move |cx| {
                    let _ = owner.update(cx, on_submit);
                });
            }));
            if let Some(on_history) = on_history {
                input.on_history = Some(Box::new(move |redo, _, cx| {
                    let owner = history_owner.clone();
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |this, cx| on_history(this, redo, cx));
                    });
                }));
            }
            input
        });
        let focus = input.read(cx).focus_handle.clone();
        window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        let subscription = cx.observe(&input, move |owner, _, cx| on_change(owner, cx));
        Self {
            target,
            input,
            _subscription: subscription,
        }
    }

    pub fn is_changed(&self, cx: &App) -> bool {
        self.target.original_text != self.input.read(cx).text()
    }

    pub fn rewrite(&self, source: &str, cx: &App) -> Option<String> {
        self.target.rewrite(source, self.input.read(cx).text())
    }
}

impl ProseTarget {
    pub fn find(
        source: &str,
        block: Range<usize>,
        context: ProseContext,
        run: usize,
        displayed: &str,
    ) -> Option<Self> {
        let original = source.get(block.clone())?;
        let (_, inlines) = prose_block(original, context)?;
        let runs = prose_runs(&inlines)?;
        let editables = || runs.iter().filter_map(ProseRun::text);
        if *editables().nth(run)? != displayed {
            return None;
        }
        let mut ranges: Vec<Range<usize>> = Vec::new();
        let mut new_run = true;
        let (parser_input, prefix) = context.parser_input(original);
        for (event, mut range) in
            Parser::new_ext(&parser_input, markdown_options()).into_offset_iter()
        {
            if matches!(event, Event::Text(_)) {
                range.start = range.start.checked_sub(prefix)?;
                range.end = range.end.checked_sub(prefix)?;
                original.get(range.clone())?;
                if new_run {
                    if range.start > 0 && original.as_bytes()[range.start - 1] == b'\\' {
                        range.start -= 1;
                    }
                    ranges.push(range);
                } else if let Some(previous) = ranges.last_mut() {
                    previous.end = range.end;
                }
                new_run = false;
            } else {
                new_run = true;
            }
        }
        if ranges.len() != editables().count() {
            return None;
        }
        let range = ranges.get(run)?;
        let text = block.start + range.start..block.start + range.end;
        let mut visible_start = 0;
        let mut text_run = 0;
        for item in &runs {
            match item {
                ProseRun::Text(_) if text_run == run => break,
                ProseRun::Text(value) => {
                    visible_start += value.len();
                    text_run += 1;
                }
                ProseRun::Fixed(bytes) => visible_start += bytes,
            }
        }
        Some(Self {
            block,
            text,
            visible_range: visible_start..visible_start + displayed.len(),
            run,
            original_text: displayed.to_owned(),
            context,
        })
    }

    pub fn find_mapped(
        source: &str,
        block: Range<usize>,
        context: ProseContext,
        run: usize,
        displayed: &str,
        visible: Range<usize>,
        map: &InlineSourceMap,
    ) -> Option<Self> {
        if map.leaf_source_range() != block
            || !map.is_valid_for(source)
            || map.visible_text.get(visible.clone()) != Some(displayed)
        {
            return None;
        }
        let start = map
            .source_at_visible(VisibleByte::new(visible.start), SourceAffinity::Downstream)?
            .get();
        let end = map
            .source_at_visible(VisibleByte::new(visible.end), SourceAffinity::Upstream)?
            .get();
        source.get(start..end)?;
        Some(Self {
            block,
            text: start..end,
            visible_range: visible,
            run,
            original_text: displayed.to_owned(),
            context,
        })
    }

    pub fn visible_run(
        source: &str,
        block: Range<usize>,
        context: ProseContext,
        run: usize,
    ) -> Option<(String, Range<usize>)> {
        let raw = source.get(block.clone())?;
        let (_, inlines) = prose_block(raw, context)?;
        let runs = prose_runs(&inlines)?;
        let mut visible_start = 0;
        let mut text_run = 0;
        for item in runs {
            match item {
                ProseRun::Text(text) if text_run == run => {
                    return Some((text.to_owned(), visible_start..visible_start + text.len()));
                }
                ProseRun::Text(text) => {
                    visible_start += text.len();
                    text_run += 1;
                }
                ProseRun::Fixed(bytes) => visible_start += bytes,
            }
        }
        None
    }

    pub fn rewrite(&self, source: &str, text: &str) -> Option<String> {
        if text.trim().is_empty() || text.contains(['\r', '\n']) {
            return None;
        }
        let original = source.get(self.block.clone())?;
        let local = self.text.start - self.block.start..self.text.end - self.block.start;
        let (kind, mut expected) = prose_block(original, self.context)?;
        let mut run = self.run;
        if !replace_prose_run(&mut expected, &mut run, text) {
            return None;
        }
        let escaped: String = text
            .chars()
            .map(|ch| {
                if ch.is_ascii_punctuation() || ch == ' ' {
                    format!("&#{};", ch as u32)
                } else {
                    ch.to_string()
                }
            })
            .collect();
        // A reference defined elsewhere in the document can turn a bare bracket pair into a link.
        let literal_brackets = if text.contains(['[', ']']) {
            Cow::Owned(text.replace('[', "&#91;").replace(']', "&#93;"))
        } else {
            Cow::Borrowed(text)
        };
        for replacement in [literal_brackets.as_ref(), escaped.as_str()] {
            let candidate = apply_splices(
                original,
                &[Splice {
                    range: graphite_core::document_edits::source_range(local.clone()),
                    expected: original.get(local.clone())?.to_owned(),
                    insert: replacement.to_owned(),
                }],
            )
            .ok()?
            .content;
            if prose_block(&candidate, self.context).is_some_and(|(candidate_kind, actual)| {
                candidate_kind == kind && actual == expected
            }) {
                return apply_splices(
                    source,
                    &[Splice {
                        range: graphite_core::document_edits::source_range(self.text.clone()),
                        expected: source.get(self.text.clone())?.to_owned(),
                        insert: replacement.to_owned(),
                    }],
                )
                .ok()
                .map(|applied| applied.content);
            }
        }
        None
    }
}

#[derive(PartialEq, Eq, Debug)]
enum ProseKind {
    Paragraph,
    TableCell,
    Heading(u8),
    ListItem {
        ordered: bool,
        checked: Option<bool>,
    },
}

fn prose_block(source: &str, context: ProseContext) -> Option<(ProseKind, Vec<Inline>)> {
    let (parser_input, _) = context.parser_input(source);
    let doc = parse_markdown_to_document(&parser_input, "");
    if context == ProseContext::TableCell {
        return match doc.blocks.as_slice() {
            [Block::Table { headers, rows, .. }] if headers.len() == 1 && rows.is_empty() => {
                Some((ProseKind::TableCell, headers[0].inlines.clone()))
            }
            _ => None,
        };
    }
    let (kind, inlines) = match doc.blocks.as_slice() {
        [Block::Paragraph { inlines, .. }] => (ProseKind::Paragraph, inlines),
        [Block::Heading { level, inlines, .. }] => (ProseKind::Heading(*level), inlines),
        [Block::List { ordered, items, .. }] if items.len() == 1 => {
            let item = &items[0];
            (
                ProseKind::ListItem {
                    ordered: *ordered,
                    checked: item.checked,
                },
                &item.inlines,
            )
        }
        _ => return None,
    };
    Some((kind, inlines.clone()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProseRun<T> {
    Text(T),
    Fixed(usize),
}

impl<T> ProseRun<T> {
    pub fn text(&self) -> Option<&T> {
        match self {
            Self::Text(text) => Some(text),
            Self::Fixed(_) => None,
        }
    }
}

impl ProseRun<&str> {
    pub fn into_owned(self) -> ProseRun<String> {
        match self {
            Self::Text(text) => ProseRun::Text(text.to_owned()),
            Self::Fixed(bytes) => ProseRun::Fixed(bytes),
        }
    }
}

pub fn prose_runs(inlines: &[Inline]) -> Option<Vec<ProseRun<&str>>> {
    fn collect<'a>(inlines: &'a [Inline], runs: &mut Vec<ProseRun<&'a str>>) -> Option<()> {
        for inline in inlines {
            match inline {
                Inline::Text(text) => runs.push(ProseRun::Text(text)),
                Inline::Code(code) => runs.push(ProseRun::Fixed(code.len())),
                Inline::SoftBreak | Inline::HardBreak => runs.push(ProseRun::Fixed(1)),
                Inline::Strong(children)
                | Inline::Emphasis(children)
                | Inline::Strikethrough(children)
                | Inline::Link { text: children, .. } => collect(children, runs)?,
                _ => return None,
            }
        }
        Some(())
    }
    let mut runs = Vec::new();
    collect(inlines, &mut runs)?;
    Some(runs)
}

pub fn replace_prose_run(inlines: &mut [Inline], index: &mut usize, replacement: &str) -> bool {
    for inline in inlines {
        match inline {
            Inline::Text(text) => {
                if *index == 0 {
                    *text = replacement.to_owned();
                    return true;
                }
                *index -= 1;
            }
            Inline::Strong(children)
            | Inline::Emphasis(children)
            | Inline::Strikethrough(children)
            | Inline::Link { text: children, .. } => {
                if replace_prose_run(children, index, replacement) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub struct ProseHit {
    pub block: Range<usize>,
    pub context: ProseContext,
    pub run: usize,
    pub cursor: usize,
    pub text: String,
    pub visible: Range<usize>,
    pub inline_source_map: Option<InlineSourceMap>,
}

pub type BeginProseEdit = dyn Fn(ProseHit, &mut Window, &mut App) + Send + Sync;
pub type ProseInteraction = (
    Range<usize>,
    ProseContext,
    Vec<ProseRun<String>>,
    Option<InlineSourceMap>,
    Arc<BeginProseEdit>,
);

/// Uses the reader's styled text for layout and adds only caret and selection paint.
pub struct EditableProse {
    pub styled: StyledText,
    pub visible_text: String,
    pub links: Vec<(Range<usize>, String)>,
    pub open_link: Option<Arc<dyn Fn(String, &mut Window, &mut App) + Send + Sync>>,
    pub on_link_context_menu:
        Option<Arc<dyn Fn(String, Point<Pixels>, &mut Window, &mut App) + Send + Sync>>,
    pub composition_range: Option<Range<usize>>,
    pub input: Option<(Range<usize>, Entity<TextInput>)>,
    pub begin: Option<ProseInteraction>,
    pub editor: Option<(Entity<InkEditor>, LeafId, u64, Range<usize>)>,
}

/// Single platform input registration for the visible Markdown workspace.
pub struct InkInputSurface {
    editor: Entity<InkEditor>,
    revision: u64,
    list_state: ListState,
    child: AnyElement,
}

pub fn ink_input_surface(
    editor: Entity<InkEditor>,
    revision: u64,
    list_state: ListState,
    focus_handle: Option<FocusHandle>,
    accessibility: (String, Range<usize>),
) -> InkInputSurface {
    let child = if let Some(focus_handle) = focus_handle {
        let (text, selection) = accessibility;
        div()
            .size_full()
            .id(ElementId::named_usize("markdown-editor", 0))
            .track_focus(&focus_handle)
            .role(accesskit::Role::TextInput)
            .aria_label("Markdown editor")
            .a11y_synthetic_children(move |builder| {
                let mut run = accesskit::Node::new(accesskit::Role::TextRun);
                run.set_value(text.clone());
                run.set_character_lengths(
                    text.chars()
                        .map(|character| character.len_utf8() as u8)
                        .collect::<Vec<_>>(),
                );
                let run_id = builder.synthetic_node_id("markdown-text");
                if builder.push_child(run_id, run) {
                    builder
                        .parent_node()
                        .set_text_selection(accesskit::TextSelection {
                            anchor: accesskit::TextPosition {
                                node: run_id,
                                character_index: selection.start,
                            },
                            focus: accesskit::TextPosition {
                                node: run_id,
                                character_index: selection.end,
                            },
                        });
                }
            })
            .into_any_element()
    } else {
        div().size_full().into_any_element()
    };
    InkInputSurface {
        editor,
        revision,
        list_state,
        child,
    }
}

fn drag_scroll_delta(y: Pixels, viewport: Bounds<Pixels>) -> Pixels {
    let edge_band = px(28.0);
    let max_step = 32.0;
    let from_top = f32::from(viewport.top() + edge_band - y);
    if from_top > 0.0 {
        return px(-from_top.min(max_step));
    }
    let from_bottom = f32::from(y - (viewport.bottom() - edge_band));
    if from_bottom > 0.0 {
        return px(from_bottom.min(max_step));
    }
    px(0.0)
}

fn fragment_local_offset(local: usize, visible_range: &Range<usize>) -> usize {
    visible_range.start + local.min(visible_range.len())
}

fn fragment_owns_caret(
    visible_range: &Range<usize>,
    caret: usize,
    affinity: SourceAffinity,
    leaf_len: usize,
) -> bool {
    if caret < visible_range.start || caret > visible_range.end {
        return false;
    }
    if caret == visible_range.start && caret > 0 && affinity == SourceAffinity::Upstream {
        return false;
    }
    if caret == visible_range.end && caret < leaf_len && affinity == SourceAffinity::Downstream {
        return false;
    }
    true
}

fn caret_is_blinkable(selection: crate::typeset::editor::Selection, focused: bool) -> bool {
    focused
        && selection.anchor.leaf == selection.head.leaf
        && selection.anchor.visible_byte == selection.head.visible_byte
}

pub fn replace_visible_range_inlines(
    inlines: &mut [Inline],
    range: Range<usize>,
    replacement: &str,
) -> bool {
    fn visit(
        inlines: &mut [Inline],
        range: &Range<usize>,
        replacement: &str,
        offset: &mut usize,
    ) -> bool {
        for inline in inlines {
            let edited = match inline {
                Inline::Text(text) | Inline::Code(text) | Inline::MathInline(text) => {
                    let start = *offset;
                    let end = start + text.len();
                    if range.start >= start
                        && range.end <= end
                        && text.is_char_boundary(range.start - start)
                        && text.is_char_boundary(range.end - start)
                    {
                        text.replace_range(range.start - start..range.end - start, replacement);
                        return true;
                    }
                    *offset = end;
                    false
                }
                Inline::Emphasis(children)
                | Inline::Strong(children)
                | Inline::Strikethrough(children) => visit(children, range, replacement, offset),
                Inline::Link { text, .. } => visit(text, range, replacement, offset),
                Inline::Image { alt, .. } => {
                    let len = if alt.is_empty() {
                        "Image unavailable".len()
                    } else {
                        "Image unavailable · ".len() + alt.len()
                    };
                    *offset += len;
                    false
                }
                Inline::FootnoteRef(label) => {
                    *offset += label.len() + 2;
                    false
                }
                Inline::SoftBreak | Inline::HardBreak => {
                    *offset += 1;
                    false
                }
            };
            if edited {
                return true;
            }
        }
        false
    }

    let mut offset = 0;
    visit(inlines, &range, replacement, &mut offset)
}

impl Element for EditableProse {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.styled.request_layout(None, None, window, cx)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled.prepaint(None, None, bounds, state, window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout_state: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        if let Some((editor, leaf, revision, visible_range)) = &self.editor {
            let layout = layout.clone();
            let bounds = bounds.clone();
            let leaf = *leaf;
            let revision = *revision;
            let visible_range = visible_range.clone();
            editor.update(cx, |editor, _| {
                if editor.revision == revision {
                    for (range, href) in &self.links {
                        let base = visible_range.start;
                        editor.geometry.links.push((
                            leaf,
                            base + range.start..base + range.end,
                            href.clone(),
                        ));
                    }
                    editor
                        .geometry
                        .register(leaf, visible_range, bounds, layout, revision);
                }
            });
        }
        if let Some((span, entity)) = &self.input {
            let input = entity.read(cx);
            let focus = input.focus_handle.clone();
            let cursor = span.start + input.cursor_offset();
            let selection = input.selection_utf8();
            if focus.is_focused(window) {
                if !selection.is_empty()
                    && let (Some(start), Some(end)) = (
                        layout.position_for_index(span.start + selection.start),
                        layout.position_for_index(span.start + selection.end),
                    )
                {
                    let line_height = layout.line_height().max(px(1.0));
                    let mut y = start.y;
                    while y <= end.y {
                        let left = if y == start.y { start.x } else { bounds.left() };
                        let right = if y + line_height > end.y {
                            end.x
                        } else {
                            bounds.right()
                        };
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(left, y),
                                size: size((right - left).max(px(1.0)), line_height),
                            },
                            hsla(0.98, 0.55, 0.5, 0.30),
                        ));
                        y += line_height;
                    }
                }
            }
            self.styled
                .paint(None, None, bounds, layout_state, prepaint, window, cx);
            if focus.is_focused(window)
                && let Some(position) = layout.position_for_index(cursor)
            {
                window.paint_quad(fill(
                    Bounds {
                        origin: position,
                        size: size(px(1.0), layout.line_height()),
                    },
                    hsla(0.0, 0.0, 1.0, 1.0),
                ));
            }
        } else {
            if let Some((editor, leaf, revision, visible_range)) = &self.editor {
                if let Some(range) = &self.composition_range {
                    if let (Some(start), Some(end)) = (
                        layout.position_for_index(range.start),
                        layout.position_for_index(range.end),
                    ) {
                        let underline_y = start.y + layout.line_height() - px(2.0);
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(start.x.min(end.x), underline_y),
                                size: size((end.x - start.x).abs().max(px(1.0)), px(1.0)),
                            },
                            hsla(0.62, 0.8, 0.7, 0.95),
                        ));
                    }
                } else {
                    let selection = editor.read(cx).selection;
                    let editor_state = editor.read(cx);
                    let leaf_order = editor_state.leaf_index(*leaf).unwrap_or(usize::MAX);
                    let selection_order = |anchor: Anchor| {
                        (
                            editor_state.leaf_index(anchor.leaf).unwrap_or(usize::MAX),
                            anchor.visible_byte.get(),
                        )
                    };
                    let (low, high) =
                        if selection_order(selection.anchor) <= selection_order(selection.head) {
                            (selection.anchor, selection.head)
                        } else {
                            (selection.head, selection.anchor)
                        };
                    let start = if low.leaf == *leaf {
                        Some(low.visible_byte.get())
                    } else if editor_state.leaf_index(low.leaf).unwrap_or(usize::MAX) < leaf_order
                        && leaf_order <= editor_state.leaf_index(high.leaf).unwrap_or(usize::MAX)
                    {
                        Some(visible_range.start)
                    } else {
                        None
                    };
                    let end = if high.leaf == *leaf {
                        Some(high.visible_byte.get())
                    } else if editor_state.leaf_index(low.leaf).unwrap_or(usize::MAX) <= leaf_order
                        && leaf_order < editor_state.leaf_index(high.leaf).unwrap_or(usize::MAX)
                    {
                        Some(visible_range.end)
                    } else {
                        None
                    };
                    if let (Some(start), Some(end)) = (start, end) {
                        let start = start.clamp(visible_range.start, visible_range.end);
                        let end = end.clamp(visible_range.start, visible_range.end);
                        if start != end
                            && let (Some(first), Some(last)) = (
                                layout.position_for_index(start - visible_range.start),
                                layout.position_for_index(end - visible_range.start),
                            )
                        {
                            let line_height = layout.line_height().max(px(1.0));
                            let mut y = first.y;
                            while y <= last.y {
                                let left = if y == first.y { first.x } else { bounds.left() };
                                let right = if y + line_height > last.y {
                                    last.x
                                } else {
                                    bounds.right()
                                };
                                window.paint_quad(fill(
                                    Bounds {
                                        origin: point(left, y),
                                        size: size((right - left).max(px(1.0)), line_height),
                                    },
                                    hsla(0.98, 0.55, 0.5, 0.30),
                                ));
                                y += line_height;
                            }
                        }
                    }
                }
                let _ = revision;
            }
            self.styled
                .paint(None, None, bounds, layout_state, prepaint, window, cx);
            if let Some((editor, leaf, revision, visible_range)) = &self.editor {
                let selection = editor.read(cx).selection;
                let focused_caret = {
                    let editor_state = editor.read(cx);
                    caret_is_blinkable(
                        selection,
                        editor_state
                            .focus_handle()
                            .is_some_and(|focus| focus.is_focused(window)),
                    ) && editor_state.composition.is_none()
                };
                if focused_caret {
                    let selection = editor.read(cx).selection;
                    if selection.head.leaf == *leaf
                        && editor.read(cx).revision == *revision
                        && let Some(epoch) =
                            editor.update(cx, |editor, _| editor.start_caret_blink())
                    {
                        let weak_editor = editor.downgrade();
                        cx.spawn(async move |cx| {
                            loop {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(530))
                                    .await;
                                let Some(editor) = weak_editor.upgrade() else {
                                    break;
                                };
                                let running = editor.update(cx, |editor, cx| {
                                    let running = editor.toggle_caret_blink(epoch);
                                    if running {
                                        cx.notify();
                                    }
                                    running
                                });
                                if !running {
                                    break;
                                }
                            }
                        })
                        .detach();
                    }
                    let editor_state = editor.read(cx);
                    let leaf_len = editor_state
                        .visible_text_for_leaf(*leaf)
                        .map_or(visible_range.end, str::len);
                    let caret = selection.head.visible_byte.get();
                    if selection.head.leaf == *leaf
                        && editor_state.revision == *revision
                        && editor_state.caret_visible()
                        && fragment_owns_caret(
                            visible_range,
                            caret,
                            selection.head.affinity,
                            leaf_len,
                        )
                        && let Some(position) =
                            layout.position_for_index(caret.saturating_sub(visible_range.start))
                    {
                        window.paint_quad(fill(
                            Bounds {
                                origin: position,
                                size: size(px(1.5), layout.line_height().max(px(1.0))),
                            },
                            hsla(0.62, 0.75, 0.62, 1.0),
                        ));
                    }
                } else {
                    editor.update(cx, |editor, _| editor.stop_caret_blink());
                }
            }
        }

        let input = self.input.clone();
        let begin = self.begin.clone();
        let editor = self.editor.clone();
        let visible_text = self.visible_text.clone();
        let links = self.links.clone();
        let open_link = self.open_link.clone();
        let on_link_context_menu = self.on_link_context_menu.clone();
        window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
            if phase != gpui::DispatchPhase::Bubble || !bounds.contains(&event.position) {
                return;
            }
            if event.button == MouseButton::Right {
                let offset = layout
                    .index_for_position(event.position)
                    .unwrap_or_else(|offset| offset);
                if let (Some((_, destination)), Some(show)) = (
                    links.iter().find(|(range, _)| range.contains(&offset)),
                    &on_link_context_menu,
                ) {
                    show(destination.clone(), event.position, window, cx);
                    cx.stop_propagation();
                }
                return;
            }
            if event.button != MouseButton::Left {
                return;
            }
            let offset = layout
                .index_for_position(event.position)
                .unwrap_or_else(|offset| offset);
            if let Some((span, entity)) = &input {
                let offset = offset.clamp(span.start, span.end) - span.start;
                let focus = entity.read(cx).focus_handle.clone();
                entity.update(cx, |input, cx| {
                    input.select_offset(offset, event.modifiers.shift, cx)
                });
                window.focus(&focus, cx);
            } else if let Some((block, context, runs, inline_source_map, begin)) = &begin {
                let mut end = 0;
                let mut run_index = 0;
                for (index, run) in runs.iter().enumerate() {
                    let start = end;
                    let text = match run {
                        ProseRun::Text(text) => text,
                        ProseRun::Fixed(bytes) => {
                            end += *bytes;
                            if offset < end {
                                break;
                            }
                            continue;
                        }
                    };
                    end += text.len();
                    if offset < end || index + 1 == runs.len() {
                        begin(
                            ProseHit {
                                block: block.clone(),
                                context: *context,
                                run: run_index,
                                cursor: offset.clamp(start, end) - start,
                                text: text.clone(),
                                visible: start..end,
                                inline_source_map: inline_source_map.clone(),
                            },
                            window,
                            cx,
                        );
                        break;
                    }
                    run_index += 1;
                }
            } else if let Some((editor, leaf, _revision, visible_range)) = &editor {
                if event.modifiers.control
                    && let Some((_, destination)) =
                        links.iter().find(|(range, _)| range.contains(&offset))
                    && let Some(open_link) = &open_link
                {
                    open_link(destination.clone(), window, cx);
                    return;
                }
                let local = offset.min(visible_range.len());
                let global = fragment_local_offset(local, visible_range);
                let caret = Anchor {
                    leaf: *leaf,
                    visible_byte: VisibleByte::new(global),
                    affinity: SourceAffinity::Downstream,
                };
                let before = editor.read(cx).selection;
                let selection_range = match event.click_count {
                    2 => word_range_at(&visible_text, global),
                    3.. => 0..visible_text.len(),
                    _ => global..global,
                };
                let (anchor, head) = if selection_range.is_empty() {
                    (
                        if event.modifiers.shift {
                            before.anchor
                        } else {
                            caret
                        },
                        caret,
                    )
                } else {
                    let start = Anchor {
                        leaf: *leaf,
                        visible_byte: VisibleByte::new(selection_range.start),
                        affinity: SourceAffinity::Downstream,
                    };
                    let end = Anchor {
                        leaf: *leaf,
                        visible_byte: VisibleByte::new(selection_range.end),
                        affinity: SourceAffinity::Upstream,
                    };
                    if event.modifiers.shift {
                        let editor_state = editor.read(cx);
                        let before_order = editor_state
                            .leaf_index(before.anchor.leaf)
                            .unwrap_or(usize::MAX);
                        let start_order = editor_state.leaf_index(start.leaf).unwrap_or(usize::MAX);
                        let head = if (before_order, before.anchor.visible_byte.get())
                            <= (start_order, start.visible_byte.get())
                        {
                            end
                        } else {
                            start
                        };
                        (before.anchor, head)
                    } else {
                        (start, end)
                    }
                };
                if let Some(focus) = editor.read(cx).focus_handle() {
                    window.focus(&focus, cx);
                }
                editor.update(cx, |editor, cx| {
                    editor.begin_selection_drag(anchor);
                    editor.extend_selection_drag(head);
                    editor.set_input_projection(*leaf, visible_text.clone());
                    cx.notify();
                });
            }
        });
    }
}

impl Element for InkInputSurface {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.editor.update(cx, |editor, _| {
            if editor.revision == self.revision {
                editor.geometry.set_viewport(bounds);
            }
        });
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let move_editor = self.editor.clone();
        let revision = self.revision;
        let list_state = self.list_state.clone();
        let moved_leaf = move_editor.update(cx, |editor, cx| {
            let moved = editor.resolve_pending_vertical_move();
            if moved.is_some() {
                cx.notify();
            }
            moved
        });
        if moved_leaf.is_some()
            && let Some(focus) = move_editor.read(cx).focus_handle()
        {
            window.notify_text_selection_changed(&focus);
            window.notify_text_input_changed(&focus);
        }
        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _window, cx| {
            if phase != gpui::DispatchPhase::Bubble {
                return;
            }
            let position = event.position;
            let autoscroll_epoch = move_editor.update(cx, |editor, cx| {
                if editor.revision != revision || !editor.is_selection_dragging() {
                    return None;
                }
                editor.update_drag_position(position);
                if let Some((leaf, visible_byte)) =
                    editor.geometry.nearest_hit_test(position, revision)
                {
                    editor.extend_selection_drag(Anchor {
                        leaf,
                        visible_byte: VisibleByte::new(visible_byte),
                        affinity: SourceAffinity::Downstream,
                    });
                    cx.notify();
                }
                if drag_scroll_delta(position.y, bounds) == px(0.0) {
                    editor.stop_drag_autoscroll();
                    None
                } else {
                    editor.start_drag_autoscroll()
                }
            });
            if let Some(epoch) = autoscroll_epoch {
                let scroll_editor = move_editor.clone();
                let scroll_list = list_state.clone();
                cx.spawn(async move |cx| {
                    let executor = cx.background_executor().clone();
                    loop {
                        executor.timer(std::time::Duration::from_millis(16)).await;
                        let delta = scroll_editor.update(cx, |editor, cx| {
                            if editor.revision != revision {
                                editor.stop_drag_autoscroll();
                                return None;
                            }
                            let Some(position) = editor.drag_autoscroll_position(epoch) else {
                                return None;
                            };
                            let delta = drag_scroll_delta(position.y, bounds);
                            if delta == px(0.0) {
                                editor.stop_drag_autoscroll();
                                return None;
                            }
                            if let Some((leaf, visible_byte)) =
                                editor.geometry.nearest_hit_test(position, revision)
                            {
                                editor.extend_selection_drag(Anchor {
                                    leaf,
                                    visible_byte: VisibleByte::new(visible_byte),
                                    affinity: SourceAffinity::Downstream,
                                });
                            }
                            cx.notify();
                            Some(delta)
                        });
                        let Some(delta) = delta else {
                            break;
                        };
                        scroll_list.scroll_by(delta);
                    }
                })
                .detach();
            }
        });
        let up_editor = self.editor.clone();
        window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _window, cx| {
            if phase != gpui::DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            up_editor.update(cx, |editor, cx| {
                if editor.is_selection_dragging() {
                    editor.end_selection_drag();
                    cx.notify();
                }
            });
        });
        if let Some(focus) = self.editor.read(cx).focus_handle()
            && focus.is_focused(window)
            && self.editor.read(cx).revision == self.revision
        {
            window.handle_input(
                &focus,
                ElementInputHandler::new(bounds, self.editor.clone()),
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragment_local_offsets_map_after_atomic_objects() {
        assert_eq!(fragment_local_offset(3, &(10..18)), 13);
        assert_eq!(fragment_local_offset(99, &(10..18)), 18);
    }

    #[test]
    fn caret_affinity_selects_one_fragment_at_formatting_boundaries() {
        assert!(fragment_owns_caret(&(0..2), 2, SourceAffinity::Upstream, 5));
        assert!(!fragment_owns_caret(
            &(0..2),
            2,
            SourceAffinity::Downstream,
            5
        ));
        assert!(!fragment_owns_caret(
            &(2..5),
            2,
            SourceAffinity::Upstream,
            5
        ));
        assert!(fragment_owns_caret(
            &(2..5),
            2,
            SourceAffinity::Downstream,
            5
        ));
        assert!(fragment_owns_caret(
            &(2..5),
            5,
            SourceAffinity::Downstream,
            5
        ));
    }

    #[test]
    fn caret_blink_requires_focus_and_collapsed_selection() {
        let anchor = Anchor {
            leaf: LeafId(1),
            visible_byte: VisibleByte::new(2),
            affinity: SourceAffinity::Downstream,
        };
        let collapsed = crate::typeset::editor::Selection {
            anchor,
            head: anchor,
        };
        assert!(caret_is_blinkable(collapsed, true));
        assert!(!caret_is_blinkable(collapsed, false));

        let extended = crate::typeset::editor::Selection {
            anchor,
            head: Anchor {
                visible_byte: VisibleByte::new(3),
                ..anchor
            },
        };
        assert!(!caret_is_blinkable(extended, true));
    }

    #[test]
    fn drag_autoscroll_is_bounded_and_uses_list_direction() {
        let viewport = Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(300.0), px(100.0)),
        };
        assert_eq!(drag_scroll_delta(px(0.0), viewport), px(-28.0));
        assert_eq!(drag_scroll_delta(px(100.0), viewport), px(28.0));
        assert_eq!(drag_scroll_delta(px(50.0), viewport), px(0.0));
        assert_eq!(drag_scroll_delta(px(-100.0), viewport), px(-32.0));
    }

    #[test]
    fn replaces_heading_text_without_touching_delimiters_or_neighboring_blocks() {
        let source = "# Resume ###\r\n\r\nKeep this.\r\n";
        let range = 0..source.find("\r\n").unwrap();
        let target = ProseTarget::find(source, range, ProseContext::Block, 0, "Resume").unwrap();
        assert_eq!(
            target.rewrite(source, "Résumé").unwrap(),
            "# Résumé ###\r\n\r\nKeep this.\r\n"
        );
    }

    #[test]
    fn writes_markdown_punctuation_as_literal_text_and_can_edit_it_again() {
        let source = "Original\n";
        let target =
            ProseTarget::find(source, 0..source.len(), ProseContext::Block, 0, "Original").unwrap();
        let edited = target.rewrite(source, "*Literal* [Link](url)").unwrap();
        assert_eq!(
            prose_block(&edited, ProseContext::Block),
            Some((
                ProseKind::Paragraph,
                vec![Inline::Text("*Literal* [Link](url)".into())]
            ))
        );
        let target = ProseTarget::find(
            &edited,
            0..edited.len(),
            ProseContext::Block,
            0,
            "*Literal* [Link](url)",
        )
        .unwrap();
        assert_eq!(target.rewrite(&edited, "New").unwrap(), "New\n");
        assert!(target.rewrite(&edited, "").is_none());
    }

    #[test]
    fn rewrites_a_styled_run_without_touching_adjacent_prose_or_its_formatting() {
        let source = "One **bold &amp; _italic_** ~~hidden~~ end.\n\nKeep this.\n";
        let end = source.find("\n\n").unwrap();
        let target = ProseTarget::find(source, 0..end, ProseContext::Block, 2, "italic").unwrap();
        let changed = target.rewrite(source, "nested").unwrap();
        assert_eq!(changed, source.replace("_italic_", "_nested_"));
        let target = ProseTarget::find(source, 0..end, ProseContext::Block, 1, "bold & ").unwrap();
        let changed = target.rewrite(source, "new & ").unwrap();
        assert_eq!(changed, source.replace("bold &amp; ", "new & "));
    }

    #[test]
    fn mapped_target_edits_the_exact_source_run_and_keeps_surrounding_markup() {
        let source = "A **bold** Z";
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(source, "t.md");
        let map = &mapped.inline_source_maps[0];
        let target = ProseTarget::find_mapped(
            source,
            0..source.len(),
            ProseContext::Block,
            1,
            "bold",
            2..6,
            map,
        )
        .unwrap();
        assert_eq!(target.text, 4..8);
        assert_eq!(target.rewrite(source, "fresh").unwrap(), "A **fresh** Z");
    }

    #[test]
    fn mapped_target_keeps_entities_atomic_and_preserves_source_encoding() {
        let source = "A &amp; B";
        let mapped = crate::typeset::markdown::parse_markdown_to_document_mapped(source, "t.md");
        let map = &mapped.inline_source_maps[0];
        let decoded = map
            .segments
            .iter()
            .find(|segment| {
                segment.kind == crate::typeset::document_model::InlineSourceKind::Decoded
            })
            .unwrap();
        assert_eq!(decoded.visible, 2..3);
        assert_eq!(decoded.source.start.get()..decoded.source.end.get(), 2..7);
        let target = ProseTarget::find_mapped(
            source,
            0..source.len(),
            ProseContext::Block,
            0,
            "A & B",
            0..5,
            map,
        )
        .unwrap();
        assert_eq!(target.text, 0..source.len());
        assert_eq!(target.rewrite(source, "A and B").unwrap(), "A and B");
    }

    #[test]
    fn edits_formatted_link_labels_and_preserves_the_destination_and_title() {
        let source = "Read [**this**](guide.md#start \"Guide\") before continuing.\r\n";
        let target =
            ProseTarget::find(source, 0..source.len(), ProseContext::Block, 1, "this").unwrap();
        let edited = target.rewrite(source, "résumé [draft]").unwrap();
        let (_, inlines) = prose_block(&edited, ProseContext::Block).unwrap();
        assert_eq!(
            prose_runs(&inlines).unwrap()[1],
            ProseRun::Text("résumé [draft]")
        );
        assert!(edited.starts_with("Read [**"));
        assert!(edited.ends_with("**](guide.md#start \"Guide\") before continuing.\r\n"));
    }

    #[test]
    fn keeps_typed_brackets_literal_even_when_the_document_defines_that_link() {
        let source = "Original\n\n[guide]: guide.md\n";
        let target = ProseTarget::find(source, 0..8, ProseContext::Block, 0, "Original").unwrap();
        let edited = target.rewrite(source, "See [guide]").unwrap();
        let doc = parse_markdown_to_document(&edited, "test.md");
        let [Block::Paragraph { inlines, .. }] = doc.blocks.as_slice() else {
            panic!("expected one paragraph");
        };
        assert_eq!(inlines, &[Inline::Text("See [guide]".into())]);
        assert!(edited.ends_with("\n\n[guide]: guide.md\n"));
    }

    #[test]
    fn edits_text_across_soft_and_hard_breaks_without_rewriting_the_breaks() {
        let source = "First\r\n**second**  \r\nlast line\r\n";
        let (_, inlines) = prose_block(source, ProseContext::Block).unwrap();
        assert_eq!(
            prose_runs(&inlines).unwrap(),
            [
                ProseRun::Text("First"),
                ProseRun::Fixed(1),
                ProseRun::Text("second"),
                ProseRun::Fixed(1),
                ProseRun::Text("last line"),
            ]
        );
        let target =
            ProseTarget::find(source, 0..source.len(), ProseContext::Block, 2, "last line")
                .unwrap();
        assert_eq!(
            target.rewrite(source, "finished").unwrap(),
            "First\r\n**second**  \r\nfinished\r\n"
        );
    }

    #[test]
    fn edits_the_prose_after_inline_code_without_touching_the_code() {
        let source = "Run ``réglage `--test value`` and finish.";
        let (_, inlines) = prose_block(source, ProseContext::Block).unwrap();
        assert_eq!(
            prose_runs(&inlines).unwrap(),
            [
                ProseRun::Text("Run "),
                ProseRun::Fixed("réglage `--test value".len()),
                ProseRun::Text(" and finish."),
            ]
        );
        let target = ProseTarget::find(
            source,
            0..source.len(),
            ProseContext::Block,
            1,
            " and finish.",
        )
        .unwrap();
        assert_eq!(
            target.rewrite(source, " and continue.").unwrap(),
            source.replace("and finish.", "and continue.")
        );
    }

    #[test]
    fn rewrites_nested_list_text_and_keeps_markers_and_order() {
        let source = "1. [ ] Parent\n   - **Child**\n2. Next\n";
        let doc = parse_markdown_to_document(source, "test.md");
        let [Block::List { items, .. }] = doc.blocks.as_slice() else {
            panic!("expected one list");
        };
        assert_eq!(
            items.iter().map(|item| item.depth).collect::<Vec<_>>(),
            [0, 1, 0]
        );
        let child = ProseTarget::find(
            source,
            items[1].source_range.clone(),
            ProseContext::Block,
            0,
            "Child",
        )
        .unwrap();
        assert_eq!(
            child.rewrite(source, "Nested").unwrap(),
            source.replace("**Child**", "**Nested**")
        );
        let parent = ProseTarget::find(
            source,
            items[0].source_range.clone(),
            ProseContext::Block,
            0,
            "Parent",
        )
        .unwrap();
        assert_eq!(
            parent.rewrite(source, "Review").unwrap(),
            source.replace("[ ] Parent", "[ ] Review")
        );
    }

    #[test]
    fn edits_a_table_cell_and_keeps_literal_pipes_inside_it() {
        let source = "| **Left** | Right |\n| --- | --- |\n|  Old  | Keep |\n";
        let doc = parse_markdown_to_document(source, "test.md");
        let [Block::Table { headers, rows, .. }] = doc.blocks.as_slice() else {
            panic!("expected a table");
        };
        let header = ProseTarget::find(
            source,
            headers[0].source_range.clone(),
            ProseContext::TableCell,
            0,
            "Left",
        )
        .unwrap();
        let edited = header.rewrite(source, "First").unwrap();
        assert_eq!(edited, source.replace("**Left**", "**First**"));
        let cell = ProseTarget::find(
            source,
            rows[0][0].source_range.clone(),
            ProseContext::TableCell,
            0,
            "Old",
        )
        .unwrap();
        let edited = cell.rewrite(source, "A | B").unwrap();
        assert_eq!(edited, source.replace("Old", "A&#32;&#124;&#32;B"));
        let result = parse_markdown_to_document(&edited, "test.md");
        let [Block::Table { rows, .. }] = result.blocks.as_slice() else {
            panic!("expected the edited table");
        };
        assert_eq!(rows[0][0].inlines, [Inline::Text("A | B".into())]);
        assert_eq!(rows[0][1].inlines, [Inline::Text("Keep".into())]);
    }

    #[test]
    fn resolves_visible_editable_runs_after_source_reparse() {
        let source = "A **bold** Z";
        assert_eq!(
            ProseTarget::visible_run(source, 0..source.len(), ProseContext::Block, 1),
            Some(("bold".into(), 2..6))
        );
    }
}
