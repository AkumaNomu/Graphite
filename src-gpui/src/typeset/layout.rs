use graphite_core::ui_preferences::DocumentWidth;

pub fn document_max_width_px(width: DocumentWidth, viewport_w: f32) -> f32 {
    match width {
        DocumentWidth::Narrow => 640.0,
        DocumentWidth::Standard => 720.0,
        DocumentWidth::Wide => 1040.0,
        DocumentWidth::Full => (viewport_w - 48.0).max(480.0),
    }
}
