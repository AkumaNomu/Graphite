use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, AppContext, Bounds, Context, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, InspectorElementId, LayoutId, MouseButton, Pixels, StyledText, Window, fill,
    hsla, point, px, size,
};
use pulldown_cmark::{Event, Parser};

use crate::typeset::document_model::{Block, Inline};
use crate::typeset::markdown::{markdown_options, parse_markdown_to_document};
use crate::ui::text_input::TextInput;

gpui::actions!(typeset, [CommitProseEdit]);

#[derive(Clone)]
pub struct ProseTarget {
    pub block: Range<usize>,
    pub text: Range<usize>,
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
        let owner = cx.entity().downgrade();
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
        Some(Self {
            block,
            text,
            run,
            original_text: displayed.to_owned(),
            context,
        })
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
            let mut candidate = original.to_owned();
            candidate.replace_range(local.clone(), replacement);
            if prose_block(&candidate, self.context).is_some_and(|(candidate_kind, actual)| {
                candidate_kind == kind && actual == expected
            }) {
                let mut updated = source.to_owned();
                updated.replace_range(self.text.clone(), replacement);
                return Some(updated);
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
}

pub type BeginProseEdit = dyn Fn(ProseHit, &mut Window, &mut App) + Send + Sync;
pub type ProseInteraction = (
    Range<usize>,
    ProseContext,
    Vec<ProseRun<String>>,
    Arc<BeginProseEdit>,
);

/// Uses the reader's styled text for layout and adds only caret and selection paint.
pub struct EditableProse {
    pub styled: StyledText,
    pub input: Option<(Range<usize>, Entity<TextInput>)>,
    pub begin: Option<ProseInteraction>,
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
        if let Some((span, entity)) = &self.input {
            let input = entity.read(cx);
            let focus = input.focus_handle.clone();
            let cursor = span.start + input.cursor_offset();
            let selection = input.selection_utf8();
            if focus.is_focused(window) {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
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
            self.styled
                .paint(None, None, bounds, layout_state, prepaint, window, cx);
        }

        let input = self.input.clone();
        let begin = self.begin.clone();
        window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
            if phase != gpui::DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !bounds.contains(&event.position)
            {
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
            } else if let Some((block, context, runs, begin)) = &begin {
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
                            },
                            window,
                            cx,
                        );
                        break;
                    }
                    run_index += 1;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
