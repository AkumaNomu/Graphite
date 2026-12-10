use std::collections::{HashMap, HashSet};

use crate::atlas::frames::{FrameSceneRect, compute_frame_rects};
use crate::atlas::projection::{ProjectedCard, ProjectedGraph};
use crate::atlas::viewport::{BoardRect, Viewport};
use crate::atlas::wires::{
    CubicWireGeometry, route_cubic_wire, route_cubic_wire_avoiding, route_hits_rect,
};

#[derive(Debug, Clone)]
pub struct SceneWire {
    pub id: String,
    pub from_identity: String,
    pub to_identity: String,
    pub label: Option<String>,
    pub is_overlay: bool,
    pub is_conditional: bool,
    pub is_relationship: bool,
    pub is_dependency: bool,
    pub geometry: CubicWireGeometry,
}

#[derive(Debug, Clone)]
pub struct BoardScene {
    pub cards: Vec<ProjectedCard>,
    pub frames: Vec<FrameSceneRect>,
    pub wires: Vec<SceneWire>,
}

impl BoardScene {
    pub fn from_projection(
        projected: &ProjectedGraph,
        drag_offsets: &HashMap<String, (f32, f32)>,
    ) -> Self {
        Self::build(projected, drag_offsets, None)
    }

    pub fn from_drag(
        projected: &ProjectedGraph,
        drag_offsets: &HashMap<String, (f32, f32)>,
        base: &BoardScene,
    ) -> Self {
        Self::build(projected, drag_offsets, Some(base))
    }

    fn build(
        projected: &ProjectedGraph,
        drag_offsets: &HashMap<String, (f32, f32)>,
        base: Option<&BoardScene>,
    ) -> Self {
        let mut cards = projected.cards.clone();
        for card in &mut cards {
            if let Some(&(dx, dy)) = drag_offsets.get(&card.identity) {
                card.x += dx;
                card.y += dy;
            }
        }

        let frames = compute_frame_rects(&projected.frames, &cards);
        let card_map: HashMap<&str, &ProjectedCard> =
            cards.iter().map(|c| (c.identity.as_str(), c)).collect();
        let base_wires: HashMap<&str, &SceneWire> = base
            .into_iter()
            .flat_map(|scene| scene.wires.iter())
            .map(|wire| (wire.id.as_str(), wire))
            .collect();

        let mut wires = Vec::with_capacity(projected.wires.len());
        let mut incoming: HashMap<&str, usize> = HashMap::new();
        let mut outgoing: HashMap<&str, usize> = HashMap::new();
        for wire in &projected.wires {
            *incoming.entry(wire.to_identity.as_str()).or_default() += 1;
            if wire.from_row.is_none() {
                *outgoing.entry(wire.from_identity.as_str()).or_default() += 1;
            }
        }
        let mut incoming_index: HashMap<&str, usize> = HashMap::new();
        let mut outgoing_index: HashMap<&str, usize> = HashMap::new();
        let mut row_anchor_counts: HashMap<(&str, i32), usize> = HashMap::new();
        for w in &projected.wires {
            if let (Some(from_c), Some(to_c)) = (
                card_map.get(w.from_identity.as_str()),
                card_map.get(w.to_identity.as_str()),
            ) {
                let start_x = from_c.x + from_c.width;
                let from_index = outgoing_index.entry(w.from_identity.as_str()).or_default();
                let fallback_y = 20.0
                    + (from_c.height - 40.0).max(0.0) * (*from_index + 1) as f32
                        / (outgoing.get(w.from_identity.as_str()).copied().unwrap_or(0) + 1) as f32;
                if w.from_row.is_none() {
                    *from_index += 1;
                }
                let row_slot = w.from_row.as_ref().and_then(|row_id| {
                    from_c
                        .page_flow
                        .as_ref()?
                        .rows
                        .iter()
                        .take(8)
                        .position(|row| &row.row_id == row_id)
                });
                let base_start_y = from_c.y
                    + row_slot
                        .map(|index| 76.0 + index as f32 * 25.0)
                        .unwrap_or(fallback_y);
                let bucket_key = (
                    w.from_identity.as_str(),
                    (base_start_y / 12.0).round() as i32,
                );
                let slot_idx = row_anchor_counts.entry(bucket_key).or_insert(0usize);
                let fan_offset = (*slot_idx as f32) * 12.0;
                *slot_idx += 1;
                let start_y = (base_start_y + fan_offset).min(from_c.y + from_c.height - 12.0);
                let end_x = to_c.x;
                let to_index = incoming_index.entry(w.to_identity.as_str()).or_default();
                let to_count = incoming.get(w.to_identity.as_str()).copied().unwrap_or(0);
                let usable_h = (to_c.height - 40.0).max(0.0);
                let natural_step = usable_h / (to_count + 1) as f32;
                let end_y = if natural_step >= 12.0 || to_count <= 1 {
                    to_c.y + 20.0 + natural_step * (*to_index + 1) as f32
                } else {
                    let span = (to_count.saturating_sub(1) as f32) * 12.0;
                    let top = to_c.y + ((to_c.height - span) * 0.5).max(16.0);
                    (top + (*to_index as f32) * 12.0).min(to_c.y + to_c.height - 12.0)
                };
                *to_index += 1;
                let direct = route_cubic_wire(start_x, start_y, end_x, end_y);
                if !drag_offsets.contains_key(&w.from_identity)
                    && !drag_offsets.contains_key(&w.to_identity)
                    && let Some(previous) = base_wires.get(w.id.as_str())
                    && previous.geometry == direct
                    && !cards
                        .iter()
                        .filter(|card| drag_offsets.contains_key(&card.identity))
                        .any(|card| {
                            route_hits_rect(
                                direct,
                                BoardRect {
                                    x: card.x,
                                    y: card.y,
                                    width: card.width,
                                    height: card.height,
                                },
                            )
                        })
                {
                    wires.push((*previous).clone());
                    continue;
                }
                let obstacles = cards
                    .iter()
                    .filter(|card| {
                        card.identity != w.from_identity && card.identity != w.to_identity
                    })
                    .map(|card| BoardRect {
                        x: card.x,
                        y: card.y,
                        width: card.width,
                        height: card.height,
                    })
                    .collect::<Vec<_>>();
                wires.push(SceneWire {
                    id: w.id.clone(),
                    from_identity: w.from_identity.clone(),
                    to_identity: w.to_identity.clone(),
                    label: w.label.clone(),
                    is_overlay: w.is_overlay,
                    is_conditional: w.is_conditional,
                    is_relationship: w.is_relationship,
                    is_dependency: w.is_dependency,
                    geometry: route_cubic_wire_avoiding(start_x, start_y, end_x, end_y, &obstacles),
                });
            }
        }

        Self {
            cards,
            frames,
            wires,
        }
    }

    pub fn hit_test_card(&self, board_x: f32, board_y: f32) -> Option<&ProjectedCard> {
        self.cards.iter().rev().find(|c| {
            BoardRect {
                x: c.x,
                y: c.y,
                width: c.width,
                height: c.height,
            }
            .contains_point(board_x, board_y)
        })
    }

    pub fn cards_in_marquee(&self, rect: BoardRect) -> HashSet<String> {
        self.cards
            .iter()
            .filter(|c| {
                BoardRect {
                    x: c.x,
                    y: c.y,
                    width: c.width,
                    height: c.height,
                }
                .intersects(&rect)
            })
            .map(|c| c.identity.clone())
            .collect()
    }

    pub fn bounding_box(&self) -> Option<BoardRect> {
        if self.cards.is_empty() {
            return None;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for c in &self.cards {
            min_x = min_x.min(c.x);
            min_y = min_y.min(c.y);
            max_x = max_x.max(c.x + c.width);
            max_y = max_y.max(c.y + c.height);
        }
        Some(BoardRect {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        })
    }

    pub fn visible_cards(&self, viewport: &Viewport, vw: f32, vh: f32) -> Vec<&ProjectedCard> {
        let vis = viewport.visible_board_rect(vw, vh, 160.0);
        self.cards
            .iter()
            .filter(|c| {
                BoardRect {
                    x: c.x,
                    y: c.y,
                    width: c.width,
                    height: c.height,
                }
                .intersects(&vis)
            })
            .collect()
    }
}
