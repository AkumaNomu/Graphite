use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, ClipboardItem, Font, FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, PathBuilder, RenderImage, SharedString, StatefulInteractiveElement,
    StrikethroughStyle, Styled, StyledText, TextRun, UnderlineStyle, canvas, div, hsla, img, px,
    rgb,
};
use graphite_core::ui_preferences::{DocumentWidth, TypesetTypographyPreferences};

use crate::app::theme::{GraphiteTheme, scale_px};
use crate::atlas::assets::{RasterizedAsset, rasterize_safe_svg};
use crate::typeset::code::{HighlightedLine, highlight_code};
use crate::typeset::document_model::{
    Block, CalloutKind, Document, Inline, InlineMark, InlineSourceMap, SourceAffinity,
    TableAlignment, VisibleByte, effective_table_alignment,
};
use crate::typeset::editor::{
    Anchor, EditKind, InkEditor, LeafId, Selection, leaf_id_for_source_range,
};
use crate::typeset::images::load_local_document_image;
use crate::typeset::layout::document_max_width_px;
use crate::typeset::link_policy::{LinkClassification, classify_link};
use crate::typeset::markdown::parse_markdown_to_document_mapped;
use crate::typeset::math::render_math_tex;
use crate::typeset::mermaid::render_mermaid_diagram;
use crate::typeset::playback::TracePlayer;
use crate::typeset::plot::PlotSeries;
use crate::typeset::prose::{
    BeginProseEdit, CommitProseEdit, EditableProse, ProseContext, ProseInteraction, ProseRun,
    prose_runs, replace_prose_run, replace_visible_range_inlines,
};
use crate::typeset::viz::{ParsedVizSpec, parse_viz_block, parse_viz_block_with_dir};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::text_input::TextInput;

type OpenReaderLink = dyn Fn(String, &mut gpui::Window, &mut gpui::App) + Send + Sync;

pub type CachedRasterImage = Result<(Arc<RenderImage>, f32, f32), String>;
pub type ReplaceEditorSelection =
    dyn Fn(LeafId, String, EditKind, &mut gpui::Window, &mut gpui::App) + Send + Sync;
pub type EditorHistory = dyn Fn(bool, &mut gpui::Window, &mut gpui::App) + Send + Sync;
pub type EditorRevealLeaf =
    dyn Fn(LeafId, Option<usize>, &mut gpui::Window, &mut gpui::App) + Send + Sync;
pub type EditorTableNavigate =
    dyn Fn(LeafId, bool, bool, &mut gpui::Window, &mut gpui::App) -> bool + Send + Sync;
pub type EditorFormat = dyn Fn(LeafId, InlineMark, &mut gpui::Window, &mut gpui::App) + Send + Sync;
pub type EditorLinkEdit = dyn Fn(LeafId, &mut gpui::Window, &mut gpui::App) + Send + Sync;
pub type LinkContextMenu =
    dyn Fn(String, gpui::Point<gpui::Pixels>, &mut gpui::Window, &mut gpui::App) + Send + Sync;

const READER_BLOCK_GAP: f32 = 14.0;
const READER_CONTENT_INSET: f32 = 24.0;

const READER_CARD_BG: u32 = 0x1a1a1d;
const READER_HEADER_BG: u32 = 0x242428;
const READER_TABLE_HEADER_BG: u32 = 0x242428;
const READER_BORDER: u32 = 0x2e2e33;
const READER_TEXT: u32 = 0xededed;
const READER_TEXT_MUTED: u32 = 0x96969f;
const READER_LINK: u32 = 0xff3eb5;

fn format_chart_number(val: f64) -> String {
    if !val.is_finite() {
        return "0".to_string();
    }
    let clean = if val.abs() < 1e-9 { 0.0 } else { val };
    if (clean - clean.round()).abs() < 1e-6 {
        let int_val = clean.round() as i64;
        let negative = int_val < 0;
        let digits = int_val.unsigned_abs().to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
        if negative {
            out.push('-');
        }
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        out
    } else {
        let formatted = format!("{clean:.2}");
        formatted
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn format_math_legend(expr: &str) -> String {
    let mut out = String::with_capacity(expr.len());
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '^' && i + 1 < chars.len() {
            let mut j = i + 1;
            let mut sup = String::new();
            while j < chars.len() {
                let mapped = match chars[j] {
                    '0' => Some('⁰'),
                    '1' => Some('¹'),
                    '2' => Some('²'),
                    '3' => Some('³'),
                    '4' => Some('⁴'),
                    '5' => Some('⁵'),
                    '6' => Some('⁶'),
                    '7' => Some('⁷'),
                    '8' => Some('⁸'),
                    '9' => Some('⁹'),
                    '-' if sup.is_empty() => Some('⁻'),
                    _ => None,
                };
                if let Some(sc) = mapped {
                    sup.push(sc);
                    j += 1;
                } else {
                    break;
                }
            }
            if !sup.is_empty() {
                out.push_str(&sup);
                i = j;
                continue;
            }
        }
        if chars[i] == '*' {
            // Drop spaces around `*` when multiplying a coefficient by a variable/function,
            // e.g. `0.1 * x` -> `0.1x`.
            let prev_digit = out
                .trim_end()
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit());
            let mut next_idx = i + 1;
            while next_idx < chars.len() && chars[next_idx] == ' ' {
                next_idx += 1;
            }
            let next_ident = chars
                .get(next_idx)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == '(');
            if prev_digit && next_ident {
                while out.ends_with(' ') {
                    out.pop();
                }
                i = next_idx;
                continue;
            }
            out.push('·');
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace("pi", "π")
}

fn compute_nice_ticks(min: f64, max: f64, target_count: usize) -> Vec<f64> {
    let span = (max - min).abs();
    if span < 1e-9 || !span.is_finite() {
        return vec![min];
    }
    let raw_step = span / target_count.max(2) as f64;
    let mag = 10.0_f64.powf(raw_step.log10().floor());
    let norm = raw_step / mag;
    let nice_norm = if norm <= 1.5 {
        1.0
    } else if norm <= 3.0 {
        2.0
    } else if norm <= 7.0 {
        5.0
    } else {
        10.0
    };
    let step = nice_norm * mag;
    let start = (min / step).ceil() * step;
    let mut ticks = Vec::new();
    let mut v = start;
    let mut guard = 0;
    while v <= max + step * 1e-4 && guard < 16 {
        ticks.push(if v.abs() < step * 1e-6 { 0.0 } else { v });
        v += step;
        guard += 1;
    }
    if ticks.is_empty() {
        ticks.push(min);
        ticks.push(max);
    }
    ticks
}

#[derive(Debug, Clone, Copy)]
pub enum TraceAction {
    First,
    Prev,
    PlayPause,
    Next,
    Last,
    CycleSpeed,
    SetStep(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEditAction {
    AppendRow,
    AppendColumn,
    InsertRowBefore(usize),
    InsertRowAfter(usize),
    DuplicateRow(usize),
    RemoveRow(Option<usize>),
    MoveRow { from: usize, to: usize },
    InsertColumnBefore(usize),
    InsertColumnAfter(usize),
    DuplicateColumn(usize),
    RemoveColumn(Option<usize>),
    MoveColumn { from: usize, to: usize },
    AlignColumn(usize, TableAlignment),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableSliceAxis {
    Row(usize),
    Column(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSliceSelection {
    pub table_start: usize,
    pub axis: TableSliceAxis,
    pub popover_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableDragPreview {
    pub table_start: usize,
    pub axis: TableSliceAxis,
    pub target_index: usize,
    pub dragging: bool,
}

#[derive(Clone)]
pub struct ReaderCallbacks {
    pub viewport_width: f32,
    pub copied_code_start: Option<usize>,
    pub code_line_numbers_off: HashSet<usize>,
    pub code_wrap: HashSet<usize>,
    pub code_expanded: HashSet<usize>,
    pub mermaid_zoom: HashMap<usize, f32>,
    pub mermaid_show_source: HashSet<usize>,
    pub trace_players: HashMap<usize, TracePlayer>,
    pub on_copy_code: Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_toggle_code_lines:
        Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_toggle_code_wrap:
        Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_toggle_code_expand:
        Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_mermaid_zoom:
        Option<Arc<dyn Fn(usize, f32, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_mermaid_source:
        Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_mermaid_fullscreen: Option<
        Arc<dyn Fn(Arc<RenderImage>, f32, f32, &mut gpui::Window, &mut gpui::App) + Send + Sync>,
    >,
    pub on_open_link: Option<Arc<OpenReaderLink>>,
    pub on_open_image: Option<
        Arc<
            dyn Fn(String, Arc<RenderImage>, f32, f32, &mut gpui::Window, &mut gpui::App)
                + Send
                + Sync,
        >,
    >,
    pub on_jump_block: Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_trace_action:
        Option<Arc<dyn Fn(usize, TraceAction, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_table_action: Option<
        Arc<dyn Fn(usize, TableEditAction, &mut gpui::Window, &mut gpui::App) + Send + Sync>,
    >,
    pub table_selection: Option<TableSliceSelection>,
    pub table_drag: Option<TableDragPreview>,
    pub on_table_select: Option<
        Arc<dyn Fn(Option<TableSliceSelection>, &mut gpui::Window, &mut gpui::App) + Send + Sync>,
    >,
    pub on_table_handle_mouse_down: Option<
        Arc<
            dyn Fn(
                    usize,
                    TableSliceAxis,
                    gpui::Point<gpui::Pixels>,
                    &mut gpui::Window,
                    &mut gpui::App,
                ) + Send
                + Sync,
        >,
    >,
    pub on_table_drag_target:
        Option<Arc<dyn Fn(usize, TableSliceAxis, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub on_toggle_checkbox:
        Option<Arc<dyn Fn(usize, &mut gpui::Window, &mut gpui::App) + Send + Sync>>,
    pub prose_input: Option<(Range<usize>, ProseContext, usize, gpui::Entity<TextInput>)>,
    pub on_begin_prose_edit: Option<Arc<BeginProseEdit>>,
    pub on_editor_replace: Option<Arc<ReplaceEditorSelection>>,
    pub on_editor_history: Option<Arc<EditorHistory>>,
    pub on_editor_reveal_leaf: Option<Arc<EditorRevealLeaf>>,
    pub on_editor_table_navigate: Option<Arc<EditorTableNavigate>>,
    pub on_editor_format: Option<Arc<EditorFormat>>,
    pub on_editor_link_edit: Option<Arc<EditorLinkEdit>>,
    pub on_link_context_menu: Option<Arc<LinkContextMenu>>,
    pub ink_editor: Option<(gpui::Entity<InkEditor>, u64)>,
    pub active_editor_leaf: Option<LeafId>,
    pub(crate) source_reveal: Option<super::reveal::SourceLine>,
}

impl Default for ReaderCallbacks {
    fn default() -> Self {
        Self {
            viewport_width: 1100.0,
            copied_code_start: None,
            code_line_numbers_off: HashSet::new(),
            code_wrap: HashSet::new(),
            code_expanded: HashSet::new(),
            mermaid_zoom: HashMap::new(),
            mermaid_show_source: HashSet::new(),
            trace_players: HashMap::new(),
            on_copy_code: None,
            on_toggle_code_lines: None,
            on_toggle_code_wrap: None,
            on_toggle_code_expand: None,
            on_mermaid_zoom: None,
            on_mermaid_source: None,
            on_mermaid_fullscreen: None,
            on_open_link: None,
            on_open_image: None,
            on_jump_block: None,
            on_trace_action: None,
            on_table_action: None,
            table_selection: None,
            table_drag: None,
            on_table_select: None,
            on_table_handle_mouse_down: None,
            on_table_drag_target: None,
            on_toggle_checkbox: None,
            prose_input: None,
            on_begin_prose_edit: None,
            on_editor_replace: None,
            on_editor_history: None,
            on_editor_reveal_leaf: None,
            on_editor_table_navigate: None,
            on_editor_format: None,
            on_editor_link_edit: None,
            on_link_context_menu: None,
            ink_editor: None,
            active_editor_leaf: None,
            source_reveal: None,
        }
    }
}

#[derive(Clone)]
pub struct TypesetDocumentCache {
    pub tab_id: String,
    pub doc_dir: Option<PathBuf>,
    pub doc: Document,
    pub inline_source_maps: Vec<InlineSourceMap>,
    pub code_blocks: HashMap<usize, Vec<HighlightedLine>>,
    pub math_images: HashMap<(bool, String), CachedRasterImage>,
    pub mermaid_images: HashMap<usize, CachedRasterImage>,
    pub data_images: HashMap<String, CachedRasterImage>,
}

impl TypesetDocumentCache {
    pub(super) fn refresh_block_assets(&mut self, block: &Block) {
        populate_block_caches(
            std::slice::from_ref(block),
            self.doc_dir.as_deref(),
            &mut self.code_blocks,
            &mut self.math_images,
            &mut self.mermaid_images,
            &mut self.data_images,
        );
    }

    pub(super) fn refresh_missing_block_assets(&mut self) {
        let missing: Vec<Block> = self
            .doc
            .blocks
            .iter()
            .filter(|block| match block {
                Block::Mermaid { source_range, .. } | Block::VizBlock { source_range, .. } => {
                    !self.mermaid_images.contains_key(&source_range.start)
                }
                Block::CodeFence { source_range, .. } => {
                    !self.code_blocks.contains_key(&source_range.start)
                }
                Block::MathDisplay { tex, .. } => {
                    !self.math_images.contains_key(&(true, tex.clone()))
                }
                _ => false,
            })
            .cloned()
            .collect();
        if !missing.is_empty() {
            populate_block_caches(
                &missing,
                self.doc_dir.as_deref(),
                &mut self.code_blocks,
                &mut self.math_images,
                &mut self.mermaid_images,
                &mut self.data_images,
            );
        }
    }
    pub fn block_count(&self) -> usize {
        self.doc.blocks.len() + usize::from(!self.doc.footnotes.is_empty())
    }

    pub fn replace_inline_source_maps(&mut self, maps: Vec<InlineSourceMap>) {
        self.inline_source_maps = maps;
    }

    pub fn find_footnote_ref_block(&self, label: &str) -> Option<usize> {
        fn has_ref(inlines: &[Inline], label: &str) -> bool {
            inlines.iter().any(|i| match i {
                Inline::FootnoteRef(l) => l == label,
                Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) => {
                    has_ref(c, label)
                }
                Inline::Link { text, .. } => has_ref(text, label),
                _ => false,
            })
        }
        self.doc.blocks.iter().position(|b| match b {
            Block::Paragraph { inlines, .. } | Block::Heading { inlines, .. } => {
                has_ref(inlines, label)
            }
            Block::List { items, .. } => items.iter().any(|it| has_ref(&it.inlines, label)),
            Block::Table { headers, rows, .. } => {
                headers.iter().any(|h| has_ref(&h.inlines, label))
                    || rows
                        .iter()
                        .any(|r| r.iter().any(|c| has_ref(&c.inlines, label)))
            }
            _ => false,
        })
    }

    pub fn render_block_item(
        &self,
        ix: usize,
        width_pref: DocumentWidth,
        typography: &TypesetTypographyPreferences,
        ui_scale: u32,
        theme: &GraphiteTheme,
        callbacks: &ReaderCallbacks,
    ) -> AnyElement {
        let max_w = document_max_width_px(width_pref, callbacks.viewport_width.max(320.0));
        let base_font = scale_px(typography.font_size as f32, ui_scale);
        let total = self.block_count();

        let inner = if let Some(block) = self.doc.blocks.get(ix) {
            render_block(
                block, ix, self, base_font, typography, theme, ui_scale, callbacks,
            )
        } else if !self.doc.footnotes.is_empty() && ix == self.doc.blocks.len() {
            let mut fn_box = div()
                .mt(scale_px(20.0, ui_scale))
                .pt(scale_px(14.0, ui_scale))
                .border_t_1()
                .border_color(rgb(READER_BORDER))
                .flex()
                .flex_col()
                .gap(scale_px(6.0, ui_scale));
            let mut entries: Vec<_> = self.doc.footnotes.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (label, text) in entries {
                let target_block = self.find_footnote_ref_block(label);
                let on_jump = callbacks.on_jump_block.clone();
                fn_box = fn_box.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(scale_px(8.0, ui_scale))
                        .text_size(scale_px(12.5, ui_scale))
                        .child(
                            div()
                                .text_color(rgb(READER_LINK))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("[{label}]")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_color(rgb(READER_TEXT_MUTED))
                                .child(text.clone()),
                        )
                        .when_some(target_block, |el, bix| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("fn-back-{label}")))
                                    .cursor_pointer()
                                    .text_color(rgb(READER_LINK))
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        if let Some(cb) = &on_jump {
                                            cb(bix, window, cx);
                                        }
                                    })
                                    .child(render_icon(
                                        IconKind::Undo,
                                        scale_px(12.0, ui_scale),
                                        rgb(READER_LINK).into(),
                                    )),
                            )
                        }),
                );
            }
            fn_box.into_any_element()
        } else {
            return div().into_any_element();
        };

        let top_pad = if ix == 0 {
            scale_px(28.0, ui_scale)
        } else {
            px(0.0)
        };
        let bottom_pad = if ix + 1 >= total {
            scale_px(36.0, ui_scale)
        } else {
            scale_px(READER_BLOCK_GAP, ui_scale)
        };

        let block_row = div()
            .id(SharedString::from(format!("ts-block-{ix}")))
            .group("reader-block")
            .relative()
            .w_full()
            .max_w(px(max_w))
            .font_family(typography.font_family.clone())
            .px(scale_px(READER_CONTENT_INSET, ui_scale))
            .rounded(px(6.0))
            .child(inner);

        div()
            .w_full()
            .flex()
            .justify_center()
            .px(scale_px(28.0, ui_scale))
            .pt(top_pad)
            .pb(bottom_pad)
            .child(block_row)
            .into_any_element()
    }
}

pub fn hash_content(s: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn raster_to_render_image(
    asset: &RasterizedAsset,
    display_scale: f32,
) -> Option<(Arc<RenderImage>, f32, f32)> {
    if asset.width == 0 || asset.height == 0 {
        return None;
    }
    let mut bgra = asset.rgba.clone();
    for px_chunk in bgra.chunks_exact_mut(4) {
        px_chunk.swap(0, 2);
    }
    let rgba_img = image::RgbaImage::from_raw(asset.width, asset.height, bgra)?;
    let frame = image::Frame::new(rgba_img);
    let render_img = Arc::new(RenderImage::new(vec![frame]));
    let w = (asset.width as f32 / display_scale).max(12.0);
    let h = (asset.height as f32 / display_scale).max(10.0);
    Some((render_img, w, h))
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("Invalid base64 length".to_string());
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0]).ok_or_else(|| "Invalid base64 char".to_string())?;
        let b = val(chunk[1]).ok_or_else(|| "Invalid base64 char".to_string())?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2]).ok_or_else(|| "Invalid base64 char".to_string())?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3]).ok_or_else(|| "Invalid base64 char".to_string())?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

fn decode_data_uri_image(src: &str) -> CachedRasterImage {
    let Some((_, rest)) = src.split_once("data:image/") else {
        return Err("Unsupported image URL".to_string());
    };
    let Some((mime_sub, b64)) = rest.split_once(";base64,") else {
        return Err("Only base64 data URI images are supported".to_string());
    };
    let bytes = decode_base64(b64)?;
    if mime_sub.eq_ignore_ascii_case("svg+xml") {
        let asset = rasterize_safe_svg(&bytes, 1024).map_err(|e| e.to_string())?;
        return raster_to_render_image(&asset, 1.0)
            .ok_or_else(|| "Failed to rasterize SVG image".to_string());
    }
    let dyn_img =
        image::load_from_memory(&bytes).map_err(|e| format!("Image decode error: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut bgra = rgba.into_raw();
    for px_chunk in bgra.chunks_exact_mut(4) {
        px_chunk.swap(0, 2);
    }
    let img = image::RgbaImage::from_raw(w, h, bgra)
        .ok_or_else(|| "Failed to allocate decoded image".to_string())?;
    let render_img = Arc::new(RenderImage::new(vec![image::Frame::new(img)]));
    Ok((render_img, w.max(16) as f32, h.max(16) as f32))
}

fn collect_inline_assets(
    inlines: &[Inline],
    doc_path: Option<&Path>,
    math_images: &mut HashMap<(bool, String), CachedRasterImage>,
    data_images: &mut HashMap<String, CachedRasterImage>,
) {
    for inline in inlines {
        match inline {
            Inline::MathInline(tex) => {
                let key = (false, tex.clone());
                if !math_images.contains_key(&key) {
                    let res = render_math_tex(tex, false).and_then(|r| {
                        r.raster
                            .as_ref()
                            .and_then(|a| raster_to_render_image(a, 3.4))
                            .ok_or_else(|| "Failed to rasterize inline math".to_string())
                    });
                    math_images.insert(key, res);
                }
            }
            Inline::Image { src, .. } => {
                if !data_images.contains_key(src) {
                    if src.starts_with("data:image/") {
                        data_images.insert(src.clone(), decode_data_uri_image(src));
                    } else if classify_link(src) == LinkClassification::LocalRelative
                        && let Some(dp) = doc_path
                    {
                        let res = load_local_document_image(dp, src)
                            .map_err(|e| e.to_string())
                            .and_then(|uri| decode_data_uri_image(&uri));
                        data_images.insert(src.clone(), res);
                    }
                }
            }
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) => {
                collect_inline_assets(c, doc_path, math_images, data_images);
            }
            Inline::Link { text, .. } => {
                collect_inline_assets(text, doc_path, math_images, data_images);
            }
            _ => {}
        }
    }
}

fn populate_block_caches(
    blocks: &[Block],
    doc_path: Option<&Path>,
    code_blocks: &mut HashMap<usize, Vec<HighlightedLine>>,
    math_images: &mut HashMap<(bool, String), CachedRasterImage>,
    mermaid_images: &mut HashMap<usize, CachedRasterImage>,
    data_images: &mut HashMap<String, CachedRasterImage>,
) {
    for block in blocks {
        match block {
            Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => {
                collect_inline_assets(inlines, doc_path, math_images, data_images);
            }
            Block::BlockQuote { blocks: inner, .. } => {
                populate_block_caches(
                    inner,
                    doc_path,
                    code_blocks,
                    math_images,
                    mermaid_images,
                    data_images,
                );
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_inline_assets(&item.inlines, doc_path, math_images, data_images);
                }
            }
            Block::Table { headers, rows, .. } => {
                for h in headers {
                    collect_inline_assets(&h.inlines, doc_path, math_images, data_images);
                }
                for row in rows {
                    for cell in row {
                        collect_inline_assets(&cell.inlines, doc_path, math_images, data_images);
                    }
                }
            }
            Block::CodeFence {
                language,
                code,
                source_range,
                ..
            } => {
                code_blocks.insert(source_range.start, highlight_code(language, code));
            }
            Block::MathDisplay { tex, .. } => {
                let key = (true, tex.clone());
                if !math_images.contains_key(&key) {
                    let res = render_math_tex(tex, true).and_then(|r| {
                        r.raster
                            .as_ref()
                            .and_then(|a| raster_to_render_image(a, 4.0))
                            .ok_or_else(|| "Failed to rasterize math SVG".to_string())
                    });
                    math_images.insert(key, res);
                }
            }
            Block::Mermaid {
                source,
                source_range,
            } => {
                let res = render_mermaid_diagram(source).and_then(|r| {
                    r.raster
                        .as_ref()
                        .and_then(|a| raster_to_render_image(a, 1.5))
                        .ok_or_else(|| "Failed to build Mermaid render image".to_string())
                });
                mermaid_images.insert(source_range.start, res);
            }
            Block::VizBlock {
                raw,
                is_chart_preset,
                source_range,
            } => {
                if let Ok(spec) = parse_viz_block_with_dir(
                    raw,
                    *is_chart_preset,
                    doc_path.and_then(|p| p.parent()),
                ) {
                    match spec {
                        ParsedVizSpec::Mermaid { source, .. } => {
                            let res = render_mermaid_diagram(&source).and_then(|r| {
                                r.raster
                                    .as_ref()
                                    .and_then(|a| raster_to_render_image(a, 1.5))
                                    .ok_or_else(|| {
                                        "Failed to build Mermaid render image".to_string()
                                    })
                            });
                            mermaid_images.insert(source_range.start, res);
                        }
                        ParsedVizSpec::Latex { tex, .. } => {
                            let key = (true, tex.clone());
                            if !math_images.contains_key(&key) {
                                let res = render_math_tex(&tex, true).and_then(|r| {
                                    r.raster
                                        .as_ref()
                                        .and_then(|a| raster_to_render_image(a, 4.0))
                                        .ok_or_else(|| "Failed to rasterize math SVG".to_string())
                                });
                                math_images.insert(key, res);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

impl TypesetDocumentCache {
    pub fn build(
        tab_id: &str,
        content: &str,
        fallback_title: &str,
        doc_path: Option<&Path>,
    ) -> Self {
        let mapped = parse_markdown_to_document_mapped(content, fallback_title);
        let mut doc = mapped.document;
        let mut inline_source_maps = mapped.inline_source_maps;
        crate::typeset::markdown::inject_virtual_blank_leaves(
            content,
            &doc.blocks,
            &mut inline_source_maps,
        );
        crate::typeset::markdown::inject_virtual_blank_blocks(content, &mut doc);
        let mut code_blocks = HashMap::new();
        let mut math_images = HashMap::new();
        let mut mermaid_images = HashMap::new();
        let mut data_images = HashMap::new();
        populate_block_caches(
            &doc.blocks,
            doc_path,
            &mut code_blocks,
            &mut math_images,
            &mut mermaid_images,
            &mut data_images,
        );
        Self {
            tab_id: tab_id.to_string(),
            doc_dir: doc_path.and_then(|p| p.parent().map(Path::to_path_buf)),
            doc,
            inline_source_maps,
            code_blocks,
            math_images,
            mermaid_images,
            data_images,
        }
    }
}

pub fn render_document_blocks(
    doc: &Document,
    width_pref: DocumentWidth,
    typography: &TypesetTypographyPreferences,
    ui_scale: u32,
    theme: &GraphiteTheme,
) -> AnyElement {
    let mut code_blocks = HashMap::new();
    let mut math_images = HashMap::new();
    let mut mermaid_images = HashMap::new();
    let mut data_images = HashMap::new();
    populate_block_caches(
        &doc.blocks,
        None,
        &mut code_blocks,
        &mut math_images,
        &mut mermaid_images,
        &mut data_images,
    );
    let cache = TypesetDocumentCache {
        tab_id: String::new(),
        doc_dir: None,
        doc: doc.clone(),
        inline_source_maps: Vec::new(),
        code_blocks,
        math_images,
        mermaid_images,
        data_images,
    };
    render_document_blocks_cached(
        &cache,
        width_pref,
        typography,
        ui_scale,
        theme,
        &ReaderCallbacks::default(),
    )
}

pub fn render_document_blocks_cached(
    cache: &TypesetDocumentCache,
    width_pref: DocumentWidth,
    typography: &TypesetTypographyPreferences,
    ui_scale: u32,
    theme: &GraphiteTheme,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    let max_w = document_max_width_px(width_pref, 1100.0);
    let base_font = scale_px(typography.font_size as f32, ui_scale);
    let doc = &cache.doc;

    let mut container = div()
        .w_full()
        .max_w(px(max_w))
        .mx_auto()
        .py(scale_px(28.0, ui_scale))
        .px(scale_px(READER_CONTENT_INSET, ui_scale))
        .flex()
        .flex_col()
        .gap(scale_px(READER_BLOCK_GAP, ui_scale));

    for (block_ix, block) in doc.blocks.iter().enumerate() {
        container = container.child(render_block(
            block, block_ix, cache, base_font, typography, theme, ui_scale, callbacks,
        ));
    }

    if !doc.footnotes.is_empty() {
        let mut fn_box = div()
            .mt(scale_px(16.0, ui_scale))
            .pt(scale_px(12.0, ui_scale))
            .border_t_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(4.0));
        let mut entries: Vec<_> = doc.footnotes.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (label, text) in entries {
            fn_box = fn_box.child(
                div()
                    .text_size(scale_px(12.5, ui_scale))
                    .text_color(theme.text_secondary)
                    .child(format!("[{label}] {text}")),
            );
        }
        container = container.child(fn_box);
    }

    container.into_any_element()
}

fn friendly_language_name(lang: &str) -> String {
    match lang.trim().to_ascii_lowercase().as_str() {
        "ts" | "typescript" => "TypeScript".to_string(),
        "tsx" => "TSX".to_string(),
        "js" | "javascript" => "JavaScript".to_string(),
        "jsx" => "JSX".to_string(),
        "rs" | "rust" => "Rust".to_string(),
        "py" | "python" => "Python".to_string(),
        "md" | "markdown" => "Markdown".to_string(),
        "mdx" => "MDX".to_string(),
        "json" => "JSON".to_string(),
        "toml" => "TOML".to_string(),
        "yaml" | "yml" => "YAML".to_string(),
        "sh" | "bash" | "zsh" => "Shell".to_string(),
        "css" => "CSS".to_string(),
        "html" => "HTML".to_string(),
        "sql" => "SQL".to_string(),
        "" => "Plain Text".to_string(),
        other => other.to_uppercase(),
    }
}

fn render_image_or_placeholder(
    src: &str,
    alt: &str,
    cache: &TypesetDocumentCache,
    ui_scale: u32,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    if let Some(Ok((render_img, w, h))) = cache.data_images.get(src) {
        let display_w = (*w).clamp(32.0, 640.0);
        let display_h = (*h) * (display_w / (*w).max(1.0));
        let on_img = callbacks.on_open_image.clone();
        let img_arc = Arc::clone(render_img);
        let full_w = *w;
        let full_h = *h;
        let alt_owned = alt.to_string();
        let is_small_icon = display_w < 120.0;
        return div()
            .py(scale_px(8.0, ui_scale))
            .flex()
            .flex_col()
            .when(is_small_icon, |el| {
                el.p(scale_px(14.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(READER_BORDER))
                    .bg(rgb(READER_CARD_BG))
                    .items_center()
            })
            .gap(scale_px(6.0, ui_scale))
            .child(
                div()
                    .id(SharedString::from(format!("ts-img-{}", hash_content(src))))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(cb) = &on_img {
                            cb(
                                alt_owned.clone(),
                                Arc::clone(&img_arc),
                                full_w,
                                full_h,
                                window,
                                cx,
                            );
                        }
                    })
                    .child(
                        img(Arc::clone(render_img))
                            .w(px(display_w))
                            .h(px(display_h))
                            .max_w_full()
                            .rounded(px(6.0)),
                    ),
            )
            .when(!alt.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(scale_px(12.0, ui_scale))
                        .text_color(rgb(READER_TEXT_MUTED))
                        .child(alt.to_string()),
                )
            })
            .into_any_element();
    }

    div()
        .p(scale_px(12.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(READER_BORDER))
        .bg(rgb(READER_CARD_BG))
        .flex()
        .items_center()
        .gap(scale_px(10.0, ui_scale))
        .child(render_icon(
            IconKind::File,
            scale_px(16.0, ui_scale),
            rgb(READER_TEXT_MUTED).into(),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(scale_px(12.5, ui_scale))
                        .text_color(rgb(READER_TEXT))
                        .child(if alt.is_empty() {
                            "Image unavailable".to_string()
                        } else {
                            alt.to_string()
                        }),
                )
                .child(
                    div()
                        .text_size(scale_px(11.0, ui_scale))
                        .text_color(rgb(READER_TEXT_MUTED))
                        .child(if src.starts_with("data:") {
                            "Embedded image could not be decoded".to_string()
                        } else {
                            src.to_string()
                        }),
                ),
        )
        .into_any_element()
}

fn render_block(
    block: &Block,
    block_ix: usize,
    cache: &TypesetDocumentCache,
    base_font: gpui::Pixels,
    typography: &TypesetTypographyPreferences,
    theme: &GraphiteTheme,
    ui_scale: u32,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    let body_text_color: Hsla = rgb(READER_TEXT).into();
    let lh = gpui::relative(typography.line_height as f32);
    let font_fam = typography.font_family.as_str();
    match block {
        Block::Heading {
            level,
            inlines,
            source_range,
            ..
        } => {
            let (scale, top_pad, bot_pad) = match level {
                1 => (1.85, 4.0, 8.0),
                2 => (1.42, 22.0, 4.0),
                3 => (1.20, 14.0, 3.0),
                4 => (1.08, 10.0, 2.0),
                _ => (1.0, 8.0, 2.0),
            };
            div()
                .pt(scale_px(top_pad, ui_scale))
                .pb(scale_px(bot_pad, ui_scale))
                .text_size(base_font * scale)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(body_text_color)
                .child(render_prose(
                    inlines,
                    source_range,
                    ProseContext::Block,
                    cache,
                    body_text_color,
                    FontWeight::SEMIBOLD,
                    font_fam,
                    theme,
                    callbacks,
                ))
                .into_any_element()
        }
        Block::Paragraph {
            inlines,
            source_range,
        } => {
            if inlines.len() == 1
                && let Inline::Image { alt, src } = &inlines[0]
            {
                return render_image_or_placeholder(src, alt, cache, ui_scale, callbacks);
            }
            div()
                .text_size(base_font)
                .line_height(lh)
                .min_h(lh)
                .text_color(body_text_color)
                .child(render_prose(
                    inlines,
                    source_range,
                    ProseContext::Block,
                    cache,
                    body_text_color,
                    FontWeight::NORMAL,
                    font_fam,
                    theme,
                    callbacks,
                ))
                .into_any_element()
        }
        Block::BlockQuote {
            callout, blocks, ..
        } => {
            let (accent, bg_tint, header_info) = match callout {
                Some(CalloutKind::Tip) => (
                    theme.status_success,
                    hsla(0.42, 0.72, 0.45, 0.08),
                    Some((IconKind::Check, "Tip")),
                ),
                Some(CalloutKind::Note) => (
                    rgb(READER_LINK).into(),
                    hsla(0.55, 0.85, 0.55, 0.08),
                    Some((IconKind::Layers, "Note")),
                ),
                Some(CalloutKind::Important) => (
                    hsla(0.74, 0.72, 0.62, 1.0),
                    hsla(0.74, 0.72, 0.62, 0.08),
                    Some((IconKind::Alert, "Important")),
                ),
                Some(CalloutKind::Warning) => (
                    theme.status_warning,
                    hsla(0.10, 0.85, 0.52, 0.08),
                    Some((IconKind::Alert, "Warning")),
                ),
                Some(CalloutKind::Caution) => (
                    theme.status_error,
                    hsla(0.98, 0.74, 0.54, 0.08),
                    Some((IconKind::Alert, "Caution")),
                ),
                None => (theme.border_strong, rgb(READER_CARD_BG).into(), None),
            };
            let reveal_callout = callout.is_some()
                && blocks.first().is_some_and(|first| {
                    callbacks.source_reveal.as_ref().is_some_and(|line| {
                        line.callout_marker
                            && leaf_id_for_source_range(
                                &cache.inline_source_maps,
                                &first.source_range(),
                            ) == Some(line.leaf)
                    })
                });
            div()
                .pl(scale_px(14.0, ui_scale))
                .pr(scale_px(14.0, ui_scale))
                .py(scale_px(10.0, ui_scale))
                .border_l_2()
                .border_color(accent)
                .bg(bg_tint)
                .rounded_r(px(6.0))
                .flex()
                .flex_col()
                .gap(scale_px(6.0, ui_scale))
                .when_some(
                    (!reveal_callout).then_some(header_info).flatten(),
                    |el, (icon, label)| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scale_px(6.0, ui_scale))
                                .text_size(scale_px(12.5, ui_scale))
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child(render_icon(icon, scale_px(13.0, ui_scale), accent))
                                .child(label),
                        )
                    },
                )
                .children(blocks.iter().map(|b| {
                    render_block(
                        b, block_ix, cache, base_font, typography, theme, ui_scale, callbacks,
                    )
                }))
                .into_any_element()
        }
        Block::List { items, .. } => div()
            .pl(scale_px(14.0, ui_scale))
            .flex()
            .flex_col()
            .gap(scale_px(8.0, ui_scale))
            .children(items.iter().map(|item| {
                let is_task = item.checked.is_some();
                let task_ix = item.task_marker_start;
                let interactive = callbacks.on_toggle_checkbox.is_some();
                let on_toggle = callbacks.on_toggle_checkbox.clone();
                let reveal_number = item.ordered_index.is_some()
                    && callbacks.source_reveal.as_ref().is_some_and(|line| {
                        line.ordered_marker
                            && leaf_id_for_source_range(
                                &cache.inline_source_maps,
                                &item.source_range,
                            ) == Some(line.leaf)
                    });
                let marker: AnyElement = match item.checked {
                    Some(true) => div()
                        .id(SharedString::from(format!(
                            "ts-chk-{}",
                            task_ix.unwrap_or_default()
                        )))
                        .mt(scale_px(3.0, ui_scale))
                        .w(scale_px(16.0, ui_scale))
                        .h(scale_px(16.0, ui_scale))
                        .rounded(px(4.0))
                        .bg(theme.status_success)
                        .when(interactive, |el| el.cursor_pointer())
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            if let (Some(cb), Some(idx)) = (&on_toggle, task_ix) {
                                cb(idx, window, cx);
                            }
                        })
                        .child(render_icon(
                            IconKind::Check,
                            scale_px(11.0, ui_scale),
                            theme.bg_canvas,
                        ))
                        .into_any_element(),
                    Some(false) => div()
                        .id(SharedString::from(format!(
                            "ts-chk-{}",
                            task_ix.unwrap_or_default()
                        )))
                        .mt(scale_px(3.0, ui_scale))
                        .w(scale_px(16.0, ui_scale))
                        .h(scale_px(16.0, ui_scale))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(theme.border_strong)
                        .bg(rgb(READER_CARD_BG))
                        .when(interactive, |el| {
                            el.cursor_pointer().hover(|s| s.border_color(theme.accent))
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            if let (Some(cb), Some(idx)) = (&on_toggle, task_ix) {
                                cb(idx, window, cx);
                            }
                        })
                        .into_any_element(),
                    None => div()
                        .min_w(scale_px(18.0, ui_scale))
                        .text_size(base_font)
                        .text_color(rgb(READER_TEXT_MUTED))
                        .child(if let Some(num) = item.ordered_index {
                            format!("{num}.")
                        } else {
                            "•".to_string()
                        })
                        .into_any_element(),
                };
                let text_color: Hsla = if item.checked == Some(true) {
                    rgb(READER_TEXT_MUTED).into()
                } else {
                    body_text_color
                };
                div()
                    .pl(scale_px((item.depth as f32) * 18.0, ui_scale))
                    .flex()
                    .items_start()
                    .gap(scale_px(if is_task { 10.0 } else { 6.0 }, ui_scale))
                    .when(!reveal_number, |row| row.child(marker))
                    .child(
                        div()
                            .flex_1()
                            .text_size(base_font)
                            .line_height(lh)
                            .text_color(text_color)
                            .child(render_prose(
                                &item.inlines,
                                &item.source_range,
                                ProseContext::Block,
                                cache,
                                text_color,
                                FontWeight::NORMAL,
                                font_fam,
                                theme,
                                callbacks,
                            )),
                    )
            }))
            .into_any_element(),
        Block::CodeFence {
            language,
            filename,
            highlight_lines,
            code,
            source_range,
        } => {
            let highlighted = cache
                .code_blocks
                .get(&source_range.start)
                .cloned()
                .unwrap_or_else(|| highlight_code(language, code));
            let total_lines = highlighted.len();
            let lang_badge = friendly_language_name(language);
            let file_label = filename
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let code_to_copy = code.clone();
            let block_start = source_range.start;
            let is_copied = callbacks.copied_code_start == Some(block_start);
            let show_numbers = !callbacks.code_line_numbers_off.contains(&block_start);
            let wrap_lines = callbacks.code_wrap.contains(&block_start);
            let is_long = total_lines > 32;
            let code_editor = callbacks.ink_editor.as_ref().and_then(|(ed, rev)| {
                let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
                Some((ed.clone(), leaf, *rev))
            });
            let code_is_focused = code_editor.as_ref().is_some_and(|(_, leaf, _)| {
                callbacks
                    .source_reveal
                    .as_ref()
                    .is_some_and(|line| line.leaf == *leaf)
            });
            let is_expanded =
                !is_long || code_is_focused || callbacks.code_expanded.contains(&block_start);
            let visible_count = if is_expanded { total_lines } else { 24 };
            let on_copy = callbacks.on_copy_code.clone();
            let on_lines = callbacks.on_toggle_code_lines.clone();
            let on_wrap = callbacks.on_toggle_code_wrap.clone();
            let on_expand = callbacks.on_toggle_code_expand.clone();
            let copy_btn_id = SharedString::from(format!("ts-copy-code-{block_start}"));
            let lines_btn_id = SharedString::from(format!("ts-lines-code-{block_start}"));
            let wrap_btn_id = SharedString::from(format!("ts-wrap-code-{block_start}"));
            let expand_btn_id = SharedString::from(format!("ts-expand-code-{block_start}"));
            div()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(scale_px(12.0, ui_scale))
                        .py(scale_px(7.0, ui_scale))
                        .bg(rgb(READER_HEADER_BG))
                        .border_b_1()
                        .border_color(rgb(READER_BORDER))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scale_px(8.0, ui_scale))
                                .child(
                                    div()
                                        .px(scale_px(6.0, ui_scale))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_subtle)
                                        .text_size(scale_px(11.0, ui_scale))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(READER_TEXT))
                                        .child(lang_badge),
                                )
                                .when_some(file_label, |el, fname| {
                                    el.child(
                                        div()
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(rgb(READER_TEXT_MUTED))
                                            .child(fname),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(scale_px(11.0, ui_scale))
                                        .text_color(theme.text_muted)
                                        .child(format!("{total_lines} lines")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scale_px(6.0, ui_scale))
                                .child(
                                    div()
                                        .id(lines_btn_id)
                                        .px(scale_px(6.0, ui_scale))
                                        .py(scale_px(3.0, ui_scale))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if show_numbers {
                                            theme.border_strong
                                        } else {
                                            rgb(READER_BORDER).into()
                                        })
                                        .text_size(scale_px(11.0, ui_scale))
                                        .text_color(if show_numbers {
                                            theme.text_primary
                                        } else {
                                            theme.text_muted
                                        })
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            if let Some(cb) = &on_lines {
                                                cb(block_start, window, cx);
                                            }
                                        })
                                        .child("#"),
                                )
                                .child(
                                    div()
                                        .id(wrap_btn_id)
                                        .px(scale_px(6.0, ui_scale))
                                        .py(scale_px(3.0, ui_scale))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if wrap_lines {
                                            theme.border_strong
                                        } else {
                                            rgb(READER_BORDER).into()
                                        })
                                        .text_size(scale_px(11.0, ui_scale))
                                        .text_color(if wrap_lines {
                                            theme.text_primary
                                        } else {
                                            theme.text_muted
                                        })
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            if let Some(cb) = &on_wrap {
                                                cb(block_start, window, cx);
                                            }
                                        })
                                        .child("Wrap"),
                                )
                                .child(
                                    div()
                                        .id(copy_btn_id)
                                        .px(scale_px(8.0, ui_scale))
                                        .py(scale_px(3.0, ui_scale))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if is_copied {
                                            theme.status_success
                                        } else {
                                            rgb(READER_BORDER).into()
                                        })
                                        .bg(rgb(READER_CARD_BG))
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(4.0, ui_scale))
                                        .text_size(scale_px(11.0, ui_scale))
                                        .text_color(if is_copied {
                                            theme.status_success
                                        } else {
                                            rgb(READER_TEXT_MUTED).into()
                                        })
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme.bg_subtle).text_color(theme.text_primary)
                                        })
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                code_to_copy.clone(),
                                            ));
                                            if let Some(cb) = &on_copy {
                                                cb(block_start, window, cx);
                                            }
                                        })
                                        .child(render_icon(
                                            if is_copied {
                                                IconKind::Check
                                            } else {
                                                IconKind::Copy
                                            },
                                            scale_px(11.0, ui_scale),
                                            if is_copied {
                                                theme.status_success
                                            } else {
                                                rgb(READER_TEXT_MUTED).into()
                                            },
                                        ))
                                        .child(if is_copied { "Copied" } else { "Copy" }),
                                ),
                        ),
                )
                .child(
                    if let Some((ed, leaf, rev)) = code_editor.filter(|_| is_expanded) {
                        let mono = crate::app::theme::mono_font_family();
                        let custom_runs = build_code_runs(&highlighted, code, &mono);
                        let line_count = code.lines().count().max(1);
                        div()
                            .id(SharedString::from(format!("ts-code-scroll-{block_start}")))
                            .w_full()
                            .when(!wrap_lines, |el| el.overflow_x_scroll())
                            .p(scale_px(12.0, ui_scale))
                            .font_family(mono.clone())
                            .text_size(scale_px(13.0, ui_scale))
                            .flex()
                            .items_start()
                            .when(show_numbers && !wrap_lines, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .min_w(scale_px(28.0, ui_scale))
                                        .pr(scale_px(10.0, ui_scale))
                                        .flex()
                                        .flex_col()
                                        .text_size(scale_px(13.0, ui_scale))
                                        .text_color(theme.text_muted)
                                        .children(
                                            (1..=line_count).map(|n| div().child(format!("{n}"))),
                                        ),
                                )
                            })
                            .child(div().flex_1().min_w_0().child(ProseInput {
                                input: None,
                                inlines: vec![Inline::Text(code.clone())],
                                begin: None,
                                link_id: SharedString::from(format!("ink-code-{}", leaf.0)),
                                links: Vec::new(),
                                open_link: None,
                                editor: Some((ed, leaf, rev, 0..code.len(), code.clone())),
                                on_link_context_menu: None,
                                custom_runs,
                                color: rgb(READER_TEXT).into(),
                                weight: FontWeight::NORMAL,
                                family: mono.to_string(),
                                theme: *theme,
                            }))
                            .into_any_element()
                    } else {
                        div()
                            .id(SharedString::from(format!("ts-code-scroll-{block_start}")))
                            .w_full()
                            .when(!wrap_lines, |el| el.overflow_x_scroll())
                            .p(scale_px(12.0, ui_scale))
                            .font_family(crate::app::theme::mono_font_family())
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(highlighted.into_iter().take(visible_count).enumerate().map(
                                |(line_idx, line)| {
                                    let line_no = line_idx + 1;
                                    let is_highlighted = highlight_lines.contains(&line_no);
                                    div()
                                        .flex()
                                        .items_start()
                                        .when(is_highlighted, |el| {
                                            el.bg(hsla(0.0, 0.0, 1.0, 0.06))
                                                .border_l_2()
                                                .border_color(theme.accent)
                                        })
                                        .when(show_numbers, |el| {
                                            el.child(
                                                div()
                                                    .min_w(scale_px(28.0, ui_scale))
                                                    .pr(scale_px(10.0, ui_scale))
                                                    .text_size(scale_px(12.0, ui_scale))
                                                    .text_color(theme.text_muted)
                                                    .child(format!("{line_no}")),
                                            )
                                        })
                                        .child(
                                            div()
                                                .flex()
                                                .when(wrap_lines, |el| el.flex_wrap())
                                                .flex_1()
                                                .children(line.spans.into_iter().map(|span| {
                                                    let color = gpui::rgb(
                                                        ((span.r as u32) << 16)
                                                            | ((span.g as u32) << 8)
                                                            | (span.b as u32),
                                                    );
                                                    div()
                                                        .text_size(scale_px(13.0, ui_scale))
                                                        .text_color(color)
                                                        .child(span.text)
                                                })),
                                        )
                                },
                            ))
                            .into_any_element()
                    },
                )
                .when(is_long, |el| {
                    el.child(
                        div()
                            .id(expand_btn_id)
                            .px(scale_px(12.0, ui_scale))
                            .py(scale_px(6.0, ui_scale))
                            .border_t_1()
                            .border_color(rgb(READER_BORDER))
                            .bg(rgb(READER_HEADER_BG))
                            .cursor_pointer()
                            .text_size(scale_px(11.5, ui_scale))
                            .text_color(rgb(READER_LINK))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cx.stop_propagation();
                                if let Some(cb) = &on_expand {
                                    cb(block_start, window, cx);
                                }
                            })
                            .child(if is_expanded {
                                "Collapse code block".to_string()
                            } else {
                                format!("Show all {total_lines} lines")
                            }),
                    )
                })
                .into_any_element()
        }
        Block::MathDisplay { tex, source_range } => {
            let editor = callbacks
                .ink_editor
                .as_ref()
                .and_then(|(editor, revision)| {
                    let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
                    Some((editor.clone(), leaf, *revision, "\u{fffc}".to_string()))
                });
            if let Some(editor) = &editor
                && let Some(line) = callbacks
                    .source_reveal
                    .as_ref()
                    .filter(|line| line.leaf == editor.1 && line.math)
            {
                return div()
                    .w_full()
                    .py(scale_px(20.0, ui_scale))
                    .px(scale_px(16.0, ui_scale))
                    .child(render_math_source(editor, line, font_fam, theme))
                    .into_any_element();
            }
            let key = (true, tex.clone());
            let rendered = match cache.math_images.get(&key) {
                Some(Ok((render_img, w, h))) => div()
                    .id(SharedString::from(format!(
                        "ts-math-scroll-{}",
                        source_range.start
                    )))
                    .w_full()
                    .overflow_x_scroll()
                    .py(scale_px(20.0, ui_scale))
                    .px(scale_px(16.0, ui_scale))
                    .flex()
                    .justify_center()
                    .items_center()
                    .child(img(Arc::clone(render_img)).w(px(*w)).h(px(*h)).max_w_full())
                    .into_any_element(),
                Some(Err(err)) => div()
                    .p(scale_px(10.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.accent)
                    .bg(theme.status_error_bg)
                    .text_size(scale_px(12.0, ui_scale))
                    .text_color(theme.status_error)
                    .child(format!("{err}\n{tex}"))
                    .into_any_element(),
                None => div()
                    .p(scale_px(12.0, ui_scale))
                    .text_color(rgb(READER_TEXT_MUTED))
                    .child(tex.trim().to_string())
                    .into_any_element(),
            };
            match editor {
                Some(editor) => focus_inline_object(rendered, &editor, 0, editor.3.clone()),
                None => rendered,
            }
        }
        Block::Mermaid {
            source,
            source_range,
        } => {
            let block_start = source_range.start;
            let editor = callbacks
                .ink_editor
                .as_ref()
                .and_then(|(editor, revision)| {
                    let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
                    Some((editor.clone(), leaf, *revision, "\u{fffc}".to_string()))
                });
            let zoom = callbacks
                .mermaid_zoom
                .get(&block_start)
                .copied()
                .unwrap_or(1.0);
            let show_source = callbacks.mermaid_show_source.contains(&block_start);
            let on_zoom = callbacks.on_mermaid_zoom.clone();
            let on_zoom_reset = callbacks.on_mermaid_zoom.clone();
            let on_zoom_in = callbacks.on_mermaid_zoom.clone();
            let on_source = callbacks.on_mermaid_source.clone();
            let on_full = callbacks.on_mermaid_fullscreen.clone();
            let rendered = cache.mermaid_images.get(&block_start);
            let header = div()
                .px(scale_px(12.0, ui_scale))
                .py(scale_px(6.0, ui_scale))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(scale_px(11.5, ui_scale))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(READER_TEXT))
                        .child("Mermaid"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scale_px(6.0, ui_scale))
                        .child(
                            div()
                                .id(SharedString::from(format!("mmd-zout-{block_start}")))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(rgb(READER_BORDER))
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(cb) = &on_zoom {
                                        cb(block_start, (zoom - 0.15).max(0.4), window, cx);
                                    }
                                })
                                .child(render_icon(
                                    IconKind::ZoomOut,
                                    scale_px(13.0, ui_scale),
                                    theme.text_secondary,
                                )),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("mmd-zrst-{block_start}")))
                                .px(px(6.0))
                                .py(px(2.0))
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(rgb(READER_TEXT_MUTED))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(cb) = &on_zoom_reset {
                                        cb(block_start, 1.0, window, cx);
                                    }
                                })
                                .child(format!("{:.0}%", zoom * 100.0)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("mmd-zin-{block_start}")))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(rgb(READER_BORDER))
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(cb) = &on_zoom_in {
                                        cb(block_start, (zoom + 0.15).min(2.5), window, cx);
                                    }
                                })
                                .child(render_icon(
                                    IconKind::ZoomIn,
                                    scale_px(13.0, ui_scale),
                                    theme.text_secondary,
                                )),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("mmd-src-{block_start}")))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(rgb(READER_BORDER))
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(cb) = &on_source {
                                        cb(block_start, window, cx);
                                    }
                                })
                                .child(if show_source { "Diagram" } else { "Source" }),
                        )
                        .when_some(
                            rendered.and_then(|r| r.as_ref().ok()).cloned(),
                            |el, (ri, w, h)| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("mmd-full-{block_start}")))
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(rgb(READER_BORDER))
                                        .cursor_pointer()
                                        .text_size(scale_px(11.0, ui_scale))
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            if let Some(cb) = &on_full {
                                                cb(Arc::clone(&ri), w, h, window, cx);
                                            }
                                        })
                                        .child("Fullscreen"),
                                )
                            },
                        ),
                );
            let body: AnyElement = if let Some(ed) = &editor
                && let Some(line) = callbacks
                    .source_reveal
                    .as_ref()
                    .filter(|line| line.leaf == ed.1 && line.math)
            {
                div()
                    .p(scale_px(12.0, ui_scale))
                    .font_family(crate::app::theme::mono_font_family())
                    .text_size(scale_px(12.5, ui_scale))
                    .child(render_math_source(
                        ed,
                        line,
                        &crate::app::theme::mono_font_family(),
                        theme,
                    ))
                    .into_any_element()
            } else {
                let inner: AnyElement = if show_source {
                    div()
                        .p(scale_px(12.0, ui_scale))
                        .font_family(crate::app::theme::mono_font_family())
                        .text_size(scale_px(12.5, ui_scale))
                        .text_color(rgb(READER_TEXT))
                        .child(source.clone())
                        .into_any_element()
                } else {
                    match rendered {
                        Some(Ok((render_img, w, h))) => div()
                            .id(SharedString::from(format!("mmd-scroll-{block_start}")))
                            .w_full()
                            .overflow_x_scroll()
                            .p(scale_px(14.0, ui_scale))
                            .flex()
                            .justify_center()
                            .items_center()
                            .child(
                                img(Arc::clone(render_img))
                                    .w(px(*w * zoom))
                                    .h(px(*h * zoom)),
                            )
                            .into_any_element(),
                        Some(Err(err)) => div()
                            .p(scale_px(10.0, ui_scale))
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.status_error)
                            .child(format!("{err}\n{source}"))
                            .into_any_element(),
                        None => div()
                            .p(scale_px(10.0, ui_scale))
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child("Mermaid diagram unavailable.")
                            .into_any_element(),
                    }
                };
                match editor {
                    Some(ed) => focus_inline_object(inner, &ed, 0, ed.3.clone()),
                    None => inner,
                }
            };
            div()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(header)
                .child(body)
                .into_any_element()
        }
        Block::VizBlock {
            raw,
            is_chart_preset,
            source_range,
        } => {
            let block_start = source_range.start;
            let editor = callbacks
                .ink_editor
                .as_ref()
                .and_then(|(editor, revision)| {
                    let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
                    Some((editor.clone(), leaf, *revision, "\u{fffc}".to_string()))
                });
            if let Some(ed) = &editor
                && let Some(line) = callbacks
                    .source_reveal
                    .as_ref()
                    .filter(|line| line.leaf == ed.1 && line.math)
            {
                return div()
                    .w_full()
                    .p(scale_px(12.0, ui_scale))
                    .font_family(crate::app::theme::mono_font_family())
                    .text_size(scale_px(12.5, ui_scale))
                    .child(render_math_source(
                        ed,
                        line,
                        &crate::app::theme::mono_font_family(),
                        theme,
                    ))
                    .into_any_element();
            }
            let parsed = parse_viz_block_with_dir(raw, *is_chart_preset, cache.doc_dir.as_deref())
                .or_else(|_| parse_viz_block(raw, *is_chart_preset));
            let rendered: AnyElement = match parsed {
                Ok(ParsedVizSpec::BarChart {
                    title,
                    labels,
                    values,
                }) => {
                    if labels.is_empty() || values.is_empty() {
                        return div()
                            .text_color(theme.status_error)
                            .child("Chart has no data to display.")
                            .into_any_element();
                    }
                    let max_val = values.iter().copied().fold(0.0_f64, f64::max).max(1.0);
                    let bar_fill = hsla(324.0 / 360.0, 0.78, 0.56, 0.76);
                    div()
                        .id(SharedString::from(format!("viz-bar-{block_start}")))
                        .w_full()
                        .p(scale_px(14.0, ui_scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgb(READER_BORDER))
                        .bg(rgb(READER_CARD_BG))
                        .flex()
                        .flex_col()
                        .gap(scale_px(12.0, ui_scale))
                        .child(
                            div().flex().items_center().justify_between().child(
                                div()
                                    .text_size(scale_px(13.0, ui_scale))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(READER_TEXT))
                                    .child(title),
                            ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(scale_px(132.0, ui_scale))
                                        .pt(scale_px(10.0, ui_scale))
                                        .px(scale_px(12.0, ui_scale))
                                        .border_b_1()
                                        .border_color(rgb(READER_BORDER))
                                        .flex()
                                        .items_end()
                                        .justify_center()
                                        .gap(scale_px(24.0, ui_scale))
                                        .children(values.iter().copied().map(|val| {
                                            let ratio = (val / max_val).clamp(0.06, 1.0) as f32;
                                            let bar_h = 92.0 * ratio;
                                            div()
                                                .w(scale_px(56.0, ui_scale))
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .justify_end()
                                                .gap(px(5.0))
                                                .child(
                                                    div()
                                                        .text_size(scale_px(10.5, ui_scale))
                                                        .font_family(
                                                            crate::app::theme::mono_font_family(),
                                                        )
                                                        .text_color(rgb(READER_TEXT_MUTED))
                                                        .child(format_chart_number(val)),
                                                )
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .h(scale_px(bar_h, ui_scale))
                                                        .rounded_t(px(4.0))
                                                        .bg(bar_fill)
                                                        .border_t_1()
                                                        .border_color(rgb(READER_LINK)),
                                                )
                                        })),
                                )
                                .child(
                                    div()
                                        .pt(px(6.0))
                                        .px(scale_px(12.0, ui_scale))
                                        .flex()
                                        .justify_center()
                                        .gap(scale_px(24.0, ui_scale))
                                        .children(labels.into_iter().map(|label| {
                                            div()
                                                .w(scale_px(56.0, ui_scale))
                                                .flex()
                                                .justify_center()
                                                .text_size(scale_px(11.0, ui_scale))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(READER_TEXT_MUTED))
                                                .child(label)
                                        })),
                                ),
                        )
                        .into_any_element()
                }
                Ok(ParsedVizSpec::Plot { title, series }) => {
                    let palette: [u32; 4] = [READER_LINK, 0xb94a50, 0x22c55e, 0xf59e0b];
                    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
                    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
                    for s in &series {
                        for &(x, y) in &s.points {
                            if x.is_finite() && y.is_finite() {
                                min_x = min_x.min(x);
                                max_x = max_x.max(x);
                                min_y = min_y.min(y);
                                max_y = max_y.max(y);
                            }
                        }
                    }
                    if !min_x.is_finite() {
                        min_x = -1.0;
                        max_x = 1.0;
                        min_y = -1.0;
                        max_y = 1.0;
                    }
                    let x_ticks = compute_nice_ticks(min_x, max_x, 4);
                    let y_ticks = compute_nice_ticks(min_y, max_y, 4);
                    let x_ticks_draw = x_ticks.clone();
                    let y_ticks_draw = y_ticks.clone();
                    let legend_items: Vec<(String, u32)> = series
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (format_math_legend(&s.label), palette[i % palette.len()]))
                        .collect();
                    let series_clone: Vec<PlotSeries> = series;
                    let plot_canvas = canvas(
                        move |_bounds, _window, _cx| {},
                        move |bounds, _state, window, _cx| {
                            let dx = (max_x - min_x).max(1e-6);
                            let dy = (max_y - min_y).max(1e-6);
                            let pad_x = 8.0_f32;
                            let pad_y = 10.0_f32;
                            let ox = f32::from(bounds.origin.x) + pad_x;
                            let oy = f32::from(bounds.origin.y) + pad_y;
                            let w = (f32::from(bounds.size.width) - pad_x * 2.0).max(10.0);
                            let h = (f32::from(bounds.size.height) - pad_y * 2.0).max(10.0);

                            let grid_color = hsla(0.0, 0.0, 1.0, 0.06);
                            let axis_color = hsla(0.0, 0.0, 1.0, 0.18);
                            let tick_color = hsla(0.0, 0.0, 1.0, 0.28);

                            // Vertical gridlines & bottom tick marks
                            for &tx in &x_ticks_draw {
                                let sx = ox + ((tx - min_x) / dx) as f32 * w;
                                let is_zero = tx.abs() < 1e-6;
                                let mut line = PathBuilder::stroke(px(1.0));
                                line.move_to(gpui::point(px(sx), px(oy)));
                                line.line_to(gpui::point(px(sx), px(oy + h)));
                                if let Ok(path) = line.build() {
                                    window.paint_path(
                                        path,
                                        if is_zero { axis_color } else { grid_color },
                                    );
                                }
                                let mut tick = PathBuilder::stroke(px(1.0));
                                tick.move_to(gpui::point(px(sx), px(oy + h)));
                                tick.line_to(gpui::point(px(sx), px(oy + h + 4.0)));
                                if let Ok(path) = tick.build() {
                                    window.paint_path(path, tick_color);
                                }
                            }

                            // Horizontal gridlines & left tick marks
                            for &ty in &y_ticks_draw {
                                let sy = oy + ((max_y - ty) / dy) as f32 * h;
                                let is_zero = ty.abs() < 1e-6;
                                let mut line = PathBuilder::stroke(px(1.0));
                                line.move_to(gpui::point(px(ox), px(sy)));
                                line.line_to(gpui::point(px(ox + w), px(sy)));
                                if let Ok(path) = line.build() {
                                    window.paint_path(
                                        path,
                                        if is_zero { axis_color } else { grid_color },
                                    );
                                }
                                let mut tick = PathBuilder::stroke(px(1.0));
                                tick.move_to(gpui::point(px(ox - 4.0), px(sy)));
                                tick.line_to(gpui::point(px(ox), px(sy)));
                                if let Ok(path) = tick.build() {
                                    window.paint_path(path, tick_color);
                                }
                            }

                            for (si, s) in series_clone.iter().enumerate() {
                                let color = rgb(palette[si % palette.len()]);
                                let mut pb = PathBuilder::stroke(px(2.0));
                                let mut has_seg = false;
                                let mut segment_open = false;
                                for &(x, y) in &s.points {
                                    if !x.is_finite() || !y.is_finite() {
                                        segment_open = false;
                                        continue;
                                    }
                                    let sx = ox + ((x - min_x) / dx) as f32 * w;
                                    let sy = oy + ((max_y - y) / dy) as f32 * h;
                                    let pt = gpui::point(px(sx), px(sy));
                                    if !segment_open {
                                        pb.move_to(pt);
                                        segment_open = true;
                                    } else {
                                        pb.line_to(pt);
                                        has_seg = true;
                                    }
                                }
                                if has_seg && let Ok(path) = pb.build() {
                                    window.paint_path(path, color);
                                }
                            }
                        },
                    )
                    .w_full()
                    .h(scale_px(164.0, ui_scale));

                    let y_labels_top_down: Vec<f64> = y_ticks.iter().copied().rev().collect();
                    div()
                        .id(SharedString::from(format!("viz-plot-{block_start}")))
                        .w_full()
                        .p(scale_px(14.0, ui_scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgb(READER_BORDER))
                        .bg(rgb(READER_CARD_BG))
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
                                        .text_size(scale_px(13.0, ui_scale))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(READER_TEXT))
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(scale_px(10.0, ui_scale))
                                        .children(legend_items.into_iter().map(|(lbl, col)| {
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(rgb(READER_TEXT_MUTED))
                                                .child(
                                                    div()
                                                        .w(px(12.0))
                                                        .h(px(2.5))
                                                        .rounded(px(1.5))
                                                        .bg(rgb(col)),
                                                )
                                                .child(lbl)
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_stretch()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .w(scale_px(36.0, ui_scale))
                                                .py(px(4.0))
                                                .flex()
                                                .flex_col()
                                                .justify_between()
                                                .items_end()
                                                .font_family(crate::app::theme::mono_font_family())
                                                .text_size(scale_px(9.5, ui_scale))
                                                .text_color(rgb(READER_TEXT_MUTED))
                                                .children(y_labels_top_down.into_iter().map(
                                                    |ty| div().child(format_chart_number(ty)),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .rounded(px(4.0))
                                                .bg(theme.bg_canvas)
                                                .border_1()
                                                .border_color(hsla(0.0, 0.0, 1.0, 0.05))
                                                .child(plot_canvas),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .pl(scale_px(42.0, ui_scale))
                                        .px(px(8.0))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .font_family(crate::app::theme::mono_font_family())
                                        .text_size(scale_px(9.5, ui_scale))
                                        .text_color(rgb(READER_TEXT_MUTED))
                                        .children(
                                            x_ticks
                                                .into_iter()
                                                .map(|tx| div().child(format_chart_number(tx))),
                                        ),
                                ),
                        )
                        .into_any_element()
                }
                Ok(ParsedVizSpec::Matrix {
                    title,
                    headers,
                    rows,
                }) => div()
                    .id(SharedString::from(format!("viz-mat-{block_start}")))
                    .w_full()
                    .overflow_x_scroll()
                    .p(scale_px(14.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(READER_BORDER))
                    .bg(rgb(READER_CARD_BG))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(READER_BORDER))
                    .bg(rgb(READER_CARD_BG))
                    .flex()
                    .flex_col()
                    .gap(scale_px(8.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(13.0, ui_scale))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(READER_TEXT))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .bg(rgb(READER_TABLE_HEADER_BG))
                            .border_1()
                            .border_color(rgb(READER_BORDER))
                            .children(headers.into_iter().map(|h| {
                                div()
                                    .flex_1()
                                    .min_w(px(64.0))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .text_size(scale_px(11.5, ui_scale))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(READER_TEXT))
                                    .child(h)
                            })),
                    )
                    .children(rows.into_iter().map(|r| {
                        div()
                            .flex()
                            .border_b_1()
                            .border_l_1()
                            .border_r_1()
                            .border_color(rgb(READER_BORDER))
                            .children(r.into_iter().map(|cell| {
                                div()
                                    .flex_1()
                                    .min_w(px(64.0))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(rgb(READER_TEXT_MUTED))
                                    .child(cell)
                            }))
                    }))
                    .into_any_element(),
                Ok(ParsedVizSpec::Mermaid { .. }) => match cache.mermaid_images.get(&block_start) {
                    Some(Ok((ri, w, h))) => div()
                        .id(SharedString::from(format!("viz-mmd-{block_start}")))
                        .w_full()
                        .overflow_x_scroll()
                        .p(scale_px(14.0, ui_scale))
                        .flex()
                        .justify_center()
                        .child(img(Arc::clone(ri)).w(px(*w)).h(px(*h)).max_w_full())
                        .into_any_element(),
                    _ => div()
                        .child("Mermaid visualization unavailable")
                        .into_any_element(),
                },
                Ok(ParsedVizSpec::Latex { tex, .. }) => {
                    match cache.math_images.get(&(true, tex.clone())) {
                        Some(Ok((ri, w, h))) => div()
                            .id(SharedString::from(format!("viz-tex-{block_start}")))
                            .w_full()
                            .overflow_x_scroll()
                            .p(scale_px(14.0, ui_scale))
                            .flex()
                            .justify_center()
                            .child(img(Arc::clone(ri)).w(px(*w)).h(px(*h)).max_w_full())
                            .into_any_element(),
                        _ => div().child(tex).into_any_element(),
                    }
                }
                Ok(ParsedVizSpec::Trace(default_player)) => {
                    let player = callbacks
                        .trace_players
                        .get(&block_start)
                        .unwrap_or(&default_player);
                    let total_steps = player.steps.len();
                    let cur_idx = player.current_index;
                    let step_info = player.current_step().cloned();
                    let on_trace = callbacks.on_trace_action.clone();
                    let icon_btn = |id_suffix: &str,
                                    icon: IconKind,
                                    primary: bool,
                                    disabled: bool,
                                    action: TraceAction| {
                        let cb = on_trace.clone();
                        let fg: Hsla = if primary && !disabled {
                            theme.accent_contrast
                        } else if disabled {
                            theme.text_muted
                        } else {
                            rgb(READER_TEXT).into()
                        };
                        div()
                            .id(SharedString::from(format!("tr-{block_start}-{id_suffix}")))
                            .w(scale_px(if primary { 30.0 } else { 26.0 }, ui_scale))
                            .h(scale_px(26.0, ui_scale))
                            .rounded(px(4.0))
                            .bg(if primary && !disabled {
                                theme.accent
                            } else {
                                gpui::transparent_black()
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!disabled, |el| {
                                el.cursor_pointer()
                                    .hover(|s| {
                                        s.bg(if primary {
                                            theme.accent_hover
                                        } else {
                                            theme.bg_subtle
                                        })
                                    })
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        cx.stop_propagation();
                                        if let Some(f) = &cb {
                                            f(block_start, action, window, cx);
                                        }
                                    })
                            })
                            .child(render_icon(icon, scale_px(13.0, ui_scale), fg))
                    };
                    let speed_btn = {
                        let cb = on_trace.clone();
                        div()
                            .id(SharedString::from(format!("tr-{block_start}-speed")))
                            .h(scale_px(28.0, ui_scale))
                            .px(scale_px(8.0, ui_scale))
                            .rounded(px(5.0))
                            .border_1()
                            .border_color(rgb(READER_BORDER))
                            .bg(theme.bg_canvas)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_subtle).border_color(theme.border_strong))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(crate::app::theme::mono_font_family())
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(rgb(READER_TEXT_MUTED))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cx.stop_propagation();
                                if let Some(f) = &cb {
                                    f(block_start, TraceAction::CycleSpeed, window, cx);
                                }
                            })
                            .child(format!("{}x", player.speed))
                    };
                    let max_val = step_info
                        .as_ref()
                        .map(|s| s.array.iter().copied().fold(0.0_f64, f64::max).max(1.0))
                        .unwrap_or(1.0);
                    let active_line = step_info.as_ref().and_then(|s| s.line_index);
                    div()
                        .p(scale_px(14.0, ui_scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgb(READER_BORDER))
                        .bg(rgb(READER_CARD_BG))
                        .flex()
                        .flex_col()
                        .gap(scale_px(12.0, ui_scale))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(scale_px(8.0, ui_scale))
                                .child(
                                    div()
                                        .text_size(scale_px(13.0, ui_scale))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(READER_TEXT))
                                        .child(player.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(scale_px(11.5, ui_scale))
                                        .text_color(rgb(READER_TEXT_MUTED))
                                        .child(format!(
                                            "Step {}/{} · {}",
                                            (cur_idx + 1).min(total_steps.max(1)),
                                            total_steps,
                                            step_info
                                                .as_ref()
                                                .map(|s| s.label.as_str())
                                                .unwrap_or("Ready")
                                        )),
                                ),
                        )
                        .when(total_steps > 0, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(10.0, ui_scale))
                                    .child(
                                        div()
                                            .p(px(2.0))
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(rgb(READER_BORDER))
                                            .bg(theme.bg_canvas)
                                            .flex()
                                            .items_center()
                                            .gap(px(2.0))
                                            .child(icon_btn(
                                                "first",
                                                IconKind::SkipBack,
                                                false,
                                                cur_idx == 0,
                                                TraceAction::First,
                                            ))
                                            .child(icon_btn(
                                                "prev",
                                                IconKind::ChevronLeft,
                                                false,
                                                cur_idx == 0,
                                                TraceAction::Prev,
                                            ))
                                            .child(icon_btn(
                                                "play",
                                                if player.playing {
                                                    IconKind::Pause
                                                } else {
                                                    IconKind::Play
                                                },
                                                true,
                                                total_steps <= 1,
                                                TraceAction::PlayPause,
                                            ))
                                            .child(icon_btn(
                                                "next",
                                                IconKind::ChevronRight,
                                                false,
                                                cur_idx + 1 >= total_steps,
                                                TraceAction::Next,
                                            ))
                                            .child(icon_btn(
                                                "last",
                                                IconKind::SkipForward,
                                                false,
                                                cur_idx + 1 >= total_steps,
                                                TraceAction::Last,
                                            )),
                                    )
                                    .child(speed_btn)
                                    .child(
                                        div()
                                            .flex_1()
                                            .h(px(10.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(2.0))
                                            .children((0..total_steps.min(32)).map(|si| {
                                                let mapped = if total_steps <= 32 {
                                                    si
                                                } else {
                                                    (si * (total_steps - 1)) / 31
                                                };
                                                let cb = on_trace.clone();
                                                let passed = mapped <= cur_idx;
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "tr-scrub-{block_start}-{si}"
                                                    )))
                                                    .flex_1()
                                                    .h(px(5.0))
                                                    .rounded(px(3.0))
                                                    .cursor_pointer()
                                                    .bg(if passed {
                                                        rgb(READER_LINK).into()
                                                    } else {
                                                        theme.bg_subtle
                                                    })
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        move |_, window, cx| {
                                                            if let Some(f) = &cb {
                                                                f(
                                                                    block_start,
                                                                    TraceAction::SetStep(mapped),
                                                                    window,
                                                                    cx,
                                                                );
                                                            }
                                                        },
                                                    )
                                            })),
                                    ),
                            )
                        })
                        .when_some(step_info, |el, step| {
                            el.when(!step.variables.is_empty(), |box_el| {
                                box_el.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(scale_px(8.0, ui_scale))
                                        .children(step.variables.iter().map(|(k, v)| {
                                            div()
                                                .px(px(6.0))
                                                .py(px(2.0))
                                                .rounded(px(4.0))
                                                .bg(theme.bg_subtle)
                                                .font_family(crate::app::theme::mono_font_family())
                                                .text_size(scale_px(11.0, ui_scale))
                                                .text_color(rgb(READER_TEXT_MUTED))
                                                .child(format!("{k}={v}"))
                                        })),
                                )
                            })
                            .when(!step.graph_states.is_empty(), |box_el| {
                                box_el.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(scale_px(8.0, ui_scale))
                                        .children(step.graph_states.iter().map(|(node, st)| {
                                            let bg = match st.as_str() {
                                                "current" => theme.status_warning,
                                                "visited" => theme.status_success,
                                                "frontier" => rgb(READER_LINK).into(),
                                                _ => theme.bg_subtle,
                                            };
                                            div()
                                                .px(scale_px(10.0, ui_scale))
                                                .py(scale_px(5.0, ui_scale))
                                                .rounded(px(999.0))
                                                .bg(bg)
                                                .text_size(scale_px(11.5, ui_scale))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if st == "unvisited" {
                                                    rgb(READER_TEXT).into()
                                                } else {
                                                    theme.bg_canvas
                                                })
                                                .child(format!("{node} ({st})"))
                                        })),
                                )
                            })
                            .when(!step.dp_row.is_empty(), |box_el| {
                                box_el.child(div().flex().flex_wrap().gap(px(4.0)).children(
                                    step.dp_row.iter().enumerate().map(|(ci, val)| {
                                        let hl = step.highlights.contains(&ci);
                                        div()
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .rounded(px(4.0))
                                            .border_1()
                                            .border_color(if hl {
                                                theme.status_warning
                                            } else {
                                                rgb(READER_BORDER).into()
                                            })
                                            .bg(if hl {
                                                theme.accent_subtle
                                            } else {
                                                rgb(READER_HEADER_BG).into()
                                            })
                                            .font_family(crate::app::theme::mono_font_family())
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(rgb(READER_TEXT))
                                            .child(val.clone())
                                    }),
                                ))
                            })
                            .when(
                                !step.array.is_empty() && step.dp_row.is_empty(),
                                |box_el| {
                                    let j_idx = step
                                        .variables
                                        .iter()
                                        .find(|(k, _)| k == "j")
                                        .and_then(|(_, v)| v.parse::<usize>().ok());
                                    let all_sorted =
                                        step.label.eq_ignore_ascii_case("sorted");
                                    let idle_bg = hsla(220.0 / 360.0, 0.14, 0.34, 0.85);
                                    let idle_top = hsla(220.0 / 360.0, 0.18, 0.50, 0.90);
                                    let active_bg = hsla(324.0 / 360.0, 0.80, 0.58, 0.80);
                                    let sorted_bg = hsla(152.0 / 360.0, 0.62, 0.44, 0.80);
                                    let arr_len = step.array.len();
                                    let bar_w = if arr_len <= 8 { 44.0 } else { 32.0 };
                                    let bar_gap = if arr_len <= 8 { 14.0 } else { 8.0 };
                                    let indices: Vec<usize> = (0..arr_len).collect();
                                    box_el.child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .child(
                                                div()
                                                    .h(scale_px(96.0, ui_scale))
                                                    .px(scale_px(16.0, ui_scale))
                                                    .border_b_1()
                                                    .border_color(rgb(READER_BORDER))
                                                    .flex()
                                                    .items_end()
                                                    .justify_center()
                                                    .gap(scale_px(bar_gap, ui_scale))
                                                    .children(
                                                        step.array.into_iter().enumerate().map(
                                                            |(idx, val)| {
                                                                let active =
                                                                    step.highlights.contains(&idx);
                                                                let sorted = all_sorted
                                                                    || step.sorted.contains(&idx);
                                                                let (fill, top_edge) = if active {
                                                                    (
                                                                        active_bg,
                                                                        Hsla::from(rgb(
                                                                            READER_LINK,
                                                                        )),
                                                                    )
                                                                } else if sorted {
                                                                    (
                                                                        sorted_bg,
                                                                        theme.status_success,
                                                                    )
                                                                } else {
                                                                    (idle_bg, idle_top)
                                                                };
                                                                let ratio = (val / max_val)
                                                                    .clamp(0.12, 1.0)
                                                                    as f32;
                                                                div()
                                                                    .w(scale_px(bar_w, ui_scale))
                                                                    .flex()
                                                                    .flex_col()
                                                                    .items_center()
                                                                    .justify_end()
                                                                    .gap(px(4.0))
                                                                    .child(
                                                                        div()
                                                                            .text_size(scale_px(
                                                                                11.0, ui_scale,
                                                                            ))
                                                                            .font_weight(
                                                                                if active {
                                                                                    FontWeight::SEMIBOLD
                                                                                } else {
                                                                                    FontWeight::NORMAL
                                                                                },
                                                                            )
                                                                            .text_color(
                                                                                if active {
                                                                                    rgb(READER_TEXT)
                                                                                } else {
                                                                                    rgb(READER_TEXT_MUTED)
                                                                                },
                                                                            )
                                                                            .child(
                                                                                format_chart_number(
                                                                                    val,
                                                                                ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .w_full()
                                                                            .h(scale_px(
                                                                                66.0 * ratio,
                                                                                ui_scale,
                                                                            ))
                                                                            .rounded_t(px(4.0))
                                                                            .bg(fill)
                                                                            .border_t_1()
                                                                            .border_color(top_edge),
                                                                    )
                                                            },
                                                        ),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .pt(px(5.0))
                                                    .px(scale_px(16.0, ui_scale))
                                                    .flex()
                                                    .justify_center()
                                                    .gap(scale_px(bar_gap, ui_scale))
                                                    .children(indices.into_iter().map(|idx| {
                                                        let pointer = match j_idx {
                                                            Some(j) if idx == j => Some("j"),
                                                            Some(j) if idx == j + 1 => Some("j+1"),
                                                            _ => None,
                                                        };
                                                        div()
                                                            .w(scale_px(bar_w, ui_scale))
                                                            .flex()
                                                            .flex_col()
                                                            .items_center()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .font_family(
                                                                        crate::app::theme::mono_font_family(),
                                                                    )
                                                                    .text_size(scale_px(
                                                                        9.5, ui_scale,
                                                                    ))
                                                                    .text_color(theme.text_muted)
                                                                    .child(format!("{idx}")),
                                                            )
                                                            .when_some(pointer, |el, tag| {
                                                                el.child(
                                                                    div()
                                                                        .px(px(4.0))
                                                                        .py(px(1.0))
                                                                        .rounded(px(3.0))
                                                                        .bg(hsla(
                                                                            324.0 / 360.0,
                                                                            0.72,
                                                                            0.55,
                                                                            0.18,
                                                                        ))
                                                                        .font_family(
                                                                            crate::app::theme::mono_font_family(),
                                                                        )
                                                                        .text_size(scale_px(
                                                                            9.0, ui_scale,
                                                                        ))
                                                                        .text_color(rgb(
                                                                            READER_LINK,
                                                                        ))
                                                                        .child(tag),
                                                                )
                                                            })
                                                    })),
                                            ),
                                    )
                                },
                            )
                        })
                        .when(!player.pseudocode.is_empty(), |el| {
                            el.child(
                                div()
                                    .p(scale_px(8.0, ui_scale))
                                    .rounded(px(6.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(hsla(0.0, 0.0, 1.0, 0.05))
                                    .font_family(crate::app::theme::mono_font_family())
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(player.pseudocode.iter().enumerate().map(
                                        |(li, line)| {
                                            let hl = active_line == Some(li);
                                            div()
                                                .pl(px(if hl { 6.0 } else { 8.0 }))
                                                .pr(px(6.0))
                                                .py(px(2.0))
                                                .rounded_r(px(3.0))
                                                .when(hl, |r| {
                                                    r.border_l_2()
                                                        .border_color(rgb(READER_LINK))
                                                        .bg(hsla(324.0 / 360.0, 0.72, 0.55, 0.14))
                                                })
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(if hl {
                                                    theme.text_primary
                                                } else {
                                                    rgb(READER_TEXT_MUTED).into()
                                                })
                                                .child(
                                                    div()
                                                        .w(px(10.0))
                                                        .text_color(if hl {
                                                            rgb(READER_LINK).into()
                                                        } else {
                                                            gpui::transparent_black()
                                                        })
                                                        .child("▸"),
                                                )
                                                .child(line.clone())
                                        },
                                    )),
                            )
                        })
                        .into_any_element()
                }
                Ok(ParsedVizSpec::Summary {
                    title, description, ..
                }) => div()
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(READER_BORDER))
                    .bg(rgb(READER_CARD_BG))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(scale_px(13.0, ui_scale))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(READER_TEXT))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(rgb(READER_TEXT_MUTED))
                            .child(description),
                    )
                    .into_any_element(),
                Err(err) => div()
                    .p(scale_px(10.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.accent)
                    .bg(theme.status_error_bg)
                    .text_size(scale_px(12.0, ui_scale))
                    .text_color(theme.status_error)
                    .child(err)
                    .into_any_element(),
            };
            match editor {
                Some(ed) => focus_inline_object(rendered, &ed, 0, ed.3.clone()),
                None => rendered,
            }
        }
        Block::Table {
            alignments,
            headers,
            rows,
            source_range,
        } => {
            let widths: Vec<f32> = (0..headers.len())
                .map(|column| {
                    let longest = std::iter::once(&headers[column])
                        .chain(rows.iter().filter_map(|row| row.get(column)))
                        .map(|cell| {
                            crate::typeset::markdown::inlines_plain_text(&cell.inlines)
                                .chars()
                                .count()
                        })
                        .max()
                        .unwrap_or(0);
                    (longest as f32 * 7.5 + 32.0).clamp(88.0, 320.0)
                })
                .collect();
            let effective_alignments: Vec<TableAlignment> = (0..headers.len())
                .map(|col_idx| {
                    let explicit = alignments
                        .get(col_idx)
                        .copied()
                        .unwrap_or(TableAlignment::None);
                    let col_texts: Vec<String> = rows
                        .iter()
                        .filter_map(|row| row.get(col_idx))
                        .map(|cell| crate::typeset::markdown::inlines_plain_text(&cell.inlines))
                        .collect();
                    effective_table_alignment(explicit, col_texts.iter().map(String::as_str))
                })
                .collect();
            let align_cell = |col_idx: usize, el: gpui::Div| -> gpui::Div {
                match effective_alignments
                    .get(col_idx)
                    .copied()
                    .unwrap_or(TableAlignment::Left)
                {
                    TableAlignment::Right => el.flex().justify_end(),
                    TableAlignment::Center => el.flex().justify_center(),
                    TableAlignment::Left | TableAlignment::None => el.flex().justify_start(),
                }
            };
            let table_start = source_range.start;
            let editable = callbacks.on_table_action.is_some();
            let can_remove_row = rows.len() > 1;
            let can_remove_col = headers.len() > 1;

            // Determine active cell (row: 0 = header, 1.. = body row + 1; col: 0..headers.len())
            let mut active_cell: Option<(usize, usize)> = None;
            if editable
                && let Some(active_leaf) = callbacks.active_editor_leaf
                && let Some(active_map) = cache
                    .inline_source_maps
                    .iter()
                    .find(|m| m.leaf_id == active_leaf.0)
            {
                let pos = active_map.leaf_source.start.get();
                for (c, cell) in headers.iter().enumerate() {
                    if cell.source_range.contains(&pos) || cell.source_range.start == pos {
                        active_cell = Some((0, c));
                        break;
                    }
                }
                if active_cell.is_none() {
                    for (r, row) in rows.iter().enumerate() {
                        for (c, cell) in row.iter().enumerate() {
                            if cell.source_range.contains(&pos) || cell.source_range.start == pos {
                                active_cell = Some((r + 1, c));
                                break;
                            }
                        }
                        if active_cell.is_some() {
                            break;
                        }
                    }
                }
            }
            let active_row = active_cell.map(|(r, _)| r);
            let active_col = active_cell.map(|(_, c)| c);

            let selected_slice = callbacks
                .table_selection
                .filter(|sel| sel.table_start == table_start);
            let selected_axis = selected_slice.map(|sel| sel.axis);
            let popover_open = selected_slice.is_some_and(|sel| sel.popover_open);
            let drag_preview = callbacks
                .table_drag
                .filter(|drag| drag.table_start == table_start && drag.dragging);

            let gutter_w = if editable {
                scale_px(18.0, ui_scale)
            } else {
                px(0.0)
            };
            let col_handle_h = if editable {
                scale_px(18.0, ui_scale)
            } else {
                px(0.0)
            };
            let slice_tint_bg = hsla(theme.accent.h, theme.accent.s, theme.accent.l, 0.12);
            let active_header_bg = hsla(theme.accent.h, theme.accent.s, theme.accent.l, 0.08);

            // Compact popover for the selected row or column handle
            let popover = if editable && popover_open {
                selected_axis.and_then(|axis| {
                    let cb = callbacks.on_table_action.as_ref()?;
                    let make_item = |id_suffix: &str,
                                     label: &'static str,
                                     action: TableEditAction,
                                     enabled: bool,
                                     danger: bool| {
                        let cb = Arc::clone(cb);
                        div()
                            .id(SharedString::from(format!(
                                "ts-tbl-pop-{table_start}-{id_suffix}"
                            )))
                            .px(scale_px(8.0, ui_scale))
                            .py(scale_px(4.0, ui_scale))
                            .rounded(px(4.0))
                            .text_size(scale_px(11.5, ui_scale))
                            .text_color(if !enabled {
                                theme.text_muted
                            } else if danger {
                                theme.status_error
                            } else {
                                theme.text_secondary
                            })
                            .when(enabled, |el| {
                                el.cursor_pointer()
                                    .hover(|s| {
                                        s.bg(theme.bg_subtle).text_color(if danger {
                                            theme.status_error
                                        } else {
                                            theme.text_primary
                                        })
                                    })
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        cx.stop_propagation();
                                        cb(table_start, action, window, cx);
                                    })
                            })
                            .child(label)
                    };

                    let mut card = div()
                        .id(SharedString::from(format!("ts-tbl-popover-{table_start}")))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .p(px(4.0))
                        .rounded(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_strong)
                        .shadow_md()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(scale_px(144.0, ui_scale));

                    match axis {
                        TableSliceAxis::Row(r) => {
                            card = card
                                .child(make_item(
                                    "ins-above",
                                    "Insert row above",
                                    TableEditAction::InsertRowBefore(r),
                                    true,
                                    false,
                                ))
                                .child(make_item(
                                    "ins-below",
                                    "Insert row below",
                                    TableEditAction::InsertRowAfter(r),
                                    true,
                                    false,
                                ))
                                .child(make_item(
                                    "dup-row",
                                    "Duplicate row",
                                    TableEditAction::DuplicateRow(r),
                                    true,
                                    false,
                                ))
                                .child(div().h(px(1.0)).my(px(2.0)).bg(theme.border_subtle))
                                .child(make_item(
                                    "del-row",
                                    "Delete row",
                                    TableEditAction::RemoveRow(Some(r)),
                                    can_remove_row,
                                    true,
                                ));
                        }
                        TableSliceAxis::Column(c) => {
                            let cur_align = effective_alignments
                                .get(c)
                                .copied()
                                .unwrap_or(TableAlignment::Left);
                            let align_btn =
                                |id_suffix: &str, icon: IconKind, align: TableAlignment| {
                                    let cb = Arc::clone(cb);
                                    let is_active = cur_align == align;
                                    div()
                                        .id(SharedString::from(format!(
                                            "ts-tbl-pop-align-{table_start}-{id_suffix}"
                                        )))
                                        .flex_1()
                                        .py(px(4.0))
                                        .rounded(px(4.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .bg(if is_active {
                                            theme.accent_subtle
                                        } else {
                                            theme.bg_surface
                                        })
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            cx.stop_propagation();
                                            cb(
                                                table_start,
                                                TableEditAction::AlignColumn(c, align),
                                                window,
                                                cx,
                                            );
                                        })
                                        .child(render_icon(
                                            icon,
                                            scale_px(12.0, ui_scale),
                                            if is_active {
                                                theme.accent
                                            } else {
                                                theme.text_secondary
                                            },
                                        ))
                                };
                            card = card
                                .child(make_item(
                                    "ins-left",
                                    "Insert column left",
                                    TableEditAction::InsertColumnBefore(c),
                                    true,
                                    false,
                                ))
                                .child(make_item(
                                    "ins-right",
                                    "Insert column right",
                                    TableEditAction::InsertColumnAfter(c),
                                    true,
                                    false,
                                ))
                                .child(
                                    div()
                                        .px(scale_px(4.0, ui_scale))
                                        .py(px(2.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(3.0))
                                        .child(align_btn(
                                            "l",
                                            IconKind::AlignLeft,
                                            TableAlignment::Left,
                                        ))
                                        .child(align_btn(
                                            "c",
                                            IconKind::AlignCenter,
                                            TableAlignment::Center,
                                        ))
                                        .child(align_btn(
                                            "r",
                                            IconKind::AlignRight,
                                            TableAlignment::Right,
                                        )),
                                )
                                .child(make_item(
                                    "dup-col",
                                    "Duplicate column",
                                    TableEditAction::DuplicateColumn(c),
                                    true,
                                    false,
                                ))
                                .child(div().h(px(1.0)).my(px(2.0)).bg(theme.border_subtle))
                                .child(make_item(
                                    "del-col",
                                    "Delete column",
                                    TableEditAction::RemoveColumn(Some(c)),
                                    can_remove_col,
                                    true,
                                ));
                        }
                    }

                    let left_offset = match axis {
                        TableSliceAxis::Row(_) => gutter_w + px(4.0),
                        TableSliceAxis::Column(c) => {
                            let prior: f32 = widths.iter().take(c).sum();
                            gutter_w + scale_px(prior, ui_scale)
                        }
                    };
                    let top_offset = match axis {
                        TableSliceAxis::Row(r) => {
                            col_handle_h + scale_px(36.0 * (r as f32 + 1.0), ui_scale)
                        }
                        TableSliceAxis::Column(_) => col_handle_h + px(2.0),
                    };

                    Some(
                        div()
                            .absolute()
                            .left(left_offset)
                            .top(top_offset)
                            .child(card),
                    )
                })
            } else {
                None
            };

            let col_handle_strip = if editable {
                let handle_down = callbacks.on_table_handle_mouse_down.as_ref();
                let on_action = callbacks.on_table_action.as_ref();
                Some(
                    div()
                        .pl(gutter_w)
                        .h(col_handle_h)
                        .flex()
                        .items_center()
                        .children((0..headers.len()).map(|col_idx| {
                            let col_w =
                                scale_px(widths.get(col_idx).copied().unwrap_or(88.0), ui_scale);
                            let is_active_col = active_col == Some(col_idx);
                            let is_selected_col =
                                selected_axis == Some(TableSliceAxis::Column(col_idx));
                            let show_handle = is_active_col || is_selected_col;
                            let show_align_pill = is_active_col && !popover_open;
                            let cur_align = effective_alignments
                                .get(col_idx)
                                .copied()
                                .unwrap_or(TableAlignment::Left);
                            let col_group =
                                SharedString::from(format!("ts-tbl-colh-{table_start}-{col_idx}"));

                            div()
                                .w(col_w)
                                .h_full()
                                .group(col_group.clone())
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "ts-tbl-col-grip-{table_start}-{col_idx}"
                                        )))
                                        .px(px(4.0))
                                        .py(px(1.0))
                                        .rounded(px(3.0))
                                        .cursor_grab()
                                        .opacity(if show_handle { 1.0 } else { 0.0 })
                                        .group_hover(col_group.clone(), |s| s.opacity(1.0))
                                        .bg(if is_selected_col {
                                            theme.accent_subtle
                                        } else {
                                            hsla(0.0, 0.0, 0.0, 0.0)
                                        })
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .when_some(handle_down.cloned(), |el, down_cb| {
                                            el.on_mouse_down(
                                                MouseButton::Left,
                                                move |event, window, cx| {
                                                    cx.stop_propagation();
                                                    down_cb(
                                                        table_start,
                                                        TableSliceAxis::Column(col_idx),
                                                        event.position,
                                                        window,
                                                        cx,
                                                    );
                                                },
                                            )
                                        })
                                        .child(render_icon(
                                            IconKind::GripHorizontal,
                                            scale_px(11.0, ui_scale),
                                            if is_selected_col {
                                                theme.accent
                                            } else {
                                                theme.text_muted
                                            },
                                        )),
                                )
                                .when(show_align_pill, |el| {
                                    el.when_some(on_action.cloned(), |el, cb| {
                                        let pill_btn = |suffix: &str,
                                                        icon: IconKind,
                                                        align: TableAlignment| {
                                            let cb = Arc::clone(&cb);
                                            let active = cur_align == align;
                                            div()
                                                .id(SharedString::from(format!(
                                                    "ts-tbl-pill-{table_start}-{col_idx}-{suffix}"
                                                )))
                                                .px(px(3.0))
                                                .py(px(2.0))
                                                .rounded(px(3.0))
                                                .cursor_pointer()
                                                .bg(if active {
                                                    theme.accent_subtle
                                                } else {
                                                    hsla(0.0, 0.0, 0.0, 0.0)
                                                })
                                                .hover(|s| s.bg(theme.bg_subtle))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, window, cx| {
                                                        cx.stop_propagation();
                                                        cb(
                                                            table_start,
                                                            TableEditAction::AlignColumn(
                                                                col_idx, align,
                                                            ),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )
                                                .child(render_icon(
                                                    icon,
                                                    scale_px(10.0, ui_scale),
                                                    if active {
                                                        theme.accent
                                                    } else {
                                                        theme.text_muted
                                                    },
                                                ))
                                        };
                                        el.child(
                                            div()
                                                .px(px(2.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(theme.bg_surface)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .gap(px(1.0))
                                                .child(pill_btn(
                                                    "l",
                                                    IconKind::AlignLeft,
                                                    TableAlignment::Left,
                                                ))
                                                .child(pill_btn(
                                                    "c",
                                                    IconKind::AlignCenter,
                                                    TableAlignment::Center,
                                                ))
                                                .child(pill_btn(
                                                    "r",
                                                    IconKind::AlignRight,
                                                    TableAlignment::Right,
                                                )),
                                        )
                                    })
                                })
                        })),
                )
            } else {
                None
            };

            let right_add_rail = if editable {
                callbacks.on_table_action.as_ref().map(|cb| {
                    let cb = Arc::clone(cb);
                    div()
                        .id(SharedString::from(format!(
                            "ts-tbl-add-col-rail-{table_start}"
                        )))
                        .w(scale_px(16.0, ui_scale))
                        .ml(px(2.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .opacity(0.0)
                        .hover(|s| {
                            s.opacity(1.0)
                                .bg(theme.bg_subtle)
                                .text_color(theme.text_primary)
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            cb(table_start, TableEditAction::AppendColumn, window, cx);
                        })
                        .child(render_icon(
                            IconKind::Plus,
                            scale_px(11.0, ui_scale),
                            theme.text_muted,
                        ))
                })
            } else {
                None
            };

            let bottom_add_rail = if editable {
                callbacks.on_table_action.as_ref().map(|cb| {
                    let cb = Arc::clone(cb);
                    div()
                        .id(SharedString::from(format!(
                            "ts-tbl-add-row-rail-{table_start}"
                        )))
                        .ml(gutter_w)
                        .mt(px(2.0))
                        .h(scale_px(14.0, ui_scale))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .opacity(0.0)
                        .hover(|s| {
                            s.opacity(1.0)
                                .bg(theme.bg_subtle)
                                .text_color(theme.text_primary)
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            cb(table_start, TableEditAction::AppendRow, window, cx);
                        })
                        .child(render_icon(
                            IconKind::Plus,
                            scale_px(11.0, ui_scale),
                            theme.text_muted,
                        ))
                })
            } else {
                None
            };

            div()
                .relative()
                .max_w_full()
                .flex()
                .flex_col()
                .children(col_handle_strip)
                .child(
                    div()
                        .max_w_full()
                        .flex()
                        .items_stretch()
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "ts-tbl-scroll-{}",
                                    source_range.start
                                )))
                                .max_w_full()
                                .overflow_x_scroll()
                                .self_start()
                                .flex()
                                .flex_col()
                                // Header row (with empty left gutter)
                                .child(
                                    div()
                                        .flex()
                                        .items_stretch()
                                        .when(editable, |el| el.child(div().w(gutter_w).flex_shrink_0()))
                                        .child(
                                            div()
                                                .bg(rgb(READER_TABLE_HEADER_BG))
                                                .rounded_t(px(6.0))
                                                .border_t_1()
                                                .border_l_1()
                                                .border_r_1()
                                                .border_b_1()
                                                .border_color(rgb(READER_BORDER))
                                                .flex()
                                                .children(headers.iter().enumerate().map(|(col_idx, cell)| {
                                                    let is_focused = active_cell == Some((0, col_idx));
                                                    let is_active_col = active_col == Some(col_idx);
                                                    let is_selected_col = selected_axis
                                                        == Some(TableSliceAxis::Column(col_idx));
                                                    let drag_col_target = drag_preview.and_then(|d| {
                                                        if let TableSliceAxis::Column(from) = d.axis {
                                                            Some((from, d.target_index))
                                                        } else {
                                                            None
                                                        }
                                                    });
                                                    let is_drag_src = drag_col_target
                                                        .is_some_and(|(from, _)| from == col_idx);
                                                    let drag_insert_left = drag_col_target
                                                        .is_some_and(|(from, to)| {
                                                            to == col_idx && to < from
                                                        });
                                                    let drag_insert_right = drag_col_target
                                                        .is_some_and(|(from, to)| {
                                                            to == col_idx && to > from
                                                        });
                                                    let drag_target_cb =
                                                        callbacks.on_table_drag_target.clone();

                                                    align_cell(
                                                        col_idx,
                                                        div()
                                                            .relative()
                                                            .w(scale_px(
                                                                widths
                                                                    .get(col_idx)
                                                                    .copied()
                                                                    .unwrap_or(88.0),
                                                                ui_scale,
                                                            ))
                                                            .px(scale_px(16.0, ui_scale))
                                                            .py(scale_px(8.0, ui_scale))
                                                            .text_size(scale_px(12.5, ui_scale))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(READER_TEXT))
                                                            .when(is_selected_col, |el| {
                                                                el.bg(slice_tint_bg)
                                                            })
                                                            .when(
                                                                !is_selected_col && is_active_col,
                                                                |el| el.bg(active_header_bg),
                                                            )
                                                            .when(is_drag_src, |el| el.opacity(0.45))
                                                            .when_some(drag_target_cb, |el, cb| {
                                                                el.on_mouse_move(move |_, window, cx| {
                                                                    cb(
                                                                        table_start,
                                                                        TableSliceAxis::Column(col_idx),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })
                                                            }),
                                                    )
                                                    .when(is_focused, |el| {
                                                        el.child(
                                                            div()
                                                                .absolute()
                                                                .inset_0()
                                                                .border(px(1.5))
                                                                .border_color(theme.accent),
                                                        )
                                                    })
                                                    .when(drag_insert_left, |el| {
                                                        el.child(
                                                            div()
                                                                .absolute()
                                                                .left_0()
                                                                .top_0()
                                                                .bottom_0()
                                                                .w(px(2.0))
                                                                .bg(theme.accent),
                                                        )
                                                    })
                                                    .when(drag_insert_right, |el| {
                                                        el.child(
                                                            div()
                                                                .absolute()
                                                                .right_0()
                                                                .top_0()
                                                                .bottom_0()
                                                                .w(px(2.0))
                                                                .bg(theme.accent),
                                                        )
                                                    })
                                                    .child(render_prose(
                                                        &cell.inlines,
                                                        &cell.source_range,
                                                        ProseContext::TableCell,
                                                        cache,
                                                        rgb(READER_TEXT).into(),
                                                        FontWeight::SEMIBOLD,
                                                        font_fam,
                                                        theme,
                                                        callbacks,
                                                    ))
                                                })),
                                        ),
                                )
                                // Body rows (each with left-edge grip handle)
                                .children(rows.iter().enumerate().map(|(row_idx, row)| {
                                    let is_last_row = row_idx + 1 == rows.len();
                                    let is_active_row = active_row == Some(row_idx + 1);
                                    let is_selected_row =
                                        selected_axis == Some(TableSliceAxis::Row(row_idx));
                                    let drag_row_target = drag_preview.and_then(|d| {
                                        if let TableSliceAxis::Row(from) = d.axis {
                                            Some((from, d.target_index))
                                        } else {
                                            None
                                        }
                                    });
                                    let is_drag_src =
                                        drag_row_target.is_some_and(|(from, _)| from == row_idx);
                                    let drag_insert_top = drag_row_target
                                        .is_some_and(|(from, to)| to == row_idx && to < from);
                                    let drag_insert_bottom = drag_row_target
                                        .is_some_and(|(from, to)| to == row_idx && to > from);
                                    let row_group = SharedString::from(format!(
                                        "ts-tbl-rowg-{table_start}-{row_idx}"
                                    ));
                                    let handle_down = callbacks.on_table_handle_mouse_down.clone();
                                    let drag_target_cb = callbacks.on_table_drag_target.clone();

                                    div()
                                        .group(row_group.clone())
                                        .flex()
                                        .items_stretch()
                                        .when(is_drag_src, |el| el.opacity(0.45))
                                        .when(editable, |el| {
                                            el.child(
                                                div()
                                                    .w(gutter_w)
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "ts-tbl-row-grip-{table_start}-{row_idx}"
                                                            )))
                                                            .p(px(2.0))
                                                            .rounded(px(3.0))
                                                            .cursor_grab()
                                                            .opacity(
                                                                if is_active_row || is_selected_row {
                                                                    1.0
                                                                } else {
                                                                    0.0
                                                                },
                                                            )
                                                            .group_hover(row_group.clone(), |s| {
                                                                s.opacity(1.0)
                                                            })
                                                            .bg(if is_selected_row {
                                                                theme.accent_subtle
                                                            } else {
                                                                hsla(0.0, 0.0, 0.0, 0.0)
                                                            })
                                                            .hover(|s| s.bg(theme.bg_subtle))
                                                            .when_some(handle_down, |el, down_cb| {
                                                                el.on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |event, window, cx| {
                                                                        cx.stop_propagation();
                                                                        down_cb(
                                                                            table_start,
                                                                            TableSliceAxis::Row(
                                                                                row_idx,
                                                                            ),
                                                                            event.position,
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )
                                                            })
                                                            .child(render_icon(
                                                                IconKind::GripVertical,
                                                                scale_px(11.0, ui_scale),
                                                                if is_selected_row {
                                                                    theme.accent
                                                                } else {
                                                                    theme.text_muted
                                                                },
                                                            )),
                                                    ),
                                            )
                                        })
                                        .child(
                                            div()
                                                .relative()
                                                .bg(rgb(READER_CARD_BG))
                                                .border_l_1()
                                                .border_r_1()
                                                .border_b_1()
                                                .border_color(rgb(READER_BORDER))
                                                .when(is_last_row, |el| el.rounded_b(px(6.0)))
                                                .when(is_selected_row, |el| el.bg(slice_tint_bg))
                                                .when(!is_selected_row, |el| {
                                                    el.hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.03)))
                                                })
                                                .when_some(drag_target_cb, |el, cb| {
                                                    el.on_mouse_move(move |_, window, cx| {
                                                        cb(
                                                            table_start,
                                                            TableSliceAxis::Row(row_idx),
                                                            window,
                                                            cx,
                                                        );
                                                    })
                                                })
                                                .when(drag_insert_top, |el| {
                                                    el.child(
                                                        div()
                                                            .absolute()
                                                            .left_0()
                                                            .right_0()
                                                            .top_0()
                                                            .h(px(2.0))
                                                            .bg(theme.accent),
                                                    )
                                                })
                                                .when(drag_insert_bottom, |el| {
                                                    el.child(
                                                        div()
                                                            .absolute()
                                                            .left_0()
                                                            .right_0()
                                                            .bottom_0()
                                                            .h(px(2.0))
                                                            .bg(theme.accent),
                                                    )
                                                })
                                                .flex()
                                                .children(row.iter().enumerate().map(
                                                    |(col_idx, cell)| {
                                                        let is_focused = active_cell
                                                            == Some((row_idx + 1, col_idx));
                                                        let is_selected_col = selected_axis
                                                            == Some(TableSliceAxis::Column(col_idx));
                                                        let drag_target_col_cb =
                                                            callbacks.on_table_drag_target.clone();

                                                        align_cell(
                                                            col_idx,
                                                            div()
                                                                .relative()
                                                                .w(scale_px(
                                                                    widths
                                                                        .get(col_idx)
                                                                        .copied()
                                                                        .unwrap_or(88.0),
                                                                    ui_scale,
                                                                ))
                                                                .px(scale_px(16.0, ui_scale))
                                                                .py(scale_px(8.0, ui_scale))
                                                                .text_size(scale_px(12.5, ui_scale))
                                                                .text_color(rgb(READER_TEXT_MUTED))
                                                                .when(is_selected_col, |el| {
                                                                    el.bg(slice_tint_bg)
                                                                })
                                                                .when_some(
                                                                    drag_target_col_cb,
                                                                    |el, cb| {
                                                                        el.on_mouse_move(
                                                                            move |_, window, cx| {
                                                                                cb(
                                                                                    table_start,
                                                                                    TableSliceAxis::Column(
                                                                                        col_idx,
                                                                                    ),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )
                                                                    },
                                                                ),
                                                        )
                                                        .when(is_focused, |el| {
                                                            el.child(
                                                                div()
                                                                    .absolute()
                                                                    .inset_0()
                                                                    .border(px(1.5))
                                                                    .border_color(theme.accent),
                                                            )
                                                        })
                                                        .child(render_prose(
                                                            &cell.inlines,
                                                            &cell.source_range,
                                                            ProseContext::TableCell,
                                                            cache,
                                                            rgb(READER_TEXT_MUTED).into(),
                                                            FontWeight::NORMAL,
                                                            font_fam,
                                                            theme,
                                                            callbacks,
                                                        ))
                                                    },
                                                )),
                                        )
                                })),
                        )
                        .children(right_add_rail),
                )
                .children(bottom_add_rail)
                .children(popover)
                .into_any_element()
        }
        Block::ThematicBreak { .. } => div()
            .w_full()
            .h(px(1.0))
            .my(scale_px(10.0, ui_scale))
            .bg(rgb(READER_BORDER))
            .into_any_element(),
        Block::InertHtml { text, .. } => div()
            .text_size(scale_px(12.0, ui_scale))
            .text_color(rgb(READER_TEXT_MUTED))
            .child(text.clone())
            .into_any_element(),
    }
}

#[derive(Clone, Copy)]
struct InlineStyle {
    color: Hsla,
    weight: FontWeight,
    italic: bool,
    strike: bool,
    underline: bool,
    bg: Option<Hsla>,
    mono: bool,
}

fn has_interactive_or_math_inlines(inlines: &[Inline]) -> bool {
    inlines.iter().any(|i| {
        matches!(
            i,
            Inline::MathInline(_) | Inline::Link { .. } | Inline::FootnoteRef(_) | Inline::Code(_)
        )
    })
}

fn render_prose(
    inlines: &[Inline],
    source_range: &Range<usize>,
    context: ProseContext,
    cache: &TypesetDocumentCache,
    color: Hsla,
    weight: FontWeight,
    family: &str,
    theme: &GraphiteTheme,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    let mut links = Vec::new();
    let mut offset = 0;
    let needs_shared_layout = collect_prose_interactions(inlines, &mut offset, &mut links);
    let mut mapped_display = String::new();
    let mut mapped_runs = Vec::new();
    push_styled_runs(
        inlines,
        InlineStyle {
            color,
            weight,
            italic: false,
            strike: false,
            underline: false,
            bg: None,
            mono: false,
        },
        family,
        theme,
        &mut mapped_display,
        &mut mapped_runs,
    );
    if (callbacks.on_begin_prose_edit.is_some()
        || callbacks.ink_editor.is_some()
        || needs_shared_layout)
        && let Some(runs) = prose_runs(inlines)
    {
        let input =
            callbacks
                .prose_input
                .as_ref()
                .and_then(|(range, input_context, run, input)| {
                    (range == source_range && *input_context == context)
                        .then(|| (*run, input.clone()))
                });
        return ProseInput {
            input,
            inlines: inlines.to_vec(),
            begin: callbacks.on_begin_prose_edit.as_ref().map(|begin| {
                (
                    source_range.clone(),
                    context,
                    runs.into_iter().map(ProseRun::into_owned).collect(),
                    cache
                        .inline_source_maps
                        .iter()
                        .find(|map| map.leaf_source_range() == *source_range)
                        .cloned(),
                    Arc::clone(begin),
                )
            }),
            link_id: SharedString::from(format!(
                "prose-links-{}-{}",
                source_range.start, source_range.end
            )),
            links: links
                .into_iter()
                .map(|(range, href)| (range, href.to_owned()))
                .collect(),
            open_link: callbacks.on_open_link.clone(),
            on_link_context_menu: callbacks.on_link_context_menu.clone(),
            custom_runs: None,
            editor: callbacks
                .ink_editor
                .as_ref()
                .and_then(|(editor, revision)| {
                    let map = cache
                        .inline_source_maps
                        .iter()
                        .find(|map| map.leaf_source_range() == *source_range)?;
                    if map.visible_text != mapped_display {
                        return None;
                    }
                    let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
                    Some((
                        editor.clone(),
                        leaf,
                        *revision,
                        0..map.visible_text.len(),
                        map.visible_text.clone(),
                    ))
                }),
            color,
            weight,
            family: family.to_owned(),
            theme: *theme,
        }
        .into_any_element();
    }
    let editor = callbacks
        .ink_editor
        .as_ref()
        .and_then(|(editor, revision)| {
            let map = cache
                .inline_source_maps
                .iter()
                .find(|map| map.leaf_source_range() == *source_range)?;
            let leaf = leaf_id_for_source_range(&cache.inline_source_maps, source_range)?;
            Some((editor.clone(), leaf, *revision, map.visible_text.clone()))
        });
    let content = if let Some(editor) = editor {
        render_ink_rich_prose(
            inlines, &editor, cache, color, weight, family, theme, callbacks,
        )
    } else {
        render_inlines_with_math(inlines, cache, color, weight, family, theme, callbacks)
    };
    div().child(content).into_any_element()
}

fn collect_prose_interactions<'a>(
    inlines: &'a [Inline],
    offset: &mut usize,
    links: &mut Vec<(Range<usize>, &'a str)>,
) -> bool {
    let mut needs_shared_layout = false;
    for inline in inlines {
        match inline {
            Inline::Text(text) => *offset += text.len(),
            Inline::Code(code) => {
                *offset += code.len();
                needs_shared_layout = true;
            }
            Inline::SoftBreak | Inline::HardBreak => *offset += 1,
            Inline::Strong(children)
            | Inline::Emphasis(children)
            | Inline::Strikethrough(children) => {
                needs_shared_layout |= collect_prose_interactions(children, offset, links);
            }
            Inline::Link { text, href } => {
                needs_shared_layout = true;
                let start = *offset;
                collect_prose_interactions(text, offset, links);
                if start < *offset && classify_link(href) != LinkClassification::Blocked {
                    links.push((start..*offset, href));
                }
            }
            _ => {}
        }
    }
    needs_shared_layout
}

enum InkProseFragment {
    Text(Vec<Inline>),
    Object(Inline),
}

fn contains_atomic_inline(inline: &Inline) -> bool {
    match inline {
        Inline::MathInline(_) | Inline::Image { .. } | Inline::FootnoteRef(_) => true,
        Inline::Strong(children)
        | Inline::Emphasis(children)
        | Inline::Strikethrough(children)
        | Inline::Link { text: children, .. } => children.iter().any(contains_atomic_inline),
        _ => false,
    }
}

fn split_ink_prose(inlines: &[Inline]) -> Vec<InkProseFragment> {
    fn flush(current: &mut Vec<Inline>, result: &mut Vec<InkProseFragment>) {
        if !current.is_empty() {
            result.push(InkProseFragment::Text(std::mem::take(current)));
        }
    }

    let mut result = Vec::new();
    let mut current = Vec::new();
    for inline in inlines {
        match inline {
            Inline::MathInline(_) | Inline::Image { .. } | Inline::FootnoteRef(_) => {
                flush(&mut current, &mut result);
                result.push(InkProseFragment::Object(inline.clone()));
            }
            Inline::Strong(children)
            | Inline::Emphasis(children)
            | Inline::Strikethrough(children)
            | Inline::Link { text: children, .. }
                if contains_atomic_inline(inline) =>
            {
                flush(&mut current, &mut result);
                let nested = split_ink_prose(children);
                for fragment in nested {
                    match fragment {
                        InkProseFragment::Text(text) => {
                            let wrapped = match inline {
                                Inline::Strong(_) => Inline::Strong(text),
                                Inline::Emphasis(_) => Inline::Emphasis(text),
                                Inline::Strikethrough(_) => Inline::Strikethrough(text),
                                Inline::Link { href, .. } => Inline::Link {
                                    text,
                                    href: href.clone(),
                                },
                                _ => unreachable!(),
                            };
                            result.push(InkProseFragment::Text(vec![wrapped]));
                        }
                        InkProseFragment::Object(object) => {
                            result.push(InkProseFragment::Object(object));
                        }
                    }
                }
            }
            _ => current.push(inline.clone()),
        }
    }
    flush(&mut current, &mut result);
    result
}

fn inline_projection_len(inline: &Inline) -> usize {
    match inline {
        Inline::Text(text) | Inline::Code(text) => text.len(),
        Inline::MathInline(_) => "\u{fffc}".len(),
        Inline::Image { .. } => "\u{fffc}".len(),
        Inline::FootnoteRef(label) => label.len() + 2,
        Inline::SoftBreak | Inline::HardBreak => 1,
        Inline::Strong(children)
        | Inline::Emphasis(children)
        | Inline::Strikethrough(children)
        | Inline::Link { text: children, .. } => children.iter().map(inline_projection_len).sum(),
    }
}

fn render_ink_rich_prose(
    inlines: &[Inline],
    editor: &(gpui::Entity<InkEditor>, LeafId, u64, String),
    cache: &TypesetDocumentCache,
    color: Hsla,
    weight: FontWeight,
    family: &str,
    theme: &GraphiteTheme,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    let expected_len = inlines.iter().map(inline_projection_len).sum::<usize>();
    if expected_len != editor.3.len() {
        return render_inlines_with_math(inlines, cache, color, weight, family, theme, callbacks);
    }

    let mut row = div().flex().flex_wrap().items_baseline();
    let reveal = callbacks
        .source_reveal
        .as_ref()
        .filter(|line| line.leaf == editor.1 && line.math);
    let projection = reveal.map_or(&editor.3, |line| &line.display);
    let mut visible_start = 0;
    for fragment in split_ink_prose(inlines) {
        let fragment_inlines = match &fragment {
            InkProseFragment::Text(text) => text.as_slice(),
            InkProseFragment::Object(object) => std::slice::from_ref(object),
        };
        let visible_end = visible_start
            + fragment_inlines
                .iter()
                .map(inline_projection_len)
                .sum::<usize>();
        let range = visible_start..visible_end;
        if let Some(line) = reveal.filter(|line| line.visible == range) {
            row = row.child(render_math_source(editor, line, family, theme));
            visible_start = visible_end;
            continue;
        }
        let projected_range =
            if let Some(line) = reveal.filter(|line| range.start >= line.visible.end) {
                let shift = line.projected.end - line.visible.end;
                range.start + shift..range.end + shift
            } else {
                range.clone()
            };
        match fragment {
            InkProseFragment::Text(text) if prose_runs(&text).is_some() => {
                let mut links = Vec::new();
                let mut offset = 0;
                collect_prose_interactions(&text, &mut offset, &mut links);
                let mut projected = String::new();
                let mut projected_runs = Vec::new();
                push_styled_runs(
                    &text,
                    InlineStyle {
                        color,
                        weight,
                        italic: false,
                        strike: false,
                        underline: false,
                        bg: None,
                        mono: false,
                    },
                    family,
                    theme,
                    &mut projected,
                    &mut projected_runs,
                );
                if editor.3.get(range.clone()) != Some(projected.as_str()) {
                    row = row.child(render_inlines_styled(&text, color, weight, family, theme));
                } else {
                    row = row.child(
                        ProseInput {
                            input: None,
                            inlines: text.clone(),
                            begin: None,
                            link_id: SharedString::from(format!(
                                "ink-rich-{}-{}-{}",
                                (editor.1).0,
                                range.start,
                                range.end
                            )),
                            links: links
                                .into_iter()
                                .map(|(range, href)| (range, href.to_owned()))
                                .collect(),
                            open_link: callbacks.on_open_link.clone(),
                            editor: Some((
                                editor.0.clone(),
                                editor.1,
                                editor.2,
                                projected_range,
                                projection.clone(),
                            )),
                            on_link_context_menu: callbacks.on_link_context_menu.clone(),
                            custom_runs: None,
                            color,
                            weight,
                            family: family.to_owned(),
                            theme: *theme,
                        }
                        .into_any_element(),
                    );
                }
            }
            InkProseFragment::Text(text) => {
                row = row.child(render_inlines_styled(&text, color, weight, family, theme));
            }
            InkProseFragment::Object(object) => {
                let child = render_inlines_with_math(
                    std::slice::from_ref(&object),
                    cache,
                    color,
                    weight,
                    family,
                    theme,
                    callbacks,
                );
                row = row.child(focus_inline_object(
                    child,
                    editor,
                    projected_range.start,
                    projection.clone(),
                ));
            }
        }
        visible_start = visible_end;
    }
    row.into_any_element()
}

fn render_math_source(
    editor: &(gpui::Entity<InkEditor>, LeafId, u64, String),
    line: &super::reveal::SourceLine,
    family: &str,
    theme: &GraphiteTheme,
) -> AnyElement {
    ProseInput {
        input: None,
        begin: None,
        inlines: vec![Inline::Text(
            line.display[line.projected.clone()].to_owned(),
        )],
        link_id: SharedString::from(format!("ink-math-{}", (editor.1).0)),
        links: Vec::new(),
        open_link: None,
        on_link_context_menu: None,
        custom_runs: None,
        editor: Some((
            editor.0.clone(),
            editor.1,
            editor.2,
            line.projected.clone(),
            line.display.clone(),
        )),
        color: theme.text_muted,
        weight: FontWeight::NORMAL,
        family: family.to_owned(),
        theme: *theme,
    }
    .into_any_element()
}

fn focus_inline_object(
    child: AnyElement,
    editor: &(gpui::Entity<InkEditor>, LeafId, u64, String),
    object_offset: usize,
    object_projection: String,
) -> AnyElement {
    let object_editor = editor.0.clone();
    let object_leaf = editor.1;
    div()
        .child(child)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            let anchor = Anchor {
                leaf: object_leaf,
                visible_byte: VisibleByte::new(object_offset),
                affinity: SourceAffinity::Downstream,
            };
            let focus = object_editor.update(cx, |editor, cx| {
                editor.set_selection(Selection {
                    anchor,
                    head: anchor,
                });
                editor.set_input_projection(object_leaf, object_projection.clone());
                cx.notify();
                editor.focus_handle()
            });
            if let Some(focus) = focus {
                window.focus(&focus, cx);
                window.notify_text_selection_changed(&focus);
                window.notify_text_input_changed(&focus);
            }
            cx.stop_propagation();
        })
        .into_any_element()
}

fn build_code_runs(
    highlighted: &[crate::typeset::code::HighlightedLine],
    expected: &str,
    font_family: &str,
) -> Option<Vec<TextRun>> {
    let mut built = String::with_capacity(expected.len());
    let mut runs = Vec::new();
    let font = gpui::font(font_family.to_owned());
    for (idx, line) in highlighted.iter().enumerate() {
        if idx > 0 {
            built.push('\n');
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: rgb(READER_TEXT).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        for span in &line.spans {
            if span.text.is_empty() {
                continue;
            }
            let color =
                gpui::rgb(((span.r as u32) << 16) | ((span.g as u32) << 8) | (span.b as u32));
            built.push_str(&span.text);
            runs.push(TextRun {
                len: span.text.len(),
                font: font.clone(),
                color: color.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
    }
    if expected.ends_with('\n') && !built.ends_with('\n') {
        built.push('\n');
        runs.push(TextRun {
            len: 1,
            font,
            color: rgb(READER_TEXT).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    (built == expected).then_some(runs)
}

#[derive(IntoElement)]
struct ProseInput {
    input: Option<(usize, gpui::Entity<TextInput>)>,
    inlines: Vec<Inline>,
    begin: Option<ProseInteraction>,
    link_id: SharedString,
    links: Vec<(Range<usize>, String)>,
    open_link: Option<Arc<OpenReaderLink>>,
    editor: Option<(gpui::Entity<InkEditor>, LeafId, u64, Range<usize>, String)>,
    on_link_context_menu: Option<Arc<LinkContextMenu>>,
    custom_runs: Option<Vec<TextRun>>,
    color: Hsla,
    weight: FontWeight,
    family: String,
    theme: GraphiteTheme,
}

impl gpui::RenderOnce for ProseInput {
    fn render(mut self, _window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        if let Some((run, input)) = &self.input {
            let mut run = *run;
            let text = input.read(cx).text();
            replace_prose_run(
                &mut self.inlines,
                &mut run,
                if text.is_empty() { "\u{200b}" } else { text },
            );
        }
        let mut composition_range = None;
        let reveal = self
            .editor
            .as_ref()
            .and_then(|(editor, leaf, _, _, projection)| {
                editor
                    .read(cx)
                    .reveal
                    .as_ref()
                    .filter(|line| line.leaf == *leaf && line.normal == *projection)
            });
        if let Some((editor, leaf, _, visible_range, _)) = &self.editor
            && reveal.is_none()
            && let Some((old_range, composition_text, new_range)) =
                editor.read(cx).composition_preview(*leaf)
            && old_range.start >= visible_range.start
            && old_range.end <= visible_range.end
            && (old_range.start < visible_range.end
                || visible_range.end
                    == editor
                        .read(cx)
                        .visible_text_for_leaf(*leaf)
                        .map_or(0, str::len))
            && replace_visible_range_inlines(
                &mut self.inlines,
                old_range.start - visible_range.start..old_range.end - visible_range.start,
                &composition_text,
            )
        {
            composition_range =
                Some(new_range.start - visible_range.start..new_range.end - visible_range.start);
        }
        let mut text = String::new();
        let mut runs = Vec::new();
        push_styled_runs(
            &self.inlines,
            InlineStyle {
                color: self.color,
                weight: self.weight,
                italic: false,
                strike: false,
                underline: false,
                bg: None,
                mono: false,
            },
            &self.family,
            &self.theme,
            &mut text,
            &mut runs,
        );
        if let Some(custom) = self.custom_runs.take()
            && composition_range.is_none()
            && reveal.is_none()
            && custom.iter().map(|r| r.len).sum::<usize>() == text.len()
        {
            runs = custom;
        }
        if let Some(line) = reveal
            && !runs.is_empty()
            && text == line.normal
            && let Some((editor, leaf, _, range, projection)) = &mut self.editor
        {
            use super::document_model::SourceAffinity;
            runs = line.styled(&runs, self.theme.text_muted);
            text = line.display.clone();
            *projection = text.clone();
            *range = 0..text.len();
            for (link, _) in &mut self.links {
                *link = line.project(link.start, SourceAffinity::Downstream)
                    ..line.project(link.end, SourceAffinity::Upstream);
            }
            if let Some((old, preview, new)) = editor.read(cx).composition_preview(*leaf)
                && text.get(old.clone()).is_some()
            {
                text.replace_range(old.clone(), &preview);
                let mut pos = 0;
                for run in &mut runs {
                    let end = pos + run.len;
                    run.len -= end.min(old.end).saturating_sub(pos.max(old.start));
                    if pos <= old.start && (old.start < end || end == projection.len()) {
                        run.len += preview.len();
                    }
                    pos = end;
                }
                runs.retain(|run| run.len > 0);
                composition_range = Some(new);
            }
        }
        let input = self.input.and_then(|(run, input)| {
            let (_, _, text_runs, _, _) = self.begin.as_ref()?;
            let (display_index, _) = text_runs
                .iter()
                .enumerate()
                .filter(|(_, run)| run.text().is_some())
                .nth(run)?;
            let start = runs
                .iter()
                .take(display_index)
                .map(|run| run.len)
                .sum::<usize>();
            let span = start..start + runs.get(display_index)?.len;
            Some((span, input))
        });
        let visible_text = self
            .editor
            .as_ref()
            .map(|(_, _, _, _, projection)| projection.clone())
            .unwrap_or_else(|| text.clone());
        let styled = if text.is_empty() && self.editor.is_some() {
            StyledText::new(SharedString::from("\u{200b}"))
        } else {
            StyledText::new(SharedString::from(text)).with_runs(runs)
        };
        if self.begin.is_none() && self.editor.is_none() {
            if let Some(open_link) = self.open_link.filter(|_| !self.links.is_empty()) {
                let (ranges, destinations): (Vec<_>, Vec<_>) = self.links.into_iter().unzip();
                return div().child(
                    gpui::InteractiveText::new(self.link_id, styled)
                        .on_click(ranges, move |index, window, cx| {
                            open_link(destinations[index].clone(), window, cx)
                        }),
                );
            }
            return div().child(styled);
        }
        let begin = if input.is_none() { self.begin } else { None };
        let mut element = div().cursor(gpui::CursorStyle::IBeam);
        if let Some((_, input)) = &input {
            let focus = input.read(cx).focus_handle.clone();
            let keys = input.clone();
            let submit = input.clone();
            element = element
                .track_focus(&focus)
                .key_context("TextInput TypesetProseInput")
                .on_action(move |_: &CommitProseEdit, window, cx| {
                    submit.update(cx, |input, cx| input.submit(window, cx));
                })
                .on_key_down(move |event, window, cx| {
                    keys.update(cx, |input, cx| {
                        input.handle_rendered_key_down(event, window, cx)
                    });
                });
        }
        element.child(EditableProse {
            input,
            visible_text,
            links: self.links,
            open_link: self.open_link,
            on_link_context_menu: self.on_link_context_menu,
            composition_range,
            styled,
            begin,
            editor: self
                .editor
                .map(|(editor, leaf, revision, visible_range, _)| {
                    (editor, leaf, revision, visible_range)
                }),
        })
    }
}

fn render_inlines_with_math(
    inlines: &[Inline],
    cache: &TypesetDocumentCache,
    base_color: Hsla,
    base_weight: FontWeight,
    font_family: &str,
    theme: &GraphiteTheme,
    callbacks: &ReaderCallbacks,
) -> AnyElement {
    if !has_interactive_or_math_inlines(inlines) {
        return render_inlines_styled(inlines, base_color, base_weight, font_family, theme);
    }
    let flush_chunk = |row: gpui::Div, chunk: &mut Vec<Inline>| -> gpui::Div {
        if chunk.is_empty() {
            return row;
        }
        // Split single plain-text runs by word so flex_wrap wraps naturally instead of breaking before links/footnotes
        if chunk.len() == 1
            && let Inline::Text(text) = &chunk[0]
        {
            let mut r = row;
            for word in text.split_inclusive(' ') {
                r = r.child(render_inlines_styled(
                    &[Inline::Text(word.to_string())],
                    base_color,
                    base_weight,
                    font_family,
                    theme,
                ));
            }
            chunk.clear();
            return r;
        }
        let r = row.child(render_inlines_styled(
            chunk,
            base_color,
            base_weight,
            font_family,
            theme,
        ));
        chunk.clear();
        r
    };
    let mut row = div().flex().flex_wrap().items_baseline();
    let mut chunk: Vec<Inline> = Vec::new();
    for (idx, inline) in inlines.iter().enumerate() {
        match inline {
            Inline::MathInline(tex) => {
                row = flush_chunk(row, &mut chunk);
                let key = (false, tex.clone());
                match cache.math_images.get(&key) {
                    Some(Ok((render_img, w, h))) => {
                        let max_h = 20.0_f32;
                        let (dw, dh) = if *h > max_h {
                            let s = max_h / *h;
                            ((*w * s).max(8.0), max_h)
                        } else {
                            (*w, *h)
                        };
                        row = row.child(img(Arc::clone(render_img)).w(px(dw)).h(px(dh)));
                    }
                    _ => {
                        row =
                            row.child(div().text_color(theme.text_muted).child("Math unavailable"));
                    }
                }
            }
            Inline::Code(c) => {
                row = flush_chunk(row, &mut chunk);
                row = row.child(
                    div()
                        .px(px(6.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(theme.bg_subtle)
                        .font_family(crate::app::theme::mono_font_family())
                        .text_color(rgb(READER_TEXT))
                        .child(c.clone()),
                );
            }
            Inline::Link { text, href } => {
                row = flush_chunk(row, &mut chunk);
                let cls = classify_link(href);
                if cls == LinkClassification::Blocked {
                    row = row.child(render_inlines_styled(
                        &[Inline::Strikethrough(text.clone())],
                        theme.text_muted,
                        base_weight,
                        font_family,
                        theme,
                    ));
                } else {
                    let href_owned = href.clone();
                    let on_link = callbacks.on_open_link.clone();
                    row = row.child(
                        div()
                            .id(SharedString::from(format!(
                                "ts-lnk-{idx}-{}",
                                hash_content(href)
                            )))
                            .border_b_1()
                            .border_color(rgb(READER_LINK))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cx.stop_propagation();
                                if let Some(cb) = &on_link {
                                    cb(href_owned.clone(), window, cx);
                                }
                            })
                            .child(render_inlines_styled(
                                text,
                                rgb(READER_LINK).into(),
                                base_weight,
                                font_family,
                                theme,
                            )),
                    );
                }
            }
            Inline::FootnoteRef(label) => {
                row = flush_chunk(row, &mut chunk);
                let target_ix = cache.doc.blocks.len();
                let on_jump = callbacks.on_jump_block.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("ts-fnref-{idx}-{label}")))
                        .cursor_pointer()
                        .text_size(scale_px(11.0, 100))
                        .text_color(rgb(READER_LINK))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            if let Some(cb) = &on_jump {
                                cb(target_ix, window, cx);
                            }
                        })
                        .child(format!("[{label}]")),
                );
            }
            _ => {
                chunk.push(inline.clone());
            }
        }
    }
    row = flush_chunk(row, &mut chunk);
    row.into_any_element()
}

#[cfg(test)]
mod rich_prose_tests {
    use super::{InkProseFragment, inline_projection_len, split_ink_prose};
    use crate::typeset::document_model::Inline;

    #[test]
    fn splits_inline_objects_without_disabling_adjacent_prose() {
        let inlines = vec![
            Inline::Text("before ".into()),
            Inline::Strong(vec![
                Inline::Text("bold ".into()),
                Inline::MathInline("x + y".into()),
                Inline::Text(" after".into()),
            ]),
            Inline::Text(" end".into()),
        ];
        let fragments = split_ink_prose(&inlines);

        assert_eq!(fragments.len(), 5);
        assert!(
            matches!(&fragments[0], InkProseFragment::Text(text) if text == &[Inline::Text("before ".into())])
        );
        assert!(
            matches!(&fragments[1], InkProseFragment::Text(text) if matches!(&text[0], Inline::Strong(children) if children == &[Inline::Text("bold ".into())]))
        );
        assert!(
            matches!(&fragments[2], InkProseFragment::Object(Inline::MathInline(tex)) if tex == "x + y")
        );
        assert!(
            matches!(&fragments[3], InkProseFragment::Text(text) if matches!(&text[0], Inline::Strong(children) if children == &[Inline::Text(" after".into())]))
        );
        assert!(
            matches!(&fragments[4], InkProseFragment::Text(text) if text == &[Inline::Text(" end".into())])
        );

        let projection_len = fragments
            .iter()
            .map(|fragment| match fragment {
                InkProseFragment::Text(text) => text.iter().map(inline_projection_len).sum(),
                InkProseFragment::Object(object) => inline_projection_len(object),
            })
            .sum::<usize>();
        assert_eq!(projection_len, "before bold \u{fffc} after end".len());
    }
}

fn push_styled_runs(
    inlines: &[Inline],
    style: InlineStyle,
    font_family: &str,
    theme: &GraphiteTheme,
    out: &mut String,
    runs: &mut Vec<TextRun>,
) {
    let push_seg = |seg: &str, s: InlineStyle, out: &mut String, runs: &mut Vec<TextRun>| {
        if seg.is_empty() {
            return;
        }
        out.push_str(seg);
        let mut font = if s.mono {
            Font {
                family: crate::app::theme::mono_font_family(),
                ..Font::default()
            }
        } else {
            Font {
                family: SharedString::from(font_family.to_string()),
                ..Font::default()
            }
        };
        font.weight = s.weight;
        font.style = if s.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        runs.push(TextRun {
            len: seg.len(),
            font,
            color: s.color,
            background_color: s.bg,
            underline: s.underline.then_some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(s.color),
                wavy: false,
            }),
            strikethrough: s.strike.then_some(StrikethroughStyle {
                thickness: px(1.0),
                color: Some(s.color),
            }),
        });
    };

    for inline in inlines {
        match inline {
            Inline::Text(t) => push_seg(t, style, out, runs),
            Inline::Code(c) => {
                let mut cs = style;
                cs.mono = true;
                cs.color = theme.text_primary;
                cs.bg = Some(theme.bg_elevated);
                push_seg(c, cs, out, runs);
            }
            Inline::MathInline(tex) => {
                let mut ms = style;
                ms.mono = true;
                ms.color = theme.accent_hover;
                push_seg(tex, ms, out, runs);
            }
            Inline::Emphasis(children) => {
                let mut es = style;
                es.italic = true;
                push_styled_runs(children, es, font_family, theme, out, runs);
            }
            Inline::Strong(children) => {
                let mut ss = style;
                ss.weight = FontWeight::BOLD;
                push_styled_runs(children, ss, font_family, theme, out, runs);
            }
            Inline::Strikethrough(children) => {
                let mut ds = style;
                ds.strike = true;
                push_styled_runs(children, ds, font_family, theme, out, runs);
            }
            Inline::Link { text, href } => {
                let mut ls = style;
                if classify_link(href) == LinkClassification::Blocked {
                    ls.color = theme.text_muted;
                    ls.strike = true;
                } else {
                    ls.color = rgb(READER_LINK).into();
                    ls.underline = true;
                }
                push_styled_runs(text, ls, font_family, theme, out, runs);
            }
            Inline::Image { alt, .. } => {
                let mut is = style;
                is.color = rgb(READER_TEXT).into();
                let label = if alt.is_empty() {
                    "Image unavailable".to_string()
                } else {
                    format!("Image unavailable · {alt}")
                };
                push_seg(&label, is, out, runs);
            }
            Inline::FootnoteRef(l) => {
                let mut fs = style;
                fs.color = rgb(READER_LINK).into();
                push_seg(&format!("[{l}]"), fs, out, runs);
            }
            Inline::SoftBreak => push_seg(" ", style, out, runs),
            Inline::HardBreak => push_seg("\n", style, out, runs),
        }
    }
}

struct ReaderTextSelection {
    id: u64,
    text: String,
    anchor: usize,
    head: usize,
    dragging: bool,
}

fn active_text_selection() -> &'static std::sync::Mutex<Option<ReaderTextSelection>> {
    static SEL: std::sync::OnceLock<std::sync::Mutex<Option<ReaderTextSelection>>> =
        std::sync::OnceLock::new();
    SEL.get_or_init(|| std::sync::Mutex::new(None))
}

struct SelectableStyledText {
    id: u64,
    text: String,
    styled: StyledText,
}

impl gpui::Element for SelectableStyledText {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let (layout_id, _) = self.styled.request_layout(None, None, window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Self::PrepaintState {
        self.styled
            .prepaint(None, None, bounds, &mut (), window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) {
        let layout = self.styled.layout().clone();
        if let Ok(guard) = active_text_selection().lock()
            && let Some(sel) = guard.as_ref()
            && sel.id == self.id
        {
            let start = sel.anchor.min(sel.head);
            let end = sel.anchor.max(sel.head);
            if start < end {
                let lh = layout.line_height();
                if let (Some(p0), Some(p1)) = (
                    layout.position_for_index(start),
                    layout.position_for_index(end),
                ) {
                    let sel_bg = hsla(0.99, 0.45, 0.50, 0.28);
                    let row_tol = f32::from(lh) * 0.4;
                    if (f32::from(p0.y) - f32::from(p1.y)).abs() <= row_tol {
                        let quad = gpui::Bounds {
                            origin: gpui::point(p0.x, p0.y),
                            size: gpui::size((p1.x - p0.x).max(px(2.0)), lh),
                        };
                        window.paint_quad(gpui::fill(quad, sel_bg));
                    } else {
                        let first_w = (bounds.right() - p0.x).max(px(2.0));
                        window.paint_quad(gpui::fill(
                            gpui::Bounds {
                                origin: gpui::point(p0.x, p0.y),
                                size: gpui::size(first_w, lh),
                            },
                            sel_bg,
                        ));
                        let mut y = p0.y + lh;
                        while y + px(row_tol) < p1.y {
                            window.paint_quad(gpui::fill(
                                gpui::Bounds {
                                    origin: gpui::point(bounds.left(), y),
                                    size: gpui::size(bounds.size.width, lh),
                                },
                                sel_bg,
                            ));
                            y += lh;
                        }
                        let last_w = (p1.x - bounds.left()).max(px(2.0));
                        window.paint_quad(gpui::fill(
                            gpui::Bounds {
                                origin: gpui::point(bounds.left(), p1.y),
                                size: gpui::size(last_w, lh),
                            },
                            sel_bg,
                        ));
                    }
                }
            }
        }

        self.styled
            .paint(None, None, bounds, &mut (), &mut (), window, cx);

        let id = self.id;
        let text_down = self.text.clone();
        let layout_down = layout.clone();
        window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, window, _cx| {
            if phase != gpui::DispatchPhase::Bubble || ev.button != MouseButton::Left {
                return;
            }
            if bounds.contains(&ev.position) {
                if let Ok(idx) = layout_down.index_for_position(ev.position)
                    && let Ok(mut guard) = active_text_selection().lock()
                {
                    *guard = Some(ReaderTextSelection {
                        id,
                        text: text_down.clone(),
                        anchor: idx,
                        head: idx,
                        dragging: true,
                    });
                    window.refresh();
                }
            } else if let Ok(mut guard) = active_text_selection().lock()
                && guard
                    .as_ref()
                    .is_some_and(|sel| sel.id == id && !sel.dragging)
            {
                *guard = None;
                window.refresh();
            }
        });

        let layout_move = layout;
        window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, window, _cx| {
            if phase != gpui::DispatchPhase::Bubble {
                return;
            }
            if let Ok(mut guard) = active_text_selection().lock()
                && let Some(sel) = guard.as_mut()
                && sel.id == id
                && sel.dragging
            {
                let idx = match layout_move.index_for_position(ev.position) {
                    Ok(i) => i,
                    Err(i) => i,
                };
                if sel.head != idx {
                    sel.head = idx;
                    window.refresh();
                }
            }
        });

        window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, _window, _cx| {
            if phase != gpui::DispatchPhase::Bubble || ev.button != MouseButton::Left {
                return;
            }
            if let Ok(mut guard) = active_text_selection().lock()
                && let Some(sel) = guard.as_mut()
                && sel.id == id
            {
                sel.dragging = false;
            }
        });

        window.on_key_event(move |ev: &gpui::KeyDownEvent, phase, _window, cx| {
            if phase != gpui::DispatchPhase::Bubble {
                return;
            }
            if (ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform)
                && ev.keystroke.key.eq_ignore_ascii_case("c")
                && let Ok(guard) = active_text_selection().lock()
                && let Some(sel) = guard.as_ref()
                && sel.id == id
            {
                let start = sel.anchor.min(sel.head).min(sel.text.len());
                let end = sel.anchor.max(sel.head).min(sel.text.len());
                if start < end
                    && let Some(slice) = sel.text.get(start..end)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(slice.to_string()));
                }
            }
        });
    }
}

fn render_inlines_styled(
    inlines: &[Inline],
    base_color: Hsla,
    base_weight: FontWeight,
    font_family: &str,
    theme: &GraphiteTheme,
) -> AnyElement {
    let mut text = String::new();
    let mut runs = Vec::new();
    let base_style = InlineStyle {
        color: base_color,
        weight: base_weight,
        italic: false,
        strike: false,
        underline: false,
        bg: None,
        mono: false,
    };
    push_styled_runs(
        inlines,
        base_style,
        font_family,
        theme,
        &mut text,
        &mut runs,
    );
    if text.is_empty() {
        return div().into_any_element();
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&text, &mut hasher);
    let id = std::hash::Hasher::finish(&hasher);
    SelectableStyledText {
        id,
        text: text.clone(),
        styled: StyledText::new(SharedString::from(text)).with_runs(runs),
    }
    .into_any_element()
}

// The persistent input surface owns focus, even when a virtual row is recycled.
pub fn bind_editor_keys(element: gpui::Div, callbacks: &ReaderCallbacks) -> gpui::Div {
    let Some((editor, _)) = callbacks.ink_editor.clone() else {
        return element;
    };
    let replace_editor = callbacks.on_editor_replace.clone();
    let editor_history = callbacks.on_editor_history.clone();
    let editor_reveal_leaf = callbacks.on_editor_reveal_leaf.clone();
    let editor_table_navigate = callbacks.on_editor_table_navigate.clone();
    let editor_format = callbacks.on_editor_format.clone();
    let editor_link_edit = callbacks.on_editor_link_edit.clone();

    let open_link = callbacks.on_open_link.clone();

    element
        .key_context("TypesetInkEditor")
        .on_key_down(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let modifiers = event.keystroke.modifiers;
            let active_leaf = editor.read(cx).selection.head.leaf;
            if active_leaf.0 == 0 {
                return;
            }
            if key == "escape" {
                let state = editor.read(cx);
                let had_composition = state.composition.is_some();
                if !had_composition
                    && state.reveal.is_some()
                    && state.selection.anchor == state.selection.head
                {
                    window.blur(cx);
                }
                editor.update(cx, |editor, cx| {
                    if had_composition {
                        let _ = editor.cancel_composition();
                    } else {
                        let head = editor.selection.head;
                        editor.set_selection(crate::typeset::editor::Selection {
                            anchor: head,
                            head,
                        });
                    }
                    cx.notify();
                });
                if had_composition && let Some(focus) = editor.read(cx).focus_handle() {
                    window.notify_text_input_changed(&focus);
                    window.notify_text_selection_changed(&focus);
                }
                cx.stop_propagation();
                return;
            }
            if modifiers.control && matches!(key, "b" | "i") {
                if let Some(format) = &editor_format {
                    format(
                        active_leaf,
                        if key == "b" {
                            InlineMark::Strong
                        } else {
                            InlineMark::Emphasis
                        },
                        window,
                        cx,
                    );
                }
                return;
            }
            if modifiers.control && key == "k" {
                if let Some(edit_link) = &editor_link_edit {
                    edit_link(active_leaf, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            if modifiers.control && key == "enter" {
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
                let target = editor
                    .read(cx)
                    .geometry
                    .links
                    .iter()
                    .find(|(leaf, range, _)| {
                        if *leaf != active_leaf {
                            return false;
                        }
                        if lo == hi {
                            lo >= range.start && lo <= range.end
                        } else {
                            range.start < hi && range.end > lo
                        }
                    });
                if let (Some((_, _, destination)), Some(open)) = (target, &open_link) {
                    open(destination.clone(), window, cx);
                }
                cx.stop_propagation();
                return;
            }
            if modifiers.control && key == "a" {
                let selected = editor.update(cx, |editor, cx| {
                    let selected = editor.select_all();
                    cx.notify();
                    selected
                });
                if selected && let Some(focus) = editor.read(cx).focus_handle() {
                    window.notify_text_selection_changed(&focus);
                    window.notify_text_input_changed(&focus);
                }
                return;
            }
            if modifiers.control && matches!(key, "c" | "x") {
                let selection = editor.read(cx).selection;
                let selected_text = editor.read(cx).selected_text();
                if !selected_text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected_text));
                }
                if key == "x"
                    && selection.anchor != selection.head
                    && let Some(replace) = &replace_editor
                {
                    replace(active_leaf, String::new(), EditKind::Typing, window, cx);
                }
                return;
            }
            if modifiers.control && matches!(key, "z" | "y") {
                cx.stop_propagation();
                if let Some(history) = &editor_history {
                    history(key == "y" || modifiers.shift, window, cx);
                }
                return;
            }
            if modifiers.control && key == "v" {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(text) = item.text()
                    && let Some(replace) = &replace_editor
                {
                    replace(active_leaf, text, EditKind::Paste, window, cx);
                }
                return;
            }
            if modifiers.control || modifiers.alt {
                return;
            }
            match key {
                "left" | "right" => {
                    let forward = key == "right";
                    let Some(movement_text) = editor
                        .read(cx)
                        .visible_text_for_leaf(active_leaf)
                        .map(str::to_owned)
                    else {
                        return;
                    };
                    let moved = editor.update(cx, |editor, cx| {
                        if editor.move_horizontal(&movement_text, forward, modifiers.shift) {
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    });
                    if moved && let Some(focus) = editor.read(cx).focus_handle() {
                        window.notify_text_selection_changed(&focus);
                        window.notify_text_input_changed(&focus);
                    }
                }
                "up" | "down" => {
                    let down = key == "down";
                    let single_line = editor
                        .read(cx)
                        .visible_text_for_leaf(active_leaf)
                        .is_some_and(|text| !text.contains('\n'));
                    if !modifiers.shift
                        && single_line
                        && let Some(navigate) = &editor_table_navigate
                        && navigate(active_leaf, !down, true, window, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    let moved = editor.update(cx, |editor, cx| {
                        let moved = editor.move_vertical(down, modifiers.shift);
                        if moved {
                            cx.notify();
                        }
                        moved
                    });
                    if !moved
                        && !modifiers.shift
                        && let Some(navigate) = &editor_table_navigate
                        && navigate(active_leaf, !down, true, window, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if !moved
                        && let Some((target, target_byte)) = editor.update(cx, |editor, _| {
                            editor.queue_vertical_move(down, modifiers.shift)
                        })
                        && let Some(reveal) = &editor_reveal_leaf
                    {
                        reveal(target, target_byte, window, cx);
                    }
                    if moved && let Some(focus) = editor.read(cx).focus_handle() {
                        window.notify_text_selection_changed(&focus);
                        window.notify_text_input_changed(&focus);
                    }
                }
                "home" | "end" => {
                    let moved = editor.update(cx, |editor, cx| {
                        let moved = editor.move_line_edge(key == "end", modifiers.shift);
                        if moved {
                            cx.notify();
                        }
                        moved
                    });
                    if moved && let Some(focus) = editor.read(cx).focus_handle() {
                        window.notify_text_selection_changed(&focus);
                        window.notify_text_input_changed(&focus);
                    }
                }
                "enter" => {
                    cx.stop_propagation();
                    if !modifiers.shift
                        && let Some(navigate) = &editor_table_navigate
                        && navigate(active_leaf, false, true, window, cx)
                    {
                        return;
                    }
                    if let Some(replace) = &replace_editor {
                        let intent = if modifiers.shift { "\r" } else { "\n" };
                        replace(
                            active_leaf,
                            intent.to_owned(),
                            EditKind::Structural,
                            window,
                            cx,
                        );
                    }
                }
                "tab" => {
                    cx.stop_propagation();
                    if let Some(navigate) = &editor_table_navigate {
                        navigate(active_leaf, modifiers.shift, false, window, cx);
                    }
                }
                _ => {}
            }
        })
}
