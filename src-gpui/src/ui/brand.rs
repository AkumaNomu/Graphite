use gpui::{AnyElement, Hsla, IntoElement, Pixels, Styled, px, svg};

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
