use std::collections::HashMap;
use std::ops::Range;

use crate::typeset::frontmatter::FrontmatterData;

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub title: String,
    pub frontmatter: Option<FrontmatterData>,
    pub blocks: Vec<Block>,
    pub outline: Vec<OutlineHeading>,
    pub footnotes: HashMap<String, String>,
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
    Left,
    Center,
    Right,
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
