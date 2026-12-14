use super::document_model::{InlineSourceKind, InlineSourceMap, SourceAffinity};
use super::editor::LeafId;
use gpui::{Hsla, TextRun};
use std::ops::Range;

/// Only the active logical line uses source bytes. All offsets outside it
/// remain in the reader's coordinate space, shifted by the added markup.
#[derive(Debug, Clone)]
pub(crate) struct SourceLine {
    pub leaf: LeafId,
    pub normal: String,
    pub display: String,
    pub source: Range<usize>,
    pub projected: Range<usize>,
    pub visible: Range<usize>,
    pub math: bool,
    pub ordered_marker: bool,
    pub callout_marker: bool,
    spans: Vec<(Range<usize>, Range<usize>)>,
}

fn is_blockquote_prefix(prefix: &str) -> bool {
    let trimmed = prefix.trim_start_matches([' ', '\t']);
    trimmed.starts_with('>')
        && trimmed
            .bytes()
            .all(|byte| matches!(byte, b'>' | b' ' | b'\t'))
}

fn is_callout_prefix(prefix: &str) -> bool {
    let trimmed = prefix.trim_start();
    let Some(rest) = trimmed.strip_prefix("[!") else {
        return false;
    };
    let Some((tag, after)) = rest.split_once(']') else {
        return false;
    };
    matches!(
        tag.to_ascii_uppercase().as_str(),
        "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION"
    ) && (after.is_empty() || after.starts_with([' ', '\t', '\r', '\n']))
}

impl SourceLine {
    pub fn new(source: &str, map: &InlineSourceMap, caret: usize) -> Option<Self> {
        let text = &map.visible_text;
        text.get(..caret)?;
        if !map.is_valid_for(source) {
            return None;
        }
        if let Some(segment) = map.segments.iter().find(|s| {
            s.kind == InlineSourceKind::Math
                && (s.visible.contains(&caret) || caret == s.visible.end)
        }) {
            let visible = segment.visible.clone();
            let source_range = segment.source.start.get()..segment.source.end.get();
            let raw = source.get(source_range.clone())?;
            let projected = visible.start..visible.start + raw.len();
            let mut display = text.clone();
            display.replace_range(visible.clone(), raw);
            return Some(Self {
                leaf: LeafId(map.leaf_id),
                normal: text.clone(),
                display,
                source: source_range,
                projected: projected.clone(),
                visible: visible.clone(),
                math: true,
                ordered_marker: false,
                callout_marker: false,
                spans: vec![(visible, projected)],
            });
        }
        let mut start = 0;
        let mut end = text.len();
        for segment in &map.segments {
            if matches!(
                segment.kind,
                InlineSourceKind::SoftBreak | InlineSourceKind::HardBreak
            ) {
                if segment.visible.end <= caret {
                    start = segment.visible.end;
                } else {
                    end = segment.visible.start;
                    break;
                }
            }
        }
        if start >= end {
            return None;
        }
        let segments = &map.segments[map.segments.partition_point(|s| s.visible.end <= start)
            ..map.segments.partition_point(|s| s.visible.start < end)];
        let mut lo = segments.first()?.source.start.get();
        let mut hi = segments.last()?.source.end.get();
        if map
            .segments
            .iter()
            .any(|s| matches!(s.kind, InlineSourceKind::Object | InlineSourceKind::Math))
        {
            return None;
        }
        let bounds = map.leaf_source_range();
        let line_start = bounds.start
            + source
                .get(bounds.start..lo)?
                .rfind('\n')
                .map_or(0, |i| i + 1);
        let mut line_end = hi
            + source
                .get(hi..bounds.end)?
                .find('\n')
                .unwrap_or(bounds.end - hi);
        if line_end > hi && source.as_bytes()[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        for mark in &map.syntax {
            for token in [&mark.opening, &mark.closing] {
                if token.start.get() >= line_start && token.end.get() <= line_end {
                    lo = lo.min(token.start.get());
                    hi = hi.max(token.end.get());
                }
            }
        }
        let body_start = lo;
        let prefix = source.get(line_start..lo)?;
        let marker = prefix.trim();
        let ordered_marker = start == 0
            && prefix.ends_with([' ', '\t'])
            && marker.strip_suffix(['.', ')']).is_some_and(|digits| {
                (1..=9).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
        if ordered_marker {
            lo = line_start + (prefix.len() - prefix.trim_start().len());
        }
        let callout_marker = !ordered_marker
            && start == 0
            && source.get(bounds.start..lo).is_some_and(is_callout_prefix);
        if callout_marker {
            lo = bounds.start;
        }
        let file_line_start = source
            .get(..lo)
            .and_then(|before| before.rfind('\n'))
            .map_or(0, |i| i + 1);
        let quote_marker = !ordered_marker
            && !callout_marker
            && start == 0
            && file_line_start < lo
            && source
                .get(file_line_start..lo)
                .is_some_and(is_blockquote_prefix);
        if quote_marker {
            let lead = source
                .get(file_line_start..lo)
                .map(|s| s.len() - s.trim_start_matches([' ', '\t']).len())
                .unwrap_or(0);
            lo = file_line_start + lead;
        }
        let hashes = prefix.trim_end();
        if (1..=6).contains(&hashes.len())
            && hashes.bytes().all(|b| b == b'#')
            && prefix.len() > hashes.len()
        {
            lo = line_start;
            if source.get(hi..line_end)?.trim().bytes().all(|b| b == b'#') {
                hi = line_end;
            }
        }
        if source.get(hi..line_end)?.trim().is_empty()
            && !map
                .segments
                .iter()
                .any(|s| s.visible.start == end && s.kind == InlineSourceKind::HardBreak)
        {
            hi = line_end;
        }
        let raw = source.get(lo..hi)?;
        let body_raw = if callout_marker {
            source.get(body_start..hi)?
        } else {
            raw
        };
        if body_raw.contains(['\r', '\n']) || raw == &text[start..end] {
            return None;
        }
        let mut display = text.clone();
        display.replace_range(start..end, raw);
        let mut spans = Vec::with_capacity(segments.len());
        let mut last = lo;
        for seg in segments {
            if seg.source.start.get() < last || seg.source.end.get() > hi {
                return None;
            }
            last = seg.source.end.get();
            spans.push((
                seg.visible.clone(),
                start + (seg.source.start.get() - lo)..start + (last - lo),
            ));
        }
        Some(Self {
            leaf: LeafId(map.leaf_id),
            normal: text.clone(),
            display,
            source: lo..hi,
            projected: start..start + raw.len(),
            visible: start..end,
            math: false,
            ordered_marker,
            callout_marker,
            spans,
        })
    }

    pub fn project(&self, byte: usize, affinity: SourceAffinity) -> usize {
        if byte < self.visible.start {
            return byte;
        }
        if byte > self.visible.end {
            return self.projected.end + (byte - self.visible.end);
        }
        if self.math && byte == self.visible.start {
            let raw = &self.display[self.projected.clone()];
            let opening = if raw.starts_with(['\x60', '~']) {
                raw.find('\n').map_or(0, |index| index + 1)
            } else if raw.starts_with(r"\(") || raw.starts_with(r"\[") {
                2
            } else {
                raw.bytes().take_while(|b| *b == b'$').count()
            };
            return self.projected.start + opening;
        }
        let i = self.spans.partition_point(|(v, _)| v.end <= byte);
        let left = i.checked_sub(1).map(|j| self.spans[j].1.end);
        let right = self.spans.get(i).map(|(_, d)| d.start);
        match affinity {
            SourceAffinity::Upstream => left.or(right),
            SourceAffinity::Downstream => right.or(left),
        }
        .unwrap_or(byte)
    }

    pub fn unproject(&self, byte: usize) -> usize {
        if byte < self.projected.start {
            return byte;
        }
        if byte > self.projected.end {
            return self.visible.end + (byte - self.projected.end);
        }
        let i = self.spans.partition_point(|(_, d)| d.end <= byte);
        self.spans.get(i).map_or(self.visible.end, |(v, _)| v.start)
    }

    pub fn ordered_marker_end(&self) -> Option<usize> {
        if !self.ordered_marker {
            return None;
        }
        let raw = self.display.get(self.projected.clone())?;
        let marker_end = raw.find([' ', '\t'])?;
        let content_offset = raw[marker_end..]
            .find(|ch: char| !matches!(ch, ' ' | '\t'))
            .map_or(raw.len(), |offset| marker_end + offset);
        Some(self.projected.start + content_offset)
    }

    pub fn source_selection(&self, a: usize, b: usize) -> Option<Range<usize>> {
        if a.min(b) < self.projected.start || a.max(b) > self.projected.end {
            return None;
        }
        let offset = |i| self.source.start + (i - self.projected.start);
        Some(offset(a.min(b))..offset(a.max(b)))
    }

    pub fn styled(&self, runs: &[TextRun], muted: Hsla) -> Vec<TextRun> {
        let mut result = Vec::new();
        let mut at = 0;
        let mut marker = runs[0].clone();
        marker.color = muted;
        marker.underline = None;
        marker.strikethrough = None;
        marker.background_color = None;
        marker.font.weight = gpui::FontWeight::NORMAL;
        marker.font.style = gpui::FontStyle::Normal;
        for run in runs {
            let end = at + run.len;
            let mut pos = if at <= self.visible.start {
                at
            } else {
                self.project(at, SourceAffinity::Upstream)
            };
            let mut payload = at
                .min(self.visible.start)
                .abs_diff(end.min(self.visible.start));
            pos += payload;
            let first = self.spans.partition_point(|(v, _)| v.start < at);
            for (_, span) in self.spans[first..]
                .iter()
                .take_while(|(v, _)| v.start < end)
            {
                if span.start > pos {
                    if payload > 0 {
                        result.push(TextRun {
                            len: payload,
                            ..run.clone()
                        });
                        payload = 0;
                    }
                    result.push(TextRun {
                        len: span.start - pos,
                        ..marker.clone()
                    });
                }
                payload += span.len();
                pos = span.end;
            }
            if end >= self.visible.end && at < self.visible.end && pos < self.projected.end {
                if payload > 0 {
                    result.push(TextRun {
                        len: payload,
                        ..run.clone()
                    });
                    payload = 0;
                }
                result.push(TextRun {
                    len: self.projected.end - pos,
                    ..marker.clone()
                });
            }
            payload += end.saturating_sub(at.max(self.visible.end));
            if payload > 0 {
                result.push(TextRun {
                    len: payload,
                    ..run.clone()
                });
            }
            at = end;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeset::{
        document_model::VisibleByte,
        editor::{Anchor, InkEditor, Selection},
        markdown::parse_markdown_to_document_mapped,
    };

    fn map(source: &str) -> InlineSourceMap {
        parse_markdown_to_document_mapped(source, "test")
            .inline_source_maps
            .remove(0)
    }

    #[test]
    fn heading_and_inline_syntax_are_exact_and_styled() {
        let source = "## **été** and [link](docs.md) with `rust`";
        let m = map(source);
        let line = SourceLine::new(source, &m, 0).unwrap();
        assert_eq!(line.display, source);
        let mut run = TextRun {
            len: "été".len(),
            font: gpui::font("Test"),
            color: gpui::white(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        run.font.weight = gpui::FontWeight::BOLD;
        let mut tail = run.clone();
        tail.len = m.visible_text.len() - run.len;
        tail.font.weight = gpui::FontWeight::NORMAL;
        let styled = line.styled(&[run, tail], gpui::black());
        assert_eq!(styled.iter().map(|r| r.len).sum::<usize>(), source.len());
        assert_eq!(styled[0].len, 5);
        assert_eq!(styled[0].color, gpui::black());
        assert_eq!(styled[1].font.weight, gpui::FontWeight::BOLD);
        assert_eq!(styled[1].len, "été".len());
        for (i, _) in m
            .visible_text
            .char_indices()
            .chain([(m.visible_text.len(), ' ')])
        {
            for affinity in [SourceAffinity::Upstream, SourceAffinity::Downstream] {
                assert_eq!(line.unproject(line.project(i, affinity)), i);
            }
        }
    }

    #[test]
    fn only_current_source_line_reveals_even_when_soft_wrapped() {
        let source = "**one**\n_two_\n[three](url)";
        let m = map(source);
        for (i, expected) in [
            (0, "**one** two three"),
            (4, "one _two_ three"),
            (8, "one two [three](url)"),
        ] {
            let line = SourceLine::new(source, &m, i).unwrap();
            assert_eq!(line.display, expected);
            assert_eq!(&source[line.source], &expected[line.projected]);
        }
    }

    #[test]
    fn backspace_inside_link_destination_preserves_label_and_undo() {
        use crate::typeset::editor::EditKind;
        use graphite_core::document_edits::{Splice, source_range};
        let original = "[site](docsX.md)";
        let mut source = original.to_owned();
        let mut maps = vec![map(original)];
        let mut editor = InkEditor::new("test");
        editor.reconcile_leaf_maps(&mut maps, &[]);
        let leaf = LeafId(maps[0].leaf_id);
        let point = Anchor {
            leaf,
            visible_byte: VisibleByte::new(4),
            affinity: SourceAffinity::Downstream,
        };
        editor.set_selection(Selection {
            anchor: point,
            head: point,
        });
        let pos = source.find('.').unwrap();
        editor.sync_reveal(&source, &maps, true, Some(pos));
        assert!(editor.prepare_delete(&source, false, false));
        let range = editor
            .reveal
            .as_ref()
            .unwrap()
            .source_selection(
                editor.selection.anchor.visible_byte.get(),
                editor.selection.head.visible_byte.get(),
            )
            .unwrap();
        assert_eq!(&source[range.clone()], "X");
        editor.conceal();
        let splice = Splice {
            range: source_range(range),
            expected: "X".into(),
            insert: String::new(),
        };
        editor
            .replace_visible_selection(
                &mut source,
                &maps[0],
                leaf,
                "",
                EditKind::Typing,
                1,
                Some((&[splice], Some(4))),
            )
            .unwrap();
        assert_eq!(source, "[site](docs.md)");
        let next = map(&source);
        assert_eq!(next.visible_text, "site");
        assert!(editor.undo(&mut source).unwrap());
        assert_eq!(source, original);
    }

    #[test]
    fn only_reveal_spaces_and_markers_owned_by_the_active_line() {
        let source = "**first**   \nlast ";
        let m = map(source);
        assert_eq!(
            SourceLine::new(source, &m, 0).unwrap().display,
            "**first**\nlast"
        );
        assert_eq!(
            SourceLine::new(source, &m, m.visible_text.len())
                .unwrap()
                .display,
            "first\nlast "
        );
        let list = "- **item**";
        assert_eq!(
            SourceLine::new(list, &map(list), 0).unwrap().display,
            "**item**"
        );
    }

    #[test]
    fn ordered_list_marker_and_payload_remain_editable() {
        let source = "4) **Start**\n5) Continue";
        let parsed = parse_markdown_to_document_mapped(source, "test");
        let first = &parsed.inline_source_maps[0];
        let line = SourceLine::new(source, first, 0).unwrap();
        assert!(line.ordered_marker);
        assert_eq!(line.ordered_marker_end(), Some(3));
        assert_eq!(line.display, "4) **Start**");
        assert_eq!(line.project(0, SourceAffinity::Downstream), "4) **".len());
        let number = line.source_selection(0, 1).unwrap();
        let mut updated = source.to_string();
        updated.replace_range(number, "7");
        let reparsed = parse_markdown_to_document_mapped(&updated, "test");
        let [crate::typeset::document_model::Block::List { items, .. }] =
            reparsed.document.blocks.as_slice()
        else {
            panic!("expected a numbered list");
        };
        assert_eq!(items[0].ordered_index, Some(7));
        assert_eq!(reparsed.inline_source_maps[0].visible_text, "Start");
        assert_eq!(reparsed.inline_source_maps[1].visible_text, "Continue");
        assert!(
            SourceLine::new(source, &parsed.inline_source_maps[1], 0)
                .unwrap()
                .ordered_marker
        );
    }

    #[test]
    fn reveals_exact_inline_and_display_math_delimiters() {
        for (source, raw) in [
            ("Before $x + 1$ after.", "$x + 1$"),
            (r"Before \(x + 1\) after.", r"\(x + 1\)"),
            ("$$\nx + 1\n$$", "$$\nx + 1\n$$"),
            (r"\[x + 1\]", r"\[x + 1\]"),
            ("~~~latex\nx + 1\n~~~", "~~~latex\nx + 1\n~~~"),
        ] {
            let m = map(source);
            let math = m
                .segments
                .iter()
                .find(|s| s.kind == InlineSourceKind::Math)
                .unwrap();
            let line = SourceLine::new(source, &m, math.visible.start).unwrap();
            assert_eq!(&line.display[line.projected.clone()], raw);
            let start = source.find("x + 1").unwrap();
            let shown = line.projected.start + start - line.source.start;
            let range = line.source_selection(shown, shown + 1).unwrap();
            let mut updated = source.to_owned();
            updated.replace_range(range, r"\beta");
            let next = map(&updated);
            assert_eq!(next.visible_text, m.visible_text);
            assert!(
                next.segments
                    .iter()
                    .any(|s| s.kind == InlineSourceKind::Math)
            );
        }
    }

    #[test]
    fn focus_and_caret_restore_without_changing_document() {
        let source = "**🙂** [site](docs.md)";
        let mut maps = vec![map(source)];
        let mut editor = InkEditor::new("test");
        editor.reconcile_leaf_maps(&mut maps, &[]);
        let leaf = LeafId(maps[0].leaf_id);
        let point = Anchor {
            leaf,
            visible_byte: VisibleByte::new(0),
            affinity: SourceAffinity::Downstream,
        };
        editor.set_selection(Selection {
            anchor: point,
            head: point,
        });
        assert!(editor.sync_reveal(source, &maps, true, None));
        assert_eq!(editor.selection.head.visible_byte.get(), 2);
        assert_eq!(editor.visible_text_for_leaf(leaf), Some(source));
        let pos = source.find("docs").unwrap();
        let line = editor.reveal.as_ref().unwrap();
        assert_eq!(line.source_selection(pos + 4, pos), Some(pos..pos + 4));
        assert!(editor.sync_reveal(source, &maps, false, None));
        assert_eq!(editor.selection.head, point);
        assert_eq!(editor.visible_text_for_leaf(leaf), Some("🙂 site"));
        assert_eq!(editor.revision, 0);
    }

    #[test]
    fn ordered_list_reveals_and_edits_with_crlf_line_endings() {
        let source = "1. **Start**\r\n2. Continue\r\n";
        let parsed = parse_markdown_to_document_mapped(source, "test");
        let first = &parsed.inline_source_maps[0];
        let line = SourceLine::new(source, first, 0).unwrap();
        assert!(line.ordered_marker);
        assert_eq!(line.display, "1. **Start**");
        let range = line.source_selection(5, 10).unwrap();
        assert_eq!(&source[range.clone()], "Start");
        let mut updated = source.to_owned();
        updated.replace_range(range, "Begin");
        let reparsed = parse_markdown_to_document_mapped(&updated, "test");
        assert_eq!(reparsed.inline_source_maps[0].visible_text, "Begin");
        assert_eq!(reparsed.inline_source_maps[1].visible_text, "Continue");
    }

    #[test]
    fn callout_tip_reveals_markdown_marker_and_supports_editing() {
        for (source, expected_display) in [
            ("> [!TIP]\n> Plain tip", "[!TIP]\n> Plain tip"),
            ("> [!TIP]\r\n> Plain tip\r\n", "[!TIP]\r\n> Plain tip"),
            ("> [!WARNING] Watch out", "[!WARNING] Watch out"),
        ] {
            let parsed = parse_markdown_to_document_mapped(source, "test");
            let first = &parsed.inline_source_maps[0];
            assert_eq!(
                first.visible_text,
                if source.contains("Watch") {
                    "Watch out"
                } else {
                    "Plain tip"
                }
            );
            let line = SourceLine::new(source, first, 0).unwrap();
            assert!(line.callout_marker);
            assert_eq!(line.display, expected_display);
            let tag_start = expected_display
                .find("TIP")
                .or_else(|| expected_display.find("WARNING"))
                .unwrap();
            let tag_len = if expected_display.contains("TIP") {
                3
            } else {
                7
            };
            let range = line
                .source_selection(tag_start, tag_start + tag_len)
                .unwrap();
            let mut updated = source.to_owned();
            updated.replace_range(range, "NOTE");
            let reparsed = parse_markdown_to_document_mapped(&updated, "test");
            assert!(matches!(
                reparsed.document.blocks.as_slice(),
                [crate::typeset::document_model::Block::BlockQuote {
                    callout: Some(crate::typeset::document_model::CalloutKind::Note),
                    ..
                }]
            ));
        }
    }
}
