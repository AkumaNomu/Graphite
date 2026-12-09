use std::collections::HashMap;
use std::collections::HashSet;

use graphite_core::vault::{VaultBoard, VaultBoardPosition};

use crate::atlas::projection::ProjectedCard;

pub const ARRANGE_GAP_PX: f32 = 40.0;

#[derive(Debug, Clone)]
pub struct ArrangementJobResult {
    pub origin_revision: u64,
    pub origin_fingerprint: Option<String>,
    pub updated_board: VaultBoard,
}

/// Computes a deterministic top-left grid arrangement for the selected cards
/// (or all cards if selection is empty), preserving frame membership.
pub fn compute_grid_arrangement(
    cards: &[ProjectedCard],
    selected: &[String],
    mut board: VaultBoard,
) -> VaultBoard {
    let target_cards: Vec<&ProjectedCard> = if selected.is_empty() {
        cards.iter().collect()
    } else {
        cards
            .iter()
            .filter(|c| selected.iter().any(|s| s == &c.identity))
            .collect()
    };

    if target_cards.is_empty() {
        return board;
    }

    let mut ordered = target_cards;
    let kind_order = |kind: &str| match kind {
        "page" => 0,
        "endpoint" | "flow" => 1,
        "data" | "model" => 2,
        "component" => 3,
        _ => 4,
    };
    ordered.sort_by(|a, b| {
        kind_order(&a.kind)
            .cmp(&kind_order(&b.kind))
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.x.total_cmp(&b.x))
            .then_with(|| a.identity.cmp(&b.identity))
    });

    let max_w = ordered.iter().map(|c| c.width).fold(288.0_f32, f32::max);
    let max_h = ordered.iter().map(|c| c.height).fold(160.0_f32, f32::max);

    let min_x = ordered.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
    let min_y = ordered.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);

    let cols = (ordered.len() as f32).sqrt().ceil().max(1.0) as usize;
    let target_ids: HashSet<&str> = ordered.iter().map(|card| card.identity.as_str()).collect();
    let mut placed: Vec<(f32, f32, f32, f32)> = cards
        .iter()
        .filter(|card| !target_ids.contains(card.identity.as_str()))
        .map(|card| (card.x, card.y, card.width, card.height))
        .collect();
    let mut new_positions: HashMap<String, (f64, f64)> = HashMap::new();
    for (idx, card) in ordered.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let nx = ((min_x + (col as f32) * (max_w + ARRANGE_GAP_PX)) / 24.0).ceil() * 24.0;
        let mut ny = ((min_y + (row as f32) * (max_h + ARRANGE_GAP_PX)) / 24.0).ceil() * 24.0;
        while placed.iter().any(|&(x, y, width, height)| {
            nx < x + width + ARRANGE_GAP_PX
                && nx + card.width + ARRANGE_GAP_PX > x
                && ny < y + height + ARRANGE_GAP_PX
                && ny + card.height + ARRANGE_GAP_PX > y
        }) {
            ny += ((max_h + ARRANGE_GAP_PX) / 24.0).ceil() * 24.0;
        }
        placed.push((nx, ny, card.width, card.height));
        new_positions.insert(card.identity.clone(), (f64::from(nx), f64::from(ny)));
    }

    for (identity, (nx, ny)) in new_positions {
        if let Some(pos) = board.positions.get_mut(&identity) {
            pos.x = nx;
            pos.y = ny;
        } else {
            board.positions.insert(
                identity,
                VaultBoardPosition {
                    x: nx,
                    y: ny,
                    parent_frame_id: None,
                    extra: Default::default(),
                },
            );
        }
    }

    board
}
