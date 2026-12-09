use std::ops::Range;

use graphite_core::vault::VaultResource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailMode {
    Resources,
    Outline,
    Diagnostics,
}

/// Computes virtualized visible row range `[start, end)` with overscan for the resource rail.
pub fn visible_list_range(
    total_items: usize,
    scroll_offset_px: f32,
    viewport_height_px: f32,
    row_height_px: f32,
    overscan: usize,
) -> Range<usize> {
    if total_items == 0 || row_height_px <= 0.0 || viewport_height_px <= 0.0 {
        return 0..0;
    }
    let first = (scroll_offset_px.max(0.0) / row_height_px).floor() as usize;
    let visible_count = (viewport_height_px / row_height_px).ceil() as usize + 1;
    let start = first.saturating_sub(overscan).min(total_items);
    let end = (first + visible_count + overscan).min(total_items);
    start..end
}

pub fn filter_resources<'a>(
    resources: &'a [VaultResource],
    query: &str,
    kind_filter: Option<&str>,
) -> Vec<&'a VaultResource> {
    let q = query.trim().to_ascii_lowercase();
    resources
        .iter()
        .filter(|r| kind_filter.is_none_or(|k| r.kind == k))
        .filter(|r| {
            if q.is_empty() {
                return true;
            }
            r.name.to_ascii_lowercase().contains(&q)
                || r.identity.to_ascii_lowercase().contains(&q)
                || r.kind.to_ascii_lowercase().contains(&q)
        })
        .collect()
}
