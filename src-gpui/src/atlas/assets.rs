use std::sync::{Arc, OnceLock};

use graphite_core::error::AppError;

pub const MAX_RASTER_DIM: u32 = 2048;

fn system_fontdb() -> &'static Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    FONTDB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
}

#[derive(Debug, Clone)]
pub struct RasterizedAsset {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Safely rasterizes an SVG byte slice using `resvg` with external resource loading disabled
/// and bounded output dimensions.
pub fn rasterize_safe_svg(
    svg_bytes: &[u8],
    target_max_dim: u32,
) -> Result<RasterizedAsset, AppError> {
    let mut opt = resvg::usvg::Options::default();
    opt.resources_dir = None;
    opt.fontdb = Arc::clone(system_fontdb());
    #[cfg(target_os = "windows")]
    {
        opt.font_family = "Segoe UI".to_string();
    }
    let tree =
        resvg::usvg::Tree::from_data(svg_bytes, &opt).map_err(|err| AppError::Application {
            code: "INVALID_SVG",
            message: format!("failed to parse SVG asset: {err}"),
        })?;

    let size = tree.size();
    let max_side = target_max_dim.clamp(16, MAX_RASTER_DIM) as f32;
    let scale = (max_side / size.width().max(size.height()).max(1.0)).min(4.0);
    let width = ((size.width() * scale).ceil() as u32).clamp(1, MAX_RASTER_DIM);
    let height = ((size.height() * scale).ceil() as u32).clamp(1, MAX_RASTER_DIM);

    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(width, height).ok_or_else(|| AppError::Infrastructure {
            code: "SVG_ALLOC_ERROR",
            message: "failed to allocate SVG raster buffer".to_string(),
        })?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    Ok(RasterizedAsset {
        width,
        height,
        rgba: pixmap.take(),
    })
}
