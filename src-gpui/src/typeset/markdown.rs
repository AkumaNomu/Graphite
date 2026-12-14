use std::collections::HashMap;
use std::ops::Range;

use graphite_core::document_edits::Splice;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::typeset::document_model::{
    Block, CalloutKind, Document, Inline, InlineMark, InlineMarkId, InlineSourceKind,
    InlineSourceMap, InlineSourceSegment, InlineSyntaxSpan, ListItem, MappedDocument,
    OutlineHeading, SourceAffinity, SourceByte, TableAlignment, TableCell, VisibleByte,
};
use crate::typeset::frontmatter::parse_frontmatter;

pub fn slugify_heading(text: &str, seen: &mut HashMap<String, usize>) -> String {
    let base: String = text
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c
            } else if c.is_whitespace() || c == '-' || c == '_' {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|&c| c != '\0')
        .collect();
    let clean = base
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let stem = if clean.is_empty() {
        "section".to_string()
    } else {
        clean
    };
    let count = seen.entry(stem.clone()).or_insert(0);
    let slug = if *count == 0 {
        stem
    } else {
        format!("{stem}-{}", *count)
    };
    *count += 1;
    slug
}

struct ListFrame {
    ordered: bool,
    next_index: usize,
    items: Vec<ListItem>,
    range: Range<usize>,
    saved_inlines: Vec<Inline>,
    current_item_range: Range<usize>,
    current_task_marker: Option<(bool, usize)>,
}

fn parse_highlight_lines_token(token: &str) -> Vec<usize> {
    let trimmed = token.trim();
    let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for part in inner.split(',') {
        let p = part.trim();
        if let Some((a, b)) = p.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                for line_no in start..=end.min(start.saturating_add(2000)) {
                    lines.push(line_no);
                }
            }
        } else if let Ok(line_no) = p.parse::<usize>() {
            lines.push(line_no);
        }
    }
    lines
}

enum InlineContainer {
    Link(String),
    Image(String),
    Emphasis,
    Strong,
    Strikethrough,
}

struct InlineFrame {
    mark_id: InlineMarkId,
    container: InlineContainer,
    children: Vec<Inline>,
    container_range: Range<usize>,
    content_range: Option<Range<usize>>,
}

fn inline_mark(container: &InlineContainer) -> Option<InlineMark> {
    match container {
        InlineContainer::Link(_) => Some(InlineMark::Link),
        InlineContainer::Image(_) => Some(InlineMark::Image),
        InlineContainer::Emphasis => Some(InlineMark::Emphasis),
        InlineContainer::Strong => Some(InlineMark::Strong),
        InlineContainer::Strikethrough => Some(InlineMark::Strikethrough),
    }
}

fn add_source_segment(
    maps: &mut [Option<InlineSourceMap>],
    source: Range<usize>,
    source_text: &str,
    visible: &str,
    kind: InlineSourceKind,
    marks: &[InlineMarkId],
) {
    let Some(map) = maps.last_mut().and_then(Option::as_mut) else {
        return;
    };
    let start = map.visible_text.len();
    map.visible_text.push_str(visible);
    if kind == InlineSourceKind::Literal && source_text == visible {
        let mut source_at = source.start;
        let mut visible_at = start;
        for ch in visible.chars() {
            let width = ch.len_utf8();
            map.segments.push(InlineSourceSegment {
                visible: visible_at..visible_at + width,
                source: SourceByte::new(source_at)..SourceByte::new(source_at + width),
                kind,
                marks: marks.to_vec(),
            });
            visible_at += width;
            source_at += width;
        }
    } else {
        map.segments.push(InlineSourceSegment {
            visible: start..map.visible_text.len(),
            source: SourceByte::new(source.start)..SourceByte::new(source.end),
            kind: if kind == InlineSourceKind::Literal {
                InlineSourceKind::Decoded
            } else {
                kind
            },
            marks: marks.to_vec(),
        });
    }
}

fn collapse_inline_image_maps(map: &mut InlineSourceMap) {
    let mut images: Vec<_> = map
        .syntax
        .iter()
        .filter(|syntax| syntax.mark == InlineMark::Image)
        .cloned()
        .collect();
    images.sort_by_key(|syntax| std::cmp::Reverse(syntax.opening.start.get()));

    for syntax in images {
        let covered: Vec<_> = map
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&syntax.id))
            .cloned()
            .collect();
        let (visible_start, visible_end, marks) =
            if let (Some(first), Some(last)) = (covered.first(), covered.last()) {
                (first.visible.start, last.visible.end, first.marks.clone())
            } else {
                let source_end = syntax.closing.end.get();
                let visible = map
                    .segments
                    .iter()
                    .find(|segment| segment.source.start.get() >= source_end)
                    .map_or(map.visible_text.len(), |segment| segment.visible.start);
                (visible, visible, vec![syntax.id])
            };
        let source_range = syntax.opening.start..syntax.closing.end;
        if map.visible_text.get(visible_start..visible_end).is_none() {
            continue;
        }
        map.visible_text
            .replace_range(visible_start..visible_end, "\u{fffc}");
        let delta = "\u{fffc}".len() as isize - (visible_end - visible_start) as isize;
        let mut next = Vec::with_capacity(map.segments.len() + 1 - covered.len());
        let mut inserted = false;
        for mut segment in map.segments.drain(..) {
            if segment.marks.contains(&syntax.id) {
                if !inserted {
                    next.push(InlineSourceSegment {
                        visible: visible_start..visible_start + "\u{fffc}".len(),
                        source: source_range.clone(),
                        kind: InlineSourceKind::Object,
                        marks: marks.clone(),
                    });
                    inserted = true;
                }
                continue;
            }
            if segment.visible.start >= visible_end {
                segment.visible.start = segment.visible.start.saturating_add_signed(delta);
                segment.visible.end = segment.visible.end.saturating_add_signed(delta);
            }
            next.push(segment);
        }
        if !inserted {
            let index = next
                .iter()
                .position(|segment| segment.visible.start > visible_start)
                .unwrap_or(next.len());
            next.insert(
                index,
                InlineSourceSegment {
                    visible: visible_start..visible_start + "\u{fffc}".len(),
                    source: source_range,
                    kind: InlineSourceKind::Object,
                    marks,
                },
            );
        }
        map.segments = next;
    }
}

fn math_source_map(source: &str, range: Range<usize>) -> InlineSourceMap {
    let end = range.start + source[range.clone()].trim_end_matches(['\n', '\r']).len();
    InlineSourceMap {
        leaf_id: 0,
        leaf_source: graphite_core::document_edits::source_range(range.clone()),
        visible_text: "\u{fffc}".into(),
        segments: vec![InlineSourceSegment {
            visible: 0.."\u{fffc}".len(),
            source: graphite_core::document_edits::source_range(range.start..end),
            kind: InlineSourceKind::Math,
            marks: Vec::new(),
        }],
        syntax: Vec::new(),
    }
}

fn finish_inline_map(
    maps: &mut Vec<Option<InlineSourceMap>>,
    completed: &mut Vec<InlineSourceMap>,
    source: &str,
    expected_visible: &str,
) {
    if let Some(Some(mut map)) = maps.pop() {
        collapse_inline_image_maps(&mut map);
        if map.visible_text == expected_visible && map.is_valid_for(source) {
            completed.push(map);
        }
    }
}

fn empty_list_item_line_range(
    source: &str,
    enclosing: &Range<usize>,
    depth: usize,
) -> Option<Range<usize>> {
    let raw = source.get(enclosing.clone())?;
    let mut offset = enclosing.start;
    let mut candidates = Vec::new();
    for line in raw.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let indent = content.len() - content.trim_start_matches([' ', '\t']).len();
        let rest = content.get(indent..)?;
        let marker_end = rest.find([' ', '\t']).map_or(rest.len(), |index| index);
        let marker = &rest[..marker_end];
        let valid_marker = matches!(marker, "-" | "*" | "+")
            || marker.strip_suffix(['.', ')']).is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
        if valid_marker {
            let suffix = rest[marker_end..].trim_start_matches([' ', '\t']);
            let suffix = suffix
                .strip_prefix("[ ]")
                .or_else(|| suffix.strip_prefix("[x]"))
                .or_else(|| suffix.strip_prefix("[X]"))
                .unwrap_or(suffix)
                .trim();
            if suffix.is_empty() {
                candidates.push((indent, offset..offset + content.len()));
            }
        }
        offset += line.len();
    }
    candidates
        .into_iter()
        .min_by_key(|(indent, range)| (indent.abs_diff(depth.saturating_mul(2)), range.start))
        .map(|(_, range)| range)
}

fn markdown_link_destination_range(source: &str, closing: &Range<usize>) -> Option<Range<usize>> {
    let suffix = source.get(closing.clone())?;
    let relative = suffix.strip_prefix("](")?;
    let absolute_start = closing.start + 2;
    let leading = relative.len() - relative.trim_start().len();
    let relative = &relative[leading..];
    let start = absolute_start + leading;
    if let Some(angle) = relative.strip_prefix('<') {
        let end = angle.find('>')?;
        return Some(start + 1..start + 1 + end);
    }
    let mut depth = 0usize;
    let mut escaped = false;
    let mut end = relative.len();
    for (index, ch) in relative.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ')' | ' ' | '\t' | '\r' | '\n' if depth == 0 => {
                end = index;
                break;
            }
            _ => {}
        }
    }
    Some(start..start + end)
}

fn reconcile_callout_map(blocks: &[Block], maps: &mut [InlineSourceMap]) {
    let Some(Block::Paragraph {
        inlines,
        source_range,
    }) = blocks.first()
    else {
        return;
    };
    let visible = inlines_editor_projection_text(inlines);
    let Some(map) = maps
        .iter_mut()
        .find(|map| map.leaf_source_range() == *source_range)
    else {
        return;
    };
    if map.visible_text == visible {
        return;
    }
    let Some(cut) = map
        .visible_text
        .len()
        .checked_sub(visible.len())
        .filter(|cut| {
            map.visible_text.is_char_boundary(*cut) && map.visible_text.ends_with(&visible)
        })
    else {
        return;
    };
    if map.segments.iter().any(|segment| {
        segment.visible.start < cut
            && cut < segment.visible.end
            && (segment.kind != InlineSourceKind::Literal
                || segment.source.end.get() - segment.source.start.get() != segment.visible.len())
    }) {
        return;
    }
    let mut segments = Vec::with_capacity(map.segments.len());
    for mut segment in map.segments.drain(..) {
        if segment.visible.end <= cut {
            continue;
        }
        if segment.visible.start < cut {
            let trim = cut - segment.visible.start;
            segment.source.start = SourceByte::new(segment.source.start.get() + trim);
            segment.visible.start = cut;
        }
        segment.visible.start -= cut;
        segment.visible.end -= cut;
        segments.push(segment);
    }
    map.visible_text = visible;
    map.segments = segments;
}

fn inlines_display_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) | Inline::MathInline(text) => {
                out.push_str(text)
            }
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children) => out.push_str(&inlines_display_text(children)),
            Inline::Link { text, .. } => out.push_str(&inlines_display_text(text)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::FootnoteRef(label) => out.push_str(&format!("[{label}]")),
            Inline::SoftBreak => out.push(' '),
            Inline::HardBreak => out.push('\n'),
        }
    }
    out
}

fn inlines_editor_projection_text(inlines: &[Inline]) -> String {
    fn append(inlines: &[Inline], out: &mut String) {
        for inline in inlines {
            match inline {
                Inline::Text(text) | Inline::Code(text) => out.push_str(text),
                Inline::MathInline(_) => out.push('\u{fffc}'),
                Inline::Image { .. } => out.push('\u{fffc}'),
                Inline::FootnoteRef(label) => {
                    out.push('[');
                    out.push_str(label);
                    out.push(']');
                }
                Inline::Strong(children)
                | Inline::Emphasis(children)
                | Inline::Strikethrough(children)
                | Inline::Link { text: children, .. } => append(children, out),
                Inline::SoftBreak => out.push(' '),
                Inline::HardBreak => out.push('\n'),
            }
        }
    }

    let mut out = String::new();
    append(inlines, &mut out);
    out
}

fn active_marks(stack: &[InlineFrame]) -> Vec<InlineMarkId> {
    stack.iter().map(|frame| frame.mark_id).collect()
}

fn note_inline_content(stack: &mut [InlineFrame], range: Range<usize>) {
    for frame in stack {
        if let Some(content) = &mut frame.content_range {
            content.start = content.start.min(range.start);
            content.end = content.end.max(range.end);
        } else {
            frame.content_range = Some(range.clone());
        }
    }
}

fn push_inline(inline: Inline, stack: &mut [InlineFrame], root: &mut Vec<Inline>) {
    let inlines = if let Some(frame) = stack.last_mut() {
        &mut frame.children
    } else {
        root
    };
    if let (Some(Inline::Text(previous)), Inline::Text(text)) = (inlines.last_mut(), &inline) {
        previous.push_str(text);
    } else {
        inlines.push(inline);
    }
}

fn push_text_with_latex_delimiters(
    text: &str,
    stack: &mut [InlineFrame],
    current_inlines: &mut Vec<Inline>,
) {
    let mut rest = text;
    while let Some(start) = rest.find(r"\(") {
        let before = &rest[..start];
        if !before.is_empty() {
            push_inline(Inline::Text(before.to_string()), stack, current_inlines);
        }
        let after = &rest[start + 2..];
        if let Some(end) = after.find(r"\)") {
            let tex = after[..end].trim();
            if !tex.is_empty() {
                push_inline(Inline::MathInline(tex.to_string()), stack, current_inlines);
            }
            rest = &after[end + 2..];
        } else {
            push_inline(
                Inline::Text(rest[start..].to_string()),
                stack,
                current_inlines,
            );
            rest = "";
            break;
        }
    }
    if !rest.is_empty() {
        push_inline(Inline::Text(rest.to_string()), stack, current_inlines);
    }
}

fn normalize_latex_delimiters(source: &str) -> (std::borrow::Cow<'_, str>, Vec<usize>) {
    if !source.contains(r"\(") && !source.contains(r"\[") {
        return (std::borrow::Cow::Borrowed(source), Vec::new());
    }
    let mut out = String::with_capacity(source.len() + 16);
    let mut removed_at = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '\0';
    for (idx, line) in source.split_inclusive('\n').enumerate() {
        let _ = idx;
        let trimmed = line.trim_start();
        if !in_fence && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            in_fence = true;
            fence_char = trimmed.chars().next().unwrap_or('`');
            out.push_str(line);
            continue;
        } else if in_fence {
            if trimmed.starts_with(&fence_char.to_string().repeat(3)) {
                in_fence = false;
            }
            out.push_str(line);
            continue;
        }
        // Outside fenced blocks, replace \(...\) and \[...\] outside backtick spans.
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut in_code_ticks = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let mut tick_count = 0;
                while i + tick_count < bytes.len() && bytes[i + tick_count] == b'`' {
                    tick_count += 1;
                }
                if in_code_ticks == 0 {
                    in_code_ticks = tick_count;
                } else if in_code_ticks == tick_count {
                    in_code_ticks = 0;
                }
                out.push_str(&line[i..i + tick_count]);
                i += tick_count;
                continue;
            }
            if in_code_ticks == 0 && i + 1 < bytes.len() && bytes[i] == b'\\' {
                if bytes[i + 1] == b'(' || bytes[i + 1] == b')' {
                    out.push('$');
                    removed_at.push(out.len());
                    i += 2;
                    continue;
                }
                if bytes[i + 1] == b'[' || bytes[i + 1] == b']' {
                    out.push_str("$$");
                    i += 2;
                    continue;
                }
            }
            let ch = line[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (std::borrow::Cow::Owned(out), removed_at)
}

pub fn markdown_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappedEditError {
    InvalidSelection,
    PartialDecodedSequence,
    ObjectIsAtomic,
    StructuralBreak,
    InvalidMap,
}

/// Build a source-safe Enter splice for a paragraph or heading leaf.
pub fn mapped_split_splice(
    source: &str,
    map: &InlineSourceMap,
    visible_caret: usize,
    separator: &str,
    affinity: SourceAffinity,
) -> Result<(Splice, String), MappedEditError> {
    if !map.is_valid_for(source)
        || visible_caret > map.visible_text.len()
        || !map.visible_text.is_char_boundary(visible_caret)
    {
        return Err(MappedEditError::InvalidSelection);
    }
    let mut source_caret = map
        .source_at_visible(VisibleByte::new(visible_caret), affinity)
        .ok_or(MappedEditError::InvalidSelection)?;
    let raw_suffix = map
        .visible_text
        .get(visible_caret..)
        .ok_or(MappedEditError::InvalidSelection)?;
    let suffix = raw_suffix.trim_start_matches([' ', '\t']);
    let removed_whitespace = raw_suffix.len() - suffix.len();
    let mut source_end = map
        .source_at_visible(
            VisibleByte::new(visible_caret + removed_whitespace),
            SourceAffinity::Downstream,
        )
        .ok_or(MappedEditError::InvalidSelection)?;
    if visible_caret == map.visible_text.len() {
        let leaf_end = map.leaf_source.end.get();
        let mut adjusted = source_caret.get();
        for syntax in &map.syntax {
            if syntax.closing.start.get() >= source_caret.get()
                && syntax.closing.end.get() <= leaf_end
            {
                adjusted = adjusted.max(syntax.closing.end.get());
            }
        }
        source_caret = SourceByte::new(adjusted);
        source_end = SourceByte::new(adjusted);
    } else if visible_caret == 0 && removed_whitespace == 0 {
        let leaf_start = map.leaf_source.start.get();
        let mut adjusted = source_caret.get();
        for syntax in &map.syntax {
            if syntax.opening.end.get() <= source_caret.get()
                && syntax.opening.start.get() >= leaf_start
            {
                adjusted = adjusted.min(syntax.opening.start.get());
            }
        }
        source_caret = SourceByte::new(adjusted);
        source_end = SourceByte::new(adjusted);
    }
    let expected = source
        .get(source_caret.get()..source_end.get())
        .ok_or(MappedEditError::InvalidMap)?;
    if !expected.chars().all(|ch| matches!(ch, ' ' | '\t')) {
        return Err(MappedEditError::InvalidMap);
    }

    let left_marks = map
        .segments
        .iter()
        .find(|segment| {
            segment.visible.start < visible_caret && segment.visible.end >= visible_caret
        })
        .map(|segment| &segment.marks);
    let right_marks = map
        .segments
        .iter()
        .find(|segment| {
            segment.visible.start <= visible_caret && segment.visible.end > visible_caret
        })
        .map(|segment| &segment.marks);
    let active_ids: Vec<_> = left_marks
        .into_iter()
        .flatten()
        .filter(|id| right_marks.is_some_and(|marks| marks.contains(id)))
        .copied()
        .collect();
    let mut active_syntax: Vec<_> = map
        .syntax
        .iter()
        .filter(|syntax| active_ids.contains(&syntax.id))
        .collect();
    if active_syntax
        .iter()
        .any(|syntax| syntax.mark == InlineMark::Link || syntax.mark == InlineMark::Image)
    {
        return Err(MappedEditError::ObjectIsAtomic);
    }
    active_syntax.sort_by_key(|syntax| syntax.opening.start.get());
    let mut insert = String::new();
    for syntax in active_syntax.iter().rev() {
        insert.push_str(
            source
                .get(syntax.closing.start.get()..syntax.closing.end.get())
                .ok_or(MappedEditError::InvalidMap)?,
        );
    }
    insert.push_str(separator);
    for syntax in &active_syntax {
        insert.push_str(
            source
                .get(syntax.opening.start.get()..syntax.opening.end.get())
                .ok_or(MappedEditError::InvalidMap)?,
        );
    }
    Ok((
        Splice {
            range: graphite_core::document_edits::source_range(
                source_caret.get()..source_end.get(),
            ),
            expected: expected.to_owned(),
            insert,
        },
        suffix.to_owned(),
    ))
}

/// Continue a simple list item on Enter, preserving its marker and task style.
pub fn mapped_list_split_splice(
    source: &str,
    map: &InlineSourceMap,
    visible_caret: usize,
    affinity: SourceAffinity,
) -> Result<(Splice, String), MappedEditError> {
    if !map.is_valid_for(source) {
        return Err(MappedEditError::InvalidMap);
    }
    if map.visible_text.is_empty() && map.segments.is_empty() {
        return Err(MappedEditError::InvalidSelection);
    }
    let first_source = map
        .segments
        .first()
        .map(|segment| segment.source.start.get())
        .ok_or(MappedEditError::InvalidMap)?;
    let line_start = source[..first_source]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let prefix = source
        .get(line_start..first_source)
        .ok_or(MappedEditError::InvalidMap)?;
    let indent_len = prefix.len() - prefix.trim_start_matches([' ', '\t']).len();
    let indent = &prefix[..indent_len];
    let marker = &prefix[indent_len..];
    let marker_end = marker.find([' ', '\t']).unwrap_or(marker.len());
    let list_marker = &marker[..marker_end];
    let task = marker[marker_end..].trim_start_matches([' ', '\t']);
    if list_marker.is_empty()
        || !(matches!(list_marker, "-" | "*" | "+")
            || list_marker.strip_suffix(['.', ')']).is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            }))
    {
        return Err(MappedEditError::InvalidMap);
    }
    let next_marker = if let Some((digits, punctuation)) =
        list_marker.split_at_checked(list_marker.len().saturating_sub(1))
    {
        if matches!(punctuation, "." | ")") {
            let number = digits
                .parse::<u64>()
                .map_err(|_| MappedEditError::InvalidMap)?;
            format!("{}{}", number.saturating_add(1), punctuation)
        } else {
            list_marker.to_owned()
        }
    } else {
        list_marker.to_owned()
    };
    let task_prefix =
        if task.starts_with("[ ]") || task.starts_with("[x]") || task.starts_with("[X]") {
            "[ ] "
        } else {
            ""
        };
    let separator = format!("\n{indent}{next_marker} {task_prefix}");
    mapped_split_splice(source, map, visible_caret, &separator, affinity)
}

struct ParsedListLine<'a> {
    marker: &'a str,
    marker_range: Range<usize>,
    ordered: Option<(u64, char)>,
    content_start: usize,
}

fn parse_list_item_prefix(line: &str) -> Option<ParsedListLine<'_>> {
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = line.get(indent_len..)?;
    let marker_len = rest.find([' ', '\t']).unwrap_or(rest.len());
    let marker = &rest[..marker_len];
    let ordered = if matches!(marker, "-" | "*" | "+") {
        None
    } else {
        let punct = marker.chars().last()?;
        if !matches!(punct, '.' | ')') {
            return None;
        }
        let digits = &marker[..marker.len() - 1];
        if !(1..=9).contains(&digits.len()) || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Some((digits.parse::<u64>().ok()?, punct))
    };
    let after_marker = indent_len + marker_len;
    let ws_len = line[after_marker..]
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let ws_end = after_marker + ws_len;
    let content_start = if line[ws_end..]
        .strip_prefix("[ ]")
        .or_else(|| line[ws_end..].strip_prefix("[x]"))
        .or_else(|| line[ws_end..].strip_prefix("[X]"))
        .is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t']))
    {
        let after_task = ws_end + 3;
        after_task
            + line[after_task..]
                .bytes()
                .take_while(|byte| matches!(byte, b' ' | b'\t'))
                .count()
    } else {
        ws_end
    };
    Some(ParsedListLine {
        marker,
        marker_range: indent_len..after_marker,
        ordered,
        content_start,
    })
}

fn renumber_following_ordered_items(
    source: &str,
    items: &[ListItem],
    start_index: usize,
    target_depth: usize,
    mut next_number: u64,
) -> Vec<Splice> {
    let mut edits = Vec::new();
    for item in &items[start_index..] {
        if item.depth < target_depth {
            break;
        }
        if item.depth > target_depth {
            continue;
        }
        if item.ordered_index.is_none() {
            break;
        }
        let line_start = source[..item.source_range.start]
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let line_end = source[line_start..]
            .find(['\r', '\n'])
            .map_or(source.len(), |offset| line_start + offset);
        let Some(line) = source.get(line_start..line_end) else {
            break;
        };
        let Some(parsed) = parse_list_item_prefix(line) else {
            break;
        };
        let Some((current_number, punct)) = parsed.ordered else {
            break;
        };
        if current_number != next_number {
            let start = line_start + parsed.marker_range.start;
            let end = line_start + parsed.marker_range.end;
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(start..end),
                expected: parsed.marker.to_owned(),
                insert: format!("{next_number}{punct}"),
            });
        }
        next_number = next_number.saturating_add(1);
    }
    edits
}

/// Continue a list item on Enter and renumber following sibling ordered items.
pub(super) fn mapped_list_split_splices(
    source: &str,
    blocks: &[Block],
    block_index: usize,
    map: &InlineSourceMap,
    visible_caret: usize,
    affinity: SourceAffinity,
) -> Result<(Vec<Splice>, String), MappedEditError> {
    let (split_splice, suffix) = mapped_list_split_splice(source, map, visible_caret, affinity)?;
    let mut splices = vec![split_splice];
    if let Some(Block::List { items, .. }) = blocks.get(block_index) {
        let leaf_range = map.leaf_source_range();
        if let Some(item_index) = items
            .iter()
            .position(|item| item.source_range == leaf_range)
            && items[item_index].ordered_index.is_some()
        {
            let line_start = source[..leaf_range.start]
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            let line_end = source[line_start..]
                .find(['\r', '\n'])
                .map_or(source.len(), |offset| line_start + offset);
            if let Some(line) = source.get(line_start..line_end)
                && let Some(parsed) = parse_list_item_prefix(line)
                && let Some((current_number, _)) = parsed.ordered
            {
                splices.extend(renumber_following_ordered_items(
                    source,
                    items,
                    item_index + 1,
                    items[item_index].depth,
                    current_number.saturating_add(2),
                ));
            }
        }
    }
    Ok((splices, suffix))
}

/// Remove an empty list marker on Enter, or outdent one level when nested.
pub fn mapped_empty_list_enter_splice(
    source: &str,
    map: &InlineSourceMap,
) -> Result<Option<(Splice, bool)>, MappedEditError> {
    if !map.is_valid_for(source) || !map.visible_text.is_empty() || !map.segments.is_empty() {
        return Ok(None);
    }
    let line_start = source[..map.leaf_source.start.get()]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let line_end = source[line_start..]
        .find(['\n', '\r'])
        .map_or(source.len(), |offset| line_start + offset);
    let line = source
        .get(line_start..line_end)
        .ok_or(MappedEditError::InvalidMap)?;
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let marker_start = indent_len;
    let marker_end = line[marker_start..]
        .find([' ', '\t'])
        .map_or(line.len(), |offset| marker_start + offset);
    let marker = &line[marker_start..marker_end];
    let valid_marker = matches!(marker, "-" | "*" | "+")
        || marker.strip_suffix(['.', ')']).is_some_and(|digits| {
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        });
    if !valid_marker {
        return Ok(None);
    }
    let rest = line[marker_end..].trim_start_matches([' ', '\t']);
    let rest = rest
        .strip_prefix("[ ]")
        .or_else(|| rest.strip_prefix("[x]"))
        .or_else(|| rest.strip_prefix("[X]"))
        .unwrap_or(rest)
        .trim();
    if !rest.is_empty() {
        return Ok(None);
    }
    if indent_len > 0 {
        let remove = if line[..indent_len].starts_with('\t') {
            1
        } else {
            indent_len.min(2)
        };
        let expected = source
            .get(line_start..line_start + remove)
            .ok_or(MappedEditError::InvalidMap)?
            .to_owned();
        Ok(Some((
            Splice {
                range: graphite_core::document_edits::source_range(line_start..line_start + remove),
                expected,
                insert: String::new(),
            },
            true,
        )))
    } else {
        Ok(Some((
            Splice {
                range: graphite_core::document_edits::source_range(line_start..line_end),
                expected: line.to_owned(),
                insert: String::new(),
            },
            false,
        )))
    }
}

pub fn mapped_list_indent_splice(
    source: &str,
    map: &InlineSourceMap,
    indent: bool,
) -> Result<Splice, MappedEditError> {
    if !map.is_valid_for(source) {
        return Err(MappedEditError::InvalidMap);
    }
    let first_source = map.segments.first().map_or_else(
        || map.leaf_source.end.get(),
        |segment| segment.source.start.get(),
    );
    let line_start = source[..first_source]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    if source
        .get(map.leaf_source_range())
        .is_none_or(|item| item.contains(['\n', '\r']))
    {
        return Err(MappedEditError::StructuralBreak);
    }
    let prefix = source
        .get(line_start..first_source)
        .ok_or(MappedEditError::InvalidMap)?;
    let indent_len = prefix
        .char_indices()
        .take_while(|(_, ch)| matches!(ch, ' ' | '\t'))
        .map(|(index, ch)| index + ch.len_utf8())
        .last()
        .unwrap_or(0);
    if indent {
        return Ok(Splice {
            range: graphite_core::document_edits::source_range(line_start..line_start),
            expected: String::new(),
            insert: "  ".to_owned(),
        });
    }
    let indent_prefix = &prefix[..indent_len];
    let remove_bytes = if indent_prefix.starts_with('\t') {
        1
    } else {
        indent_prefix.len().min(2)
    };
    if remove_bytes == 0 {
        return Err(MappedEditError::InvalidSelection);
    }
    let range = line_start..line_start + remove_bytes;
    Ok(Splice {
        expected: source
            .get(range.clone())
            .ok_or(MappedEditError::InvalidMap)?
            .to_owned(),
        range: graphite_core::document_edits::source_range(range),
        insert: String::new(),
    })
}

pub fn reconcile_inline_source_maps(
    before: &[InlineSourceMap],
    after: &mut Vec<InlineSourceMap>,
    splice: &Splice,
) -> bool {
    if before.len() != after.len() {
        return false;
    }
    let delta = splice.insert.len() as isize - splice.expected.len() as isize;
    let mut used = vec![false; after.len()];
    let mut reordered = Vec::with_capacity(after.len());
    for old in before {
        let new_start = if splice.range.is_empty() {
            if old.leaf_source.start.get() >= splice.range.start.get() {
                old.leaf_source
                    .start
                    .get()
                    .saturating_add(splice.insert.len())
            } else {
                old.leaf_source.start.get()
            }
        } else if old.leaf_source.start.get() >= splice.range.end.get() {
            old.leaf_source
                .start
                .get()
                .checked_add_signed(delta)
                .unwrap_or(usize::MAX)
        } else if old.leaf_source.start.get() >= splice.range.start.get() {
            splice.range.start.get()
        } else {
            old.leaf_source.start.get()
        };
        let Some(index) = after.iter().enumerate().position(|(index, candidate)| {
            !used[index]
                && candidate.leaf_source.start.get() == new_start
                && candidate.visible_text == old.visible_text
        }) else {
            return false;
        };
        used[index] = true;
        reordered.push(after[index].clone());
    }
    *after = reordered;
    true
}

/// Join adjacent plain-text paragraph leaves without rewriting their payloads.
pub fn mapped_paragraph_join_splice(
    source: &str,
    left: &InlineSourceMap,
    right: &InlineSourceMap,
) -> Result<Splice, MappedEditError> {
    if !left.is_valid_for(source)
        || !right.is_valid_for(source)
        || left.leaf_source.end.get() > right.leaf_source.start.get()
    {
        return Err(MappedEditError::InvalidMap);
    }
    let gap = source
        .get(left.leaf_source.end.get()..right.leaf_source.start.get())
        .ok_or(MappedEditError::InvalidMap)?;
    if gap.is_empty() || !gap.chars().all(|ch| matches!(ch, '\n' | '\r')) {
        return Err(MappedEditError::StructuralBreak);
    }
    Ok(Splice {
        range: graphite_core::document_edits::source_range(
            left.leaf_source.end.get()..right.leaf_source.start.get(),
        ),
        expected: gap.to_owned(),
        insert: String::new(),
    })
}

/// Join paragraphs that share a parent. The reparse must keep every enclosing quote.
pub(super) fn join_adjacent_paragraphs(
    source: &str,
    title: &str,
    blocks: &[Block],
    left: &InlineSourceMap,
    right: &InlineSourceMap,
) -> Option<(Splice, String, MappedDocument, Range<usize>)> {
    let left_range = left.leaf_source_range();
    let right_range = right.leaf_source_range();
    let mut parents = Vec::new();
    let mut siblings = blocks;
    loop {
        let index = siblings
            .iter()
            .position(|block| block.source_range().contains(&left_range.start))?;
        match &siblings[index] {
            Block::BlockQuote { blocks, .. } => {
                parents.push(index);
                siblings = blocks;
            }
            Block::Paragraph { source_range, .. } if *source_range == left_range => {
                let Some(Block::Paragraph { source_range, .. }) = siblings.get(index + 1) else {
                    return None;
                };
                if *source_range != right_range {
                    return None;
                }
                let splice = if parents.is_empty() {
                    mapped_paragraph_join_splice(source, left, right).ok()?
                } else {
                    let end = left_range.start
                        + source
                            .get(left_range.clone())?
                            .trim_end_matches(['\r', '\n'])
                            .len();
                    let gap = source.get(end..right_range.start)?;
                    if !gap.contains('\n')
                        || !gap
                            .bytes()
                            .all(|byte| matches!(byte, b'>' | b' ' | b'\t' | b'\r' | b'\n'))
                    {
                        return None;
                    }
                    Splice {
                        range: graphite_core::document_edits::source_range(end..right_range.start),
                        expected: gap.to_owned(),
                        insert: " ".to_owned(),
                    }
                };
                let applied = graphite_core::document_edits::apply_splices(
                    source,
                    std::slice::from_ref(&splice),
                )
                .ok()?;
                let parsed = parse_markdown_to_document_mapped(&applied.content, title);
                let mut before = blocks;
                let mut after = parsed.document.blocks.as_slice();
                for &parent in &parents {
                    if before.len() != after.len() {
                        return None;
                    }
                    let Block::BlockQuote {
                        callout: old_callout,
                        blocks: old_children,
                        ..
                    } = &before[parent]
                    else {
                        return None;
                    };
                    let Block::BlockQuote {
                        callout: new_callout,
                        blocks: new_children,
                        ..
                    } = &after[parent]
                    else {
                        return None;
                    };
                    if old_callout != new_callout {
                        return None;
                    }
                    before = old_children;
                    after = new_children;
                }
                if before.len() != after.len() + 1
                    || !matches!(after.get(index), Some(Block::Paragraph { source_range, .. })
                        if source_range.start == left_range.start)
                {
                    return None;
                }
                let affected = parents
                    .first()
                    .map_or(index..index + 2, |&parent| parent..parent + 1);
                return Some((splice, applied.content, parsed, affected));
            }
            _ => return None,
        }
    }
}

pub(super) struct JoinedListItems {
    pub splices: Vec<Splice>,
    pub content: String,
    pub parsed: MappedDocument,
    pub affected: Range<usize>,
    pub inserted_space: bool,
}

/// Join adjacent items inside the same list while preserving list formatting and numbering.
pub(super) fn join_adjacent_list_items(
    source: &str,
    title: &str,
    blocks: &[Block],
    left: &InlineSourceMap,
    right: &InlineSourceMap,
) -> Option<JoinedListItems> {
    let left_range = left.leaf_source_range();
    let right_range = right.leaf_source_range();
    let mut parents = Vec::new();
    let mut siblings = blocks;
    loop {
        let index = siblings
            .iter()
            .position(|block| block.source_range().contains(&left_range.start))?;
        match &siblings[index] {
            Block::BlockQuote { blocks, .. } => {
                parents.push(index);
                siblings = blocks;
            }
            Block::List {
                ordered,
                items,
                source_range,
            } => {
                if !source_range.contains(&right_range.start) {
                    return None;
                }
                let left_item_index = items
                    .iter()
                    .position(|item| item.source_range == left_range)?;
                let left_item = &items[left_item_index];
                let right_item = items.get(left_item_index + 1)?;
                if right_item.source_range != right_range
                    || left_item.depth != right_item.depth
                    || left_item.ordered_index.is_some() != right_item.ordered_index.is_some()
                {
                    return None;
                }
                let left_raw = source.get(left_range.clone())?;
                let left_trimmed = left_raw.trim_end_matches(['\r', '\n']);
                let left_content_end = left_range.start + left_trimmed.len();

                let right_line_start = source[..right_range.start]
                    .rfind('\n')
                    .map_or(0, |newline| newline + 1);
                let right_line_end = source[right_line_start..]
                    .find(['\r', '\n'])
                    .map_or(source.len(), |offset| right_line_start + offset);
                let right_line = source.get(right_line_start..right_line_end)?;
                let parsed_right = parse_list_item_prefix(right_line)?;
                let right_content_start = right_line_start + parsed_right.content_start;

                if left_content_end > right_content_start {
                    return None;
                }
                let gap = source.get(left_content_end..right_content_start)?;
                if !gap.contains('\n') {
                    return None;
                }
                let renumber_splices = if left_item.ordered_index.is_some() {
                    let left_line_start = source[..left_range.start]
                        .rfind('\n')
                        .map_or(0, |newline| newline + 1);
                    let left_line_end = source[left_line_start..]
                        .find(['\r', '\n'])
                        .map_or(source.len(), |offset| left_line_start + offset);
                    let left_line = source.get(left_line_start..left_line_end)?;
                    let parsed_left = parse_list_item_prefix(left_line)?;
                    let (left_number, _) = parsed_left.ordered?;
                    renumber_following_ordered_items(
                        source,
                        items,
                        left_item_index + 2,
                        left_item.depth,
                        left_number.saturating_add(1),
                    )
                } else {
                    Vec::new()
                };

                let left_needs_marker_space = left.visible_text.is_empty()
                    && !left_trimmed.ends_with([' ', '\t'])
                    && !right.visible_text.is_empty();
                let mut candidates = vec![(if left_needs_marker_space { " " } else { "" }, false)];
                if !left.visible_text.is_empty() && !right.visible_text.is_empty() {
                    candidates.push((" ", true));
                }

                let affected = parents
                    .first()
                    .map_or(index..index + 1, |&parent| parent..parent + 1);
                let mut expected_marks: Vec<_> = left
                    .syntax
                    .iter()
                    .chain(&right.syntax)
                    .map(|span| span.mark as u8)
                    .collect();
                expected_marks.sort_unstable();

                for (separator, inserted_space) in candidates {
                    let mut splices = Vec::with_capacity(1 + renumber_splices.len());
                    splices.push(Splice {
                        range: graphite_core::document_edits::source_range(
                            left_content_end..right_content_start,
                        ),
                        expected: gap.to_owned(),
                        insert: separator.to_owned(),
                    });
                    splices.extend(renumber_splices.iter().cloned());
                    let Ok(applied) =
                        graphite_core::document_edits::apply_splices(source, &splices)
                    else {
                        continue;
                    };
                    let parsed = parse_markdown_to_document_mapped(&applied.content, title);
                    let mut before_blocks = blocks;
                    let mut after_blocks = parsed.document.blocks.as_slice();
                    let mut valid_parents = true;
                    for &parent in &parents {
                        if before_blocks.len() != after_blocks.len() {
                            valid_parents = false;
                            break;
                        }
                        let (
                            Block::BlockQuote {
                                callout: old_callout,
                                blocks: old_children,
                                ..
                            },
                            Block::BlockQuote {
                                callout: new_callout,
                                blocks: new_children,
                                ..
                            },
                        ) = (&before_blocks[parent], &after_blocks[parent])
                        else {
                            valid_parents = false;
                            break;
                        };
                        if old_callout != new_callout {
                            valid_parents = false;
                            break;
                        }
                        before_blocks = old_children;
                        after_blocks = new_children;
                    }
                    if !valid_parents || before_blocks.len() != after_blocks.len() {
                        continue;
                    }
                    let Some(Block::List {
                        ordered: after_ordered,
                        items: after_items,
                        ..
                    }) = after_blocks.get(index)
                    else {
                        continue;
                    };
                    if after_ordered != ordered
                        || after_items.len() + 1 != items.len()
                        || after_items.get(left_item_index).is_none_or(|joined| {
                            joined.depth != left_item.depth
                                || joined.ordered_index != left_item.ordered_index
                                || joined.checked != left_item.checked
                        })
                    {
                        continue;
                    }
                    let expected_visible = if inserted_space {
                        format!("{} {}", left.visible_text, right.visible_text)
                    } else {
                        format!("{}{}", left.visible_text, right.visible_text)
                    };
                    let Some(candidate_map) = parsed.inline_source_maps.iter().find(|candidate| {
                        candidate.leaf_source_range() == after_items[left_item_index].source_range
                    }) else {
                        continue;
                    };
                    let mut actual_marks: Vec<_> = candidate_map
                        .syntax
                        .iter()
                        .map(|span| span.mark as u8)
                        .collect();
                    actual_marks.sort_unstable();
                    if candidate_map.visible_text == expected_visible
                        && actual_marks == expected_marks
                    {
                        return Some(JoinedListItems {
                            splices,
                            content: applied.content,
                            parsed,
                            affected,
                            inserted_space,
                        });
                    }
                }
                return None;
            }
            _ => return None,
        }
    }
}

pub(super) fn virtual_blank_line_offsets(source: &str, blocks: &[Block]) -> Vec<usize> {
    if source.is_empty() {
        return vec![0];
    }
    if blocks.is_empty() {
        if source.bytes().all(|byte| matches!(byte, b'\r' | b'\n')) {
            let mut offsets = vec![0];
            for (idx, byte) in source.bytes().enumerate() {
                if byte == b'\n' {
                    offsets.push(idx + 1);
                }
            }
            return offsets;
        }
        return if source.ends_with('\n') {
            vec![source.len()]
        } else {
            Vec::new()
        };
    }

    let mut offsets = Vec::new();
    let first_start = blocks[0].source_range().start;
    if first_start > 0
        && source
            .get(..first_start)
            .is_some_and(|lead| lead.bytes().all(|byte| matches!(byte, b'\r' | b'\n')))
    {
        for (idx, byte) in source[..first_start].bytes().enumerate() {
            if byte == b'\n' {
                offsets.push(idx);
            }
        }
    }

    for pair in blocks.windows(2) {
        let prev_range = pair[0].source_range();
        let next_start = pair[1].source_range().start;
        if prev_range.end >= next_start {
            continue;
        }
        let Some(gap) = source.get(prev_range.end..next_start) else {
            continue;
        };
        if !gap.bytes().all(|byte| matches!(byte, b'\r' | b'\n')) {
            continue;
        }
        let prev_has_nl = source
            .get(prev_range.clone())
            .is_some_and(|slice| slice.ends_with('\n'));
        let standard_sep = if prev_has_nl { 1 } else { 2 };
        let mut seen_nl = 0usize;
        for (rel, byte) in gap.bytes().enumerate() {
            if byte == b'\n' {
                seen_nl += 1;
                if seen_nl > standard_sep {
                    offsets.push(prev_range.end + rel);
                }
            }
        }
    }

    if source.ends_with('\n') {
        let last_range = blocks.last().unwrap().source_range();
        let tail_start = last_range.end.min(source.len());
        let tail = &source[tail_start..];
        let mut tail_offsets = Vec::new();
        for (rel, byte) in tail.bytes().enumerate() {
            if byte == b'\n' {
                tail_offsets.push(tail_start + rel + 1);
            }
        }
        if tail_offsets.is_empty() {
            offsets.push(source.len());
        } else {
            offsets.extend(tail_offsets);
        }
    }
    offsets
}

pub(super) fn inject_virtual_blank_blocks(source: &str, document: &mut Document) {
    let real_blocks: Vec<Block> = document
        .blocks
        .iter()
        .filter(|block| {
            !matches!(
                block,
                Block::Paragraph {
                    inlines,
                    source_range
                } if inlines.is_empty() && source_range.is_empty()
            )
        })
        .cloned()
        .collect();
    for offset in virtual_blank_line_offsets(source, &real_blocks) {
        if document.blocks.iter().any(|block| {
            matches!(
                block,
                Block::Paragraph {
                    inlines,
                    source_range
                } if inlines.is_empty() && *source_range == (offset..offset)
            )
        }) {
            continue;
        }
        let insert_at = document
            .blocks
            .iter()
            .position(|block| block.source_range().start > offset)
            .unwrap_or(document.blocks.len());
        document.blocks.insert(
            insert_at,
            Block::Paragraph {
                inlines: Vec::new(),
                source_range: offset..offset,
            },
        );
    }
}

pub(super) fn inject_virtual_blank_leaves(
    source: &str,
    blocks: &[Block],
    maps: &mut Vec<InlineSourceMap>,
) {
    let real_blocks: Vec<Block> = blocks
        .iter()
        .filter(|block| {
            !matches!(
                block,
                Block::Paragraph {
                    inlines,
                    source_range
                } if inlines.is_empty() && source_range.is_empty()
            )
        })
        .cloned()
        .collect();
    for offset in virtual_blank_line_offsets(source, &real_blocks) {
        if maps
            .iter()
            .any(|map| map.visible_text.is_empty() && map.leaf_source_range() == (offset..offset))
        {
            continue;
        }
        let insert_at = maps
            .iter()
            .position(|map| map.leaf_source.start.get() > offset)
            .unwrap_or(maps.len());
        let next_id = maps
            .iter()
            .map(|map| map.leaf_id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        maps.insert(
            insert_at,
            InlineSourceMap {
                leaf_id: next_id,
                leaf_source: SourceByte::new(offset)..SourceByte::new(offset),
                visible_text: String::new(),
                segments: Vec::new(),
                syntax: Vec::new(),
            },
        );
    }
}

/// Build lossless source edits for a visible selection in one mapped leaf.
pub fn mapped_source_splices(
    source: &str,
    map: &InlineSourceMap,
    visible: Range<usize>,
    insert: &str,
    affinity: crate::typeset::document_model::SourceAffinity,
) -> Result<Vec<Splice>, MappedEditError> {
    if !map.is_valid_for(source)
        || visible.start > visible.end
        || visible.end > map.visible_text.len()
        || !map.visible_text.is_char_boundary(visible.start)
        || !map.visible_text.is_char_boundary(visible.end)
    {
        return Err(MappedEditError::InvalidSelection);
    }
    if visible.is_empty() && insert.is_empty() {
        return Ok(Vec::new());
    }

    let mut prepend_list_space = false;
    let insertion_at = map
        .source_at_visible(VisibleByte::new(visible.start), affinity)
        .or_else(|| {
            let range = map.leaf_source_range();
            let raw = source.get(range.clone())?;
            let line = raw.trim_end_matches(['\r', '\n']);
            let line_end = range.start + line.len();
            if map.visible_text.is_empty() && line.trim().is_empty() {
                Some(SourceByte::new(range.start))
            } else if map.visible_text.is_empty() {
                let is_empty_list = parse_list_item_prefix(line)
                    .is_some_and(|parsed| line[parsed.content_start..].trim().is_empty());
                let trimmed = line.trim();
                let is_empty_heading =
                    (1..=6).contains(&trimmed.len()) && trimmed.bytes().all(|byte| byte == b'#');
                let is_empty_quote = trimmed.starts_with('>')
                    && trimmed
                        .bytes()
                        .all(|byte| matches!(byte, b'>' | b' ' | b'\t'));
                if is_empty_list || is_empty_heading || is_empty_quote {
                    prepend_list_space = !line.ends_with([' ', '\t']);
                    Some(SourceByte::new(line_end))
                } else {
                    None
                }
            } else {
                None
            }
        })
        .ok_or(MappedEditError::InvalidSelection)?;
    let insertion_at = insertion_at.get();
    let mut edits = Vec::new();
    if !visible.is_empty() {
        let mut selected_any = false;
        for segment in &map.segments {
            let start = visible.start.max(segment.visible.start);
            let end = visible.end.min(segment.visible.end);
            if start >= end {
                continue;
            }
            selected_any = true;
            let source_range = match segment.kind {
                InlineSourceKind::Literal => {
                    if segment.source.end.get() - segment.source.start.get()
                        != segment.visible.len()
                    {
                        return Err(MappedEditError::InvalidMap);
                    }
                    segment.source.start.get() + start - segment.visible.start
                        ..segment.source.start.get() + end - segment.visible.start
                }
                InlineSourceKind::Decoded => {
                    if start != segment.visible.start || end != segment.visible.end {
                        return Err(MappedEditError::PartialDecodedSequence);
                    }
                    segment.source.start.get()..segment.source.end.get()
                }
                InlineSourceKind::Object | InlineSourceKind::Math => {
                    return Err(MappedEditError::ObjectIsAtomic);
                }
                InlineSourceKind::SoftBreak | InlineSourceKind::HardBreak => {
                    let next = map
                        .segments
                        .iter()
                        .find(|next| next.visible.start == segment.visible.end)
                        .ok_or(MappedEditError::StructuralBreak)?;
                    let next_token_start = next
                        .marks
                        .iter()
                        .filter_map(|id| map.syntax.iter().find(|syntax| syntax.id == *id))
                        .map(|syntax| syntax.opening.start.get())
                        .filter(|start| *start >= segment.source.end.get())
                        .min()
                        .unwrap_or(next.source.start.get())
                        .min(next.source.start.get());
                    let gap = segment.source.end.get()..next_token_start;
                    if !source
                        .get(gap)
                        .is_some_and(|text| text.bytes().all(|b| matches!(b, b' ' | b'\t' | b'>')))
                    {
                        return Err(MappedEditError::StructuralBreak);
                    }
                    segment.source.start.get()..next_token_start
                }
            };
            edits.push(Splice {
                expected: source
                    .get(source_range.clone())
                    .ok_or(MappedEditError::InvalidMap)?
                    .to_owned(),
                range: graphite_core::document_edits::source_range(source_range),
                insert: String::new(),
            });
        }
        if !selected_any {
            return Err(MappedEditError::InvalidSelection);
        }

        for syntax in &map.syntax {
            let covered: Vec<_> = map
                .segments
                .iter()
                .filter(|segment| segment.marks.contains(&syntax.id))
                .collect();
            let (Some(first), Some(last)) = (covered.first(), covered.last()) else {
                continue;
            };
            if visible.start <= first.visible.start
                && visible.end >= last.visible.end
                && (insert.is_empty()
                    || syntax.mark != InlineMark::Link
                    || visible.start != first.visible.start
                    || visible.end != last.visible.end)
                && (syntax.mark != InlineMark::Code || insert.is_empty())
            {
                for range in [&syntax.opening, &syntax.closing] {
                    if range.is_empty() {
                        continue;
                    }
                    let start = range.start.get();
                    let end = range.end.get();
                    edits.push(Splice {
                        expected: source
                            .get(start..end)
                            .ok_or(MappedEditError::InvalidMap)?
                            .to_owned(),
                        range: graphite_core::document_edits::source_range(start..end),
                        insert: String::new(),
                    });
                }
            }
        }
    }
    if !insert.is_empty() {
        // A space at the end of a paragraph needs an entity to survive parsing.
        // Once typing makes it interior, keep the resulting Markdown readable.
        let restore_space = visible.is_empty()
            && visible.start == map.visible_text.len()
            && visible.start > 1
            && insert.starts_with(char::is_alphanumeric)
            && map.segments.last().is_some_and(|last| {
                last.kind == InlineSourceKind::Decoded
                    && last.marks.is_empty()
                    && last.source.end.get() == insertion_at
                    && source.get(last.source.start.get()..insertion_at) == Some("&#32;")
            });
        let prefix = if restore_space { "&#32;" } else { "" };
        edits.push(Splice {
            range: graphite_core::document_edits::source_range(
                insertion_at - prefix.len()..insertion_at,
            ),
            expected: prefix.to_owned(),
            insert: if restore_space || prepend_list_space {
                format!(" {insert}")
            } else {
                insert.to_owned()
            },
        });
    }
    let longest_backtick_run = insert
        .split(|ch| ch != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    if longest_backtick_run > 0 {
        for syntax in map
            .syntax
            .iter()
            .filter(|syntax| syntax.mark == InlineMark::Code)
        {
            let contains_selection = map
                .segments
                .iter()
                .filter(|segment| segment.marks.contains(&syntax.id))
                .any(|segment| {
                    if visible.is_empty() {
                        visible.start >= segment.visible.start
                            && visible.start <= segment.visible.end
                    } else {
                        visible.start < segment.visible.end && segment.visible.start < visible.end
                    }
                });
            if !contains_selection {
                continue;
            }
            let opening = source
                .get(syntax.opening.start.get()..syntax.opening.end.get())
                .ok_or(MappedEditError::InvalidMap)?;
            if longest_backtick_run < opening.len() {
                continue;
            }
            let delimiter_len = longest_backtick_run.max(opening.len()) + 1;
            let delimiter = "`".repeat(delimiter_len);
            let opening_text = source
                .get(syntax.opening.start.get()..syntax.opening.end.get())
                .ok_or(MappedEditError::InvalidMap)?
                .to_owned();
            let closing_text = source
                .get(syntax.closing.start.get()..syntax.closing.end.get())
                .ok_or(MappedEditError::InvalidMap)?
                .to_owned();
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(
                    syntax.opening.start.get()..syntax.opening.end.get(),
                ),
                expected: opening_text,
                insert: format!("{delimiter} "),
            });
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(
                    syntax.closing.start.get()..syntax.closing.end.get(),
                ),
                expected: closing_text,
                insert: format!(" {delimiter}"),
            });
        }
    }
    edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut compacted: Vec<Splice> = Vec::with_capacity(edits.len());
    for edit in edits {
        if let Some(previous) = compacted.last_mut()
            && previous.insert.is_empty()
            && edit.insert.is_empty()
            && previous.range.end == edit.range.start
        {
            previous.range.end = edit.range.end;
            previous.expected.push_str(&edit.expected);
        } else {
            compacted.push(edit);
        }
    }
    Ok(compacted)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossParagraphSplice {
    pub splices: Vec<Splice>,
    pub expected_visible: String,
    pub first_block_index: usize,
    pub last_block_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedMultilineInsert {
    pub source_text: String,
    pub inherits_marks: bool,
}

pub fn split_multiline_paste(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .filter(|part| !part.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn mapped_multiline_insert(
    source: &str,
    map: &InlineSourceMap,
    caret: usize,
    affinity: SourceAffinity,
    parts: &[&str],
    inherit_inline_style: bool,
) -> Result<MappedMultilineInsert, MappedEditError> {
    if !map.is_valid_for(source) || parts.len() < 2 || parts.iter().any(|part| part.is_empty()) {
        return Err(MappedEditError::InvalidSelection);
    }
    let probe = match affinity {
        SourceAffinity::Downstream => caret.min(map.visible_text.len().saturating_sub(1)),
        SourceAffinity::Upstream => caret.saturating_sub(1),
    };
    let active_marks = map
        .segments
        .iter()
        .find(|segment| segment.visible.contains(&probe))
        .map(|segment| segment.marks.clone())
        .unwrap_or_default();
    let inherits_marks = inherit_inline_style && !active_marks.is_empty();
    if !inherits_marks {
        return Ok(MappedMultilineInsert {
            source_text: parts.join("\n\n"),
            inherits_marks: false,
        });
    }
    let mut openings = Vec::with_capacity(active_marks.len());
    let mut closings = Vec::with_capacity(active_marks.len());
    for mark_id in &active_marks {
        let syntax = map
            .syntax
            .iter()
            .find(|syntax| syntax.id == *mark_id)
            .ok_or(MappedEditError::InvalidMap)?;
        if syntax.mark == InlineMark::Image
            || (syntax.mark == InlineMark::Code && parts.iter().any(|part| part.contains('`')))
        {
            return Err(MappedEditError::ObjectIsAtomic);
        }
        openings.push(
            source
                .get(syntax.opening.start.get()..syntax.opening.end.get())
                .ok_or(MappedEditError::InvalidMap)?,
        );
        closings.push(
            source
                .get(syntax.closing.start.get()..syntax.closing.end.get())
                .ok_or(MappedEditError::InvalidMap)?,
        );
    }
    let open = openings.concat();
    let close = closings.into_iter().rev().collect::<Vec<_>>().concat();
    let mut source_text = String::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            source_text.push_str(&close);
            source_text.push_str("\n\n");
            source_text.push_str(&open);
        }
        source_text.push_str(part);
    }
    Ok(MappedMultilineInsert {
        source_text,
        inherits_marks: true,
    })
}

/// Build source edits for a selection across adjacent paragraph leaves.
pub fn mapped_cross_paragraph_splice(
    source: &str,
    document: &Document,
    maps: &[InlineSourceMap],
    first_map_index: usize,
    last_map_index: usize,
    first_offset: usize,
    first_affinity: SourceAffinity,
    last_offset: usize,
    last_affinity: SourceAffinity,
    insert: &str,
) -> Result<CrossParagraphSplice, MappedEditError> {
    if first_map_index >= last_map_index || insert.contains(['\n', '\r']) {
        return Err(MappedEditError::InvalidSelection);
    }
    let selected_maps = maps
        .get(first_map_index..=last_map_index)
        .ok_or(MappedEditError::InvalidSelection)?;
    let first_map = selected_maps
        .first()
        .ok_or(MappedEditError::InvalidSelection)?;
    let last_map = selected_maps
        .last()
        .ok_or(MappedEditError::InvalidSelection)?;
    if !first_map.is_valid_for(source) || !last_map.is_valid_for(source) {
        return Err(MappedEditError::InvalidMap);
    }
    let prefix = first_map
        .visible_text
        .get(..first_offset)
        .ok_or(MappedEditError::InvalidSelection)?;
    let suffix = last_map
        .visible_text
        .get(last_offset..)
        .ok_or(MappedEditError::InvalidSelection)?;
    let first_block_index = document
        .blocks
        .iter()
        .position(|block| {
            matches!(block, Block::Paragraph { .. })
                && block
                    .source_range()
                    .contains(&first_map.leaf_source.start.get())
        })
        .ok_or(MappedEditError::StructuralBreak)?;
    let last_block_index = document
        .blocks
        .iter()
        .position(|block| {
            matches!(block, Block::Paragraph { .. })
                && block
                    .source_range()
                    .contains(&last_map.leaf_source.start.get())
        })
        .ok_or(MappedEditError::StructuralBreak)?;
    if last_block_index <= first_block_index
        || selected_maps.len() != last_block_index - first_block_index + 1
        || document.blocks[first_block_index..=last_block_index]
            .iter()
            .any(|block| !matches!(block, Block::Paragraph { .. }))
        || selected_maps.iter().enumerate().any(|(offset, map)| {
            document.blocks.iter().position(|block| {
                matches!(block, Block::Paragraph { .. })
                    && block.source_range().contains(&map.leaf_source.start.get())
            }) != Some(first_block_index + offset)
        })
    {
        return Err(MappedEditError::StructuralBreak);
    }
    let mut splices = mapped_source_splices(
        source,
        first_map,
        first_offset..first_map.visible_text.len(),
        insert,
        first_affinity,
    )?;
    splices.extend(mapped_source_splices(
        source,
        last_map,
        0..last_offset,
        "",
        last_affinity,
    )?);
    let first_content_end = first_map
        .segments
        .iter()
        .map(|segment| segment.source.end.get())
        .chain(first_map.syntax.iter().flat_map(|syntax| {
            std::iter::once(syntax.opening.end.get())
                .chain(std::iter::once(syntax.closing.end.get()))
                .chain(syntax.destination.iter().map(|range| range.end.get()))
        }))
        .max()
        .ok_or(MappedEditError::InvalidMap)?;
    let last_content_start = last_map
        .segments
        .iter()
        .map(|segment| segment.source.start.get())
        .chain(last_map.syntax.iter().flat_map(|syntax| {
            std::iter::once(syntax.opening.start.get())
                .chain(std::iter::once(syntax.closing.start.get()))
                .chain(syntax.destination.iter().map(|range| range.start.get()))
        }))
        .min()
        .ok_or(MappedEditError::InvalidMap)?;
    let gap = first_content_end..last_content_start;
    if gap.start < gap.end {
        let expected = source.get(gap.clone()).ok_or(MappedEditError::InvalidMap)?;
        splices.push(Splice {
            range: graphite_core::document_edits::source_range(gap),
            expected: expected.to_owned(),
            insert: String::new(),
        });
    }
    splices.sort_by_key(|splice| (splice.range.start, splice.range.end));
    if splices
        .windows(2)
        .any(|pair| pair[0].range.end > pair[1].range.start)
    {
        return Err(MappedEditError::InvalidMap);
    }
    Ok(CrossParagraphSplice {
        splices,
        expected_visible: format!("{prefix}{insert}{suffix}"),
        first_block_index,
        last_block_index,
    })
}

pub fn mapped_cross_paragraph_styles_preserved(
    first_before: &InlineSourceMap,
    last_before: &InlineSourceMap,
    after: &InlineSourceMap,
    source: &str,
    updated_source: &str,
    first_prefix_end: usize,
    last_suffix_start: usize,
    after_suffix_start: usize,
) -> bool {
    if first_prefix_end > first_before.visible_text.len()
        || last_suffix_start > last_before.visible_text.len()
    {
        return false;
    }
    mapped_style_range_preserved(
        first_before,
        after,
        source,
        updated_source,
        0..first_prefix_end,
        0,
    ) && mapped_style_range_preserved(
        last_before,
        after,
        source,
        updated_source,
        last_suffix_start..last_before.visible_text.len(),
        after_suffix_start,
    )
}

pub fn mapped_style_range_preserved(
    before: &InlineSourceMap,
    after: &InlineSourceMap,
    source: &str,
    updated_source: &str,
    visible: Range<usize>,
    after_start: usize,
) -> bool {
    if !before.is_valid_for(source)
        || !after.is_valid_for(updated_source)
        || visible.start > visible.end
        || visible.end > before.visible_text.len()
    {
        return false;
    }
    for (offset, _) in before.visible_text[visible.clone()].char_indices() {
        let before_offset = visible.start + offset;
        let after_offset = after_start + offset;
        if mapped_style_signature(before, source, before_offset)
            != mapped_style_signature(after, updated_source, after_offset)
        {
            return false;
        }
    }
    true
}

pub fn mapped_multiline_inserted_styles_match(
    before: &InlineSourceMap,
    after: &[InlineSourceMap],
    source: &str,
    updated_source: &str,
    caret: usize,
    affinity: SourceAffinity,
    prefix_len: usize,
    parts: &[&str],
    inherits_marks: bool,
) -> bool {
    if !before.is_valid_for(source) || after.len() != parts.len() {
        return false;
    }
    let probe = match affinity {
        SourceAffinity::Downstream => caret.min(before.visible_text.len().saturating_sub(1)),
        SourceAffinity::Upstream => caret.saturating_sub(1),
    };
    let inherited = if inherits_marks {
        mapped_style_signature(before, source, probe)
    } else {
        Vec::new()
    };
    for (index, (map, part)) in after.iter().zip(parts).enumerate() {
        if !map.is_valid_for(updated_source) {
            return false;
        }
        let start = if index == 0 { prefix_len } else { 0 };
        for (offset, _) in part.char_indices() {
            if mapped_style_signature(map, updated_source, start + offset) != inherited {
                return false;
            }
        }
    }
    true
}

fn mapped_style_signature(
    map: &InlineSourceMap,
    source: &str,
    visible_byte: usize,
) -> Vec<(String, String)> {
    let mut styles: Vec<_> = map
        .segments
        .iter()
        .find(|segment| segment.visible.contains(&visible_byte))
        .into_iter()
        .flat_map(|segment| segment.marks.iter())
        .filter_map(|mark_id| {
            let syntax = map.syntax.iter().find(|syntax| syntax.id == *mark_id)?;
            let destination = syntax
                .destination
                .as_ref()
                .and_then(|range| source.get(range.start.get()..range.end.get()))
                .unwrap_or_default();
            Some((format!("{:?}", syntax.mark), destination.to_owned()))
        })
        .collect();
    styles.sort();
    styles
}

/// Verify a proposed leaf replacement against a fresh authoritative parse.
pub fn mapped_toggle_mark_splices(
    source: &str,
    map: &InlineSourceMap,
    visible: Range<usize>,
    mark: InlineMark,
    affinity: SourceAffinity,
) -> Result<Vec<Splice>, MappedEditError> {
    if !map.is_valid_for(source)
        || visible.start >= visible.end
        || visible.end > map.visible_text.len()
        || !map.visible_text.is_char_boundary(visible.start)
        || !map.visible_text.is_char_boundary(visible.end)
        || matches!(mark, InlineMark::Link | InlineMark::Image)
    {
        return Err(MappedEditError::InvalidSelection);
    }
    let selected: Vec<_> = map
        .segments
        .iter()
        .filter(|segment| {
            segment.visible.start < visible.end && visible.start < segment.visible.end
        })
        .collect();
    if selected.is_empty()
        || selected.iter().any(|segment| {
            matches!(
                segment.kind,
                InlineSourceKind::Object
                    | InlineSourceKind::SoftBreak
                    | InlineSourceKind::HardBreak
            ) || ((visible.start > segment.visible.start || visible.end < segment.visible.end)
                && (segment.kind != InlineSourceKind::Literal
                    || segment.source.end.get() - segment.source.start.get()
                        != segment.visible.len()))
        })
    {
        return Err(MappedEditError::ObjectIsAtomic);
    }
    let source_start = map
        .source_at_visible(VisibleByte::new(visible.start), SourceAffinity::Downstream)
        .ok_or(MappedEditError::InvalidSelection)?;
    let _ = affinity;
    let source_end = map
        .source_at_visible(VisibleByte::new(visible.end), SourceAffinity::Upstream)
        .ok_or(MappedEditError::InvalidSelection)?;
    let source_start = source_start.get();
    let source_end = source_end.get();
    if source_start >= source_end {
        return Err(MappedEditError::InvalidSelection);
    }

    let active = map.syntax.iter().find(|syntax| {
        syntax.mark == mark
            && selected
                .iter()
                .all(|segment| segment.marks.contains(&syntax.id))
    });
    if let Some(syntax) = active {
        let marked_start = map
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&syntax.id))
            .map(|segment| segment.visible.start)
            .min()
            .ok_or(MappedEditError::InvalidMap)?;
        let marked_end = map
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&syntax.id))
            .map(|segment| segment.visible.end)
            .max()
            .ok_or(MappedEditError::InvalidMap)?;
        if visible.start < marked_start || visible.end > marked_end {
            return Err(MappedEditError::InvalidSelection);
        }
        let open = source
            .get(syntax.opening.start.get()..syntax.opening.end.get())
            .ok_or(MappedEditError::InvalidMap)?
            .to_owned();
        let close = source
            .get(syntax.closing.start.get()..syntax.closing.end.get())
            .ok_or(MappedEditError::InvalidMap)?
            .to_owned();
        if visible.start == marked_start && visible.end == marked_end {
            return Ok(vec![
                Splice {
                    range: graphite_core::document_edits::source_range(
                        syntax.opening.start.get()..syntax.opening.end.get(),
                    ),
                    expected: open.clone(),
                    insert: String::new(),
                },
                Splice {
                    range: graphite_core::document_edits::source_range(
                        syntax.closing.start.get()..syntax.closing.end.get(),
                    ),
                    expected: close.clone(),
                    insert: String::new(),
                },
            ]);
        }
        let marked_source_start = map
            .source_at_visible(VisibleByte::new(marked_start), SourceAffinity::Downstream)
            .ok_or(MappedEditError::InvalidMap)?;
        let marked_source_end = map
            .source_at_visible(VisibleByte::new(marked_end), SourceAffinity::Upstream)
            .ok_or(MappedEditError::InvalidMap)?;
        let marked_source_start = marked_source_start.get();
        let marked_source_end = marked_source_end.get();
        let mut edits = vec![
            Splice {
                range: graphite_core::document_edits::source_range(
                    syntax.opening.start.get()..syntax.opening.end.get(),
                ),
                expected: open.clone(),
                insert: String::new(),
            },
            Splice {
                range: graphite_core::document_edits::source_range(
                    syntax.closing.start.get()..syntax.closing.end.get(),
                ),
                expected: close.clone(),
                insert: String::new(),
            },
        ];
        if visible.start > marked_start {
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(
                    marked_source_start..marked_source_start,
                ),
                expected: String::new(),
                insert: open.clone(),
            });
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(source_start..source_start),
                expected: String::new(),
                insert: close.clone(),
            });
        }
        if visible.end < marked_end {
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(source_end..source_end),
                expected: String::new(),
                insert: open,
            });
            edits.push(Splice {
                range: graphite_core::document_edits::source_range(
                    marked_source_end..marked_source_end,
                ),
                expected: String::new(),
                insert: close,
            });
        }
        return Ok(edits);
    }

    let delimiter = map
        .syntax
        .iter()
        .find(|syntax| syntax.mark == mark)
        .and_then(|syntax| source.get(syntax.opening.start.get()..syntax.opening.end.get()))
        .map(str::to_owned)
        .unwrap_or_else(|| match mark {
            InlineMark::Strong => "**".to_owned(),
            InlineMark::Emphasis => "*".to_owned(),
            InlineMark::Strikethrough => "~~".to_owned(),
            InlineMark::Code => "`".to_owned(),
            InlineMark::Link | InlineMark::Image => unreachable!(),
        });
    Ok(vec![
        Splice {
            range: graphite_core::document_edits::source_range(source_start..source_start),
            expected: String::new(),
            insert: delimiter.clone(),
        },
        Splice {
            range: graphite_core::document_edits::source_range(source_end..source_end),
            expected: String::new(),
            insert: delimiter,
        },
    ])
}

pub fn mapped_format_matches(
    source: &str,
    updated_source: &str,
    before: &InlineSourceMap,
    after: &InlineSourceMap,
    visible: Range<usize>,
    mark: InlineMark,
    marked_after: bool,
) -> bool {
    if !before.is_valid_for(source)
        || !after.is_valid_for(updated_source)
        || before.visible_text != after.visible_text
        || visible.start >= visible.end
        || visible.end > before.visible_text.len()
    {
        return false;
    }
    for (offset, _) in before.visible_text.char_indices() {
        let before_marks = mark_stack_at(before, offset, &[]);
        let after_marks = mark_stack_at(after, offset, &[]);
        if visible.contains(&offset) {
            if after_marks.contains(&mark) != marked_after {
                return false;
            }
        } else if before_marks != after_marks {
            return false;
        }
    }
    let link_syntax = |map: &InlineSourceMap, text: &str| {
        let mut links: Vec<_> = map
            .syntax
            .iter()
            .filter(|syntax| syntax.mark == InlineMark::Link)
            .filter_map(|syntax| {
                Some((
                    text.get(syntax.opening.start.get()..syntax.opening.end.get())?
                        .to_owned(),
                    text.get(syntax.closing.start.get()..syntax.closing.end.get())?
                        .to_owned(),
                ))
            })
            .collect();
        links.sort();
        links
    };
    link_syntax(before, source) == link_syntax(after, updated_source)
}

/// A literal space can disappear at a paragraph edge or invalidate emphasis.
/// Retry with entities only when the ordinary Markdown edit failed validation.
pub fn literal_retry_splices(
    source: &str,
    map: &InlineSourceMap,
    visible: Range<usize>,
    edits: &[Splice],
) -> Option<Vec<Splice>> {
    let mut retry = edits.to_vec();
    for edit in &mut retry {
        if !edit.insert.is_empty() {
            edit.insert = edit
                .insert
                .chars()
                .map(|ch| {
                    if ch == ' ' || ch.is_ascii_punctuation() {
                        format!("&#{};", ch as u32)
                    } else {
                        ch.to_string()
                    }
                })
                .collect();
        }
    }
    // Deleting the last word can expose a previously internal space.
    for segment in &map.segments {
        if (segment.visible.end == visible.start || segment.visible.start == visible.end)
            && segment.kind == InlineSourceKind::Literal
            && source.get(segment.source.start.get()..segment.source.end.get())? == " "
        {
            retry.push(Splice {
                range: segment.source.clone(),
                expected: " ".into(),
                insert: "&#32;".into(),
            });
        }
    }
    (retry != edits).then_some(retry)
}

pub fn mapped_replacement_matches(
    source: &str,
    updated_source: &str,
    before: &InlineSourceMap,
    after: &InlineSourceMap,
    visible: Range<usize>,
    insert: &str,
    affinity: crate::typeset::document_model::SourceAffinity,
) -> bool {
    let same_leaf_start = before.leaf_source.start == after.leaf_source.start
        || ((before.visible_text.is_empty() || after.visible_text.is_empty())
            && after.leaf_source.start.get() <= before.leaf_source.end.get().saturating_add(1)
            && before.leaf_source.start.get() <= after.leaf_source.end.get().saturating_add(1));
    if !before.is_valid_for(source)
        || !after.is_valid_for(updated_source)
        || !same_leaf_start
        || visible.start > visible.end
        || visible.end > before.visible_text.len()
    {
        return false;
    }
    let mut expected = before.visible_text.clone();
    if expected.get(visible.clone()).is_none() {
        return false;
    }
    expected.replace_range(visible.clone(), insert);
    if after.visible_text != expected {
        return false;
    }

    let removed_marks: Vec<_> = before
        .syntax
        .iter()
        .filter(|syntax| {
            let covered: Vec<_> = before
                .segments
                .iter()
                .filter(|segment| segment.marks.contains(&syntax.id))
                .collect();
            matches!((covered.first(), covered.last()), (Some(first), Some(last))
                if visible.start <= first.visible.start && visible.end >= last.visible.end
                && (insert.is_empty() || syntax.mark != InlineMark::Link || visible.start != first.visible.start || visible.end != last.visible.end))
        })
        .map(|syntax| syntax.id)
        .collect();
    for (offset, _) in before.visible_text.char_indices() {
        if visible.contains(&offset) {
            continue;
        }
        let mapped_offset = if offset >= visible.end {
            offset - (visible.end - visible.start) + insert.len()
        } else {
            offset
        };
        if mark_stack_at(before, offset, &[]) != mark_stack_at(after, mapped_offset, &[]) {
            return false;
        }
    }

    if !insert.is_empty() && removed_marks.is_empty() {
        // At either end only one adjacent run exists. Mirror source_at_visible's
        // fallback so typing at the end of a styled leaf retains its marks.
        let probe = match affinity {
            SourceAffinity::Downstream => visible
                .start
                .min(before.visible_text.len().saturating_sub(1)),
            SourceAffinity::Upstream => visible.start.saturating_sub(1),
        };
        let inherited = mark_stack_at(before, probe, &[]);
        for (relative, _) in insert.char_indices() {
            if mark_stack_at(after, visible.start + relative, &[]) != inherited {
                return false;
            }
        }
    }

    let preserved_links = |map: &InlineSourceMap, text: &str, omit: &[InlineMarkId]| {
        let mut links: Vec<_> = map
            .syntax
            .iter()
            .filter(|syntax| syntax.mark == InlineMark::Link && !omit.contains(&syntax.id))
            .filter_map(|syntax| {
                Some((
                    text.get(syntax.opening.start.get()..syntax.opening.end.get())?
                        .to_owned(),
                    text.get(syntax.closing.start.get()..syntax.closing.end.get())?
                        .to_owned(),
                ))
            })
            .collect();
        links.sort();
        links
    };
    let after_links = preserved_links(after, updated_source, &[]);
    let before_links = preserved_links(before, source, &removed_marks);
    after_links == before_links
}

fn mark_stack_at(
    map: &InlineSourceMap,
    visible_byte: usize,
    excluded: &[InlineMarkId],
) -> Vec<crate::typeset::document_model::InlineMark> {
    let index = map
        .segments
        .partition_point(|segment| segment.visible.end <= visible_byte);
    let Some(segment) = map
        .segments
        .get(index)
        .filter(|segment| segment.visible.contains(&visible_byte))
    else {
        return Vec::new();
    };
    segment
        .marks
        .iter()
        .filter(|id| !excluded.contains(id))
        .filter_map(|id| map.syntax.iter().find(|syntax| syntax.id == *id))
        .map(|syntax| syntax.mark)
        .collect()
}

pub fn toggle_task_marker(source: &str, marker_start: usize) -> Option<String> {
    let end = marker_start.checked_add(3)?;
    let replacement = match source.get(marker_start..end)? {
        "[ ]" => "[x]",
        "[x]" | "[X]" => "[ ]",
        _ => return None,
    };
    let mut updated = source.to_owned();
    updated.replace_range(marker_start..end, replacement);
    Some(updated)
}

/// Parses Markdown/MDX source into a typed `Document` with source ranges,
/// frontmatter, outline headings, math, Mermaid, chart/workspace-viz blocks, and footnotes.
pub fn parse_markdown_to_document(source: &str, fallback_title: &str) -> Document {
    parse_markdown_to_document_mapped(source, fallback_title).document
}

fn local_paragraph_inlines_supported(inlines: &[Inline]) -> bool {
    inlines.iter().all(|inline| match inline {
        Inline::Text(_) => true,
        Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children) => {
            local_paragraph_inlines_supported(children)
        }
        Inline::Link { text, .. } => local_paragraph_inlines_supported(text),
        Inline::Code(_)
        | Inline::MathInline(_)
        | Inline::Image { .. }
        | Inline::FootnoteRef(_)
        | Inline::SoftBreak
        | Inline::HardBreak => false,
    })
}

fn shift_local_source_range(range: &Range<usize>, splice: &Splice) -> Option<Range<usize>> {
    let delta = splice.insert.len() as isize - splice.expected.len() as isize;
    if range.end <= splice.range.start.get() {
        Some(range.clone())
    } else if range.start >= splice.range.end.get() {
        Some(range.start.checked_add_signed(delta)?..range.end.checked_add_signed(delta)?)
    } else {
        None
    }
}

fn reconcile_local_mark_ids(
    previous: &InlineSourceMap,
    current: &mut InlineSourceMap,
    splice: &Splice,
) {
    let mut remapped = std::collections::HashMap::new();
    for syntax in &mut current.syntax {
        if let Some(old) = previous.syntax.iter().find(|old| {
            old.mark == syntax.mark
                && shift_local_source_range(
                    &(old.opening.start.get()..old.opening.end.get()),
                    splice,
                )
                .map(|range| SourceByte::new(range.start)..SourceByte::new(range.end))
                .as_ref()
                    == Some(&syntax.opening)
                && shift_local_source_range(
                    &(old.closing.start.get()..old.closing.end.get()),
                    splice,
                )
                .map(|range| SourceByte::new(range.start)..SourceByte::new(range.end))
                .as_ref()
                    == Some(&syntax.closing)
                && match (&old.destination, &syntax.destination) {
                    (Some(before), Some(after)) => {
                        shift_local_source_range(&(before.start.get()..before.end.get()), splice)
                            .map(|range| SourceByte::new(range.start)..SourceByte::new(range.end))
                            .as_ref()
                            == Some(after)
                    }
                    (None, None) => true,
                    _ => false,
                }
        }) {
            remapped.insert(syntax.id, old.id);
            syntax.id = old.id;
        }
    }
    for segment in &mut current.segments {
        for mark in &mut segment.marks {
            if let Some(previous_id) = remapped.get(mark) {
                *mark = *previous_id;
            }
        }
    }
}

pub(crate) struct LocalParagraphPatch {
    pub block_index: usize,
    pub block: Block,
    pub map_index: usize,
    pub map: InlineSourceMap,
    pub old_block_end: usize,
    pub delta: isize,
}

fn shift_range_saturating(range: &mut Range<usize>, delta: isize) {
    range.start = range.start.saturating_add_signed(delta);
    range.end = range.end.saturating_add_signed(delta);
}

fn shift_source_range_saturating(range: &mut Range<SourceByte>, delta: isize) {
    range.start = SourceByte::new(range.start.get().saturating_add_signed(delta));
    range.end = SourceByte::new(range.end.get().saturating_add_signed(delta));
}

fn shift_block_ranges(block: &mut Block, delta: isize) {
    match block {
        Block::Heading { source_range, .. }
        | Block::Paragraph { source_range, .. }
        | Block::BlockQuote { source_range, .. }
        | Block::List { source_range, .. }
        | Block::CodeFence { source_range, .. }
        | Block::MathDisplay { source_range, .. }
        | Block::Mermaid { source_range, .. }
        | Block::VizBlock { source_range, .. }
        | Block::Table { source_range, .. }
        | Block::ThematicBreak { source_range }
        | Block::InertHtml { source_range, .. } => shift_range_saturating(source_range, delta),
    }
    match block {
        Block::BlockQuote { blocks, .. } => {
            for child in blocks {
                shift_block_ranges(child, delta);
            }
        }
        Block::List { items, .. } => {
            for item in items {
                shift_range_saturating(&mut item.source_range, delta);
                if let Some(marker) = item.task_marker_start.as_mut() {
                    *marker = marker.saturating_add_signed(delta);
                }
            }
        }
        Block::Table { headers, rows, .. } => {
            for cell in headers.iter_mut().chain(rows.iter_mut().flatten()) {
                shift_range_saturating(&mut cell.source_range, delta);
            }
        }
        _ => {}
    }
}

fn shift_inline_map_source_ranges(map: &mut InlineSourceMap, delta: isize) {
    shift_source_range_saturating(&mut map.leaf_source, delta);
    for segment in &mut map.segments {
        shift_source_range_saturating(&mut segment.source, delta);
    }
    for syntax in &mut map.syntax {
        shift_source_range_saturating(&mut syntax.opening, delta);
        shift_source_range_saturating(&mut syntax.closing, delta);
        if let Some(destination) = &mut syntax.destination {
            shift_source_range_saturating(destination, delta);
        }
    }
}

impl LocalParagraphPatch {
    pub fn apply_to(self, document: &mut Document, maps: &mut [InlineSourceMap]) -> bool {
        if self.block_index >= document.blocks.len()
            || self.map_index >= maps.len()
            || self.block_index + 1 > document.blocks.len()
        {
            return false;
        }
        document.blocks[self.block_index] = self.block;
        for block in document.blocks.iter_mut().skip(self.block_index + 1) {
            shift_block_ranges(block, self.delta);
        }
        for heading in &mut document.outline {
            if heading.source_range.start >= self.old_block_end {
                shift_range_saturating(&mut heading.source_range, self.delta);
            }
        }
        maps[self.map_index] = self.map;
        for map in maps.iter_mut().skip(self.map_index + 1) {
            shift_inline_map_source_ranges(map, self.delta);
        }
        true
    }
}

pub(crate) fn prepare_local_paragraph_patch(
    original_source: &str,
    fallback_title: &str,
    document: &Document,
    maps: &[InlineSourceMap],
    block_index: usize,
    map_index: usize,
    splice: &Splice,
    expected_visible: &str,
) -> Option<LocalParagraphPatch> {
    let delta = splice.insert.len() as isize - splice.expected.len() as isize;
    if splice.range.end.get() > original_source.len()
        || !original_source.is_char_boundary(splice.range.start.get())
        || !original_source.is_char_boundary(splice.range.end.get())
        || original_source.get(splice.range.start.get()..splice.range.end.get())? != splice.expected
        || splice.insert.contains([
            '\n', '\r', '*', '_', '`', '~', '$', '[', ']', '!', '\\', '<', '>', '|', '{', '}',
        ])
    {
        return None;
    }
    let Block::Paragraph {
        inlines,
        source_range: old_block_range,
    } = document.blocks.get(block_index)?
    else {
        return None;
    };
    if !local_paragraph_inlines_supported(inlines) {
        return None;
    }
    let old_block_range = old_block_range.clone();
    let original_paragraph_source = original_source.get(old_block_range.clone())?;
    if splice.range.start.get() < old_block_range.start
        || splice.range.end.get() > old_block_range.end
    {
        return None;
    }
    let local_splice = Splice {
        range: graphite_core::document_edits::source_range(
            splice.range.start.get() - old_block_range.start
                ..splice.range.end.get() - old_block_range.start,
        ),
        expected: splice.expected.clone(),
        insert: splice.insert.clone(),
    };
    let updated_paragraph_source =
        graphite_core::document_edits::apply_splices(original_paragraph_source, &[local_splice])
            .ok()?
            .content;
    let old_map = maps.get(map_index)?.clone();
    if old_map.segments.iter().any(|segment| {
        !matches!(
            segment.kind,
            InlineSourceKind::Literal | InlineSourceKind::Decoded
        )
    }) || !old_map.is_valid_for(original_source)
        || old_map.leaf_source.start.get() < old_block_range.start
        || old_map.leaf_source.end.get() > old_block_range.end
        || splice.range.start.get() < old_map.leaf_source.start.get()
        || splice.range.end.get() > old_map.leaf_source.end.get()
    {
        return None;
    }
    let mut local = parse_markdown_to_document_mapped(&updated_paragraph_source, fallback_title);
    // Markdown drops an empty paragraph. Keep a zero-width caret target in
    // the active layout without writing a placeholder into the document.
    if expected_visible.is_empty()
        && splice.insert.is_empty()
        && matches!(updated_paragraph_source.as_str(), "" | "\n")
        && local.document.blocks.is_empty()
        && local.inline_source_maps.is_empty()
    {
        let empty = SourceByte::new(0)..SourceByte::new(0);
        local.document.blocks.push(Block::Paragraph {
            inlines: Vec::new(),
            source_range: 0..updated_paragraph_source.len(),
        });
        local.inline_source_maps.push(InlineSourceMap {
            leaf_id: old_map.leaf_id,
            leaf_source: empty.clone(),
            visible_text: String::new(),
            segments: vec![InlineSourceSegment {
                visible: 0..0,
                source: empty,
                kind: InlineSourceKind::Literal,
                marks: Vec::new(),
            }],
            syntax: Vec::new(),
        });
    }
    if local.document.frontmatter.is_some()
        || local.document.blocks.len() != 1
        || local.inline_source_maps.len() != 1
        || !matches!(
            local.document.blocks.first(),
            Some(Block::Paragraph { inlines, .. }) if local_paragraph_inlines_supported(inlines)
        )
        || local.inline_source_maps[0].visible_text != expected_visible
        || local.inline_source_maps[0].segments.iter().any(|segment| {
            !matches!(
                segment.kind,
                InlineSourceKind::Literal | InlineSourceKind::Decoded
            )
        })
    {
        return None;
    }
    let mut block = local.document.blocks.pop()?;
    match &mut block {
        Block::Heading { source_range, .. }
        | Block::Paragraph { source_range, .. }
        | Block::BlockQuote { source_range, .. }
        | Block::List { source_range, .. }
        | Block::CodeFence { source_range, .. }
        | Block::MathDisplay { source_range, .. }
        | Block::Mermaid { source_range, .. }
        | Block::VizBlock { source_range, .. }
        | Block::Table { source_range, .. }
        | Block::ThematicBreak { source_range }
        | Block::InertHtml { source_range, .. } => {
            source_range.start = source_range.start.checked_add(old_block_range.start)?;
            source_range.end = source_range.end.checked_add(old_block_range.start)?;
        }
    }
    let mut map = local.inline_source_maps.pop()?;
    map.leaf_id = old_map.leaf_id;
    for segment in &mut map.segments {
        segment.source.start = SourceByte::new(
            segment
                .source
                .start
                .get()
                .checked_add(old_block_range.start)?,
        );
        segment.source.end = SourceByte::new(
            segment
                .source
                .end
                .get()
                .checked_add(old_block_range.start)?,
        );
    }
    for syntax in &mut map.syntax {
        shift_source_range_saturating(&mut syntax.opening, old_block_range.start as isize);
        shift_source_range_saturating(&mut syntax.closing, old_block_range.start as isize);
        if let Some(destination) = &mut syntax.destination {
            shift_source_range_saturating(destination, old_block_range.start as isize);
        }
    }
    map.leaf_source.start = SourceByte::new(
        map.leaf_source
            .start
            .get()
            .checked_add(old_block_range.start)?,
    );
    map.leaf_source.end = SourceByte::new(
        map.leaf_source
            .end
            .get()
            .checked_add(old_block_range.start)?,
    );
    reconcile_local_mark_ids(&old_map, &mut map, splice);
    Some(LocalParagraphPatch {
        block_index,
        block,
        map_index,
        map,
        old_block_end: old_block_range.end,
        delta,
    })
}

/// Reparse one local top-level paragraph and shift unaffected source ranges.
/// Markdown constructs with document-wide meaning and structural syntax stay on
/// the authoritative full-document parser path.
pub(crate) fn reparse_local_paragraph(
    original_source: &str,
    updated_source: &str,
    fallback_title: &str,
    mut previous: MappedDocument,
    block_index: usize,
    map_index: usize,
    splice: &Splice,
    expected_visible: &str,
) -> Option<MappedDocument> {
    let delta = splice.insert.len() as isize - splice.expected.len() as isize;
    if splice.range.end.get() > original_source.len()
        || !original_source.is_char_boundary(splice.range.start.get())
        || !original_source.is_char_boundary(splice.range.end.get())
        || original_source.get(splice.range.start.get()..splice.range.end.get())? != splice.expected
        || updated_source.len() != original_source.len().checked_add_signed(delta)?
        || splice.insert.contains([
            '\n', '\r', '*', '_', '`', '~', '$', '[', ']', '!', '\\', '<', '>', '|', '{', '}',
        ])
    {
        return None;
    }
    let Block::Paragraph {
        inlines: old_inlines,
        source_range: old_block_range,
    } = previous.document.blocks.get(block_index)?
    else {
        return None;
    };
    if !local_paragraph_inlines_supported(old_inlines) {
        return None;
    }
    let old_block_range = old_block_range.clone();
    let old_map = previous.inline_source_maps.get(map_index)?.clone();
    if old_map.segments.iter().any(|segment| {
        !matches!(
            segment.kind,
            InlineSourceKind::Literal | InlineSourceKind::Decoded
        )
    }) || !old_map.is_valid_for(original_source)
        || old_map.leaf_source.start.get() < old_block_range.start
        || old_map.leaf_source.end.get() > old_block_range.end
        || splice.range.start.get() < old_map.leaf_source.start.get()
        || splice.range.end.get() > old_map.leaf_source.end.get()
    {
        return None;
    }
    let updated_paragraph_source = updated_source
        .get(old_block_range.start..old_block_range.end.checked_add_signed(delta)?)?;
    let mut local = parse_markdown_to_document_mapped(updated_paragraph_source, fallback_title);
    if local.document.frontmatter.is_some()
        || local.document.blocks.len() != 1
        || local.inline_source_maps.len() != 1
        || !matches!(
            local.document.blocks.first(),
            Some(Block::Paragraph { inlines, .. }) if local_paragraph_inlines_supported(inlines)
        )
        || local.inline_source_maps[0].visible_text != expected_visible
        || local.inline_source_maps[0].segments.iter().any(|segment| {
            !matches!(
                segment.kind,
                InlineSourceKind::Literal | InlineSourceKind::Decoded
            )
        })
    {
        return None;
    }
    let local_block = local.document.blocks.pop()?;
    let offset_block = |mut block: Block, base: usize| -> Option<Block> {
        match &mut block {
            Block::Heading { source_range, .. }
            | Block::Paragraph { source_range, .. }
            | Block::BlockQuote { source_range, .. }
            | Block::List { source_range, .. }
            | Block::CodeFence { source_range, .. }
            | Block::MathDisplay { source_range, .. }
            | Block::Mermaid { source_range, .. }
            | Block::VizBlock { source_range, .. }
            | Block::Table { source_range, .. }
            | Block::ThematicBreak { source_range }
            | Block::InertHtml { source_range, .. } => {
                source_range.start = source_range.start.checked_add(base)?;
                source_range.end = source_range.end.checked_add(base)?;
            }
        }
        Some(block)
    };
    let local_block = offset_block(local_block, old_block_range.start)?;
    previous.document.blocks[block_index] = local_block;
    fn shift_nested_block(block: &mut Block, delta: isize) -> Option<()> {
        let shift_range = |range: &mut Range<usize>| -> Option<()> {
            range.start = range.start.checked_add_signed(delta)?;
            range.end = range.end.checked_add_signed(delta)?;
            Some(())
        };
        match block {
            Block::Heading { source_range, .. }
            | Block::Paragraph { source_range, .. }
            | Block::BlockQuote { source_range, .. }
            | Block::List { source_range, .. }
            | Block::CodeFence { source_range, .. }
            | Block::MathDisplay { source_range, .. }
            | Block::Mermaid { source_range, .. }
            | Block::VizBlock { source_range, .. }
            | Block::Table { source_range, .. }
            | Block::ThematicBreak { source_range }
            | Block::InertHtml { source_range, .. } => shift_range(source_range)?,
        }
        match block {
            Block::BlockQuote { blocks, .. } => {
                for child in blocks {
                    shift_nested_block(child, delta)?;
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    shift_range(&mut item.source_range)?;
                    if let Some(marker) = item.task_marker_start.as_mut() {
                        *marker = marker.checked_add_signed(delta)?;
                    }
                }
            }
            Block::Table { headers, rows, .. } => {
                for cell in headers.iter_mut().chain(rows.iter_mut().flatten()) {
                    shift_range(&mut cell.source_range)?;
                }
            }
            _ => {}
        }
        Some(())
    }
    for (index, block) in previous.document.blocks.iter_mut().enumerate() {
        if index > block_index {
            shift_nested_block(block, delta)?;
        }
    }
    for heading in &mut previous.document.outline {
        if heading.source_range.start >= old_block_range.end {
            heading.source_range.start = heading.source_range.start.checked_add_signed(delta)?;
            heading.source_range.end = heading.source_range.end.checked_add_signed(delta)?;
        }
    }
    let local_map = local.inline_source_maps.pop()?;
    let mut local_map = local_map;
    local_map.leaf_id = old_map.leaf_id;
    for segment in &mut local_map.segments {
        segment.source.start = SourceByte::new(
            segment
                .source
                .start
                .get()
                .checked_add(old_block_range.start)?,
        );
        segment.source.end = SourceByte::new(
            segment
                .source
                .end
                .get()
                .checked_add(old_block_range.start)?,
        );
    }
    for syntax in &mut local_map.syntax {
        syntax.opening.start = SourceByte::new(
            syntax
                .opening
                .start
                .get()
                .checked_add(old_block_range.start)?,
        );
        syntax.opening.end = SourceByte::new(
            syntax
                .opening
                .end
                .get()
                .checked_add(old_block_range.start)?,
        );
        syntax.closing.start = SourceByte::new(
            syntax
                .closing
                .start
                .get()
                .checked_add(old_block_range.start)?,
        );
        syntax.closing.end = SourceByte::new(
            syntax
                .closing
                .end
                .get()
                .checked_add(old_block_range.start)?,
        );
        if let Some(destination) = &mut syntax.destination {
            destination.start =
                SourceByte::new(destination.start.get().checked_add(old_block_range.start)?);
            destination.end =
                SourceByte::new(destination.end.get().checked_add(old_block_range.start)?);
        }
    }
    local_map.leaf_source.start = SourceByte::new(
        local_map
            .leaf_source
            .start
            .get()
            .checked_add(old_block_range.start)?,
    );
    local_map.leaf_source.end = SourceByte::new(
        local_map
            .leaf_source
            .end
            .get()
            .checked_add(old_block_range.start)?,
    );
    reconcile_local_mark_ids(&old_map, &mut local_map, splice);
    previous.inline_source_maps[map_index] = local_map;
    for (index, map) in previous.inline_source_maps.iter_mut().enumerate() {
        if index <= map_index {
            continue;
        }
        map.leaf_source.start =
            SourceByte::new(map.leaf_source.start.get().checked_add_signed(delta)?);
        map.leaf_source.end = SourceByte::new(map.leaf_source.end.get().checked_add_signed(delta)?);
        for segment in &mut map.segments {
            segment.source.start =
                SourceByte::new(segment.source.start.get().checked_add_signed(delta)?);
            segment.source.end =
                SourceByte::new(segment.source.end.get().checked_add_signed(delta)?);
        }
        for syntax in &mut map.syntax {
            syntax.opening.start =
                SourceByte::new(syntax.opening.start.get().checked_add_signed(delta)?);
            syntax.opening.end =
                SourceByte::new(syntax.opening.end.get().checked_add_signed(delta)?);
            syntax.closing.start =
                SourceByte::new(syntax.closing.start.get().checked_add_signed(delta)?);
            syntax.closing.end =
                SourceByte::new(syntax.closing.end.get().checked_add_signed(delta)?);
            if let Some(destination) = &mut syntax.destination {
                destination.start =
                    SourceByte::new(destination.start.get().checked_add_signed(delta)?);
                destination.end = SourceByte::new(destination.end.get().checked_add_signed(delta)?);
            }
        }
    }
    Some(previous)
}

pub fn parse_markdown_to_document_mapped(source: &str, fallback_title: &str) -> MappedDocument {
    let frontmatter = parse_frontmatter(source);
    let body_offset = frontmatter
        .as_ref()
        .map(|f| f.body_start_offset)
        .unwrap_or(0);
    let raw_body = &source[body_offset..];
    let (normalized_body, removed_at) = normalize_latex_delimiters(raw_body);
    let body: &str = normalized_body.as_ref();
    // Each replaced inline delimiter removes one byte from the parser input.
    let source_offset =
        |offset| body_offset + offset + removed_at.partition_point(|&at| at <= offset);
    let title = frontmatter
        .as_ref()
        .and_then(|f| f.title.clone())
        .unwrap_or_else(|| fallback_title.to_string());

    let parser = Parser::new_ext(body, markdown_options()).into_offset_iter();

    let mut blocks: Vec<Block> = Vec::new();
    let mut outline: Vec<OutlineHeading> = Vec::new();
    let mut footnotes: HashMap<String, String> = HashMap::new();
    let mut slug_counts: HashMap<String, usize> = HashMap::new();

    let mut current_inlines: Vec<Inline> = Vec::new();
    let mut heading_level: Option<u8> = None;
    let mut heading_range: Range<usize> = 0..0;
    let mut in_paragraph = false;
    let mut para_range: Range<usize> = 0..0;
    let mut in_code: Option<(String, Option<String>, Vec<usize>, Range<usize>)> = None;
    let mut code_buf = String::new();
    let mut list_stack: Vec<ListFrame> = Vec::new();
    let mut quote_stack: Vec<(Vec<Block>, Range<usize>)> = Vec::new();

    let mut in_table = false;
    let mut table_alignments: Vec<TableAlignment> = Vec::new();
    let mut table_headers = Vec::new();
    let mut table_rows = Vec::new();
    let mut current_row = Vec::new();
    let mut table_cell_range = 0..0;
    let mut in_table_head = false;
    let mut table_range: Range<usize> = 0..0;

    let mut in_footnote: Option<String> = None;
    let mut footnote_buf = String::new();
    let mut inline_footnote_counter: usize = 0;

    let mut inline_stack: Vec<InlineFrame> = Vec::new();
    let mut next_mark_id = 1u64;
    let mut inline_source_maps: Vec<InlineSourceMap> = Vec::new();
    let mut inline_map_stack: Vec<Option<InlineSourceMap>> = Vec::new();

    let push_block = |block: Block,
                      quote_stack: &mut Vec<(Vec<Block>, Range<usize>)>,
                      blocks: &mut Vec<Block>| {
        if let Some((qblocks, _)) = quote_stack.last_mut() {
            qblocks.push(block);
        } else {
            blocks.push(block);
        }
    };

    for (event, rel_range) in parser {
        let range = source_offset(rel_range.start)..source_offset(rel_range.end);
        match &event {
            Event::End(
                TagEnd::Link
                | TagEnd::Image
                | TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough,
            ) => {
                let parent_count = inline_stack.len().saturating_sub(1);
                note_inline_content(&mut inline_stack[..parent_count], range.clone());
            }
            _ => note_inline_content(&mut inline_stack, range.clone()),
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    let lvl = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    };
                    heading_level = Some(lvl);
                    heading_range = range;
                    current_inlines.clear();
                    inline_map_stack.push(Some(InlineSourceMap {
                        leaf_id: 0,
                        leaf_source: SourceByte::new(heading_range.start)
                            ..SourceByte::new(heading_range.end),
                        visible_text: String::new(),
                        segments: Vec::new(),
                        syntax: Vec::new(),
                    }));
                }
                Tag::Paragraph => {
                    in_paragraph = true;
                    para_range = range.clone();
                    if list_stack.is_empty() {
                        current_inlines.clear();
                        inline_map_stack.push(Some(InlineSourceMap {
                            leaf_id: 0,
                            leaf_source: SourceByte::new(para_range.start)
                                ..SourceByte::new(para_range.end),
                            visible_text: String::new(),
                            segments: Vec::new(),
                            syntax: Vec::new(),
                        }));
                    } else if !current_inlines.is_empty() {
                        current_inlines.push(Inline::SoftBreak);
                        add_source_segment(
                            &mut inline_map_stack,
                            range.clone(),
                            source.get(range.clone()).unwrap_or_default(),
                            " ",
                            InlineSourceKind::SoftBreak,
                            &active_marks(&inline_stack),
                        );
                    }
                }
                Tag::BlockQuote(_) => {
                    quote_stack.push((Vec::new(), range));
                }
                Tag::CodeBlock(kind) => {
                    let raw_info = match kind {
                        CodeBlockKind::Fenced(info) => info.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    let mut parts = raw_info.split_whitespace();
                    let lang = parts.next().unwrap_or("").to_ascii_lowercase();
                    let mut filename = None;
                    let mut highlight_lines = Vec::new();
                    for p in parts {
                        if let Some(f) = p
                            .strip_prefix("filename=")
                            .or_else(|| p.strip_prefix("title="))
                            .or_else(|| p.strip_prefix("file="))
                        {
                            filename = Some(f.trim_matches('"').to_string());
                        } else if p.starts_with('{') && p.ends_with('}') {
                            highlight_lines.extend(parse_highlight_lines_token(p));
                        }
                    }
                    if !matches!(
                        lang.as_str(),
                        "mermaid" | "chart" | "workspace-viz" | "math" | "latex"
                    ) {
                        inline_map_stack.push(Some(InlineSourceMap {
                            leaf_id: 0,
                            leaf_source: SourceByte::new(range.start)..SourceByte::new(range.end),
                            visible_text: String::new(),
                            segments: Vec::new(),
                            syntax: Vec::new(),
                        }));
                    }
                    in_code = Some((lang, filename, highlight_lines, range));
                    code_buf.clear();
                }
                Tag::List(start) => {
                    if let Some(parent) = list_stack.last_mut() {
                        parent.current_item_range.end =
                            parent.current_item_range.end.min(range.start);
                    }
                    if let Some(Some(parent_map)) = inline_map_stack.last_mut() {
                        parent_map.leaf_source.end =
                            SourceByte::new(parent_map.leaf_source.end.get().min(range.start));
                    }
                    let saved = if !list_stack.is_empty() {
                        std::mem::take(&mut current_inlines)
                    } else {
                        Vec::new()
                    };
                    list_stack.push(ListFrame {
                        ordered: start.is_some(),
                        next_index: start.unwrap_or(1) as usize,
                        items: Vec::new(),
                        range,
                        saved_inlines: saved,
                        current_item_range: 0..0,
                        current_task_marker: None,
                    });
                }
                Tag::Item => {
                    if let Some(frame) = list_stack.last_mut() {
                        frame.current_item_range = range.clone();
                        frame.current_task_marker = None;
                    }
                    current_inlines.clear();
                    inline_map_stack.push(Some(InlineSourceMap {
                        leaf_id: 0,
                        leaf_source: SourceByte::new(range.start)..SourceByte::new(range.end),
                        visible_text: String::new(),
                        segments: Vec::new(),
                        syntax: Vec::new(),
                    }));
                }
                Tag::Table(alignments) => {
                    in_table = true;
                    table_alignments = alignments
                        .into_iter()
                        .map(|a| match a {
                            Alignment::Right => TableAlignment::Right,
                            Alignment::Center => TableAlignment::Center,
                            Alignment::Left => TableAlignment::Left,
                            Alignment::None => TableAlignment::None,
                        })
                        .collect();
                    table_headers.clear();
                    table_rows.clear();
                    table_range = range;
                }
                Tag::TableHead => {
                    in_table_head = true;
                    current_row.clear();
                }
                Tag::TableRow => {
                    current_row.clear();
                }
                Tag::TableCell => {
                    table_cell_range = range;
                    current_inlines.clear();
                    inline_map_stack.push(Some(InlineSourceMap {
                        leaf_id: 0,
                        leaf_source: SourceByte::new(table_cell_range.start)
                            ..SourceByte::new(table_cell_range.end),
                        visible_text: String::new(),
                        segments: Vec::new(),
                        syntax: Vec::new(),
                    }));
                }
                Tag::FootnoteDefinition(label) => {
                    in_footnote = Some(label.to_string());
                    footnote_buf.clear();
                }
                Tag::Link { dest_url, .. } => {
                    let mark_id = InlineMarkId(next_mark_id);
                    next_mark_id += 1;
                    inline_stack.push(InlineFrame {
                        mark_id,
                        container: InlineContainer::Link(dest_url.to_string()),
                        children: Vec::new(),
                        container_range: range,
                        content_range: None,
                    })
                }
                Tag::Image { dest_url, .. } => {
                    let mark_id = InlineMarkId(next_mark_id);
                    next_mark_id += 1;
                    inline_stack.push(InlineFrame {
                        mark_id,
                        container: InlineContainer::Image(dest_url.to_string()),
                        children: Vec::new(),
                        container_range: range,
                        content_range: None,
                    })
                }
                Tag::Emphasis | Tag::Strong | Tag::Strikethrough => {
                    let mark_id = InlineMarkId(next_mark_id);
                    next_mark_id += 1;
                    inline_stack.push(InlineFrame {
                        mark_id,
                        container: match tag {
                            Tag::Emphasis => InlineContainer::Emphasis,
                            Tag::Strong => InlineContainer::Strong,
                            _ => InlineContainer::Strikethrough,
                        },
                        children: Vec::new(),
                        container_range: range,
                        content_range: None,
                    })
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(_) => {
                    if let Some(level) = heading_level.take() {
                        extract_inline_footnotes(
                            &mut current_inlines,
                            &mut footnotes,
                            &mut inline_footnote_counter,
                        );
                        let plain = inlines_plain_text(&current_inlines);
                        let visible = inlines_editor_projection_text(&current_inlines);
                        let slug = slugify_heading(&plain, &mut slug_counts);
                        outline.push(OutlineHeading {
                            level,
                            text: plain.clone(),
                            slug: slug.clone(),
                            source_range: heading_range.clone(),
                        });
                        push_block(
                            Block::Heading {
                                level,
                                slug,
                                inlines: std::mem::take(&mut current_inlines),
                                source_range: heading_range.clone(),
                            },
                            &mut quote_stack,
                            &mut blocks,
                        );
                        finish_inline_map(
                            &mut inline_map_stack,
                            &mut inline_source_maps,
                            source,
                            &visible,
                        );
                    }
                }
                TagEnd::Paragraph => {
                    in_paragraph = false;
                    if in_footnote.is_none() && list_stack.is_empty() {
                        extract_inline_footnotes(
                            &mut current_inlines,
                            &mut footnotes,
                            &mut inline_footnote_counter,
                        );
                        let taken = std::mem::take(&mut current_inlines);
                        if taken.is_empty() {
                            finish_inline_map(
                                &mut inline_map_stack,
                                &mut inline_source_maps,
                                source,
                                "",
                            );
                            continue;
                        }
                        let plain = inlines_plain_text(&taken);
                        let visible = inlines_editor_projection_text(&taken);
                        let trimmed = plain.trim();
                        let block = if let Some(inner) = trimmed
                            .strip_prefix(r"\[")
                            .and_then(|s| s.strip_suffix(r"\]"))
                        {
                            Block::MathDisplay {
                                tex: inner.trim().to_string(),
                                source_range: para_range.clone(),
                            }
                        } else {
                            Block::Paragraph {
                                inlines: taken,
                                source_range: para_range.clone(),
                            }
                        };
                        if matches!(block, Block::MathDisplay { .. }) {
                            inline_map_stack.pop();
                            inline_source_maps.push(math_source_map(source, para_range.clone()));
                            push_block(block, &mut quote_stack, &mut blocks);
                            continue;
                        }
                        push_block(block, &mut quote_stack, &mut blocks);
                        if list_stack.is_empty() {
                            finish_inline_map(
                                &mut inline_map_stack,
                                &mut inline_source_maps,
                                source,
                                &visible,
                            );
                        }
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some((mut inner, qrange)) = quote_stack.pop() {
                        let callout = extract_callout(&mut inner);
                        if callout.is_some() {
                            reconcile_callout_map(&inner, &mut inline_source_maps);
                        }
                        if inner.is_empty() {
                            inner.push(Block::Paragraph {
                                inlines: Vec::new(),
                                source_range: qrange.clone(),
                            });
                            inline_source_maps.push(InlineSourceMap {
                                leaf_id: 0,
                                leaf_source: graphite_core::document_edits::source_range(
                                    qrange.clone(),
                                ),
                                visible_text: String::new(),
                                segments: Vec::new(),
                                syntax: Vec::new(),
                            });
                        }
                        push_block(
                            Block::BlockQuote {
                                callout,
                                blocks: inner,
                                source_range: qrange,
                            },
                            &mut quote_stack,
                            &mut blocks,
                        );
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some((lang, filename, highlight_lines, crange)) = in_code.take() {
                        let code = std::mem::take(&mut code_buf);
                        if !matches!(
                            lang.as_str(),
                            "mermaid" | "chart" | "workspace-viz" | "math" | "latex"
                        ) {
                            finish_inline_map(
                                &mut inline_map_stack,
                                &mut inline_source_maps,
                                source,
                                &code,
                            );
                        }
                        if matches!(
                            lang.as_str(),
                            "mermaid" | "chart" | "workspace-viz" | "math" | "latex"
                        ) {
                            inline_map_stack.pop();
                            inline_source_maps.push(math_source_map(source, crange.clone()));
                        }
                        let block = match lang.as_str() {
                            "mermaid" => Block::Mermaid {
                                source: code,
                                source_range: crange,
                            },
                            "chart" | "workspace-viz" => Block::VizBlock {
                                raw: code,
                                is_chart_preset: lang == "chart",
                                source_range: crange,
                            },
                            "math" | "latex" => Block::MathDisplay {
                                tex: code,
                                source_range: crange,
                            },
                            _ => Block::CodeFence {
                                language: lang,
                                filename,
                                highlight_lines,
                                code,
                                source_range: crange,
                            },
                        };
                        push_block(block, &mut quote_stack, &mut blocks);
                    }
                }
                TagEnd::Item => {
                    let depth = list_stack.len().saturating_sub(1);
                    if let Some(frame) = list_stack.last_mut() {
                        extract_inline_footnotes(
                            &mut current_inlines,
                            &mut footnotes,
                            &mut inline_footnote_counter,
                        );
                        let inlines = std::mem::take(&mut current_inlines);
                        let task_marker = frame.current_task_marker.take();
                        let checked = task_marker.map(|(checked, _)| checked);
                        if inlines.is_empty()
                            && let Some(line_range) =
                                empty_list_item_line_range(source, &frame.current_item_range, depth)
                        {
                            frame.current_item_range = line_range.clone();
                            if let Some(Some(map)) = inline_map_stack.last_mut() {
                                map.leaf_source = SourceByte::new(line_range.start)
                                    ..SourceByte::new(line_range.end);
                            }
                        }
                        let ordered_index = if frame.ordered {
                            let idx = frame.next_index;
                            frame.next_index += 1;
                            Some(idx)
                        } else {
                            None
                        };
                        frame.items.push(ListItem {
                            source_range: frame.current_item_range.clone(),
                            checked,
                            task_marker_start: task_marker.map(|(_, start)| start),
                            depth,
                            ordered_index,
                            inlines,
                        });
                        let visible = frame
                            .items
                            .last()
                            .filter(|item| item.source_range == frame.current_item_range)
                            .map(|item| inlines_editor_projection_text(&item.inlines))
                            .unwrap_or_default();
                        finish_inline_map(
                            &mut inline_map_stack,
                            &mut inline_source_maps,
                            source,
                            &visible,
                        );
                    }
                }
                TagEnd::List(_) => {
                    if let Some(mut frame) = list_stack.pop() {
                        current_inlines = frame.saved_inlines;
                        if !list_stack.is_empty() {
                            if let Some(parent) = list_stack.last_mut() {
                                parent.items.extend(frame.items);
                            }
                        } else {
                            frame.items.sort_by_key(|item| item.source_range.start);
                            push_block(
                                Block::List {
                                    ordered: frame.ordered,
                                    items: frame.items,
                                    source_range: frame.range,
                                },
                                &mut quote_stack,
                                &mut blocks,
                            );
                        }
                    }
                }
                TagEnd::TableCell => {
                    extract_inline_footnotes(
                        &mut current_inlines,
                        &mut footnotes,
                        &mut inline_footnote_counter,
                    );
                    current_row.push(TableCell {
                        inlines: std::mem::take(&mut current_inlines),
                        source_range: table_cell_range.clone(),
                    });
                    let visible =
                        inlines_editor_projection_text(&current_row.last().unwrap().inlines);
                    finish_inline_map(
                        &mut inline_map_stack,
                        &mut inline_source_maps,
                        source,
                        &visible,
                    );
                }
                TagEnd::TableHead => {
                    in_table_head = false;
                    table_headers = std::mem::take(&mut current_row);
                }
                TagEnd::TableRow => {
                    if !in_table_head {
                        table_rows.push(std::mem::take(&mut current_row));
                    }
                }
                TagEnd::Table => {
                    in_table = false;
                    push_block(
                        Block::Table {
                            alignments: std::mem::take(&mut table_alignments),
                            headers: std::mem::take(&mut table_headers),
                            rows: std::mem::take(&mut table_rows),
                            source_range: table_range.clone(),
                        },
                        &mut quote_stack,
                        &mut blocks,
                    );
                }
                TagEnd::FootnoteDefinition => {
                    if let Some(label) = in_footnote.take() {
                        footnotes.insert(label, std::mem::take(&mut footnote_buf));
                    }
                }
                TagEnd::Link
                | TagEnd::Image
                | TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough => {
                    if let Some(InlineFrame {
                        mark_id,
                        container,
                        children,
                        container_range,
                        content_range,
                    }) = inline_stack.pop()
                    {
                        if let (Some(mark), Some(Some(map))) =
                            (inline_mark(&container), inline_map_stack.last_mut())
                        {
                            if mark == InlineMark::Image && content_range.is_none() {
                                map.syntax.push(InlineSyntaxSpan {
                                    id: mark_id,
                                    mark,
                                    opening: SourceByte::new(container_range.start)
                                        ..SourceByte::new(container_range.end),
                                    closing: SourceByte::new(container_range.end)
                                        ..SourceByte::new(container_range.end),
                                    destination: None,
                                });
                            } else if let Some(content) = content_range {
                                if container_range.start <= content.start
                                    && content.end <= container_range.end
                                {
                                    map.syntax.push(InlineSyntaxSpan {
                                        id: mark_id,
                                        mark,
                                        opening: SourceByte::new(container_range.start)
                                            ..SourceByte::new(content.start),
                                        closing: SourceByte::new(content.end)
                                            ..SourceByte::new(container_range.end),
                                        destination: if mark == InlineMark::Link {
                                            markdown_link_destination_range(
                                                source,
                                                &(content.end..container_range.end),
                                            )
                                            .map(
                                                |range| {
                                                    SourceByte::new(range.start)
                                                        ..SourceByte::new(range.end)
                                                },
                                            )
                                        } else {
                                            None
                                        },
                                    });
                                }
                            }
                        }
                        let inline = match container {
                            InlineContainer::Link(href) => Inline::Link {
                                text: children,
                                href,
                            },
                            InlineContainer::Image(src) => Inline::Image {
                                alt: inlines_plain_text(&children),
                                src,
                            },
                            InlineContainer::Emphasis => Inline::Emphasis(children),
                            InlineContainer::Strong => Inline::Strong(children),
                            InlineContainer::Strikethrough => Inline::Strikethrough(children),
                        };
                        push_inline(inline, &mut inline_stack, &mut current_inlines);
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if in_code.is_some() {
                    let raw = source.get(range.clone()).unwrap_or_default();
                    add_source_segment(
                        &mut inline_map_stack,
                        range,
                        raw,
                        &text,
                        InlineSourceKind::Literal,
                        &[],
                    );
                    code_buf.push_str(&text);
                } else if in_footnote.is_some() {
                    footnote_buf.push_str(&text);
                } else {
                    let raw = source.get(range.clone()).unwrap_or_default();
                    add_source_segment(
                        &mut inline_map_stack,
                        range,
                        raw,
                        &text,
                        InlineSourceKind::Literal,
                        &active_marks(&inline_stack),
                    );
                    push_text_with_latex_delimiters(&text, &mut inline_stack, &mut current_inlines);
                }
            }
            Event::Code(code) => {
                if in_footnote.is_some() {
                    footnote_buf.push('`');
                    footnote_buf.push_str(&code);
                    footnote_buf.push('`');
                } else {
                    let raw = source.get(range.clone()).unwrap_or_default();
                    let delimiter_len = raw.bytes().take_while(|byte| *byte == b'`').count();
                    let has_matching_delimiter = delimiter_len > 0
                        && raw.len() >= delimiter_len * 2
                        && raw.as_bytes()[raw.len() - delimiter_len..]
                            .iter()
                            .all(|byte| *byte == b'`');
                    if has_matching_delimiter {
                        let mut payload = range.start + delimiter_len..range.end - delimiter_len;
                        let raw_payload = source.get(payload.clone()).unwrap_or_default();
                        if raw_payload.starts_with(' ')
                            && raw_payload.ends_with(' ')
                            && raw_payload.len() > 1
                            && !raw_payload.trim().is_empty()
                        {
                            payload.start += 1;
                            payload.end -= 1;
                        }
                        let raw_payload = source.get(payload.clone()).unwrap_or_default();
                        let mark_id = InlineMarkId(next_mark_id);
                        next_mark_id += 1;
                        add_source_segment(
                            &mut inline_map_stack,
                            payload,
                            raw_payload,
                            &code,
                            InlineSourceKind::Literal,
                            &[mark_id],
                        );
                        if let Some(Some(map)) = inline_map_stack.last_mut() {
                            map.syntax.push(InlineSyntaxSpan {
                                id: mark_id,
                                mark: InlineMark::Code,
                                opening: SourceByte::new(range.start)
                                    ..SourceByte::new(range.start + delimiter_len),
                                closing: SourceByte::new(range.end - delimiter_len)
                                    ..SourceByte::new(range.end),
                                destination: None,
                            });
                        }
                    } else {
                        add_source_segment(
                            &mut inline_map_stack,
                            range,
                            raw,
                            &code,
                            InlineSourceKind::Object,
                            &active_marks(&inline_stack),
                        );
                    }
                    push_inline(
                        Inline::Code(code.to_string()),
                        &mut inline_stack,
                        &mut current_inlines,
                    );
                }
            }
            Event::InlineMath(tex) => {
                let raw = source.get(range.clone()).unwrap_or_default();
                add_source_segment(
                    &mut inline_map_stack,
                    range,
                    raw,
                    "\u{fffc}",
                    InlineSourceKind::Math,
                    &active_marks(&inline_stack),
                );
                push_inline(
                    Inline::MathInline(tex.to_string()),
                    &mut inline_stack,
                    &mut current_inlines,
                );
            }
            Event::DisplayMath(tex) => {
                inline_source_maps.push(math_source_map(source, range.clone()));
                push_block(
                    Block::MathDisplay {
                        tex: tex.to_string(),
                        source_range: range,
                    },
                    &mut quote_stack,
                    &mut blocks,
                );
            }
            Event::FootnoteReference(label) => {
                let visible = format!("[{label}]");
                let raw = source.get(range.clone()).unwrap_or_default();
                add_source_segment(
                    &mut inline_map_stack,
                    range,
                    raw,
                    &visible,
                    InlineSourceKind::Object,
                    &active_marks(&inline_stack),
                );
                push_inline(
                    Inline::FootnoteRef(label.to_string()),
                    &mut inline_stack,
                    &mut current_inlines,
                );
            }
            Event::TaskListMarker(checked) => {
                if let Some(frame) = list_stack.last_mut() {
                    frame.current_task_marker = Some((checked, range.start));
                }
            }
            Event::SoftBreak => {
                if in_footnote.is_some() {
                    footnote_buf.push(' ');
                } else {
                    let raw = source.get(range.clone()).unwrap_or_default();
                    add_source_segment(
                        &mut inline_map_stack,
                        range,
                        raw,
                        " ",
                        InlineSourceKind::SoftBreak,
                        &active_marks(&inline_stack),
                    );
                    push_inline(Inline::SoftBreak, &mut inline_stack, &mut current_inlines);
                }
            }
            Event::HardBreak => {
                if in_footnote.is_some() {
                    footnote_buf.push('\n');
                } else {
                    let raw = source.get(range.clone()).unwrap_or_default();
                    add_source_segment(
                        &mut inline_map_stack,
                        range,
                        raw,
                        "\n",
                        InlineSourceKind::HardBreak,
                        &active_marks(&inline_stack),
                    );
                    push_inline(Inline::HardBreak, &mut inline_stack, &mut current_inlines);
                }
            }
            Event::Rule => {
                push_block(
                    Block::ThematicBreak {
                        source_range: range,
                    },
                    &mut quote_stack,
                    &mut blocks,
                );
            }
            Event::InlineHtml(html) => {
                let raw = html.trim();
                if raw.eq_ignore_ascii_case("<br>")
                    || raw.eq_ignore_ascii_case("<br/>")
                    || raw.eq_ignore_ascii_case("<br />")
                {
                    let raw_source = source.get(range.clone()).unwrap_or_default();
                    add_source_segment(
                        &mut inline_map_stack,
                        range,
                        raw_source,
                        "\n",
                        InlineSourceKind::HardBreak,
                        &active_marks(&inline_stack),
                    );
                    push_inline(Inline::HardBreak, &mut inline_stack, &mut current_inlines);
                } else if !raw.is_empty() && !in_paragraph && list_stack.is_empty() && !in_table {
                    push_block(
                        Block::InertHtml {
                            tag: "html".to_string(),
                            text: raw.to_string(),
                            source_range: range,
                        },
                        &mut quote_stack,
                        &mut blocks,
                    );
                }
            }
            Event::Html(html) => {
                let raw = html.trim().to_string();
                if !raw.is_empty() && !in_table && !in_paragraph {
                    push_block(
                        Block::InertHtml {
                            tag: "html".to_string(),
                            text: raw,
                            source_range: range,
                        },
                        &mut quote_stack,
                        &mut blocks,
                    );
                }
            }
        }
    }

    for (index, map) in inline_source_maps.iter_mut().enumerate() {
        map.leaf_id = index as u64 + 1;
    }
    MappedDocument {
        document: Document {
            title,
            frontmatter,
            blocks,
            outline,
            footnotes,
        },
        inline_source_maps,
    }
}

pub fn inlines_plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Code(t) | Inline::MathInline(t) => out.push_str(t),
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) => {
                out.push_str(&inlines_plain_text(c));
            }
            Inline::Link { text, .. } => out.push_str(&inlines_plain_text(text)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::FootnoteRef(l) => out.push_str(&format!("[^{l}]")),
            Inline::SoftBreak => out.push(' '),
            Inline::HardBreak => out.push('\n'),
        }
    }
    out
}

fn extract_inline_footnotes(
    inlines: &mut Vec<Inline>,
    footnotes: &mut HashMap<String, String>,
    counter: &mut usize,
) {
    // First recurse into nested emphasis/strong/strikethrough containers
    for inline in inlines.iter_mut() {
        match inline {
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) => {
                extract_inline_footnotes(c, footnotes, counter);
            }
            _ => {}
        }
    }

    // Merge adjacent text nodes so `^[...]` tokens aren't split across raw text runs
    let mut merged: Vec<Inline> = Vec::with_capacity(inlines.len());
    for inline in std::mem::take(inlines) {
        if let (Some(Inline::Text(previous)), Inline::Text(text)) = (merged.last_mut(), &inline) {
            previous.push_str(text);
        } else {
            merged.push(inline);
        }
    }

    // Scan across inlines so `^[...]` works even if the note body contains Code, Emphasis, SoftBreak, or Link
    let mut out: Vec<Inline> = Vec::with_capacity(merged.len());
    let mut capturing: Option<(String, usize)> = None; // (accumulated_text, bracket_depth)

    let push_text_with_footnotes = |text: &str,
                                    out: &mut Vec<Inline>,
                                    capturing: &mut Option<(String, usize)>,
                                    footnotes: &mut HashMap<String, String>,
                                    counter: &mut usize| {
        let mut rest = text;
        while !rest.is_empty() {
            if let Some((buf, depth)) = capturing.as_mut() {
                let mut closed_at = None;
                for (idx, ch) in rest.char_indices() {
                    match ch {
                        '[' => *depth += 1,
                        ']' => {
                            *depth -= 1;
                            if *depth == 0 {
                                closed_at = Some(idx);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(end) = closed_at {
                    buf.push_str(&rest[..end]);
                    let note_text = buf.trim().to_string();
                    *capturing = None;
                    *counter += 1;
                    let label = counter.to_string();
                    footnotes.insert(label.clone(), note_text);
                    out.push(Inline::FootnoteRef(label));
                    rest = &rest[end + 1..];
                } else {
                    buf.push_str(rest);
                    break;
                }
            } else if let Some(start) = rest.find("^[") {
                let before = &rest[..start];
                if !before.is_empty() {
                    out.push(Inline::Text(before.to_string()));
                }
                *capturing = Some((String::new(), 1));
                rest = &rest[start + 2..];
            } else {
                out.push(Inline::Text(rest.to_string()));
                break;
            }
        }
    };

    for inline in merged {
        if let Inline::Text(ref t) = inline {
            push_text_with_footnotes(t, &mut out, &mut capturing, footnotes, counter);
        } else if let Some((buf, _)) = capturing.as_mut() {
            buf.push_str(&inlines_plain_text(&[inline]));
        } else {
            out.push(inline);
        }
    }

    if let Some((unclosed, _)) = capturing {
        out.push(Inline::Text(format!("^[{unclosed}")));
    }

    *inlines = out;
}

fn extract_callout(blocks: &mut Vec<Block>) -> Option<CalloutKind> {
    let kind = {
        let Some(Block::Paragraph { inlines, .. }) = blocks.first() else {
            return None;
        };
        let text = inlines_plain_text(inlines);
        let upper = text.trim_start().to_ascii_uppercase();
        if upper.starts_with("[!NOTE]") {
            Some((CalloutKind::Note, 7))
        } else if upper.starts_with("[!TIP]") {
            Some((CalloutKind::Tip, 6))
        } else if upper.starts_with("[!IMPORTANT]") {
            Some((CalloutKind::Important, 12))
        } else if upper.starts_with("[!WARNING]") {
            Some((CalloutKind::Warning, 10))
        } else if upper.starts_with("[!CAUTION]") {
            Some((CalloutKind::Caution, 10))
        } else {
            None
        }
    }?;

    if let Some(Block::Paragraph { inlines, .. }) = blocks.first_mut() {
        let mut remaining = kind.1;
        let mut new_inlines = Vec::with_capacity(inlines.len());
        let mut stripping_break = true;
        for inline in std::mem::take(inlines) {
            if remaining > 0 {
                match inline {
                    Inline::Text(t) => {
                        let trimmed = if remaining == kind.1 {
                            t.trim_start()
                        } else {
                            t.as_str()
                        };
                        if trimmed.len() <= remaining {
                            remaining -= trimmed.len();
                        } else {
                            let rest = trimmed[remaining..].trim_start_matches([' ', '\t']);
                            remaining = 0;
                            stripping_break = rest.is_empty();
                            if !rest.is_empty() {
                                new_inlines.push(Inline::Text(rest.to_string()));
                            }
                        }
                    }
                    _ => {
                        remaining = 0;
                        stripping_break = false;
                        new_inlines.push(inline);
                    }
                }
            } else if stripping_break && matches!(inline, Inline::SoftBreak | Inline::HardBreak) {
                stripping_break = false;
            } else {
                stripping_break = false;
                new_inlines.push(inline);
            }
        }
        *inlines = new_inlines;
    }

    if let Some(Block::Paragraph { inlines, .. }) = blocks.first()
        && inlines.is_empty()
    {
        blocks.remove(0);
    }

    Some(kind.0)
}
