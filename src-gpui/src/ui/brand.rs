use std::sync::{Arc, OnceLock};
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, ContentMask, Corners, FontWeight, Hsla, IntoElement, ParentElement,
    PathBuilder, Pixels, RenderImage, Styled, Window, canvas, div, hsla, point, px, size, svg,
};

/// Renders the supplied Graphite lockup at a fixed visual height.
pub fn render_graphite_lockup(height: Pixels, text_color: Hsla) -> AnyElement {
    let source = include_str!("../../assets/brand/graphite-lockup.svg");
    let aspect_ratio = 415.23 / 121.0;

    svg()
        .data(source.as_bytes())
        .w(px(f32::from(height) * aspect_ratio))
        .h(height)
        .text_color(text_color)
        .into_any_element()
}

/// Renders the supplied Graphite symbol without its wordmark.
pub fn render_graphite_icon(height: Pixels) -> AnyElement {
    let source = include_str!("../../assets/brand/variants/graphite-icon-incarnadine.svg");
    let aspect_ratio = 100.0 / 121.0;

    svg()
        .data(source.as_bytes())
        .w(px(f32::from(height) * aspect_ratio))
        .h(height)
        .into_any_element()
}

fn spotlight_image() -> Arc<RenderImage> {
    static GLOW: OnceLock<Arc<RenderImage>> = OnceLock::new();
    Arc::clone(GLOW.get_or_init(|| {
        let w = 512u32;
        let h = 320u32;
        let img = image::RgbaImage::from_fn(w, h, |x, y| {
            let nx = (x as f32 / (w - 1) as f32 - 0.5) / 0.5;
            let ny = (y as f32 / (h - 1) as f32 - 0.46) / 0.5;
            // Elliptical spotlight matching CSS radial-gradient(ellipse 68% 54% at 50% 46%)
            let rx = nx / 0.86;
            let ry = ny / 0.74;
            let d = (rx * rx + ry * ry).sqrt().min(1.0);
            let falloff = (1.0 - d).powf(2.4);
            let alpha = (falloff * 0.115 * 255.0).clamp(0.0, 255.0) as u8;
            image::Rgba([255, 255, 255, alpha])
        });
        Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
    }))
}

/// Renders a smooth radial spotlight glow behind the launch screen content.
pub fn render_ambient_spotlight() -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .size_full()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let img = spotlight_image();
                    let _ = window.paint_image(bounds, bounds, Corners::default(), img, 0, false);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn anim_elapsed_secs() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn progress(t: f32, start: f32, duration: f32) -> f32 {
    clamp01((t - start) / duration)
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - clamp01(t);
    1.0 - inv * inv * inv
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn ease_out_back(t: f32) -> f32 {
    let t = clamp01(t);
    let c1 = 1.5;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn paint_dashed_segment(
    a: (f32, f32),
    b: (f32, f32),
    dash: f32,
    gap: f32,
    stroke_w: f32,
    color: Hsla,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.001 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let mut dist = 0.0;
    let step = dash + gap;
    while dist < len {
        let end = (dist + dash).min(len);
        let mut pb = PathBuilder::stroke(px(stroke_w));
        pb.move_to(map(a.0 + ux * dist, a.1 + uy * dist));
        pb.line_to(map(a.0 + ux * end, a.1 + uy * end));
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
        dist += step;
    }
}

fn paint_dotted_line(
    a: (f32, f32),
    b: (f32, f32),
    spacing: f32,
    dot_r: f32,
    color: Hsla,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.001 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let mut dist = 0.0;
    let d = (dot_r * 2.0).max(1.2);
    while dist <= len {
        let p = map(a.0 + ux * dist, a.1 + uy * dist);
        let quad = Bounds {
            origin: point(px(f32::from(p.x) - d * 0.5), px(f32::from(p.y) - d * 0.5)),
            size: size(px(d), px(d)),
        };
        window.paint_quad(gpui::fill(quad, color).corner_radii(Corners::all(px(d * 0.5))));
        dist += spacing;
    }
}

fn paint_circle_ring(
    cx: f32,
    cy: f32,
    r: f32,
    stroke_w: f32,
    color: Hsla,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    let segs = 24;
    let mut pb = PathBuilder::stroke(px(stroke_w));
    for i in 0..=segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let pt = map(cx + r * ang.cos(), cy + r * ang.sin());
        if i == 0 {
            pb.move_to(pt);
        } else {
            pb.line_to(pt);
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_polygon_fill(
    pts: &[(f32, f32)],
    color: Hsla,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::fill();
    pb.move_to(map(pts[0].0, pts[0].1));
    for &(x, y) in &pts[1..] {
        pb.line_to(map(x, y));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_partial_polyline(
    pts: &[(f32, f32)],
    closed: bool,
    frac: f32,
    stroke_w: f32,
    color: Hsla,
    map: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    if pts.len() < 2 || frac <= 0.001 {
        return;
    }
    let mut segs: Vec<((f32, f32), (f32, f32), f32)> = Vec::new();
    let mut total = 0.0;
    for i in 0..pts.len() - 1 {
        let d = ((pts[i + 1].0 - pts[i].0).powi(2) + (pts[i + 1].1 - pts[i].1).powi(2)).sqrt();
        segs.push((pts[i], pts[i + 1], d));
        total += d;
    }
    if closed {
        let a = *pts.last().unwrap();
        let b = pts[0];
        let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        segs.push((a, b, d));
        total += d;
    }
    let mut remaining = total * clamp01(frac);
    let mut pb = PathBuilder::stroke(px(stroke_w));
    pb.move_to(map(pts[0].0, pts[0].1));
    for (a, b, len) in segs {
        if remaining <= 0.0 {
            break;
        }
        if remaining >= len {
            pb.line_to(map(b.0, b.1));
            remaining -= len;
        } else {
            let f = remaining / len.max(0.0001);
            pb.line_to(map(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f));
            break;
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// Renders the animated isometric Graphite mark (Isometric Build first, then looping Precision Draw) with construction guides and wordmark.
pub fn render_graphite_isometric_lockup(height: Pixels, text_color: Hsla) -> AnyElement {
    const INTRO_SECS: f32 = 4.6;
    const DRAW_CYCLE_SECS: f32 = 3.6;

    let elapsed = anim_elapsed_secs();
    let is_intro = elapsed < INTRO_SECS;
    let t = if is_intro {
        elapsed
    } else {
        (elapsed - INTRO_SECS) % DRAW_CYCLE_SECS
    };
    let loop_fade = 1.0_f32;

    let h = f32::from(height);
    let mark_w = h * (128.0 / 148.0);
    let word_size = h * 0.60;
    let word_lh = word_size * 1.12;
    let mark_slide_x = if is_intro {
        let slide_p = ease_out_cubic(progress(t, 0.68, 0.72));
        (1.0 - slide_p) * (h * 0.42)
    } else {
        0.0
    };
    let mark_scale = if is_intro {
        1.0
    } else {
        0.93 + 0.07 * ease_out_cubic(progress(t, 0.0, 1.20))
    };

    let mark_canvas = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx_mid = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy_mid = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let base_scale = (f32::from(bounds.size.height) / 148.0) * mark_scale;
            let ox = cx_mid - (64.0 * base_scale) + mark_slide_x;
            let oy = cy_mid - (74.0 * base_scale);
            let map = |x: f32, y: f32| {
                point(
                    px(ox + (x + 14.0) * base_scale),
                    px(oy + (y + 14.0) * base_scale),
                )
            };

            // 1. Isometric Construction Guides
            let guide_dur = if is_intro { 1.55 } else { 1.35 };
            let guide_boost = if t < guide_dur {
                let p = t / guide_dur;
                if p < 0.2 {
                    0.5 + 0.75 * (p / 0.2)
                } else {
                    1.25 - 0.25 * ((p - 0.2) / 0.8)
                }
            } else {
                1.0
            };
            let hex_pts = [
                (50.0, 2.0),
                (100.0, 30.9),
                (100.0, 88.1),
                (50.0, 117.0),
                (0.0, 88.1),
                (0.0, 30.9),
            ];
            let hex_color = hsla(0.0, 0.0, 0.96, (0.20 * guide_boost * loop_fade).min(0.45));
            for i in 0..hex_pts.len() {
                let a = hex_pts[i];
                let b = hex_pts[(i + 1) % hex_pts.len()];
                paint_dashed_segment(
                    a,
                    b,
                    4.0,
                    3.0,
                    (0.95 * base_scale).max(0.8),
                    hex_color,
                    &map,
                    window,
                );
            }

            let axis_color = hsla(0.0, 0.0, 0.96, (0.24 * guide_boost * loop_fade).min(0.50));
            let dot_r = (0.55 * base_scale).max(0.65);
            paint_dotted_line(
                (50.0, -10.0),
                (50.0, 128.0),
                5.0,
                dot_r,
                axis_color,
                &map,
                window,
            );
            paint_dotted_line(
                (-10.0, 24.9),
                (110.0, 94.1),
                5.0,
                dot_r,
                axis_color,
                &map,
                window,
            );
            paint_dotted_line(
                (-10.0, 94.1),
                (110.0, 24.9),
                5.0,
                dot_r,
                axis_color,
                &map,
                window,
            );

            let node_color = hsla(0.0, 0.0, 0.96, (0.50 * guide_boost * loop_fade).min(0.80));
            let node_w = (1.05 * base_scale).max(0.9);
            paint_circle_ring(50.0, 2.0, 2.2, node_w, node_color, &map, window);
            paint_circle_ring(50.0, 91.7, 2.6, node_w, node_color, &map, window);
            paint_circle_ring(50.0, 117.0, 2.2, node_w, node_color, &map, window);
            paint_circle_ring(94.5, 47.5, 2.1, node_w, node_color, &map, window);

            let shell_pts = [
                (50.0, 2.0),
                (93.5, 27.1),
                (71.5, 39.8),
                (50.0, 27.4),
                (22.0, 43.6),
                (22.0, 75.5),
                (50.0, 91.7),
                (50.0, 117.0),
                (0.0, 88.1),
                (0.0, 30.9),
            ];
            let bar_pts_base = [(50.0, 64.5), (94.5, 47.5), (94.5, 74.7), (50.0, 91.7)];

            if is_intro {
                // Isometric Build: top-down shell wipe + sliding bar + trace + vertex spark
                let shell_p = ease_out_cubic(progress(t, 0.36, 0.58));
                if shell_p > 0.001 {
                    let clip_h = f32::from(bounds.size.height) * shell_p;
                    let clip_bounds = Bounds {
                        origin: bounds.origin,
                        size: size(bounds.size.width, px(clip_h)),
                    };
                    window.with_content_mask(
                        Some(ContentMask {
                            bounds: clip_bounds,
                        }),
                        |window| {
                            paint_polygon_fill(
                                &shell_pts,
                                hsla(0.0, 0.0, 0.96, loop_fade),
                                &map,
                                window,
                            );
                        },
                    );
                }

                let bar_raw = progress(t, 0.56, 0.62);
                if bar_raw > 0.001 {
                    let bar_ease = ease_out_back(bar_raw);
                    let dx = 34.0 * (1.0 - bar_ease);
                    let dy = -13.0 * (1.0 - bar_ease);
                    let bar_alpha = clamp01(bar_raw / 0.35) * loop_fade;
                    let bar_pts = [
                        (bar_pts_base[0].0 + dx, bar_pts_base[0].1 + dy),
                        (bar_pts_base[1].0 + dx, bar_pts_base[1].1 + dy),
                        (bar_pts_base[2].0 + dx, bar_pts_base[2].1 + dy),
                        (bar_pts_base[3].0 + dx, bar_pts_base[3].1 + dy),
                    ];
                    paint_polygon_fill(&bar_pts, hsla(0.0, 0.0, 0.96, bar_alpha), &map, window);
                }

                let trace_p = ease_in_out_cubic(progress(t, 0.08, 0.62));
                let trace_fade = 1.0 - progress(t, 0.68, 0.32);
                if trace_p > 0.001 && trace_fade > 0.001 {
                    paint_partial_polyline(
                        &shell_pts,
                        true,
                        trace_p,
                        (2.1 * base_scale).max(1.2),
                        hsla(0.0, 0.0, 0.96, trace_fade * loop_fade),
                        &map,
                        window,
                    );
                }

                let spark_p = progress(t, 0.98, 0.52);
                if spark_p > 0.001 && spark_p < 0.999 {
                    let r = 7.0 * (0.2 + 2.0 * ease_out_cubic(spark_p));
                    let spark_alpha = if spark_p < 0.3 {
                        0.85 * (spark_p / 0.3)
                    } else {
                        0.85 * (1.0 - (spark_p - 0.3) / 0.7)
                    };
                    paint_circle_ring(
                        50.0,
                        91.7,
                        r,
                        (1.4 * base_scale).max(1.0),
                        hsla(0.0, 0.0, 1.0, spark_alpha * loop_fade),
                        &map,
                        window,
                    );
                }
            } else {
                // Precision Draw: shell-outline + bar-outline draw, then solid fills fade in
                let fill_alpha = progress(t, 0.75, 0.45) * loop_fade;
                if fill_alpha > 0.001 {
                    let fill_col = hsla(0.0, 0.0, 0.96, fill_alpha);
                    paint_polygon_fill(&shell_pts, fill_col, &map, window);
                    paint_polygon_fill(&bar_pts_base, fill_col, &map, window);
                }

                let outline_fade = 1.0 - progress(t, 0.88, 0.35);
                if outline_fade > 0.001 {
                    let stroke_w = (2.1 * base_scale).max(1.2);
                    let stroke_col = hsla(0.0, 0.0, 0.96, outline_fade * loop_fade);
                    let shell_draw = ease_in_out_cubic(progress(t, 0.06, 0.85));
                    if shell_draw > 0.001 {
                        paint_partial_polyline(
                            &shell_pts, true, shell_draw, stroke_w, stroke_col, &map, window,
                        );
                    }
                    let bar_draw = ease_in_out_cubic(progress(t, 0.28, 0.62));
                    if bar_draw > 0.001 {
                        paint_partial_polyline(
                            &bar_pts_base,
                            true,
                            bar_draw,
                            stroke_w,
                            stroke_col,
                            &map,
                            window,
                        );
                    }
                }
            }
        },
    )
    .w(px(mark_w))
    .h(height);

    let chars = ["G", "r", "a", "p", "h", "i", "t", "e"];
    let wordmark = div()
        .flex()
        .items_center()
        .children(chars.into_iter().enumerate().map(|(i, ch)| {
            let (rise_px, alpha) = if is_intro {
                let delay = 0.86 + i as f32 * 0.042;
                let p = ease_out_cubic(progress(t, delay, 0.58));
                ((1.0 - p) * (word_lh * 1.08), clamp01(p / 0.25))
            } else {
                (0.0, 1.0)
            };
            let mut c = text_color;
            c.a *= alpha;
            div().h(px(word_lh)).overflow_hidden().child(
                div()
                    .mt(px(rise_px))
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(word_size))
                    .line_height(px(word_lh))
                    .text_color(c)
                    .child(ch),
            )
        }));

    div()
        .flex()
        .items_center()
        .gap(px(h * 0.20))
        .child(mark_canvas)
        .child(wordmark)
        .into_any_element()
}
