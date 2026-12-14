use std::ops::Range;

use gpui::{Bounds, Pixels, Point, TextLayout, point, px};

use crate::typeset::editor::LeafId;

pub struct LeafGeometry {
    pub leaf: LeafId,
    pub visible_range: Range<usize>,
    pub bounds: Bounds<Pixels>,
    pub layout: TextLayout,
    pub revision: u64,
    pub frame: u64,
}

#[derive(Default)]
pub struct LeafGeometryRegistry {
    frame: u64,
    revision: u64,
    leaves: Vec<LeafGeometry>,
    pub links: Vec<(LeafId, Range<usize>, String)>,
    viewport: Option<Bounds<Pixels>>,
}

impl LeafGeometryRegistry {
    pub fn begin_frame(&mut self, revision: u64) {
        self.frame = self.frame.wrapping_add(1);
        self.revision = revision;
        self.leaves.clear();
        self.links.clear();
    }

    pub fn set_viewport(&mut self, viewport: Bounds<Pixels>) {
        self.viewport = Some(viewport);
    }

    pub fn position_is_visible(&self, position: Point<Pixels>) -> bool {
        self.viewport
            .is_none_or(|viewport| viewport.contains(&position))
    }

    pub fn reveal_delta(&self, leaf: LeafId, visible_byte: usize, revision: u64) -> Option<Pixels> {
        let viewport = self.viewport?;
        let position = self.caret_position(leaf, visible_byte, revision)?;
        if position.y < viewport.top() {
            Some(position.y - viewport.top())
        } else if position.y > viewport.bottom() {
            Some(position.y - viewport.bottom())
        } else {
            Some(px(0.0))
        }
    }

    pub fn register(
        &mut self,
        leaf: LeafId,
        visible_range: Range<usize>,
        bounds: Bounds<Pixels>,
        layout: TextLayout,
        revision: u64,
    ) {
        if revision != self.revision {
            return;
        }
        self.leaves.retain(|registered| {
            registered.leaf != leaf || registered.visible_range != visible_range
        });
        self.leaves.push(LeafGeometry {
            leaf,
            visible_range,
            bounds,
            layout,
            revision,
            frame: self.frame,
        });
    }

    pub fn hit_test(
        &self,
        position: gpui::Point<Pixels>,
        revision: u64,
    ) -> Option<(LeafId, usize)> {
        self.leaves
            .iter()
            .find(|leaf| leaf.revision == revision && leaf.bounds.contains(&position))
            .map(|leaf| {
                let local = leaf
                    .layout
                    .index_for_position(position)
                    .unwrap_or_else(|offset| offset);
                let local = local.clamp(0, leaf.visible_range.len());
                (leaf.leaf, leaf.visible_range.start + local)
            })
    }

    pub fn nearest_hit_test(
        &self,
        position: gpui::Point<Pixels>,
        revision: u64,
    ) -> Option<(LeafId, usize)> {
        self.leaves
            .iter()
            .filter(|leaf| leaf.revision == revision && leaf.frame == self.frame)
            .filter_map(|leaf| {
                let nearest = clamp_to_bounds(position, leaf.bounds);
                let dx = f32::from(position.x - nearest.x);
                let dy = f32::from(position.y - nearest.y);
                let local = leaf
                    .layout
                    .index_for_position(nearest)
                    .unwrap_or_else(|offset| offset)
                    .clamp(0, leaf.visible_range.len());
                Some((
                    dx.mul_add(dx, dy * dy),
                    leaf.leaf,
                    leaf.visible_range.start + local,
                ))
            })
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, leaf, index)| (leaf, index))
    }

    pub fn vertical_hit_test(
        &self,
        target: Point<Pixels>,
        current_y: Pixels,
        down: bool,
        revision: u64,
    ) -> Option<(LeafId, usize, Point<Pixels>)> {
        self.leaves
            .iter()
            .filter(|leaf| leaf.revision == revision && leaf.frame == self.frame)
            .filter_map(|leaf| {
                let index = leaf
                    .layout
                    .index_for_position(target)
                    .unwrap_or_else(|offset| offset)
                    .clamp(0, leaf.visible_range.len());
                let index = leaf.visible_range.start + index;
                let position = leaf
                    .layout
                    .position_for_index(index - leaf.visible_range.start)?;
                let delta_y = f32::from(position.y - current_y);
                if (down && delta_y <= 0.5) || (!down && delta_y >= -0.5) {
                    return None;
                }
                let distance = (f32::from(position.y - target.y).abs() * 100.0)
                    + f32::from(position.x - target.x).abs();
                Some((distance, leaf.leaf, index, position))
            })
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, leaf, index, position)| (leaf, index, position))
    }

    pub fn line_height(&self, leaf: LeafId, revision: u64) -> Option<Pixels> {
        self.leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)
            .map(|geometry| geometry.layout.line_height().max(px(1.0)))
    }

    pub fn line_hit_at_x(
        &self,
        leaf: LeafId,
        x: Pixels,
        last_line: bool,
        revision: u64,
    ) -> Option<usize> {
        let geometry = self
            .leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)?;
        let line_height = geometry.layout.line_height().max(px(1.0));
        let y = if last_line {
            geometry.bounds.bottom() - line_height / 2.0
        } else {
            geometry.bounds.top() + line_height / 2.0
        };
        let position = point(x.clamp(geometry.bounds.left(), geometry.bounds.right()), y);
        let local = geometry
            .layout
            .index_for_position(position)
            .unwrap_or_else(|offset| offset)
            .clamp(0, geometry.visible_range.len());
        Some(geometry.visible_range.start + local)
    }

    pub fn line_edge_hit(
        &self,
        leaf: LeafId,
        visible_byte: usize,
        to_end: bool,
        revision: u64,
    ) -> Option<usize> {
        let geometry = self
            .leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)?;
        let position = self.caret_position(leaf, visible_byte, revision)?;
        let x = if to_end {
            geometry.bounds.right()
        } else {
            geometry.bounds.left()
        };
        let index = geometry
            .layout
            .index_for_position(point(x, position.y))
            .unwrap_or_else(|offset| offset)
            .clamp(0, geometry.visible_range.len());
        Some(geometry.visible_range.start + index)
    }

    pub fn caret_position(
        &self,
        leaf: LeafId,
        visible_byte: usize,
        revision: u64,
    ) -> Option<gpui::Point<Pixels>> {
        let geometry = self
            .leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)?;
        if visible_byte < geometry.visible_range.start || visible_byte > geometry.visible_range.end
        {
            return None;
        }
        geometry
            .layout
            .position_for_index(visible_byte - geometry.visible_range.start)
    }

    pub fn caret_bounds(
        &self,
        leaf: LeafId,
        visible_byte: usize,
        revision: u64,
    ) -> Option<Bounds<Pixels>> {
        let geometry = self
            .leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)?;
        let origin = self.caret_position(leaf, visible_byte, revision)?;
        Some(Bounds {
            origin,
            size: gpui::size(gpui::px(1.0), geometry.layout.line_height()),
        })
    }

    pub fn selection_bounds(
        &self,
        leaf: LeafId,
        visible_range: Range<usize>,
        revision: u64,
    ) -> Vec<Bounds<Pixels>> {
        let Some(geometry) = self
            .leaves
            .iter()
            .find(|geometry| geometry.leaf == leaf && geometry.revision == revision)
        else {
            return Vec::new();
        };
        let start = visible_range
            .start
            .clamp(geometry.visible_range.start, geometry.visible_range.end);
        let end = visible_range
            .end
            .clamp(geometry.visible_range.start, geometry.visible_range.end);
        let (Some(first), Some(last)) = (
            self.caret_position(leaf, start, revision),
            self.caret_position(leaf, end, revision),
        ) else {
            return Vec::new();
        };
        let line_height = geometry.layout.line_height().max(gpui::px(1.0));
        let mut output = Vec::new();
        let mut y = first.y.min(last.y);
        let end_y = first.y.max(last.y);
        while y <= end_y {
            let top_line = y == first.y;
            let bottom_line = y == last.y;
            let left = if top_line {
                first.x.min(last.x)
            } else {
                geometry.bounds.left()
            };
            let right = if bottom_line {
                first.x.max(last.x)
            } else {
                geometry.bounds.right()
            };
            output.push(Bounds {
                origin: gpui::point(left, y),
                size: gpui::size((right - left).max(gpui::px(1.0)), line_height),
            });
            y += line_height;
        }
        output
    }

    pub fn expire_stale(&mut self, revision: u64) {
        self.leaves
            .retain(|leaf| leaf.revision == revision && leaf.frame == self.frame);
    }
}

fn clamp_to_bounds(position: Point<Pixels>, bounds: Bounds<Pixels>) -> Point<Pixels> {
    let x = f32::from(position.x).clamp(f32::from(bounds.left()), f32::from(bounds.right()));
    let y = f32::from(position.y).clamp(f32::from(bounds.top()), f32::from(bounds.bottom()));
    point(gpui::px(x), gpui::px(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_positions_clamp_to_the_nearest_leaf_edge() {
        let bounds = Bounds {
            origin: point(gpui::px(10.0), gpui::px(20.0)),
            size: gpui::size(gpui::px(100.0), gpui::px(30.0)),
        };

        assert_eq!(
            clamp_to_bounds(point(gpui::px(140.0), gpui::px(60.0)), bounds),
            point(gpui::px(110.0), gpui::px(50.0))
        );
        assert_eq!(
            clamp_to_bounds(point(gpui::px(-5.0), gpui::px(25.0)), bounds),
            point(gpui::px(10.0), gpui::px(25.0))
        );
    }
}
