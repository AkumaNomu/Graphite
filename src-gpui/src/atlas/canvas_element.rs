use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct OffscreenEdgeChip {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub target_identity: String,
}

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Edges, Font, FontWeight, Hsla, IntoElement,
    PathBuilder, Pixels, Point, SharedString, Styled, TextAlign, TextRun, Window, canvas, hsla, px,
    quad, size,
};

use crate::app::theme::{GraphiteTheme, display_font_family, mono_font_family};
use crate::atlas::board::{BoardScene, SceneWire};
use crate::atlas::frames::FRAME_HEADER_HEIGHT;
use crate::atlas::gestures::ActiveGesture;
use crate::atlas::presentation::{SemanticZoomTier, semantic_zoom_tier};
use crate::atlas::projection::{CARD_WIDTH_STANDARD, WireKind};
use crate::atlas::session::{PageDisplayMode, TraceViewportMode};
use crate::atlas::viewport::{BoardRect, Viewport};
use crate::atlas::wires::sample_rounded_polyline;
use crate::ui::icons::{IconKind, lucide_svg};

#[derive(Clone, Copy)]
enum WirePattern {
    Solid,
    Dashed,
    Dotted,
}

fn wire_base_color(kind: WireKind, theme: &GraphiteTheme) -> Hsla {
    match kind {
        WireKind::Navigation => theme.resource_color("page"),
        WireKind::Composition => theme.resource_color("component"),
        WireKind::Data => theme.resource_color("data"),
    }
}

fn wire_pattern(wire: &SceneWire) -> WirePattern {
    match wire.wire_kind {
        WireKind::Navigation if wire.is_overlay || wire.is_conditional => WirePattern::Dashed,
        WireKind::Navigation => WirePattern::Solid,
        WireKind::Composition => WirePattern::Dashed,
        WireKind::Data => WirePattern::Dotted,
    }
}

fn wire_style(
    wire: &SceneWire,
    selected: &HashSet<String>,
    hovered: Option<&str>,
    focus_subgraph: bool,
    theme: &GraphiteTheme,
) -> Option<(Hsla, bool)> {
    let selected_edge =
        selected.contains(&wire.from_identity) || selected.contains(&wire.to_identity);
    if focus_subgraph && !selected.is_empty() && !selected_edge {
        return None;
    }
    let hovered_edge = hovered.is_some_and(|id| wire.from_identity == id || wire.to_identity == id);
    let spotlighted = if hovered.is_some() {
        hovered_edge
    } else {
        selected_edge
    };
    let base = wire_base_color(wire.wire_kind, theme);
    let alpha = if spotlighted {
        0.95
    } else if hovered.is_some() || !selected.is_empty() {
        0.12
    } else {
        0.15
    };
    Some((base.opacity(alpha), spotlighted))
}

fn paint_polyline_stroke(
    points: &[(f32, f32)],
    stroke_w: f32,
    pattern: WirePattern,
    zoom: f32,
    color: Hsla,
    window: &mut Window,
) {
    if points.len() < 2 {
        return;
    }
    match pattern {
        WirePattern::Solid => {
            let mut pb = PathBuilder::stroke(px(stroke_w));
            pb.move_to(gpui::point(px(points[0].0), px(points[0].1)));
            for &(x, y) in &points[1..] {
                pb.line_to(gpui::point(px(x), px(y)));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        WirePattern::Dashed | WirePattern::Dotted => {
            let (dash_len, gap_len) = match pattern {
                WirePattern::Dashed => ((8.0 * zoom).max(4.0), (5.0 * zoom).max(3.0)),
                WirePattern::Dotted => ((2.4 * zoom).max(1.5), (4.5 * zoom).max(2.5)),
                WirePattern::Solid => unreachable!(),
            };
            let mut pb = PathBuilder::stroke(px(stroke_w));
            let mut drawing = true;
            let mut remaining = dash_len;
            let mut has_segments = false;
            for pair in points.windows(2) {
                let (mut x0, mut y0) = pair[0];
                let (x1, y1) = pair[1];
                let mut seg_len = (x1 - x0).hypot(y1 - y0);
                if seg_len < 0.001 {
                    continue;
                }
                let ux = (x1 - x0) / seg_len;
                let uy = (y1 - y0) / seg_len;
                while seg_len > 0.001 {
                    let step = seg_len.min(remaining);
                    let nx = x0 + ux * step;
                    let ny = y0 + uy * step;
                    if drawing {
                        pb.move_to(gpui::point(px(x0), px(y0)));
                        pb.line_to(gpui::point(px(nx), px(ny)));
                        has_segments = true;
                    }
                    x0 = nx;
                    y0 = ny;
                    seg_len -= step;
                    remaining -= step;
                    if remaining <= 0.001 {
                        drawing = !drawing;
                        remaining = if drawing { dash_len } else { gap_len };
                    }
                }
            }
            if has_segments && let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct MinimapLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub board: BoardRect,
    pub viewport_width: f32,
    pub viewport_height: f32,
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let cleaned = text.replace(['\r', '\n'], " ");
    let mut chars = cleaned.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 1 {
        let mut trimmed: String = collected.chars().take(max_chars - 1).collect();
        trimmed.push('…');
        trimmed
    } else {
        collected
    }
}

fn paint_canvas_text(
    text: &str,
    origin: Point<Pixels>,
    font_size_px: f32,
    color: Hsla,
    weight: FontWeight,
    base_font: &Font,
    max_chars: usize,
    window: &mut Window,
    cx: &mut App,
) {
    if font_size_px < 6.5 || text.is_empty() {
        return;
    }
    let display = truncate_chars(text, max_chars);
    if display.is_empty() {
        return;
    }
    let mut font = base_font.clone();
    font.weight = weight;
    let font_size = px(font_size_px);
    let line_height = px(font_size_px * 1.3);
    let run = TextRun {
        len: display.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped =
        window
            .text_system()
            .shape_line(SharedString::from(display), font_size, &[run], None);
    let _ = shaped.paint(origin, line_height, TextAlign::Left, None, window, cx);
}

fn kind_accent_color(kind: &str, theme: &GraphiteTheme) -> Hsla {
    theme.resource_color(kind)
}

fn paint_node_icon(
    kind: &str,
    origin: Point<Pixels>,
    tile_size: f32,
    z: f32,
    color: Hsla,
    window: &mut Window,
) {
    if tile_size < 7.0 {
        return;
    }
    let ox = f32::from(origin.x);
    let oy = f32::from(origin.y);
    let pt = |nx: f32, ny: f32| gpui::point(px(ox + nx * tile_size), px(oy + ny * tile_size));
    let stroke_w = (1.25 * z).clamp(0.8, 2.2);
    let mut p = PathBuilder::stroke(px(stroke_w));

    match kind {
        "page" => {
            p.move_to(pt(0.22, 0.20));
            p.line_to(pt(0.78, 0.20));
            p.line_to(pt(0.78, 0.80));
            p.line_to(pt(0.22, 0.80));
            p.close();
            p.move_to(pt(0.22, 0.38));
            p.line_to(pt(0.78, 0.38));
            p.move_to(pt(0.34, 0.54));
            p.line_to(pt(0.66, 0.54));
            p.move_to(pt(0.34, 0.67));
            p.line_to(pt(0.56, 0.67));
        }
        "component" => {
            for (cx, cy) in [
                (0.50_f32, 0.26_f32),
                (0.74, 0.50),
                (0.50, 0.74),
                (0.26, 0.50),
            ] {
                let r = 0.13;
                p.move_to(pt(cx, cy - r));
                p.line_to(pt(cx + r, cy));
                p.line_to(pt(cx, cy + r));
                p.line_to(pt(cx - r, cy));
                p.close();
            }
        }
        "token" | "theme" | "tokens" => {
            let r = 0.28;
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let c = pt(0.50 + r * a.cos(), 0.50 + r * a.sin());
                if i == 0 {
                    p.move_to(c);
                } else {
                    p.line_to(c);
                }
            }
            p.close();
            p.move_to(pt(0.50, 0.36));
            p.line_to(pt(0.64, 0.50));
            p.line_to(pt(0.50, 0.64));
            p.line_to(pt(0.36, 0.50));
            p.close();
        }
        "asset" => {
            p.move_to(pt(0.20, 0.24));
            p.line_to(pt(0.80, 0.24));
            p.line_to(pt(0.80, 0.76));
            p.line_to(pt(0.20, 0.76));
            p.close();
            p.move_to(pt(0.24, 0.70));
            p.line_to(pt(0.44, 0.46));
            p.line_to(pt(0.58, 0.60));
            p.line_to(pt(0.68, 0.50));
            p.line_to(pt(0.76, 0.70));
        }
        "skill" | "documentation" => {
            p.move_to(pt(0.26, 0.20));
            p.line_to(pt(0.60, 0.20));
            p.line_to(pt(0.74, 0.34));
            p.line_to(pt(0.74, 0.80));
            p.line_to(pt(0.26, 0.80));
            p.close();
            p.move_to(pt(0.36, 0.46));
            p.line_to(pt(0.64, 0.46));
            p.move_to(pt(0.36, 0.58));
            p.line_to(pt(0.64, 0.58));
            p.move_to(pt(0.36, 0.70));
            p.line_to(pt(0.54, 0.70));
        }
        "endpoint" => {
            p.move_to(pt(0.22, 0.50));
            p.line_to(pt(0.44, 0.50));
            p.move_to(pt(0.56, 0.50));
            p.line_to(pt(0.78, 0.50));
            p.move_to(pt(0.44, 0.32));
            p.line_to(pt(0.56, 0.32));
            p.line_to(pt(0.56, 0.68));
            p.line_to(pt(0.44, 0.68));
            p.close();
        }
        "model" => {
            p.move_to(pt(0.24, 0.28));
            p.line_to(pt(0.76, 0.28));
            p.line_to(pt(0.76, 0.72));
            p.line_to(pt(0.24, 0.72));
            p.close();
            p.move_to(pt(0.24, 0.43));
            p.line_to(pt(0.76, 0.43));
            p.move_to(pt(0.24, 0.58));
            p.line_to(pt(0.76, 0.58));
        }
        _ => {
            p.move_to(pt(0.50, 0.20));
            p.line_to(pt(0.78, 0.36));
            p.line_to(pt(0.78, 0.64));
            p.line_to(pt(0.50, 0.80));
            p.line_to(pt(0.22, 0.64));
            p.line_to(pt(0.22, 0.36));
            p.close();
        }
    }

    if let Ok(built) = p.build() {
        window.paint_path(built, color);
    }
}

fn kind_badge_label(kind: &str, is_entry: bool, is_overlay: bool) -> &'static str {
    if is_entry {
        "ENTRY"
    } else if is_overlay {
        "OVERLAY"
    } else {
        match kind {
            "page" => "PAGE",
            "component" => "COMPONENT",
            "token" | "theme" | "tokens" => "DESIGN",
            "asset" => "ASSET",
            "data" => "DATA",
            "relationship" => "LINK",
            "endpoint" => "ENDPOINT",
            "model" => "MODEL",
            "requirement" => "REQ",
            "state" => "STATE",
            "skill" => "SKILL",
            "documentation" => "DOC",
            _ => "RESOURCE",
        }
    }
}

use crate::ui::background::paint_dot_grid;

/// Renders the Atlas board in one GPUI canvas element:
/// 1. Background + dot grid
/// 2. Frames
/// 3. Wires (navigation, overlay, conditional, relationship) + labels
/// 4. Cards (culled to visible viewport + overscan) with titles, routes, badges & rows
/// 5. Selection + transient marquee / link-preview overlays
pub fn render_board_canvas(
    scene: Arc<BoardScene>,
    viewport: Viewport,
    selected: Arc<HashSet<String>>,
    hovered_identity: Option<String>,
    drop_target_identity: Option<String>,
    gesture: ActiveGesture,
    show_minimap: bool,
    page_display_mode: PageDisplayMode,
    viewport_mode: TraceViewportMode,
    focus_subgraph: bool,
    minimap_layout: Arc<Mutex<Option<MinimapLayout>>>,
    offscreen_chips: Arc<Mutex<Vec<OffscreenEdgeChip>>>,
    canvas_origin: Arc<Mutex<(f32, f32)>>,
    theme: GraphiteTheme,
) -> AnyElement {
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds: Bounds<Pixels>, _state, window, cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            if let Ok(mut origin) = canvas_origin.lock() {
                *origin = (ox, oy);
            }
            let vw = f32::from(bounds.size.width);
            let vh = f32::from(bounds.size.height);
            let z = viewport.zoom;
            let base_font = window.text_style().font();
            let mut display_font = base_font.clone();
            display_font.family = display_font_family();
            let mut mono_font = base_font.clone();
            mono_font.family = mono_font_family();

            let to_win = |bx: f32, by: f32| {
                let (sx, sy) = viewport.board_to_screen(bx, by);
                gpui::point(px(ox + sx), px(oy + sy))
            };

            // 1. Background + tiled dot grid
            paint_dot_grid(
                bounds,
                theme.bg_canvas,
                viewport.pan_x,
                viewport.pan_y,
                z,
                window,
            );

            let vis = viewport.visible_board_rect(vw, vh, 160.0);

            // 2. Frames
            for frame in &scene.frames {
                if !frame.rect.intersects(&vis) {
                    continue;
                }
                let p0 = to_win(frame.rect.x, frame.rect.y);
                let fw = frame.rect.width * z;
                let header_h = (FRAME_HEADER_HEIGHT * z).max(12.0);
                let fh = if frame.collapsed {
                    header_h
                } else {
                    frame.rect.height * z
                };
                let fbounds = Bounds {
                    origin: p0,
                    size: size(px(fw), px(fh)),
                };
                window.paint_quad(quad(
                    fbounds,
                    Corners::all(px((6.0 * z).max(3.0))),
                    hsla(0.0, 0.0, 0.08, 0.68),
                    Edges::all(px(1.0)),
                    theme.border_strong,
                    BorderStyle::Solid,
                ));
                let header_bounds = Bounds {
                    origin: p0,
                    size: size(px(fw), px(header_h)),
                };
                window.paint_quad(gpui::fill(header_bounds, hsla(0.0, 0.0, 0.11, 0.85)));
                let (kind, icon_path) = if frame.collapsed {
                    (IconKind::ChevronRight, "lucide/chevron-right")
                } else {
                    (IconKind::ChevronDown, "lucide/chevron-down")
                };
                let icon_size = px(12.0 * z);
                let icon_bounds = Bounds {
                    origin: p0 + gpui::point(px(11.0 * z), px(9.0 * z)),
                    size: size(icon_size, icon_size),
                };
                if let Err(error) = window.paint_svg(
                    icon_bounds,
                    icon_path.into(),
                    Some(lucide_svg(kind).as_bytes()),
                    gpui::TransformationMatrix::unit(),
                    theme.text_secondary,
                    cx,
                ) {
                    log::debug!("Could not paint frame disclosure icon: {error}");
                }
                paint_canvas_text(
                    &frame.label,
                    p0 + gpui::point(px(27.0 * z), px(8.0 * z)),
                    11.5 * z,
                    theme.text_secondary,
                    FontWeight::SEMIBOLD,
                    &base_font,
                    36,
                    window,
                    cx,
                );
            }

            let marquee_candidates: HashSet<String> = gesture
                .marquee_rect()
                .map(|rect| scene.cards_in_marquee(rect))
                .unwrap_or_default();
            let effective_selected: HashSet<String> = if marquee_candidates.is_empty() {
                (*selected).clone()
            } else {
                let mut merged = (*selected).clone();
                merged.extend(marquee_candidates.iter().cloned());
                merged
            };

            let spotlight_active = hovered_identity.is_some() || !effective_selected.is_empty();
            let mut spotlight_neighbors = HashSet::new();
            if let Some(hovered) = hovered_identity.as_deref() {
                for wire in &scene.wires {
                    if wire.from_identity == hovered {
                        spotlight_neighbors.insert(wire.to_identity.as_str());
                    } else if wire.to_identity == hovered {
                        spotlight_neighbors.insert(wire.from_identity.as_str());
                    }
                }
            } else if !effective_selected.is_empty() {
                for wire in &scene.wires {
                    if effective_selected.contains(&wire.from_identity) {
                        spotlight_neighbors.insert(wire.to_identity.as_str());
                    }
                    if effective_selected.contains(&wire.to_identity) {
                        spotlight_neighbors.insert(wire.from_identity.as_str());
                    }
                }
            }
            let mut focus_neighbors = HashSet::new();
            if focus_subgraph && !effective_selected.is_empty() {
                for wire in &scene.wires {
                    if effective_selected.contains(&wire.from_identity) {
                        focus_neighbors.insert(wire.to_identity.as_str());
                    }
                    if effective_selected.contains(&wire.to_identity) {
                        focus_neighbors.insert(wire.from_identity.as_str());
                    }
                }
            }

            // 3. Wires (paint dimmed background wires first, then spotlighted wires on top)
            let mut spotlighted_ports: HashSet<(&str, WireKind)> = HashSet::new();
            for pass_spotlight in [false, true] {
                for wire in &scene.wires {
                    let wrect = wire.geometry.bounding_rect(24.0);
                    if !wrect.intersects(&vis) {
                        continue;
                    }
                    let Some((wire_color, is_spotlight)) = wire_style(
                        wire,
                        &effective_selected,
                        hovered_identity.as_deref(),
                        focus_subgraph,
                        &theme,
                    ) else {
                        continue;
                    };
                    if is_spotlight != pass_spotlight {
                        continue;
                    }
                    if is_spotlight {
                        spotlighted_ports.insert((wire.from_identity.as_str(), wire.wire_kind));
                        spotlighted_ports.insert((wire.to_identity.as_str(), wire.wire_kind));
                    }
                    let screen_pts: Vec<(f32, f32)> = wire
                        .geometry
                        .waypoints
                        .iter()
                        .map(|&(x, y)| {
                            let pt = to_win(x, y);
                            (f32::from(pt.x), f32::from(pt.y))
                        })
                        .collect();
                    let rounded = sample_rounded_polyline(&screen_pts, (10.0 * z).max(3.0));
                    let stroke_w = if is_spotlight { 2.2 } else { 1.4 };
                    paint_polyline_stroke(
                        &rounded,
                        stroke_w,
                        wire_pattern(wire),
                        z,
                        wire_color,
                        window,
                    );

                    if z >= 0.55
                        && is_spotlight
                        && let Some(label) = &wire.label
                    {
                        let (mid_x, mid_y) = wire.geometry.midpoint();
                        let mid = to_win(mid_x, mid_y);
                        let pill_w = ((label.chars().count().min(20) as f32) * 6.5 + 14.0) * z;
                        let pill_h = 18.0 * z;
                        let pill_origin = gpui::point(
                            px(f32::from(mid.x) - pill_w * 0.5),
                            px(f32::from(mid.y) - pill_h * 0.5),
                        );
                        window.paint_quad(quad(
                            Bounds {
                                origin: pill_origin,
                                size: size(px(pill_w), px(pill_h)),
                            },
                            Corners::all(px(4.0 * z)),
                            theme.bg_elevated,
                            Edges::all(px(1.0)),
                            wire_color,
                            BorderStyle::Solid,
                        ));
                        paint_canvas_text(
                            label,
                            gpui::point(
                                px(f32::from(pill_origin.x) + 7.0 * z),
                                px(f32::from(pill_origin.y) + 3.0 * z),
                            ),
                            10.0 * z,
                            theme.text_secondary,
                            FontWeight::MEDIUM,
                            &base_font,
                            20,
                            window,
                            cx,
                        );
                    }
                }
            }

            // 4. Cards (culled via BoardScene::visible_cards)
            let tier = semantic_zoom_tier(z, CARD_WIDTH_STANDARD);
            for card in scene.visible_cards(&viewport, vw, vh) {
                let origin = to_win(card.x, card.y);
                let cx0 = f32::from(origin.x);
                let cy0 = f32::from(origin.y);
                let cw = card.width * z;
                let ch = card.height * z;
                let cbounds = Bounds {
                    origin,
                    size: size(px(cw), px(ch)),
                };
                let is_marquee_hit = marquee_candidates.contains(&card.identity);
                let is_sel = effective_selected.contains(&card.identity);
                let is_hovered = hovered_identity.as_deref() == Some(card.identity.as_str());
                let is_drop_target =
                    drop_target_identity.as_deref() == Some(card.identity.as_str());
                let is_spotlight_member = if hovered_identity.is_some() {
                    is_hovered || spotlight_neighbors.contains(card.identity.as_str())
                } else {
                    is_sel || spotlight_neighbors.contains(card.identity.as_str())
                };
                let in_focus = !focus_subgraph
                    || effective_selected.is_empty()
                    || is_sel
                    || focus_neighbors.contains(card.identity.as_str());
                let is_entry = card.page_flow.as_ref().is_some_and(|p| p.is_entry);
                let is_overlay = card.page_flow.as_ref().is_some_and(|p| p.is_overlay);

                let kind_accent = kind_accent_color(&card.kind, &theme);

                let bg = if !in_focus {
                    hsla(0.0, 0.0, 0.05, 0.45)
                } else if is_sel || is_drop_target {
                    theme.bg_elevated
                } else {
                    theme.bg_surface
                };
                let border = if !in_focus {
                    hsla(0.0, 0.0, 0.2, 0.35)
                } else if is_drop_target || is_sel {
                    theme.accent
                } else if is_hovered {
                    theme.border_strong
                } else if card.stale {
                    theme.status_warning
                } else if is_entry {
                    theme.accent.opacity(0.85)
                } else {
                    theme.border_subtle
                };
                let is_mobile_page =
                    card.kind == "page" && viewport_mode == TraceViewportMode::Mobile;
                let border_w = if is_drop_target {
                    2.5
                } else if is_sel || is_hovered {
                    2.0
                } else if is_mobile_page {
                    1.5
                } else {
                    1.0
                };
                let radius = if is_mobile_page {
                    (16.0 * z).max(4.0)
                } else {
                    (6.0 * z).max(3.0)
                };

                window.paint_quad(quad(
                    cbounds,
                    Corners::all(px(radius)),
                    bg,
                    Edges::all(px(border_w)),
                    border,
                    BorderStyle::Solid,
                ));
                if is_marquee_hit {
                    window.paint_quad(quad(
                        cbounds,
                        Corners::all(px(radius)),
                        theme.accent.opacity(0.10),
                        Edges::all(px(0.0)),
                        gpui::transparent_black(),
                        BorderStyle::Solid,
                    ));
                }

                if card.kind == "page" {
                    let chrome_offset = if is_mobile_page { 14.0 } else { 14.0 };
                    if is_mobile_page {
                        // Subtle top speaker/notch pill
                        let notch_w = 42.0 * z;
                        let notch_h = (4.0 * z).max(2.0);
                        window.paint_quad(quad(
                            Bounds {
                                origin: gpui::point(
                                    px(cx0 + (cw - notch_w) * 0.5),
                                    px(cy0 + 6.0 * z),
                                ),
                                size: size(px(notch_w), px(notch_h)),
                            },
                            Corners::all(px(notch_h * 0.5)),
                            theme.border_strong.opacity(0.65),
                            Edges::all(px(0.0)),
                            gpui::transparent_black(),
                            BorderStyle::Solid,
                        ));
                        // Subtle bottom home-indicator pill
                        let home_w = 48.0 * z;
                        let home_h = (3.0 * z).max(1.5);
                        window.paint_quad(quad(
                            Bounds {
                                origin: gpui::point(
                                    px(cx0 + (cw - home_w) * 0.5),
                                    px(cy0 + ch - 7.0 * z),
                                ),
                                size: size(px(home_w), px(home_h)),
                            },
                            Corners::all(px(home_h * 0.5)),
                            theme.border_strong.opacity(0.55),
                            Edges::all(px(0.0)),
                            gpui::transparent_black(),
                            BorderStyle::Solid,
                        ));
                    } else {
                        // Subtle desktop browser top strip with window dots
                        let bar_h = 16.0 * z;
                        window.paint_quad(quad(
                            Bounds {
                                origin,
                                size: size(px(cw), px(bar_h)),
                            },
                            Corners {
                                top_left: px(radius),
                                top_right: px(radius),
                                bottom_left: px(0.0),
                                bottom_right: px(0.0),
                            },
                            theme.bg_subtle.opacity(0.75),
                            Edges::all(px(0.0)),
                            gpui::transparent_black(),
                            BorderStyle::Solid,
                        ));
                        let dot_r = (2.4 * z).max(1.2);
                        for idx in 0..3 {
                            let dx = cx0 + (10.0 + (idx as f32) * 8.0) * z;
                            let dy = cy0 + bar_h * 0.5 - dot_r;
                            window.paint_quad(quad(
                                Bounds {
                                    origin: gpui::point(px(dx), px(dy)),
                                    size: size(px(dot_r * 2.0), px(dot_r * 2.0)),
                                },
                                Corners::all(px(dot_r)),
                                theme.border_strong.opacity(0.65),
                                Edges::all(px(0.0)),
                                gpui::transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                    }

                    let is_state_page = card
                        .page_flow
                        .as_ref()
                        .is_some_and(|p| p.state_of_page.is_some());
                    let special_badge = card.page_flow.as_ref().and_then(|p| {
                        crate::atlas::page_editor::page_presentation_badge(&p.presentation)
                    });
                    if is_entry || is_overlay || is_state_page || special_badge.is_some() {
                        let badge_label = if is_state_page {
                            "STATE"
                        } else if let Some(badge) = special_badge {
                            badge
                        } else {
                            kind_badge_label(&card.kind, is_entry, is_overlay)
                        };
                        paint_canvas_text(
                            badge_label,
                            gpui::point(
                                px(cx0 + cw - 58.0 * z),
                                px(cy0 + (if is_mobile_page { 14.0 } else { 3.0 }) * z),
                            ),
                            9.0 * z,
                            theme.accent_hover,
                            FontWeight::SEMIBOLD,
                            &mono_font,
                            10,
                            window,
                            cx,
                        );
                    }

                    // Icon tile
                    let tile_size = 28.0 * z;
                    let tile_origin =
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + (22.0 + chrome_offset) * z));
                    window.paint_quad(quad(
                        Bounds {
                            origin: tile_origin,
                            size: size(px(tile_size), px(tile_size)),
                        },
                        Corners::all(px((4.0 * z).max(2.0))),
                        theme.bg_subtle,
                        Edges::all(px(1.0)),
                        kind_accent,
                        BorderStyle::Solid,
                    ));
                    paint_node_icon("page", tile_origin, tile_size, z, kind_accent, window);

                    // Title & route
                    paint_canvas_text(
                        &card.title,
                        gpui::point(px(cx0 + 50.0 * z), px(cy0 + (21.0 + chrome_offset) * z)),
                        13.0 * z,
                        theme.text_primary,
                        FontWeight::SEMIBOLD,
                        &display_font,
                        if is_mobile_page { 16 } else { 24 },
                        window,
                        cx,
                    );
                    paint_canvas_text(
                        &card.subtitle,
                        gpui::point(px(cx0 + 50.0 * z), px(cy0 + (38.0 + chrome_offset) * z)),
                        11.0 * z,
                        theme.text_muted,
                        FontWeight::NORMAL,
                        &mono_font,
                        if is_mobile_page { 18 } else { 28 },
                        window,
                        cx,
                    );

                    // Divider + Body rows (hidden in Compact mode)
                    if page_display_mode != PageDisplayMode::Compact {
                        window.paint_quad(gpui::fill(
                            Bounds {
                                origin: gpui::point(
                                    px(cx0 + 14.0 * z),
                                    px(cy0 + (58.0 + chrome_offset) * z),
                                ),
                                size: size(px((cw - 28.0 * z).max(0.0)), px(1.0)),
                            },
                            theme.border_subtle,
                        ));
                    }

                    // Body rows
                    if page_display_mode != PageDisplayMode::Compact
                        && let Some(pf) = &card.page_flow
                    {
                        if tier == SemanticZoomTier::Overview {
                            paint_canvas_text(
                                &format!("{} elements", pf.rows.len()),
                                gpui::point(
                                    px(cx0 + 14.0 * z),
                                    px(cy0 + (68.0 + chrome_offset) * z),
                                ),
                                11.0 * z,
                                theme.text_muted,
                                FontWeight::NORMAL,
                                &base_font,
                                24,
                                window,
                                cx,
                            );
                        } else {
                            let mut ry = card.y + 66.0 + chrome_offset;
                            for row in pf.rows.iter().take(8) {
                                let indent = (row.depth.min(4) as f32) * 10.0;
                                let row_origin = to_win(card.x + 12.0 + indent, ry);
                                let has_nav = row.nav_target.is_some();
                                let prefix = if row.component_ref.is_some() {
                                    "<> "
                                } else if has_nav {
                                    "-> "
                                } else {
                                    "- "
                                };
                                let row_text = format!("{prefix}{}", row.label);
                                paint_canvas_text(
                                    &row_text,
                                    gpui::point(
                                        px(f32::from(row_origin.x) + 7.0 * z),
                                        px(f32::from(row_origin.y) + 4.0 * z),
                                    ),
                                    10.5 * z,
                                    theme.text_secondary,
                                    FontWeight::NORMAL,
                                    &base_font,
                                    if is_mobile_page { 20 } else { 28 },
                                    window,
                                    cx,
                                );
                                ry += 25.0;
                            }
                        }
                    }
                } else if card.kind == "component" {
                    // Left component accent bar
                    window.paint_quad(quad(
                        Bounds {
                            origin,
                            size: size(px((4.0 * z).max(2.0)), px(ch)),
                        },
                        Corners {
                            top_left: px(radius),
                            top_right: px(0.0),
                            bottom_left: px(radius),
                            bottom_right: px(0.0),
                        },
                        kind_accent,
                        Edges::all(px(0.0)),
                        kind_accent,
                        BorderStyle::Solid,
                    ));

                    // Icon tile
                    let tile_size = 28.0 * z;
                    let tile_origin = gpui::point(px(cx0 + 14.0 * z), px(cy0 + 22.0 * z));
                    window.paint_quad(quad(
                        Bounds {
                            origin: tile_origin,
                            size: size(px(tile_size), px(tile_size)),
                        },
                        Corners::all(px((4.0 * z).max(2.0))),
                        theme.bg_subtle,
                        Edges::all(px(1.0)),
                        kind_accent,
                        BorderStyle::Solid,
                    ));
                    paint_node_icon("component", tile_origin, tile_size, z, kind_accent, window);

                    paint_canvas_text(
                        "COMPONENT",
                        gpui::point(px(cx0 + cw - 72.0 * z), px(cy0 + 10.0 * z)),
                        8.5 * z,
                        kind_accent,
                        FontWeight::SEMIBOLD,
                        &mono_font,
                        12,
                        window,
                        cx,
                    );

                    paint_canvas_text(
                        &card.title,
                        gpui::point(px(cx0 + 50.0 * z), px(cy0 + 21.0 * z)),
                        13.0 * z,
                        theme.text_primary,
                        FontWeight::SEMIBOLD,
                        &display_font,
                        22,
                        window,
                        cx,
                    );
                    paint_canvas_text(
                        &card.subtitle,
                        gpui::point(px(cx0 + 50.0 * z), px(cy0 + 38.0 * z)),
                        11.0 * z,
                        theme.text_muted,
                        FontWeight::NORMAL,
                        &base_font,
                        24,
                        window,
                        cx,
                    );
                } else if let Some(preview) =
                    card.design_preview.as_deref().filter(|p| p.is_color_token)
                {
                    // Full-size square color token swatch with a dark gap inside the selection ring
                    let swatch_color: Hsla = preview
                        .colors
                        .first()
                        .map(|(_, rgb)| gpui::rgb(*rgb).into())
                        .unwrap_or(theme.accent);
                    let inset = if is_sel { (5.0 * z).max(3.0) } else { 0.0 };
                    let inner_bounds = Bounds {
                        origin: gpui::point(px(cx0 + inset), px(cy0 + inset)),
                        size: size(
                            px((cw - inset * 2.0).max(8.0)),
                            px((ch - inset * 2.0).max(8.0)),
                        ),
                    };
                    let inner_radius = (radius - inset * 0.4).max(2.0);
                    if is_sel {
                        window.paint_quad(quad(
                            cbounds,
                            Corners::all(px(radius)),
                            theme.bg_canvas,
                            Edges::all(px(border_w)),
                            border,
                            BorderStyle::Solid,
                        ));
                    }
                    window.paint_quad(quad(
                        inner_bounds,
                        Corners::all(px(inner_radius)),
                        swatch_color,
                        Edges::all(px(if is_sel { 1.0 } else { border_w })),
                        if is_sel { theme.border_subtle } else { border },
                        BorderStyle::Solid,
                    ));
                    let inner_x = cx0 + inset;
                    let inner_y = cy0 + inset;
                    let inner_w = (cw - inset * 2.0).max(8.0);
                    let inner_h = (ch - inset * 2.0).max(8.0);
                    let footer_h = (44.0 * z).min(inner_h * 0.45);
                    window.paint_quad(quad(
                        Bounds {
                            origin: gpui::point(px(inner_x), px(inner_y + inner_h - footer_h)),
                            size: size(px(inner_w), px(footer_h)),
                        },
                        Corners {
                            top_left: px(0.0),
                            top_right: px(0.0),
                            bottom_left: px(inner_radius),
                            bottom_right: px(inner_radius),
                        },
                        hsla(0.0, 0.0, 0.04, 0.62),
                        Edges::all(px(0.0)),
                        gpui::transparent_black(),
                        BorderStyle::Solid,
                    ));
                    paint_canvas_text(
                        &card.title,
                        gpui::point(
                            px(inner_x + 12.0 * z),
                            px(inner_y + inner_h - footer_h + 7.0 * z),
                        ),
                        12.0 * z,
                        hsla(0.0, 0.0, 0.98, 1.0),
                        FontWeight::SEMIBOLD,
                        &display_font,
                        20,
                        window,
                        cx,
                    );
                    if let Some(hex) = &preview.color_hex {
                        paint_canvas_text(
                            hex,
                            gpui::point(
                                px(inner_x + 12.0 * z),
                                px(inner_y + inner_h - footer_h + 23.0 * z),
                            ),
                            10.0 * z,
                            hsla(0.0, 0.0, 0.85, 0.9),
                            FontWeight::NORMAL,
                            &mono_font,
                            16,
                            window,
                            cx,
                        );
                    }
                } else if let Some(preview) = card
                    .design_preview
                    .as_deref()
                    .filter(|p| p.is_typography_token)
                {
                    // Live typography specimen card rendered in all weights & styles
                    let family_name = preview.font_family.as_deref().unwrap_or("Inter");
                    let mut specimen_font = base_font.clone();
                    specimen_font.family = SharedString::from(family_name.to_string());
                    let mut italic_font = specimen_font.clone();
                    italic_font.style = gpui::FontStyle::Italic;

                    paint_canvas_text(
                        &card.title,
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + 12.0 * z)),
                        11.0 * z,
                        theme.text_muted,
                        FontWeight::MEDIUM,
                        &base_font,
                        28,
                        window,
                        cx,
                    );
                    paint_canvas_text(
                        family_name,
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + 28.0 * z)),
                        15.0 * z,
                        theme.text_primary,
                        FontWeight::SEMIBOLD,
                        &specimen_font,
                        28,
                        window,
                        cx,
                    );
                    paint_canvas_text(
                        "Aa Bb Cc 123",
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + 50.0 * z)),
                        26.0 * z,
                        theme.text_primary,
                        FontWeight::BOLD,
                        &specimen_font,
                        18,
                        window,
                        cx,
                    );
                    if page_display_mode != PageDisplayMode::Compact {
                        window.paint_quad(gpui::fill(
                            Bounds {
                                origin: gpui::point(px(cx0 + 14.0 * z), px(cy0 + 86.0 * z)),
                                size: size(px((cw - 28.0 * z).max(0.0)), px(1.0)),
                            },
                            theme.border_subtle,
                        ));
                        let weights: [(&str, FontWeight); 7] = [
                            ("100 Thin", FontWeight::THIN),
                            ("300 Light", FontWeight::LIGHT),
                            ("400 Regular", FontWeight::NORMAL),
                            ("500 Medium", FontWeight::MEDIUM),
                            ("600 SemiBold", FontWeight::SEMIBOLD),
                            ("700 Bold", FontWeight::BOLD),
                            ("800 ExtraBold", FontWeight::EXTRA_BOLD),
                        ];
                        for (idx, (wlabel, weight)) in weights.iter().enumerate() {
                            let y = cy0 + (96.0 + (idx as f32) * 23.0) * z;
                            paint_canvas_text(
                                wlabel,
                                gpui::point(px(cx0 + 14.0 * z), px(y + 1.0 * z)),
                                9.0 * z,
                                theme.text_muted,
                                FontWeight::NORMAL,
                                &mono_font,
                                14,
                                window,
                                cx,
                            );
                            paint_canvas_text(
                                "The quick brown fox jumps",
                                gpui::point(px(cx0 + 104.0 * z), px(y)),
                                11.5 * z,
                                theme.text_primary,
                                *weight,
                                &specimen_font,
                                28,
                                window,
                                cx,
                            );
                        }
                        let italic_y = cy0 + (96.0 + 7.0 * 23.0) * z;
                        paint_canvas_text(
                            "Italic",
                            gpui::point(px(cx0 + 14.0 * z), px(italic_y + 1.0 * z)),
                            9.0 * z,
                            theme.text_muted,
                            FontWeight::NORMAL,
                            &mono_font,
                            14,
                            window,
                            cx,
                        );
                        paint_canvas_text(
                            "The quick brown fox jumps",
                            gpui::point(px(cx0 + 104.0 * z), px(italic_y)),
                            11.5 * z,
                            theme.text_secondary,
                            FontWeight::NORMAL,
                            &italic_font,
                            28,
                            window,
                            cx,
                        );
                    }
                } else {
                    // Other resource families.
                    let header_h = (32.0 * z).max(8.0);
                    window.paint_quad(quad(
                        Bounds {
                            origin,
                            size: size(px(cw), px(header_h)),
                        },
                        Corners {
                            top_left: px(radius),
                            top_right: px(radius),
                            bottom_left: px(0.0),
                            bottom_right: px(0.0),
                        },
                        theme.bg_elevated,
                        Edges::all(px(0.0)),
                        theme.border_subtle,
                        BorderStyle::Solid,
                    ));

                    // Left kind accent bar
                    window.paint_quad(quad(
                        Bounds {
                            origin,
                            size: size(px((4.0 * z).max(2.0)), px(ch)),
                        },
                        Corners {
                            top_left: px(radius),
                            top_right: px(0.0),
                            bottom_left: px(radius),
                            bottom_right: px(0.0),
                        },
                        kind_accent,
                        Edges::all(px(0.0)),
                        kind_accent,
                        BorderStyle::Solid,
                    ));

                    let icon_size = 16.0 * z;
                    paint_node_icon(
                        &card.kind,
                        gpui::point(px(cx0 + 12.0 * z), px(cy0 + 8.0 * z)),
                        icon_size,
                        z,
                        kind_accent,
                        window,
                    );
                    let badge = kind_badge_label(&card.kind, false, false);
                    paint_canvas_text(
                        badge,
                        gpui::point(px(cx0 + 32.0 * z), px(cy0 + 9.0 * z)),
                        9.5 * z,
                        kind_accent,
                        FontWeight::SEMIBOLD,
                        &mono_font,
                        14,
                        window,
                        cx,
                    );
                    if card.read_only {
                        paint_canvas_text(
                            "READ-ONLY",
                            gpui::point(px(cx0 + cw - 72.0 * z), px(cy0 + 9.0 * z)),
                            8.5 * z,
                            theme.text_muted,
                            FontWeight::MEDIUM,
                            &base_font,
                            10,
                            window,
                            cx,
                        );
                    }

                    paint_canvas_text(
                        &card.title,
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + 44.0 * z)),
                        13.5 * z,
                        theme.text_primary,
                        FontWeight::SEMIBOLD,
                        &base_font,
                        28,
                        window,
                        cx,
                    );
                    paint_canvas_text(
                        &card.subtitle,
                        gpui::point(px(cx0 + 14.0 * z), px(cy0 + 64.0 * z)),
                        11.0 * z,
                        theme.text_muted,
                        FontWeight::NORMAL,
                        &base_font,
                        32,
                        window,
                        cx,
                    );

                    // Kind-specific preview strip (hidden in Compact mode)
                    if page_display_mode == PageDisplayMode::Compact {
                        // Compact cards show only header + title + subtitle
                    } else if matches!(
                        card.kind.as_str(),
                        "token" | "tokenCollection" | "theme" | "tokens"
                    ) {
                        let preview = card.design_preview.as_deref();
                        let swatch_radius = preview
                            .and_then(|p| p.corner_radius)
                            .map(|r| (r.min(10.0) * z).max(2.0))
                            .unwrap_or_else(|| (4.0 * z).max(2.0));
                        let swatches: Vec<Hsla> = preview
                            .filter(|p| !p.colors.is_empty())
                            .map(|p| {
                                p.colors
                                    .iter()
                                    .take(6)
                                    .map(|(_, rgb)| gpui::rgb(*rgb).into())
                                    .collect()
                            })
                            .unwrap_or_else(|| {
                                vec![
                                    theme.accent,
                                    theme.text_secondary,
                                    theme.text_muted,
                                    theme.border_strong,
                                    theme.bg_elevated,
                                ]
                            });
                        for (i, swatch) in swatches.iter().enumerate() {
                            let sx = cx0 + (14.0 + (i as f32) * 26.0) * z;
                            let sy = cy0 + 88.0 * z;
                            window.paint_quad(quad(
                                Bounds {
                                    origin: gpui::point(px(sx), px(sy)),
                                    size: size(px(20.0 * z), px(20.0 * z)),
                                },
                                Corners::all(px(swatch_radius)),
                                *swatch,
                                Edges::all(px(1.0)),
                                theme.border_subtle,
                                BorderStyle::Solid,
                            ));
                        }
                        if let Some(preview) = preview {
                            let mut meta_x = cx0 + 14.0 * z;
                            let meta_y = cy0 + 118.0 * z;
                            if let Some(font) = &preview.font_family {
                                let label = format!("Aa · {font}");
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: gpui::point(px(meta_x), px(meta_y)),
                                        size: size(px(116.0 * z), px(24.0 * z)),
                                    },
                                    Corners::all(px((4.0 * z).max(2.0))),
                                    theme.bg_subtle,
                                    Edges::all(px(1.0)),
                                    theme.border_subtle,
                                    BorderStyle::Solid,
                                ));
                                paint_canvas_text(
                                    &label,
                                    gpui::point(px(meta_x + 7.0 * z), px(meta_y + 5.0 * z)),
                                    9.5 * z,
                                    theme.text_primary,
                                    FontWeight::MEDIUM,
                                    &base_font,
                                    16,
                                    window,
                                    cx,
                                );
                                meta_x += 122.0 * z;
                            }
                            if let Some(radius) = preview.corner_radius {
                                let r_preview = (radius.min(8.0) * z).max(1.5);
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: gpui::point(px(meta_x), px(meta_y)),
                                        size: size(px(62.0 * z), px(24.0 * z)),
                                    },
                                    Corners::all(px((4.0 * z).max(2.0))),
                                    theme.bg_subtle,
                                    Edges::all(px(1.0)),
                                    theme.border_subtle,
                                    BorderStyle::Solid,
                                ));
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: gpui::point(
                                            px(meta_x + 6.0 * z),
                                            px(meta_y + 5.0 * z),
                                        ),
                                        size: size(px(12.0 * z), px(12.0 * z)),
                                    },
                                    Corners::all(px(r_preview)),
                                    theme.bg_elevated,
                                    Edges::all(px(1.0)),
                                    kind_accent,
                                    BorderStyle::Solid,
                                ));
                                paint_canvas_text(
                                    &format!("{radius:.0}px"),
                                    gpui::point(px(meta_x + 22.0 * z), px(meta_y + 5.0 * z)),
                                    9.5 * z,
                                    theme.text_secondary,
                                    FontWeight::NORMAL,
                                    &mono_font,
                                    8,
                                    window,
                                    cx,
                                );
                            }
                        }
                    } else if card.kind == "asset" {
                        window.paint_quad(quad(
                            Bounds {
                                origin: gpui::point(px(cx0 + 14.0 * z), px(cy0 + 86.0 * z)),
                                size: size(px((cw - 28.0 * z).max(20.0)), px(28.0 * z)),
                            },
                            Corners::all(px((6.0 * z).max(2.0))),
                            theme.bg_subtle,
                            Edges::all(px(1.0)),
                            theme.border_subtle,
                            BorderStyle::Solid,
                        ));
                        paint_canvas_text(
                            &format!("Asset · {}", card.identity),
                            gpui::point(px(cx0 + 22.0 * z), px(cy0 + 93.0 * z)),
                            10.0 * z,
                            theme.text_secondary,
                            FontWeight::NORMAL,
                            &base_font,
                            30,
                            window,
                            cx,
                        );
                    } else if card.kind == "skill" {
                        window.paint_quad(quad(
                            Bounds {
                                origin: gpui::point(px(cx0 + 14.0 * z), px(cy0 + 86.0 * z)),
                                size: size(px((cw - 28.0 * z).max(20.0)), px(28.0 * z)),
                            },
                            Corners::all(px((6.0 * z).max(2.0))),
                            theme.bg_subtle,
                            Edges::all(px(1.0)),
                            theme.border_subtle,
                            BorderStyle::Solid,
                        ));
                        paint_canvas_text(
                            "Double-click to open in Ink",
                            gpui::point(px(cx0 + 22.0 * z), px(cy0 + 93.0 * z)),
                            10.0 * z,
                            theme.text_secondary,
                            FontWeight::NORMAL,
                            &base_font,
                            30,
                            window,
                            cx,
                        );
                    }
                }

                // Stale badge dot
                if card.stale {
                    let sr = (4.5 * z).max(2.5);
                    window.paint_quad(quad(
                        Bounds {
                            origin: gpui::point(
                                px(cx0 + cw - 14.0 * z - sr),
                                px(cy0 + 24.0 * z - sr),
                            ),
                            size: size(px(sr * 2.0), px(sr * 2.0)),
                        },
                        Corners::all(px(sr)),
                        theme.status_warning,
                        Edges::all(px(0.0)),
                        theme.status_warning,
                        BorderStyle::Solid,
                    ));
                }
                let is_design_card = matches!(
                    card.kind.as_str(),
                    "token" | "theme" | "tokens" | "tokenCollection"
                );
                if spotlight_active && !is_spotlight_member && !is_drop_target && !is_design_card {
                    window.paint_quad(quad(
                        cbounds,
                        Corners::all(px(radius)),
                        hsla(0.0, 0.0, 0.0, 0.52),
                        Edges::all(px(0.0)),
                        hsla(0.0, 0.0, 0.0, 0.0),
                        BorderStyle::Solid,
                    ));
                }
            }

            // 5. Consolidated semantic ports sit above opaque cards.
            for port in &scene.ports {
                let port_spotlighted =
                    spotlighted_ports.contains(&(port.card_identity.as_str(), port.wire_kind));
                let port_color =
                    wire_base_color(port.wire_kind, &theme).opacity(if port_spotlighted {
                        0.95
                    } else if spotlight_active {
                        0.18
                    } else {
                        0.32
                    });
                let center = to_win(port.x, port.y);
                let radius = (4.2 * z).max(2.4);
                window.paint_quad(quad(
                    Bounds {
                        origin: gpui::point(
                            px(f32::from(center.x) - radius),
                            px(f32::from(center.y) - radius),
                        ),
                        size: size(px(radius * 2.0), px(radius * 2.0)),
                    },
                    Corners::all(px(radius)),
                    theme.bg_surface,
                    Edges::all(px((1.6 * z).max(1.0))),
                    port_color,
                    BorderStyle::Solid,
                ));
            }

            // 5b. Edge-of-viewport chips for wires trailing off-screen.
            let mut next_chips: Vec<OffscreenEdgeChip> = Vec::new();
            if vw > 120.0 && vh > 120.0 {
                let card_titles: HashMap<&str, &str> = scene
                    .cards
                    .iter()
                    .map(|c| (c.identity.as_str(), c.title.as_str()))
                    .collect();
                let mut seen_targets: HashSet<&str> = HashSet::new();
                let in_screen = |sx: f32, sy: f32| sx >= 0.0 && sx <= vw && sy >= 0.0 && sy <= vh;
                for wire in &scene.wires {
                    let Some((wire_color, is_spotlight)) = wire_style(
                        wire,
                        &selected,
                        hovered_identity.as_deref(),
                        focus_subgraph,
                        &theme,
                    ) else {
                        continue;
                    };
                    if spotlight_active && !is_spotlight {
                        continue;
                    }
                    let (sx0, sy0) = viewport.board_to_screen(
                        wire.geometry.waypoints.first().map_or(0.0, |p| p.0),
                        wire.geometry.waypoints.first().map_or(0.0, |p| p.1),
                    );
                    let (ex, ey) = wire.geometry.end();
                    let (sx1, sy1) = viewport.board_to_screen(ex, ey);
                    let start_in = in_screen(sx0, sy0);
                    let end_in = in_screen(sx1, sy1);
                    if start_in == end_in {
                        continue;
                    }
                    let (on_x, on_y, off_x, off_y, target_id, arrow) = if start_in {
                        (sx0, sy0, sx1, sy1, wire.to_identity.as_str(), "→")
                    } else {
                        (sx1, sy1, sx0, sy0, wire.from_identity.as_str(), "←")
                    };
                    if !seen_targets.insert(target_id) {
                        continue;
                    }
                    let title = card_titles.get(target_id).copied().unwrap_or(target_id);
                    let label = format!("{arrow} {}", truncate_chars(title, 18));
                    let chip_h = 22.0_f32;
                    let chip_w = ((label.chars().count() as f32) * 6.4 + 16.0).clamp(64.0, 168.0);
                    let dx = off_x - on_x;
                    let dy = off_y - on_y;
                    let mut t = 1.0_f32;
                    let pad = 14.0_f32;
                    if dx > 0.001 {
                        t = t.min(((vw - pad) - on_x) / dx);
                    } else if dx < -0.001 {
                        t = t.min((pad - on_x) / dx);
                    }
                    if dy > 0.001 {
                        t = t.min(((vh - pad) - on_y) / dy);
                    } else if dy < -0.001 {
                        t = t.min((pad - on_y) / dy);
                    }
                    let hit_x = (on_x + dx * t.clamp(0.0, 1.0)).clamp(pad, vw - pad);
                    let hit_y = (on_y + dy * t.clamp(0.0, 1.0)).clamp(pad, vh - pad);
                    let chip_x = if hit_x > vw * 0.5 {
                        (vw - chip_w - 10.0).max(10.0)
                    } else if hit_x < 40.0 {
                        10.0
                    } else {
                        (hit_x - chip_w * 0.5).clamp(10.0, (vw - chip_w - 10.0).max(10.0))
                    };
                    let mut chip_y =
                        (hit_y - chip_h * 0.5).clamp(12.0, (vh - chip_h - 60.0).max(12.0));
                    for existing in &next_chips {
                        if (existing.x - chip_x).abs() < chip_w
                            && (existing.y - chip_y).abs() < chip_h + 4.0
                        {
                            chip_y =
                                (existing.y + chip_h + 6.0).min((vh - chip_h - 60.0).max(12.0));
                        }
                    }
                    let accent = wire_color.opacity(0.95);
                    window.paint_quad(quad(
                        Bounds {
                            origin: gpui::point(px(ox + chip_x), px(oy + chip_y)),
                            size: size(px(chip_w), px(chip_h)),
                        },
                        Corners::all(px(11.0)),
                        theme.bg_elevated,
                        Edges::all(px(1.0)),
                        accent,
                        BorderStyle::Solid,
                    ));
                    paint_canvas_text(
                        &label,
                        gpui::point(px(ox + chip_x + 8.0), px(oy + chip_y + 4.5)),
                        10.5,
                        theme.text_primary,
                        FontWeight::MEDIUM,
                        &base_font,
                        22,
                        window,
                        cx,
                    );
                    next_chips.push(OffscreenEdgeChip {
                        x: chip_x,
                        y: chip_y,
                        width: chip_w,
                        height: chip_h,
                        target_identity: target_id.to_string(),
                    });
                    if next_chips.len() >= 8 {
                        break;
                    }
                }
            }
            if let Ok(mut stored) = offscreen_chips.lock() {
                *stored = next_chips;
            }

            // 6. Transient marquee / link preview
            if let Some(mrect) = gesture.marquee_rect() {
                let mbounds = Bounds {
                    origin: to_win(mrect.x, mrect.y),
                    size: size(px(mrect.width * z), px(mrect.height * z)),
                };
                window.paint_quad(gpui::fill(mbounds, theme.accent.opacity(0.12)));
                window.paint_quad(gpui::outline(
                    mbounds,
                    theme.accent_hover,
                    BorderStyle::Solid,
                ));
            }
            if let ActiveGesture::LinkPort {
                start_x,
                start_y,
                current_x,
                current_y,
                ..
            } = gesture
            {
                let mut pb = PathBuilder::stroke(px(2.0));
                pb.move_to(to_win(start_x, start_y));
                pb.line_to(to_win(current_x, current_y));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, theme.accent_hover);
                }
            }
            if let Ok(mut layout) = minimap_layout.lock() {
                *layout = None;
            }
            if show_minimap
                && vw > 40.0
                && vh > 40.0
                && let Some(board) = scene.bounding_box()
            {
                let width = 180.0_f32.min(vw - 24.0).max(1.0);
                let height = 110.0_f32.min(vh - 24.0).max(1.0);
                let x = ox + vw - width - 12.0;
                let y = oy + 12.0;
                let map_bounds = Bounds {
                    origin: gpui::point(px(x), px(y)),
                    size: size(px(width), px(height)),
                };
                window.paint_quad(gpui::fill(map_bounds, theme.bg_surface));
                window.paint_quad(gpui::outline(
                    map_bounds,
                    theme.border_strong,
                    BorderStyle::Solid,
                ));
                let scale = ((width - 12.0) / board.width.max(1.0))
                    .min((height - 12.0) / board.height.max(1.0));
                if let Ok(mut layout) = minimap_layout.lock() {
                    *layout = Some(MinimapLayout {
                        x,
                        y,
                        width,
                        height,
                        scale,
                        board,
                        viewport_width: vw,
                        viewport_height: vh,
                    });
                }
                for card in &scene.cards {
                    let rect = Bounds {
                        origin: gpui::point(
                            px(x + 6.0 + (card.x - board.x) * scale),
                            px(y + 6.0 + (card.y - board.y) * scale),
                        ),
                        size: size(
                            px((card.width * scale).max(1.0)),
                            px((card.height * scale).max(1.0)),
                        ),
                    };
                    window.paint_quad(gpui::fill(rect, theme.text_muted));
                }
                let visible = viewport.visible_board_rect(vw, vh, 0.0);
                let left = visible.x.max(board.x);
                let top = visible.y.max(board.y);
                let right = (visible.x + visible.width).min(board.x + board.width);
                let bottom = (visible.y + visible.height).min(board.y + board.height);
                if right > left && bottom > top {
                    let visible_bounds = Bounds {
                        origin: gpui::point(
                            px(x + 6.0 + (left - board.x) * scale),
                            px(y + 6.0 + (top - board.y) * scale),
                        ),
                        size: size(px((right - left) * scale), px((bottom - top) * scale)),
                    };
                    window.paint_quad(gpui::outline(
                        visible_bounds,
                        theme.accent_hover,
                        BorderStyle::Solid,
                    ));
                }
            }
        },
    )
    .size_full()
    .into_any_element()
}
