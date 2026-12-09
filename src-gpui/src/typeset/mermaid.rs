use merman::render::{RenderRequest, Renderer, SvgRequest};
use merman::{MermaidEngine, SourcePresentationConfig};

use crate::atlas::assets::{RasterizedAsset, rasterize_safe_svg};

#[derive(Debug, Clone)]
pub struct RenderedDiagram {
    pub svg: String,
    pub raster: Option<RasterizedAsset>,
}

/// Renders a Mermaid diagram natively via `merman =0.12.0` with a dark theme and external resources disabled.
pub fn render_mermaid_diagram(source: &str) -> Result<RenderedDiagram, String> {
    let config = SourcePresentationConfig::from_value(serde_json::json!({
        "theme": "base",
        "themeVariables": {
            "background": "#0c0d10",
            "primaryColor": "#16181d",
            "primaryBorderColor": "#58a6ff",
            "primaryTextColor": "#d8dee9",
            "lineColor": "#8e95a2",
            "secondaryColor": "#202733",
            "tertiaryColor": "#16181d"
        }
    }));
    let renderer =
        Renderer::new().with_presentation_engine(MermaidEngine::new().with_site_config(config));
    let req = RenderRequest::svg(source, Default::default(), SvgRequest::default());
    let svg = renderer
        .render_svg_data(req)
        .map_err(|err| format!("Mermaid render error: {err:?}"))?
        .ok_or_else(|| "Mermaid produced empty diagram output".to_string())?;
    let raster = rasterize_safe_svg(svg.as_bytes(), 1400).ok();
    Ok(RenderedDiagram { svg, raster })
}
