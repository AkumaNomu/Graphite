use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, Corners, IntoElement, ParentElement, Pixels, RenderImage, Styled, canvas, div, img,
    px,
};

fn decode_brand_png(bytes: &[u8]) -> (Arc<RenderImage>, f32) {
    let dyn_img = image::load_from_memory(bytes).expect("embedded brand PNG should decode");
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut bgra = rgba.into_raw();
    for px_chunk in bgra.as_chunks_mut::<4>().0 {
        px_chunk.swap(0, 2);
    }
    let img_buf =
        image::RgbaImage::from_raw(w, h, bgra).expect("embedded brand PNG buffer should match");
    let render_img = Arc::new(RenderImage::new(vec![image::Frame::new(img_buf)]));
    let aspect = w as f32 / (h.max(1) as f32);
    (render_img, aspect)
}

fn graffiti_lockup_image() -> &'static (Arc<RenderImage>, f32) {
    static ASSET: OnceLock<(Arc<RenderImage>, f32)> = OnceLock::new();
    ASSET.get_or_init(|| decode_brand_png(include_bytes!("../../assets/brand/graffiti-lockup.png")))
}

fn graffiti_icon_image() -> &'static (Arc<RenderImage>, f32) {
    static ASSET: OnceLock<(Arc<RenderImage>, f32)> = OnceLock::new();
    ASSET.get_or_init(|| decode_brand_png(include_bytes!("../../assets/brand/graffiti-icon.png")))
}

fn trace_icon_image() -> &'static (Arc<RenderImage>, f32) {
    static ASSET: OnceLock<(Arc<RenderImage>, f32)> = OnceLock::new();
    ASSET.get_or_init(|| decode_brand_png(include_bytes!("../../assets/brand/trace-icon.png")))
}

fn ink_icon_image() -> &'static (Arc<RenderImage>, f32) {
    static ASSET: OnceLock<(Arc<RenderImage>, f32)> = OnceLock::new();
    ASSET.get_or_init(|| decode_brand_png(include_bytes!("../../assets/brand/ink-icon.png")))
}

/// Renders the Graffiti lockup (mark + wordmark) at a fixed visual height.
pub fn render_graffiti_lockup(height: Pixels) -> AnyElement {
    let (render_img, aspect) = graffiti_lockup_image();
    img(Arc::clone(render_img))
        .w(px(f32::from(height) * *aspect))
        .h(height)
        .flex_shrink_0()
        .into_any_element()
}

/// Renders the Graffiti "G" symbol without its wordmark.
pub fn render_graffiti_icon(height: Pixels) -> AnyElement {
    let (render_img, aspect) = graffiti_icon_image();
    img(Arc::clone(render_img))
        .w(px(f32::from(height) * *aspect))
        .h(height)
        .flex_shrink_0()
        .into_any_element()
}

/// Renders the Trace workspace icon at a fixed visual height.
pub fn render_trace_icon(height: Pixels) -> AnyElement {
    let (render_img, aspect) = trace_icon_image();
    img(Arc::clone(render_img))
        .w(px(f32::from(height) * *aspect))
        .h(height)
        .flex_shrink_0()
        .into_any_element()
}

/// Renders the Ink workspace icon at a fixed visual height.
pub fn render_ink_icon(height: Pixels) -> AnyElement {
    let (render_img, aspect) = ink_icon_image();
    img(Arc::clone(render_img))
        .w(px(f32::from(height) * *aspect))
        .h(height)
        .flex_shrink_0()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_brand_pngs_decode_with_positive_aspect_ratios() {
        for &(_, aspect) in [
            graffiti_lockup_image(),
            graffiti_icon_image(),
            trace_icon_image(),
            ink_icon_image(),
        ] {
            assert!(aspect > 0.5 && aspect < 2.0, "unexpected aspect: {aspect}");
        }
    }
}
