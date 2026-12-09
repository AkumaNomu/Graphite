use std::collections::HashMap;

use crate::atlas::projection::ProjectedCard;
use crate::atlas::viewport::BoardRect;

pub const SNAP_SCREEN_THRESHOLD_PX: f32 = 8.0;
pub const ADJACENCY_GAP_PX: f32 = 40.0;

#[derive(Debug, Clone)]
pub enum ActiveGesture {
    None,
    Pan {
        start_screen_x: f32,
        start_screen_y: f32,
        start_pan_x: f32,
        start_pan_y: f32,
    },
    DragCards {
        start_board_x: f32,
        start_board_y: f32,
        offsets: HashMap<String, (f32, f32)>,
    },
    Marquee {
        start_board_x: f32,
        start_board_y: f32,
        current_board_x: f32,
        current_board_y: f32,
    },
    LinkPort {
        from_identity: String,
        from_row: Option<String>,
        start_x: f32,
        start_y: f32,
        current_x: f32,
        current_y: f32,
    },
}

impl ActiveGesture {
    pub fn marquee_rect(&self) -> Option<BoardRect> {
        if let Self::Marquee {
            start_board_x,
            start_board_y,
            current_board_x,
            current_board_y,
        } = *self
        {
            Some(BoardRect {
                x: start_board_x.min(current_board_x),
                y: start_board_y.min(current_board_y),
                width: (current_board_x - start_board_x).abs(),
                height: (current_board_y - start_board_y).abs(),
            })
        } else {
            None
        }
    }
}

/// Applies magnetic alignment / 40-unit gap snapping for a dragged card against
/// stationary cards on the board.
pub fn snap_drag_delta(
    dragged: &ProjectedCard,
    raw_dx: f32,
    raw_dy: f32,
    others: &[&ProjectedCard],
    zoom: f32,
) -> (f32, f32) {
    let threshold = SNAP_SCREEN_THRESHOLD_PX / zoom.max(0.1);
    let mut best_dx = raw_dx;
    let mut best_dy = raw_dy;
    let mut best_dist_x = threshold;
    let mut best_dist_y = threshold;

    let cand_x = dragged.x + raw_dx;
    let cand_y = dragged.y + raw_dy;

    for other in others {
        // Align left edges or maintain the minimum 40px card gap.
        let snap_xs = [
            other.x,
            other.x + other.width + ADJACENCY_GAP_PX,
            other.x - dragged.width - ADJACENCY_GAP_PX,
        ];
        for sx in snap_xs {
            let d = (sx - cand_x).abs();
            if d < best_dist_x {
                best_dist_x = d;
                best_dx = sx - dragged.x;
            }
        }

        let snap_ys = [
            other.y,
            other.y + other.height + ADJACENCY_GAP_PX,
            other.y - dragged.height - ADJACENCY_GAP_PX,
        ];
        for sy in snap_ys {
            let d = (sy - cand_y).abs();
            if d < best_dist_y {
                best_dist_y = d;
                best_dy = sy - dragged.y;
            }
        }
    }

    (best_dx, best_dy)
}
