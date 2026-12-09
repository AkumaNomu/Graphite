use std::collections::{HashMap, HashSet};

use graphite_core::vault::VaultBoardFrame;

use crate::atlas::projection::ProjectedCard;
use crate::atlas::viewport::BoardRect;

pub const FRAME_PADDING: f32 = 24.0;
pub const FRAME_HEADER_HEIGHT: f32 = 34.0;

#[derive(Debug, Clone)]
pub struct FrameSceneRect {
    pub id: String,
    pub label: String,
    pub collapsed: bool,
    pub rect: BoardRect,
}

pub fn compute_frame_rects(
    frames: &[VaultBoardFrame],
    cards: &[ProjectedCard],
) -> Vec<FrameSceneRect> {
    let mut bounds: HashMap<&str, (f32, f32, f32, f32)> = HashMap::new();
    for card in cards {
        if let Some(frame_id) = card.frame_id.as_deref() {
            let entry = bounds.entry(frame_id).or_insert((
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ));
            entry.0 = entry.0.min(card.x);
            entry.1 = entry.1.min(card.y);
            entry.2 = entry.2.max(card.x + card.width);
            entry.3 = entry.3.max(card.y + card.height);
        }
    }

    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let rect = if let Some(&(min_x, min_y, max_x, max_y)) = bounds.get(frame.id.as_str()) {
            BoardRect {
                x: min_x - FRAME_PADDING,
                y: min_y - FRAME_PADDING - FRAME_HEADER_HEIGHT,
                width: (max_x - min_x) + FRAME_PADDING * 2.0,
                height: (max_y - min_y) + FRAME_PADDING * 2.0 + FRAME_HEADER_HEIGHT,
            }
        } else {
            BoardRect {
                x: frame.x as f32,
                y: frame.y as f32,
                width: frame.width as f32,
                height: frame.height as f32,
            }
        };

        out.push(FrameSceneRect {
            id: frame.id.clone(),
            label: frame.name.clone(),
            collapsed: false,
            rect,
        });
    }
    out
}

/// Checks for parent cycles before reparenting a frame.
pub fn would_create_frame_cycle(
    frames: &[VaultBoardFrame],
    frame_id: &str,
    candidate_parent: &str,
) -> bool {
    if frame_id == candidate_parent {
        return true;
    }
    let parent_map: HashMap<&str, Option<&str>> = frames
        .iter()
        .map(|f| (f.id.as_str(), f.parent_frame_id.as_deref()))
        .collect();
    let mut visited = HashSet::new();
    let mut cur = Some(candidate_parent);
    while let Some(id) = cur {
        if id == frame_id || !visited.insert(id) {
            return true;
        }
        cur = parent_map.get(id).copied().flatten();
    }
    false
}
