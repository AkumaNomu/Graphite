use std::collections::HashMap;
use std::ops::Range;

use crate::typeset::frontmatter::FrontmatterData;
pub use graphite_core::document_edits::SourceByte;

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub title: String,
    pub frontmatter: Option<FrontmatterData>,
    pub blocks: Vec<Block>,
    pub outline: Vec<OutlineHeading>,
    pub footnotes: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSourceMap {
    /// Stable within a document editing session; reconciled across accepted reparses.
    pub leaf_id: u64,
    pub leaf_source: Range<SourceByte>,
    pub visible_text: String,
    pub segments: Vec<InlineSourceSegment>,
    pub syntax: Vec<InlineSyntaxSpan>,
}

/// UTF-8 byte offset in the visible text projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VisibleByte(usize);

impl VisibleByte {
    pub const fn new(value: usize) -> Self {
        Self(value)
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

/// UTF-16 code-unit offset exchanged with the platform text-input API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlatformUtf16(usize);

impl PlatformUtf16 {
    pub const fn new(value: usize) -> Self {
        Self(value)
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceAffinity {
    Upstream,
    Downstream,
}

impl InlineSourceMap {
    pub fn leaf_source_range(&self) -> Range<usize> {
        self.leaf_source.start.get()..self.leaf_source.end.get()
    }

    pub fn is_valid_for(&self, source: &str) -> bool {
        if source
            .get(self.leaf_source.start.get()..self.leaf_source.end.get())
            .is_none()
        {
            return false;
        }
        if self.syntax.iter().any(|syntax| {
            [&syntax.opening, &syntax.closing].into_iter().any(|range| {
                range.start.get() < self.leaf_source.start.get()
                    || range.end.get() > self.leaf_source.end.get()
                    || source.get(range.start.get()..range.end.get()).is_none()
            }) || syntax.destination.as_ref().is_some_and(|range| {
                range.start.get() < self.leaf_source.start.get()
                    || range.end.get() > self.leaf_source.end.get()
                    || source.get(range.start.get()..range.end.get()).is_none()
            })
        }) {
            return false;
        }
        let mut visible_at = 0;
        let mut source_at = self.leaf_source.start.get();
        for segment in &self.segments {
            if segment.visible.start != visible_at
                || segment.visible.start > segment.visible.end
                || self.visible_text.get(segment.visible.clone()).is_none()
                || segment.source.start.get() < self.leaf_source.start.get()
                || segment.source.end.get() > self.leaf_source.end.get()
                || segment.source.start.get() < source_at
                || source
                    .get(segment.source.start.get()..segment.source.end.get())
                    .is_none()
            {
                return false;
            }
            let mapped = &self.visible_text[segment.visible.clone()];
            if segment.kind == InlineSourceKind::Literal
                && source.get(segment.source.start.get()..segment.source.end.get()) != Some(mapped)
            {
                return false;
            }
            visible_at = segment.visible.end;
            source_at = segment.source.end.get();
        }
        visible_at == self.visible_text.len()
    }

    /// Map a visible UTF-8 byte boundary to a safe source byte boundary.
    pub fn source_at_visible(
        &self,
        visible: VisibleByte,
        affinity: SourceAffinity,
    ) -> Option<SourceByte> {
        let visible = visible.get();
        if visible > self.visible_text.len() || !self.visible_text.is_char_boundary(visible) {
            return None;
        }
        let mut before = None;
        let mut after = None;
        for segment in &self.segments {
            if visible > segment.visible.start && visible < segment.visible.end {
                if segment.kind != InlineSourceKind::Literal
                    || segment.source.end.get() - segment.source.start.get()
                        != segment.visible.len()
                {
                    return None;
                }
                return Some(SourceByte::new(
                    segment.source.start.get() + visible - segment.visible.start,
                ));
            }
            if visible == segment.visible.end {
                before = Some(segment.source.end.get());
            }
            if visible == segment.visible.start && after.is_none() {
                after = Some(segment.source.start.get());
            }
        }
        match affinity {
            SourceAffinity::Upstream => before.or(after),
            SourceAffinity::Downstream => after.or(before),
        }
        .map(SourceByte::new)
    }
}

#[cfg(test)]
mod source_map_tests {
    use super::{InlineSourceKind, InlineSourceMap, InlineSourceSegment, SourceByte};

    #[test]
    fn rejects_segments_outside_their_leaf_source_range() {
        let map = InlineSourceMap {
            leaf_id: 1,
            leaf_source: SourceByte::new(0)..SourceByte::new(3),
            visible_text: "x".into(),
            segments: vec![InlineSourceSegment {
                visible: 0..1,
                source: SourceByte::new(2)..SourceByte::new(4),
                kind: InlineSourceKind::Decoded,
                marks: Vec::new(),
            }],
            syntax: Vec::new(),
        };

        assert!(!map.is_valid_for("abcd"));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSourceSegment {
    pub visible: Range<usize>,
    pub source: Range<SourceByte>,
    pub kind: InlineSourceKind,
    pub marks: Vec<InlineMarkId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InlineMarkId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineSourceKind {
    Literal,
    Decoded,
    SoftBreak,
    HardBreak,
    Math,
    Object,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineMark {
    Emphasis,
    Strong,
    Strikethrough,
    Code,
    Link,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSyntaxSpan {
    pub id: InlineMarkId,
    pub mark: InlineMark,
    pub opening: Range<SourceByte>,
    pub closing: Range<SourceByte>,
    pub destination: Option<Range<SourceByte>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MappedDocument {
    pub document: Document,
    pub inline_source_maps: Vec<InlineSourceMap>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineHeading {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub source_range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Code(String),
    MathInline(String),
    Link { text: Vec<Inline>, href: String },
    Image { alt: String, src: String },
    FootnoteRef(String),
    SoftBreak,
    HardBreak,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlignment {
    None,
    Left,
    Center,
    Right,
}

/// Returns `true` when a trimmed cell string represents a number, currency amount, or percentage
/// (e.g. `1,280`, `$42.50`, `-19.5`, `74%`).
pub fn is_numeric_table_value(raw: &str) -> bool {
    let mut s = raw.trim();
    if s.is_empty() {
        return false;
    }
    if let Some(rest) = s.strip_prefix(['+', '-']) {
        s = rest.trim_start();
    }
    if let Some(rest) = s.strip_prefix(['$', '€', '£', '¥']) {
        s = rest.trim_start();
        if let Some(after_sign) = s.strip_prefix(['+', '-']) {
            s = after_sign.trim_start();
        }
    }
    if let Some(rest) = s.strip_suffix('%') {
        s = rest.trim_end();
    }
    if s.is_empty() {
        return false;
    }
    let mut saw_digit = false;
    let mut saw_dot = false;
    let mut prev_sep = false;
    for (idx, ch) in s.char_indices() {
        if ch.is_ascii_digit() {
            saw_digit = true;
            prev_sep = false;
        } else if ch == ',' {
            if !saw_digit || saw_dot || prev_sep {
                return false;
            }
            prev_sep = true;
        } else if ch == '.' {
            if saw_dot || prev_sep {
                return false;
            }
            saw_dot = true;
            prev_sep = false;
        } else if idx == 0 {
            return false;
        } else {
            return false;
        }
    }
    saw_digit && !prev_sep
}

/// Resolves the effective display alignment for a column: explicit alignments are preserved,
/// while `TableAlignment::None` auto-aligns right when all non-empty body cells are numeric.
pub fn effective_table_alignment<'a>(
    explicit: TableAlignment,
    body_cells: impl Iterator<Item = &'a str>,
) -> TableAlignment {
    match explicit {
        TableAlignment::Left | TableAlignment::Center | TableAlignment::Right => explicit,
        TableAlignment::None => {
            let mut has_value = false;
            for cell in body_cells {
                let trimmed = cell.trim();
                if trimmed.is_empty() {
                    continue;
                }
                has_value = true;
                if !is_numeric_table_value(trimmed) {
                    return TableAlignment::Left;
                }
            }
            if has_value {
                TableAlignment::Right
            } else {
                TableAlignment::Left
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        slug: String,
        inlines: Vec<Inline>,
        source_range: Range<usize>,
    },
    Paragraph {
        inlines: Vec<Inline>,
        source_range: Range<usize>,
    },
    BlockQuote {
        callout: Option<CalloutKind>,
        blocks: Vec<Block>,
        source_range: Range<usize>,
    },
    List {
        ordered: bool,
        items: Vec<ListItem>,
        source_range: Range<usize>,
    },
    CodeFence {
        language: String,
        filename: Option<String>,
        highlight_lines: Vec<usize>,
        code: String,
        source_range: Range<usize>,
    },
    MathDisplay {
        tex: String,
        source_range: Range<usize>,
    },
    Mermaid {
        source: String,
        source_range: Range<usize>,
    },
    VizBlock {
        raw: String,
        is_chart_preset: bool,
        source_range: Range<usize>,
    },
    Table {
        alignments: Vec<TableAlignment>,
        headers: Vec<TableCell>,
        rows: Vec<Vec<TableCell>>,
        source_range: Range<usize>,
    },
    ThematicBreak {
        source_range: Range<usize>,
    },
    InertHtml {
        tag: String,
        text: String,
        source_range: Range<usize>,
    },
}

impl Block {
    pub fn source_range(&self) -> &Range<usize> {
        match self {
            Self::Heading { source_range, .. }
            | Self::Paragraph { source_range, .. }
            | Self::BlockQuote { source_range, .. }
            | Self::List { source_range, .. }
            | Self::CodeFence { source_range, .. }
            | Self::MathDisplay { source_range, .. }
            | Self::Mermaid { source_range, .. }
            | Self::VizBlock { source_range, .. }
            | Self::Table { source_range, .. }
            | Self::ThematicBreak { source_range }
            | Self::InertHtml { source_range, .. } => source_range,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub inlines: Vec<Inline>,
    pub source_range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub source_range: Range<usize>,
    pub checked: Option<bool>,
    pub task_marker_start: Option<usize>,
    pub depth: usize,
    pub ordered_index: Option<usize>,
    pub inlines: Vec<Inline>,
}

pub fn update_task_marker(blocks: &mut [Block], start: usize, checked: bool) -> bool {
    for block in blocks {
        match block {
            Block::List { items, .. } => {
                if let Some(item) = items
                    .iter_mut()
                    .find(|item| item.task_marker_start == Some(start))
                {
                    item.checked = Some(checked);
                    return true;
                }
            }
            Block::BlockQuote { blocks, .. } => {
                if update_task_marker(blocks, start, checked) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}
