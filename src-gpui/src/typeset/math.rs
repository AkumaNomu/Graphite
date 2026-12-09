use ratex_layout::{LayoutOptions, layout, to_display_list};
use ratex_parser::parse;
use ratex_svg::{SvgColorSyntax, SvgOptions, render_to_svg_with_color_syntax};

use crate::atlas::assets::{RasterizedAsset, rasterize_safe_svg};

#[derive(Debug, Clone)]
pub struct RenderedMath {
    pub svg: String,
    pub raster: Option<RasterizedAsset>,
    pub width_em: f64,
    pub height_em: f64,
    pub depth_em: f64,
}

/// Parses, lays out, and renders a TeX formula via RaTeX (`=0.1.15`).
pub fn render_math_tex(tex: &str, display_mode: bool) -> Result<RenderedMath, String> {
    let nodes = parse(tex).map_err(|err| format!("Math parse error: {err}"))?;
    let opts = LayoutOptions::default();
    let layout_box = layout(&nodes, &opts);
    let width_em = layout_box.width;
    let height_em = layout_box.height;
    let depth_em = layout_box.depth;
    let display_list = to_display_list(&layout_box);

    let svg_opts = SvgOptions {
        font_size: if display_mode { 20.0 } else { 15.0 },
        padding: if display_mode { 6.0 } else { 2.0 },
        embed_glyphs: true,
        ..Default::default()
    };
    let raw_svg = render_to_svg_with_color_syntax(&display_list, &svg_opts, SvgColorSyntax::Rgb);
    let svg = raw_svg
        .replace("rgb(0,0,0)", "rgb(244,244,245)")
        .replace("rgba(0,0,0,", "rgba(244,244,245,")
        .replace("fill=\"#000000\"", "fill=\"#f4f4f5\"")
        .replace("fill=\"#000\"", "fill=\"#f4f4f5\"")
        .replace("stroke=\"#000000\"", "stroke=\"#f4f4f5\"")
        .replace("stroke=\"#000\"", "stroke=\"#f4f4f5\"")
        .replace("currentColor", "#f4f4f5");
    let max_dim = if display_mode { 1024 } else { 384 };
    let raster = rasterize_safe_svg(svg.as_bytes(), max_dim).ok();

    Ok(RenderedMath {
        svg,
        raster,
        width_em,
        height_em,
        depth_em,
    })
}
