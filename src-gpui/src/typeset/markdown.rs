use std::collections::HashMap;
use std::ops::Range;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::typeset::document_model::{
    Block, CalloutKind, Document, Inline, ListItem, OutlineHeading, TableAlignment,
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

fn push_text_with_latex_delimiters(
    text: &str,
    link_stack: &mut Vec<(String, Vec<Inline>)>,
    image_stack: &mut Vec<(String, Vec<Inline>)>,
    emphasis_stack: &mut Vec<Vec<Inline>>,
    strong_stack: &mut Vec<Vec<Inline>>,
    strike_stack: &mut Vec<Vec<Inline>>,
    current_inlines: &mut Vec<Inline>,
) {
    let push = |inline: Inline,
                link_stack: &mut Vec<(String, Vec<Inline>)>,
                image_stack: &mut Vec<(String, Vec<Inline>)>,
                emphasis_stack: &mut Vec<Vec<Inline>>,
                strong_stack: &mut Vec<Vec<Inline>>,
                strike_stack: &mut Vec<Vec<Inline>>,
                current_inlines: &mut Vec<Inline>| {
        if let Some((_, buf)) = image_stack.last_mut() {
            buf.push(inline);
        } else if let Some((_, buf)) = link_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = strong_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = emphasis_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = strike_stack.last_mut() {
            buf.push(inline);
        } else {
            current_inlines.push(inline);
        }
    };

    let mut rest = text;
    while let Some(start) = rest.find(r"\(") {
        let before = &rest[..start];
        if !before.is_empty() {
            push(
                Inline::Text(before.to_string()),
                link_stack,
                image_stack,
                emphasis_stack,
                strong_stack,
                strike_stack,
                current_inlines,
            );
        }
        let after = &rest[start + 2..];
        if let Some(end) = after.find(r"\)") {
            let tex = after[..end].trim();
            if !tex.is_empty() {
                push(
                    Inline::MathInline(tex.to_string()),
                    link_stack,
                    image_stack,
                    emphasis_stack,
                    strong_stack,
                    strike_stack,
                    current_inlines,
                );
            }
            rest = &after[end + 2..];
        } else {
            push(
                Inline::Text(rest[start..].to_string()),
                link_stack,
                image_stack,
                emphasis_stack,
                strong_stack,
                strike_stack,
                current_inlines,
            );
            rest = "";
            break;
        }
    }
    if !rest.is_empty() {
        push(
            Inline::Text(rest.to_string()),
            link_stack,
            image_stack,
            emphasis_stack,
            strong_stack,
            strike_stack,
            current_inlines,
        );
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

    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_MATH);

    let parser = Parser::new_ext(body, opts).into_offset_iter();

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
    let mut table_headers: Vec<Vec<Inline>> = Vec::new();
    let mut table_rows: Vec<Vec<Vec<Inline>>> = Vec::new();
    let mut current_row: Vec<Vec<Inline>> = Vec::new();
    let mut in_table_head = false;
    let mut table_range: Range<usize> = 0..0;

    let mut in_footnote: Option<String> = None;
    let mut footnote_buf = String::new();
    let mut inline_footnote_counter: usize = 0;

    let mut link_stack: Vec<(String, Vec<Inline>)> = Vec::new();
    let mut image_stack: Vec<(String, Vec<Inline>)> = Vec::new();
    let mut emphasis_stack: Vec<Vec<Inline>> = Vec::new();
    let mut strong_stack: Vec<Vec<Inline>> = Vec::new();
    let mut strike_stack: Vec<Vec<Inline>> = Vec::new();

    let push_block = |block: Block,
                      quote_stack: &mut Vec<(Vec<Block>, Range<usize>)>,
                      blocks: &mut Vec<Block>| {
        if let Some((qblocks, _)) = quote_stack.last_mut() {
            qblocks.push(block);
        } else {
            blocks.push(block);
        }
    };

    let push_inline = |inline: Inline,
                       link_stack: &mut Vec<(String, Vec<Inline>)>,
                       image_stack: &mut Vec<(String, Vec<Inline>)>,
                       emphasis_stack: &mut Vec<Vec<Inline>>,
                       strong_stack: &mut Vec<Vec<Inline>>,
                       strike_stack: &mut Vec<Vec<Inline>>,
                       current_inlines: &mut Vec<Inline>| {
        if let Some((_, buf)) = image_stack.last_mut() {
            buf.push(inline);
        } else if let Some((_, buf)) = link_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = strong_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = emphasis_stack.last_mut() {
            buf.push(inline);
        } else if let Some(buf) = strike_stack.last_mut() {
            buf.push(inline);
        } else {
            current_inlines.push(inline);
        }
    };

    for (event, rel_range) in parser {
        let range = source_offset(rel_range.start)..source_offset(rel_range.end);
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
                }
                Tag::Paragraph => {
                    in_paragraph = true;
                    para_range = range;
                    if list_stack.is_empty() {
                        current_inlines.clear();
                    } else if !current_inlines.is_empty() {
                        current_inlines.push(Inline::SoftBreak);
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
                    in_code = Some((lang, filename, highlight_lines, range));
                    code_buf.clear();
                }
                Tag::List(start) => {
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
                        current_task_marker: None,
                    });
                }
                Tag::Item => {
                    if let Some(frame) = list_stack.last_mut() {
                        frame.current_task_marker = None;
                    }
                    current_inlines.clear();
                }
                Tag::Table(alignments) => {
                    in_table = true;
                    table_alignments = alignments
                        .into_iter()
                        .map(|a| match a {
                            Alignment::Right => TableAlignment::Right,
                            Alignment::Center => TableAlignment::Center,
                            Alignment::Left | Alignment::None => TableAlignment::Left,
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
                    current_inlines.clear();
                }
                Tag::FootnoteDefinition(label) => {
                    in_footnote = Some(label.to_string());
                    footnote_buf.clear();
                }
                Tag::Link { dest_url, .. } => {
                    link_stack.push((dest_url.to_string(), Vec::new()));
                }
                Tag::Image { dest_url, .. } => {
                    image_stack.push((dest_url.to_string(), Vec::new()));
                }
                Tag::Emphasis => emphasis_stack.push(Vec::new()),
                Tag::Strong => strong_stack.push(Vec::new()),
                Tag::Strikethrough => strike_stack.push(Vec::new()),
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
                        let slug = slugify_heading(&plain, &mut slug_counts);
                        outline.push(OutlineHeading {
                            level,
                            text: plain,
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
                            continue;
                        }
                        let plain = inlines_plain_text(&taken);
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
                        push_block(block, &mut quote_stack, &mut blocks);
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some((mut inner, qrange)) = quote_stack.pop() {
                        let callout = extract_callout(&mut inner);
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
                        if !inlines.is_empty() || checked.is_some() {
                            let ordered_index = if frame.ordered {
                                let idx = frame.next_index;
                                frame.next_index += 1;
                                Some(idx)
                            } else {
                                None
                            };
                            frame.items.push(ListItem {
                                checked,
                                task_marker_start: task_marker.map(|(_, start)| start),
                                depth,
                                ordered_index,
                                inlines,
                            });
                        }
                    }
                }
                TagEnd::List(_) => {
                    if let Some(frame) = list_stack.pop() {
                        current_inlines = frame.saved_inlines;
                        if !list_stack.is_empty() {
                            if let Some(parent) = list_stack.last_mut() {
                                parent.items.extend(frame.items);
                            }
                        } else {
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
                    current_row.push(std::mem::take(&mut current_inlines));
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
                TagEnd::Link => {
                    if let Some((href, text)) = link_stack.pop() {
                        push_inline(
                            Inline::Link { text, href },
                            &mut link_stack,
                            &mut image_stack,
                            &mut emphasis_stack,
                            &mut strong_stack,
                            &mut strike_stack,
                            &mut current_inlines,
                        );
                    }
                }
                TagEnd::Image => {
                    if let Some((src, alt_inlines)) = image_stack.pop() {
                        let alt = inlines_plain_text(&alt_inlines);
                        push_inline(
                            Inline::Image { alt, src },
                            &mut link_stack,
                            &mut image_stack,
                            &mut emphasis_stack,
                            &mut strong_stack,
                            &mut strike_stack,
                            &mut current_inlines,
                        );
                    }
                }
                TagEnd::Emphasis => {
                    if let Some(inner) = emphasis_stack.pop() {
                        push_inline(
                            Inline::Emphasis(inner),
                            &mut link_stack,
                            &mut image_stack,
                            &mut emphasis_stack,
                            &mut strong_stack,
                            &mut strike_stack,
                            &mut current_inlines,
                        );
                    }
                }
                TagEnd::Strong => {
                    if let Some(inner) = strong_stack.pop() {
                        push_inline(
                            Inline::Strong(inner),
                            &mut link_stack,
                            &mut image_stack,
                            &mut emphasis_stack,
                            &mut strong_stack,
                            &mut strike_stack,
                            &mut current_inlines,
                        );
                    }
                }
                TagEnd::Strikethrough => {
                    if let Some(inner) = strike_stack.pop() {
                        push_inline(
                            Inline::Strikethrough(inner),
                            &mut link_stack,
                            &mut image_stack,
                            &mut emphasis_stack,
                            &mut strong_stack,
                            &mut strike_stack,
                            &mut current_inlines,
                        );
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if in_code.is_some() {
                    code_buf.push_str(&text);
                } else if in_footnote.is_some() {
                    footnote_buf.push_str(&text);
                } else {
                    push_text_with_latex_delimiters(
                        &text,
                        &mut link_stack,
                        &mut image_stack,
                        &mut emphasis_stack,
                        &mut strong_stack,
                        &mut strike_stack,
                        &mut current_inlines,
                    );
                }
            }
            Event::Code(code) => {
                if in_footnote.is_some() {
                    footnote_buf.push('`');
                    footnote_buf.push_str(&code);
                    footnote_buf.push('`');
                } else {
                    push_inline(
                        Inline::Code(code.to_string()),
                        &mut link_stack,
                        &mut image_stack,
                        &mut emphasis_stack,
                        &mut strong_stack,
                        &mut strike_stack,
                        &mut current_inlines,
                    );
                }
            }
            Event::InlineMath(tex) => {
                push_inline(
                    Inline::MathInline(tex.to_string()),
                    &mut link_stack,
                    &mut image_stack,
                    &mut emphasis_stack,
                    &mut strong_stack,
                    &mut strike_stack,
                    &mut current_inlines,
                );
            }
            Event::DisplayMath(tex) => {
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
                push_inline(
                    Inline::FootnoteRef(label.to_string()),
                    &mut link_stack,
                    &mut image_stack,
                    &mut emphasis_stack,
                    &mut strong_stack,
                    &mut strike_stack,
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
                    push_inline(
                        Inline::SoftBreak,
                        &mut link_stack,
                        &mut image_stack,
                        &mut emphasis_stack,
                        &mut strong_stack,
                        &mut strike_stack,
                        &mut current_inlines,
                    );
                }
            }
            Event::HardBreak => {
                if in_footnote.is_some() {
                    footnote_buf.push('\n');
                } else {
                    push_inline(
                        Inline::HardBreak,
                        &mut link_stack,
                        &mut image_stack,
                        &mut emphasis_stack,
                        &mut strong_stack,
                        &mut strike_stack,
                        &mut current_inlines,
                    );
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
                    push_inline(
                        Inline::HardBreak,
                        &mut link_stack,
                        &mut image_stack,
                        &mut emphasis_stack,
                        &mut strong_stack,
                        &mut strike_stack,
                        &mut current_inlines,
                    );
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

    Document {
        title,
        frontmatter,
        blocks,
        outline,
        footnotes,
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
