use std::sync::{Arc, Mutex, OnceLock};

use gpui::{
    Bounds, Corners, Hsla, IntoElement, ParentElement, Pixels, RenderImage, Styled, Window, canvas,
    px, size,
};

pub const GRID_TILE_CELLS: u32 = 10;

pub fn dot_grid_tile(cell: u32) -> Arc<RenderImage> {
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
            [74, 74, 74, 72]
        } else {
            [0; 4]
        })
    });
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(img)]));
    *cache = Some((cell, Arc::clone(&image)));
    image
}

pub fn paint_dot_grid(
    bounds: Bounds<Pixels>,
    bg: Hsla,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
    window: &mut Window,
) {
    window.paint_quad(gpui::fill(bounds, bg));
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let vw = f32::from(bounds.size.width).max(1.0);
    let vh = f32::from(bounds.size.height).max(1.0);

    let mut cell_step = 24.0 * zoom.max(0.1);
    while cell_step < 16.0 {
        cell_step *= 2.0;
    }
    cell_step = cell_step.round();
    let tile_px = cell_step * GRID_TILE_CELLS as f32;
    let start_x = pan_x.rem_euclid(cell_step) - cell_step;
    let start_y = pan_y.rem_euclid(cell_step) - cell_step;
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
                log::warn!("Could not paint dot grid: {error}");
                break 'grid;
            }
            gy += tile_px;
        }
        gx += tile_px;
    }
}

pub fn dotted_background(bg: Hsla) -> impl IntoElement {
    gpui::div().absolute().inset_0().size_full().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                paint_dot_grid(bounds, bg, 0.0, 0.0, 1.0, window);
            },
        )
        .size_full(),
    )
}
