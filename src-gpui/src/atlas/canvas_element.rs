use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Edges, Font, FontWeight, Hsla, IntoElement,
    PathBuilder, Pixels, Point, RenderImage, SharedString, Styled, TextAlign, TextRun, Window,
    canvas, hsla, px, quad, size,
};

use crate::app::theme::GraphiteTheme;
use crate::atlas::board::BoardScene;
use crate::atlas::frames::FRAME_HEADER_HEIGHT;
use crate::atlas::gestures::ActiveGesture;
use crate::atlas::presentation::{SemanticZoomTier, semantic_zoom_tier};
use crate::atlas::projection::CARD_WIDTH_STANDARD;
use crate::atlas::session::PageDisplayMode;
use crate::atlas::viewport::{BoardRect, Viewport};
use crate::ui::icons::{IconKind, lucide_svg};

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

fn kind_accent_color(_kind: &str, theme: &GraphiteTheme) -> Hsla {
    theme.text_muted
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
            _ => "RESOURCE",
        }
    }
}

const GRID_TILE_CELLS: u32 = 10;

fn dot_grid_tile(cell: u32) -> Arc<RenderImage> {
    static TILE: OnceLock<Mutex<Option<(u32, Arc<RenderImage>)>>> = OnceLock::new();
    let mut cache = TILE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if let Some((cached_cell, image)) = &*cache
        && *cached_cell == cell
    {
        return Arc::clone(image);
    }
    let dim = cell * GRID_TILE_CELLS;
    let img = image::RgbaImage::from_fn(dim, dim, |x, y| {
        image::Rgba(if x % cell < 2 && y % cell < 2 {
            [100, 100, 100, 180]
        } else {
            [0; 4]
        })
    });
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(img)]));
    *cache = Some((cell, Arc::clone(&image)));
    image
}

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
    gesture: ActiveGesture,
    show_minimap: bool,
    page_display_mode: PageDisplayMode,
    focus_subgraph: bool,
    minimap_layout: Arc<Mutex<Option<MinimapLayout>>>,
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

            let to_win = |bx: f32, by: f32| {
                let (sx, sy) = viewport.board_to_screen(bx, by);
                gpui::point(px(ox + sx), px(oy + sy))
            };

            // 1. Background + tiled dot grid
            window.paint_quad(gpui::fill(bounds, theme.bg_canvas));
            let mut cell_step = 24.0 * z;
            while cell_step < 16.0 {
                cell_step *= 2.0;
            }
            cell_step = cell_step.round();
            let tile_px = cell_step * GRID_TILE_CELLS as f32;
            let start_x = viewport.pan_x.rem_euclid(cell_step) - cell_step;
            let start_y = viewport.pan_y.rem_euclid(cell_step) - cell_step;
            let tile = dot_grid_tile(cell_step as u32);
            let mut gx = start_x;
            'grid: while gx < vw {
                let mut gy = start_y;
                while gy < vh {
                    let tile_bounds = Bounds {
                        origin: gpui::point(px(ox + gx), px(oy + gy)),
                        size: size(px(tile_px), px(tile_px)),
                    };
                    if let Err(error) = window.paint_image(
                        bounds,
                        tile_bounds,
                        Corners::default(),
                        Arc::clone(&tile),
                        0,
                        false,
                    ) {
                        log::warn!("Could not paint Atlas grid: {error}");
                        break 'grid;
                    }
                    gy += tile_px;
                }
                gx += tile_px;
            }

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

            let mut hover_neighbors = HashSet::new();
            if let Some(hovered) = hovered_identity.as_deref() {
                for wire in &scene.wires {
                    if wire.from_identity == hovered {
                        hover_neighbors.insert(wire.to_identity.as_str());
                    } else if wire.to_identity == hovered {
                        hover_neighbors.insert(wire.from_identity.as_str());
                    }
                }
            }
            let mut focus_neighbors = HashSet::new();
            if focus_subgraph && !selected.is_empty() {
                for wire in &scene.wires {
                    if selected.contains(&wire.from_identity) {
                        focus_neighbors.insert(wire.to_identity.as_str());
                    }
                    if selected.contains(&wire.to_identity) {
                        focus_neighbors.insert(wire.from_identity.as_str());
                    }
                }
            }

            // 3. Wires
            for wire in &scene.wires {
                let g = wire.geometry;
                let wrect = BoardRect {
                    x: g.start_x.min(g.end_x).min(g.ctrl1_x).min(g.ctrl2_x) - 24.0,
                    y: g.start_y.min(g.end_y).min(g.ctrl1_y).min(g.ctrl2_y) - 24.0,
                    width: g.start_x.max(g.end_x).max(g.ctrl1_x).max(g.ctrl2_x)
                        - g.start_x.min(g.end_x).min(g.ctrl1_x).min(g.ctrl2_x)
                        + 48.0,
                    height: g.start_y.max(g.end_y).max(g.ctrl1_y).max(g.ctrl2_y)
                        - g.start_y.min(g.end_y).min(g.ctrl1_y).min(g.ctrl2_y)
                        + 48.0,
                };
                if !wrect.intersects(&vis) {
                    continue;
                }
                let connected_to_hover = hovered_identity.as_deref().is_some_and(|hovered| {
                    wire.from_identity == hovered || wire.to_identity == hovered
                });
                let connected_to_focus = !focus_subgraph
                    || selected.is_empty()
                    || selected.contains(&wire.from_identity)
                    || selected.contains(&wire.to_identity);
                if focus_subgraph && !selected.is_empty() && !connected_to_focus {
                    continue;
                }
                let selected_edge =
                    selected.contains(&wire.from_identity) || selected.contains(&wire.to_identity);
                let wire_color = if (hovered_identity.is_some() || !selected.is_empty())
                    && !connected_to_hover
                    && !selected_edge
                {
                    hsla(0.0, 0.0, 0.62, 0.10)
                } else if connected_to_hover || selected_edge {
                    theme.accent
                } else {
                    hsla(0.0, 0.0, 0.62, 0.24)
                };
                {
                    // Clean orthogonal step routing to avoid tangled curves behind cards
                    let mid_x = if (g.end_x - g.start_x).abs() >= 24.0 {
                        (g.start_x + g.end_x) * 0.5
                    } else {
                        g.start_x + 24.0
                    };
                    let mut pb = PathBuilder::stroke(px(1.5));
                    pb.move_to(to_win(g.start_x, g.start_y));
                    pb.line_to(to_win(mid_x, g.start_y));
                    pb.line_to(to_win(mid_x, g.end_y));
                    pb.line_to(to_win(g.end_x, g.end_y));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, wire_color);
                    }
                }

                if z >= 0.55
                    && connected_to_hover
                    && let Some(label) = &wire.label
                {
                    let mid_x = (g.start_x + g.ctrl1_x + g.ctrl2_x + g.end_x) * 0.25;
                    let mid_y = (g.start_y + g.ctrl1_y + g.ctrl2_y + g.end_y) * 0.25;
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
                let is_sel = selected.contains(&card.identity);
                let is_hovered = hovered_identity.as_deref() == Some(card.identity.as_str());
                let is_hover_neighbor = hover_neighbors.contains(card.identity.as_str());
                let in_focus = !focus_subgraph
                    || selected.is_empty()
                    || is_sel
                    || focus_neighbors.contains(card.identity.as_str());
                let is_entry = card.page_flow.as_ref().is_some_and(|p| p.is_entry);
                let is_overlay = card.page_flow.as_ref().is_some_and(|p| p.is_overlay);

                let kind_accent = kind_accent_color(&card.kind, &theme);

                let bg = if !in_focus {
                    hsla(0.0, 0.0, 0.05, 0.45)
                } else if is_sel {
                    theme.bg_elevated
                } else {
                    theme.bg_surface
                };
                let border = if !in_focus {
                    hsla(0.0, 0.0, 0.2, 0.35)
                } else if is_sel {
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
                let border_w = if is_sel || is_hovered { 2.0 } else { 1.0 };
                let radius = (6.0 * z).max(3.0);

                window.paint_quad(quad(
                    cbounds,
                    Corners::all(px(radius)),
                    bg,
                    Edges::all(px(border_w)),
                    border,
                    BorderStyle::Solid,
                ));

                if card.kind == "page" {
                    if is_entry || is_overlay {
                        let badge_label = kind_badge_label(&card.kind, is_entry, is_overlay);
                        paint_canvas_text(
                            badge_label,
                            gpui::point(px(cx0 + cw - 58.0 * z), px(cy0 + 12.0 * z)),
                            9.0 * z,
                            theme.accent_hover,
                            FontWeight::SEMIBOLD,
                            &base_font,
                            10,
                            window,
                            cx,
                        );
                    }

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
                    paint_node_icon("page", tile_origin, tile_size, z, kind_accent, window);

                    // Title & route
                    paint_canvas_text(
                        &card.title,
                        gpui::point(px(cx0 + 50.0 * z), px(cy0 + 21.0 * z)),
                        13.0 * z,
                        theme.text_primary,
                        FontWeight::SEMIBOLD,
                        &base_font,
                        24,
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
                        28,
                        window,
                        cx,
                    );

                    // Divider
                    window.paint_quad(gpui::fill(
                        Bounds {
                            origin: gpui::point(px(cx0 + 14.0 * z), px(cy0 + 58.0 * z)),
                            size: size(px((cw - 28.0 * z).max(0.0)), px(1.0)),
                        },
                        theme.border_subtle,
                    ));

                    // Body rows
                    if page_display_mode != PageDisplayMode::Compact
                        && let Some(pf) = &card.page_flow
                    {
                        if tier == SemanticZoomTier::Overview {
                            paint_canvas_text(
                                &format!("{} elements", pf.rows.len()),
                                gpui::point(px(cx0 + 14.0 * z), px(cy0 + 68.0 * z)),
                                11.0 * z,
                                theme.text_muted,
                                FontWeight::NORMAL,
                                &base_font,
                                24,
                                window,
                                cx,
                            );
                        } else {
                            let mut ry = card.y + 66.0;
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
                                    26,
                                    window,
                                    cx,
                                );
                                ry += 25.0;
                            }
                            if page_display_mode == PageDisplayMode::Schematic {
                                let port_count =
                                    pf.rows.iter().filter(|r| r.nav_target.is_some()).count();
                                paint_canvas_text(
                                    &format!("Schematic: {port_count} ports"),
                                    gpui::point(px(cx0 + 14.0 * z), px(cy0 + ch - 18.0 * z)),
                                    9.5 * z,
                                    theme.text_muted,
                                    FontWeight::MEDIUM,
                                    &base_font,
                                    24,
                                    window,
                                    cx,
                                );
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
                        &base_font,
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
                        &base_font,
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
                        theme.text_secondary,
                        FontWeight::SEMIBOLD,
                        &base_font,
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

                    // Kind-specific preview strip
                    if matches!(card.kind.as_str(), "token" | "theme" | "tokens") {
                        let swatches = [
                            theme.accent,
                            theme.text_secondary,
                            theme.text_muted,
                            theme.border_strong,
                            theme.bg_elevated,
                        ];
                        for (i, swatch) in swatches.iter().enumerate() {
                            let sx = cx0 + (14.0 + (i as f32) * 26.0) * z;
                            let sy = cy0 + 90.0 * z;
                            window.paint_quad(quad(
                                Bounds {
                                    origin: gpui::point(px(sx), px(sy)),
                                    size: size(px(20.0 * z), px(20.0 * z)),
                                },
                                Corners::all(px((4.0 * z).max(2.0))),
                                *swatch,
                                Edges::all(px(1.0)),
                                theme.border_subtle,
                                BorderStyle::Solid,
                            ));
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
                if hovered_identity.is_some() && !is_hovered && !is_hover_neighbor {
                    window.paint_quad(quad(
                        cbounds,
                        Corners::all(px(radius)),
                        hsla(0.0, 0.0, 0.0, 0.58),
                        Edges::all(px(0.0)),
                        hsla(0.0, 0.0, 0.0, 0.0),
                        BorderStyle::Solid,
                    ));
                }
            }

            // 5. Direction arrows and source/target ports sit above opaque cards.
            for wire in &scene.wires {
                let g = wire.geometry;
                let wire_color = if wire.is_dependency {
                    theme.border_strong
                } else if wire.is_relationship {
                    theme.border_strong
                } else if wire.is_conditional {
                    theme.status_warning
                } else if wire.is_overlay {
                    theme.accent_hover
                } else {
                    theme.border_strong
                };
                let target_x = g.end_x + 8.0;
                let mut draw_port = |x: f32, y: f32| {
                    let center = to_win(x, y);
                    let radius = (4.0 * z).max(2.2);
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
                        Edges::all(px((1.4 * z).max(1.0))),
                        wire_color,
                        BorderStyle::Solid,
                    ));
                };
                draw_port(g.start_x, g.start_y);
                draw_port(target_x, g.end_y);

                let tangent = (g.end_x - g.ctrl2_x, g.end_y - g.ctrl2_y);
                let length = tangent.0.hypot(tangent.1).max(0.001);
                let ux = tangent.0 / length;
                let uy = tangent.1 / length;
                let tip = to_win(g.end_x, g.end_y);
                let tip_x = f32::from(tip.x);
                let tip_y = f32::from(tip.y);
                let base_x = tip_x - ux * 9.0 * z;
                let base_y = tip_y - uy * 9.0 * z;
                let wing = 4.5 * z;
                let left = (base_x - uy * wing, base_y + ux * wing);
                let right = (base_x + uy * wing, base_y - ux * wing);
                let mut arrow = PathBuilder::stroke(px((1.8 * z).max(1.0)));
                arrow.move_to(gpui::point(px(left.0), px(left.1)));
                arrow.line_to(tip);
                arrow.line_to(gpui::point(px(right.0), px(right.1)));
                if let Ok(path) = arrow.build() {
                    window.paint_path(path, wire_color);
                }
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
