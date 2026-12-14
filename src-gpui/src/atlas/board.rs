use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::atlas::frames::{FrameSceneRect, compute_frame_rects};
use crate::atlas::projection::{ProjectedCard, ProjectedGraph, WireKind};
use crate::atlas::viewport::{BoardRect, Viewport};
use crate::atlas::wires::{
    OrthogonalWireGeometry, route_hits_rect, route_orthogonal_wire, route_orthogonal_wire_avoiding,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum CardSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScenePort {
    pub card_identity: String,
    pub wire_kind: WireKind,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone)]
pub struct SceneWire {
    pub id: String,
    pub from_identity: String,
    pub to_identity: String,
    pub label: Option<String>,
    pub wire_kind: WireKind,
    pub is_overlay: bool,
    pub is_conditional: bool,
    pub is_relationship: bool,
    pub is_dependency: bool,
    pub geometry: OrthogonalWireGeometry,
}

#[derive(Debug, Clone)]
pub struct BoardScene {
    pub cards: Vec<ProjectedCard>,
    pub frames: Vec<FrameSceneRect>,
    pub wires: Vec<SceneWire>,
    pub ports: Vec<ScenePort>,
}

fn semantic_port_y(card: &ProjectedCard, kinds: &[WireKind], kind: WireKind) -> f32 {
    let idx = kinds.iter().position(|&k| k == kind).unwrap_or(0);
    let frac = match kinds.len() {
        0 | 1 => 0.5,
        2 => {
            if idx == 0 {
                0.35
            } else {
                0.65
            }
        }
        _ => 0.25 + (idx as f32) * 0.25,
    };
    card.y + card.height * frac
}

fn corridor_offset_for(kind: WireKind) -> f32 {
    match kind {
        WireKind::Navigation => 0.0,
        WireKind::Composition => 10.0,
        WireKind::Data => -10.0,
    }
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

        // Pass 1: Collect distinct semantic port kinds per (card, side), max 3 per side.
        let mut side_kinds: BTreeMap<(&str, CardSide), BTreeSet<WireKind>> = BTreeMap::new();
        for w in &projected.wires {
            if let (Some(from_c), Some(to_c)) = (
                card_map.get(w.from_identity.as_str()),
                card_map.get(w.to_identity.as_str()),
            ) {
                let target_is_left = to_c.x + to_c.width * 0.5 < from_c.x + from_c.width * 0.5;
                let from_side = if target_is_left {
                    CardSide::Left
                } else {
                    CardSide::Right
                };
                let to_side = if target_is_left {
                    CardSide::Right
                } else {
                    CardSide::Left
                };
                side_kinds
                    .entry((w.from_identity.as_str(), from_side))
                    .or_default()
                    .insert(w.wire_kind);
                side_kinds
                    .entry((w.to_identity.as_str(), to_side))
                    .or_default()
                    .insert(w.wire_kind);
            }
        }

        let side_kind_lists: HashMap<(&str, CardSide), Vec<WireKind>> = side_kinds
            .into_iter()
            .map(|(k, set)| (k, set.into_iter().collect()))
            .collect();

        let mut ports = Vec::new();
        for (&(card_id, side), kinds) in &side_kind_lists {
            if let Some(card) = card_map.get(card_id) {
                let x = match side {
                    CardSide::Left => card.x,
                    CardSide::Right => card.x + card.width,
                };
                for &kind in kinds {
                    ports.push(ScenePort {
                        card_identity: card_id.to_string(),
                        wire_kind: kind,
                        x,
                        y: semantic_port_y(card, kinds, kind),
                    });
                }
            }
        }

        // Pass 2: Route each wire between its consolidated semantic ports.
        let mut wires = Vec::with_capacity(projected.wires.len());
        for w in &projected.wires {
            if let (Some(from_c), Some(to_c)) = (
                card_map.get(w.from_identity.as_str()),
                card_map.get(w.to_identity.as_str()),
            ) {
                let target_is_left = to_c.x + to_c.width * 0.5 < from_c.x + from_c.width * 0.5;
                let (from_side, start_x, start_dir) = if target_is_left {
                    (CardSide::Left, from_c.x, -1.0)
                } else {
                    (CardSide::Right, from_c.x + from_c.width, 1.0)
                };
                let (to_side, end_x, end_dir) = if target_is_left {
                    (CardSide::Right, to_c.x + to_c.width, 1.0)
                } else {
                    (CardSide::Left, to_c.x, -1.0)
                };

                let from_kinds = side_kind_lists
                    .get(&(w.from_identity.as_str(), from_side))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let to_kinds = side_kind_lists
                    .get(&(w.to_identity.as_str(), to_side))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let start_y = semantic_port_y(from_c, from_kinds, w.wire_kind);
                let end_y = semantic_port_y(to_c, to_kinds, w.wire_kind);
                let corridor_offset = corridor_offset_for(w.wire_kind);

                let direct = route_orthogonal_wire(
                    start_x,
                    start_y,
                    start_dir,
                    end_x,
                    end_y,
                    end_dir,
                    corridor_offset,
                );
                if !drag_offsets.contains_key(&w.from_identity)
                    && !drag_offsets.contains_key(&w.to_identity)
                    && let Some(previous) = base_wires.get(w.id.as_str())
                    && previous.geometry == direct
                    && !cards
                        .iter()
                        .filter(|card| drag_offsets.contains_key(&card.identity))
                        .any(|card| {
                            route_hits_rect(
                                &direct,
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
                    wire_kind: w.wire_kind,
                    is_overlay: w.is_overlay,
                    is_conditional: w.is_conditional,
                    is_relationship: w.is_relationship,
                    is_dependency: w.is_dependency,
                    geometry: route_orthogonal_wire_avoiding(
                        start_x,
                        start_y,
                        start_dir,
                        end_x,
                        end_y,
                        end_dir,
                        corridor_offset,
                        &obstacles,
                    ),
                });
            }
        }

        Self {
            cards,
            frames,
            wires,
            ports,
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

    pub fn hit_test_page(&self, board_x: f32, board_y: f32) -> Option<&ProjectedCard> {
        self.cards.iter().rev().find(|c| {
            c.kind == "page"
                && BoardRect {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::projection::ProjectedWire;

    fn card(identity: &str, x: f32) -> ProjectedCard {
        ProjectedCard {
            identity: identity.into(),
            kind: "page".into(),
            title: identity.into(),
            subtitle: String::new(),
            x,
            y: 0.0,
            width: 200.0,
            height: 120.0,
            stale: false,
            read_only: false,
            page_flow: None,
            design_preview: None,
            frame_id: None,
            is_global: false,
            global_badges: Vec::new(),
        }
    }

    #[test]
    fn wires_use_facing_card_edges_in_both_directions() {
        let graph = ProjectedGraph {
            cards: vec![card("a", 0.0), card("b", 400.0)],
            frames: vec![],
            wires: [("a", "b"), ("b", "a")]
                .into_iter()
                .map(|(from, to)| ProjectedWire {
                    id: format!("{from}-{to}"),
                    from_identity: from.into(),
                    from_row: None,
                    to_identity: to.into(),
                    label: None,
                    wire_kind: WireKind::Navigation,
                    is_overlay: false,
                    is_conditional: false,
                    is_relationship: false,
                    is_dependency: false,
                })
                .collect(),
        };
        let scene = BoardScene::from_projection(&graph, &HashMap::new());
        let forward = &scene.wires[0].geometry;
        let backward = &scene.wires[1].geometry;
        assert_eq!((forward.start().0, forward.end().0), (200.0, 400.0));
        assert_eq!((backward.start().0, backward.end().0), (400.0, 200.0));
        // Consolidated semantic ports: 1 Navigation port on A's right edge and 1 on B's left edge.
        assert_eq!(scene.ports.len(), 2);
    }

    #[test]
    fn semantic_ports_consolidate_many_edges_into_at_most_three_per_side() {
        let mut cards = vec![card("page:hub", 0.0)];
        let mut wires = Vec::new();
        for i in 0..8 {
            let target = format!("page:dest-{i}");
            cards.push(card(&target, 420.0));
            wires.push(ProjectedWire {
                id: format!("nav-{i}"),
                from_identity: "page:hub".into(),
                from_row: None,
                to_identity: target,
                label: None,
                wire_kind: WireKind::Navigation,
                is_overlay: false,
                is_conditional: false,
                is_relationship: false,
                is_dependency: false,
            });
        }
        for i in 0..4 {
            let target = format!("component:c-{i}");
            cards.push(card(&target, 420.0));
            wires.push(ProjectedWire {
                id: format!("comp-{i}"),
                from_identity: "page:hub".into(),
                from_row: None,
                to_identity: target,
                label: None,
                wire_kind: WireKind::Composition,
                is_overlay: false,
                is_conditional: false,
                is_relationship: true,
                is_dependency: true,
            });
        }
        let graph = ProjectedGraph {
            cards,
            frames: vec![],
            wires,
        };
        let scene = BoardScene::from_projection(&graph, &HashMap::new());
        let hub_ports: Vec<_> = scene
            .ports
            .iter()
            .filter(|p| p.card_identity == "page:hub")
            .collect();
        assert_eq!(hub_ports.len(), 2);
    }
}
