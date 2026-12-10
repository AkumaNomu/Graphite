use std::ops::Range;

use gpui::{
    App, AppContext, Bounds, Context, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, InspectorElementId, LayoutId, MouseButton, Pixels, StyledText, Window, fill,
    hsla, point, px, size,
};
use pulldown_cmark::{Event, Options, Parser};

use crate::typeset::document_model::{Block, Inline};
use crate::typeset::markdown::parse_markdown_to_document;
use crate::ui::text_input::TextInput;

#[derive(Clone)]
pub struct ProseTarget {
    pub block: Range<usize>,
    pub text: Range<usize>,
    pub original_text: String,
}

pub struct ProseDraft {
    pub target: ProseTarget,
    pub input: Entity<TextInput>,
    _subscription: gpui::Subscription,
}

impl ProseDraft {
    pub fn begin<T: 'static>(
        target: ProseTarget,
        on_change: fn(&mut T, &mut Context<T>),
        on_submit: fn(&mut T, &mut Context<T>),
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let owner = cx.entity().downgrade();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "");
            input.set_text(&target.original_text, cx);
            input.on_submit = Some(Box::new(move |_, _, cx| {
                let owner = owner.clone();
                cx.defer(move |cx| {
                    let _ = owner.update(cx, on_submit);
                });
            }));
            input
        });
        let focus = input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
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
    pub fn find(source: &str, block: Range<usize>, displayed: &str) -> Option<Self> {
        let original = source.get(block.clone())?;
        if prose_block(original)?.1 != displayed {
            return None;
        }
        let mut runs = Parser::new_ext(original, Options::ENABLE_STRIKETHROUGH)
            .into_offset_iter()
            .filter_map(|(event, range)| matches!(event, Event::Text(_)).then_some(range));
        let first = runs.next()?;
        let mut start = first.start;
        if start > 0 && original.as_bytes()[start - 1] == b'\\' {
            start -= 1;
        }
        let end = runs.last().map_or(first.end, |range| range.end);
        let text = block.start + start..block.start + end;
        Some(Self {
            block,
            text,
            original_text: displayed.to_owned(),
        })
    }

    pub fn rewrite(&self, source: &str, text: &str) -> Option<String> {
        if text.trim().is_empty() || text.contains(['\r', '\n']) {
            return None;
        }
        let original = source.get(self.block.clone())?;
        let local = self.text.start - self.block.start..self.text.end - self.block.start;
        let original_kind = prose_block(original)?.0;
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
        for replacement in [text, escaped.as_str()] {
            let mut candidate = original.to_owned();
            candidate.replace_range(local.clone(), replacement);
            if prose_block(&candidate)
                .is_some_and(|(kind, display)| kind == original_kind && display == text)
            {
                let mut updated = source.to_owned();
                updated.replace_range(self.text.clone(), replacement);
                return Some(updated);
            }
        }
        None
    }
}

fn prose_block(source: &str) -> Option<(Option<u8>, String)> {
    let doc = parse_markdown_to_document(source, "");
    let (kind, inlines) = match doc.blocks.as_slice() {
        [Block::Paragraph { inlines, .. }] => (None, inlines),
        [Block::Heading { level, inlines, .. }] => (Some(*level), inlines),
        _ => return None,
    };
    match inlines.as_slice() {
        [Inline::Text(text)] => Some((kind, text.clone())),
        _ => None,
    }
}

/// Uses the reader's styled text for layout and adds only caret and selection paint.
pub struct EditableProse {
    pub input: Entity<TextInput>,
    pub styled: StyledText,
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
        let input = self.input.read(cx);
        let focus = input.focus_handle.clone();
        let cursor = input.cursor_offset();
        let selection = input.selection_utf8();
        if focus.is_focused(window) {
            window.handle_input(
                &focus,
                ElementInputHandler::new(bounds, self.input.clone()),
                cx,
            );
            if !selection.is_empty()
                && let (Some(start), Some(end)) = (
                    layout.position_for_index(selection.start),
                    layout.position_for_index(selection.end),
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

        let entity = self.input.clone();
        window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
            if phase == gpui::DispatchPhase::Bubble
                && event.button == MouseButton::Left
                && bounds.contains(&event.position)
            {
                let offset = layout
                    .index_for_position(event.position)
                    .unwrap_or_else(|offset| offset);
                entity.update(cx, |input, cx| {
                    input.select_offset(offset, event.modifiers.shift, cx)
                });
                window.focus(&focus, cx);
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
        let target = ProseTarget::find(source, range, "Resume").unwrap();
        assert_eq!(
            target.rewrite(source, "Résumé").unwrap(),
            "# Résumé ###\r\n\r\nKeep this.\r\n"
        );
    }

    #[test]
    fn writes_markdown_punctuation_as_literal_text_and_can_edit_it_again() {
        let source = "Original\n";
        let target = ProseTarget::find(source, 0..source.len(), "Original").unwrap();
        let edited = target.rewrite(source, "*Literal* [Link](url)").unwrap();
        assert_eq!(
            prose_block(&edited),
            Some((None, "*Literal* [Link](url)".into()))
        );
        let target = ProseTarget::find(&edited, 0..edited.len(), "*Literal* [Link](url)").unwrap();
        assert_eq!(target.rewrite(&edited, "New").unwrap(), "New\n");
        assert!(target.rewrite(&edited, "").is_none());
    }
}
