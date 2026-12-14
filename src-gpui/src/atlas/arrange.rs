use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::atlas::projection::ProjectedCard;
use graphite_core::vault::{VaultBoard, VaultBoardPosition};

pub const ARRANGE_GAP_PX: f32 = 40.0;
const GROUP_GAP: f32 = 160.0;
const TREE_COLUMN_GAP: f32 = 160.0;

#[derive(Debug, Clone)]
pub struct ArrangementJobResult {
    pub origin_revision: u64,
    pub origin_fingerprint: Option<String>,
    pub updated_board: VaultBoard,
}

/// Arranges visible cards by category and connections, with pages in a navigation forest.
/// Selected cards alone move when selection is non-empty.
pub fn compute_board_arrangement(
    cards: &[ProjectedCard],
    selected: &[String],
    mut board: VaultBoard,
    navigation: &[(String, String)],
    connections: &[(String, String)],
    entry: Option<&str>,
) -> VaultBoard {
    let targets: Vec<&ProjectedCard> = cards
        .iter()
        .filter(|card| selected.is_empty() || selected.contains(&card.identity))
        .collect();
    if targets.is_empty() {
        return board;
    }
    let target_ids: HashSet<&str> = targets.iter().map(|c| c.identity.as_str()).collect();
    let origin_x = snap(targets.iter().map(|c| c.x).fold(f32::INFINITY, f32::min));
    let origin_y = snap(targets.iter().map(|c| c.y).fold(f32::INFINITY, f32::min));
    let mut positions: HashMap<&str, (f32, f32)> = HashMap::new();
    let mut next_y = origin_y;

    // Pin global layout components into a horizontal strip at the top.
    let mut globals: Vec<&ProjectedCard> =
        targets.iter().copied().filter(|c| c.is_global).collect();
    globals.sort_by(|a, b| a.identity.cmp(&b.identity));
    if !globals.is_empty() {
        let mut gx = origin_x;
        let mut max_gh = 0.0_f32;
        for card in globals {
            positions.insert(&card.identity, (snap(gx), origin_y));
            gx += card.width + ARRANGE_GAP_PX;
            max_gh = max_gh.max(card.height);
        }
        next_y = snap(origin_y + max_gh + GROUP_GAP);
    }
    let pages_origin_y = next_y;

    let mut pages: Vec<&ProjectedCard> = targets
        .iter()
        .copied()
        .filter(|c| c.kind == "page")
        .collect();
    pages.sort_by(|a, b| a.identity.cmp(&b.identity));
    if !pages.is_empty() {
        let index: HashMap<&str, usize> = pages
            .iter()
            .enumerate()
            .map(|(i, c)| (c.identity.as_str(), i))
            .collect();
        let mut edges = vec![Vec::<usize>::new(); pages.len()];
        let mut indegree = vec![0usize; pages.len()];
        for (from, to) in navigation {
            if let (Some(&a), Some(&b)) = (index.get(from.as_str()), index.get(to.as_str()))
                && a != b
                && !edges[a].contains(&b)
            {
                edges[a].push(b);
                indegree[b] += 1;
            }
        }
        for children in &mut edges {
            children.sort_unstable();
        }
        let mut candidates = Vec::new();
        if let Some(i) = entry.and_then(|id| index.get(id).copied()) {
            candidates.push(i);
        }
        candidates.extend((0..pages.len()).filter(|&i| indegree[i] == 0));
        candidates.extend(0..pages.len());
        let mut visited = vec![false; pages.len()];
        let mut children = vec![Vec::<usize>::new(); pages.len()];
        let mut depth = vec![0usize; pages.len()];
        let mut roots = Vec::new();
        for root in candidates {
            if visited[root] {
                continue;
            }
            visited[root] = true;
            roots.push(root);
            let mut queue = VecDeque::from([root]);
            while let Some(parent) = queue.pop_front() {
                for &child in &edges[parent] {
                    if !visited[child] {
                        visited[child] = true;
                        depth[child] = depth[parent] + 1;
                        children[parent].push(child);
                        queue.push_back(child);
                    }
                }
            }
        }
        let max_w = pages.iter().map(|c| c.width).fold(0.0_f32, f32::max);
        let max_h = pages.iter().map(|c| c.height).fold(0.0_f32, f32::max);
        let row_step = snap(max_h + ARRANGE_GAP_PX);
        let column_step = snap(max_w + TREE_COLUMN_GAP);
        // Pack independent trees in two dimensions. Within each tree, reserve a
        // row for each leaf and center its parents over their descendants.
        let mut tree_sizes = Vec::new();
        for &root in &roots {
            let mut stack = vec![root];
            let mut leaves = 0usize;
            let mut max_depth = 0usize;
            while let Some(node) = stack.pop() {
                max_depth = max_depth.max(depth[node]);
                if children[node].is_empty() {
                    leaves += 1;
                }
                stack.extend(children[node].iter().copied());
            }
            tree_sizes.push((leaves, max_depth));
        }
        let forest_cols = (roots.len() as f32).sqrt().ceil() as usize;
        let tile_width = snap(
            (tree_sizes.iter().map(|(_, d)| *d).max().unwrap_or(0) as f32 * column_step)
                + max_w
                + GROUP_GAP,
        );
        let tile_height = snap(
            (tree_sizes
                .iter()
                .map(|(leaves, _)| *leaves)
                .max()
                .unwrap_or(1)
                .saturating_sub(1) as f32
                * row_step)
                + max_h
                + GROUP_GAP,
        );
        let mut x = vec![0.0f32; pages.len()];
        let mut y = vec![0.0f32; pages.len()];
        for (tree_index, root) in roots.into_iter().enumerate() {
            let tree_x = origin_x + (tree_index % forest_cols) as f32 * tile_width;
            let tree_y = pages_origin_y + (tree_index / forest_cols) as f32 * tile_height;
            let mut row = 0usize;
            let mut stack = vec![(root, false)];
            while let Some((node, expanded)) = stack.pop() {
                if !expanded {
                    x[node] = tree_x + depth[node] as f32 * column_step;
                    stack.push((node, true));
                    for &child in children[node].iter().rev() {
                        stack.push((child, false));
                    }
                } else if children[node].is_empty() {
                    y[node] = tree_y + row as f32 * row_step;
                    row += 1;
                } else {
                    let first = children[node][0];
                    let last = *children[node].last().unwrap();
                    y[node] = snap((y[first] + y[last]) * 0.5);
                }
            }
        }
        for (i, page) in pages.iter().enumerate() {
            positions.insert(&page.identity, (x[i], y[i]));
            next_y = next_y.max(y[i] + page.height);
        }
        next_y = snap(next_y + GROUP_GAP);
    }
    let mut categories: BTreeMap<(u8, &str), Vec<&ProjectedCard>> = BTreeMap::new();
    for card in targets
        .iter()
        .copied()
        .filter(|c| c.kind != "page" && !c.is_global)
    {
        let rank = match card.kind.as_str() {
            "component" | "instance" | "layout" | "section" => 0,
            "data" | "model" | "endpoint" => 1,
            "token" | "tokenCollection" | "theme" | "tokens" => 2,
            "asset" => 3,
            "documentation" => 4,
            _ => 5,
        };
        categories
            .entry((rank, card.kind.as_str()))
            .or_default()
            .push(card);
    }
    // Order each category by the positions of connected cards where available.
    // Tile categories in two dimensions rather than stacking narrow bands.
    let groups: Vec<_> = categories.values_mut().collect();
    let group_cols = (groups.len() as f32).sqrt().ceil() as usize;
    let mut group_x = origin_x;
    let mut group_y = next_y;
    let mut row_bottom = group_y;
    for (group_index, group) in groups.into_iter().enumerate() {
        if group_index > 0 && group_index % group_cols == 0 {
            group_x = origin_x;
            group_y = snap(row_bottom + GROUP_GAP);
            row_bottom = group_y;
        }
        let neighbor_y = |card: &ProjectedCard| -> Option<f32> {
            let mut sum = 0.0;
            let mut count = 0;
            for (from, to) in connections {
                let other = if from == &card.identity {
                    to
                } else if to == &card.identity {
                    from
                } else {
                    continue;
                };
                if let Some((_, y)) = positions.get(other.as_str()) {
                    sum += y;
                    count += 1;
                }
            }
            (count > 0).then(|| sum / count as f32)
        };
        group.sort_by(|a, b| {
            match (neighbor_y(a), neighbor_y(b)) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.identity.cmp(&b.identity))
        });
        let cols = (group.len() as f32).sqrt().ceil() as usize;
        let step_x = snap(group.iter().map(|c| c.width).fold(0.0_f32, f32::max) + ARRANGE_GAP_PX);
        let step_y = snap(group.iter().map(|c| c.height).fold(0.0_f32, f32::max) + ARRANGE_GAP_PX);
        let mut right = group_x;
        for (i, card) in group.iter().enumerate() {
            let x = group_x + (i % cols) as f32 * step_x;
            let y = group_y + (i / cols) as f32 * step_y;
            positions.insert(&card.identity, (x, y));
            right = right.max(x + card.width);
            row_bottom = row_bottom.max(y + card.height);
        }
        group_x = snap(right + GROUP_GAP);
    }
    // Move the arrangement as one unit so unselected cards cannot fragment its structure.
    let mut shift = 0.0f32;
    loop {
        let mut needed = shift;
        for card in &targets {
            let (x, y) = positions[card.identity.as_str()];
            for other in cards
                .iter()
                .filter(|c| !target_ids.contains(c.identity.as_str()))
            {
                if x < other.x + other.width + ARRANGE_GAP_PX
                    && x + card.width + ARRANGE_GAP_PX > other.x
                    && y + shift < other.y + other.height + ARRANGE_GAP_PX
                    && y + shift + card.height + ARRANGE_GAP_PX > other.y
                {
                    needed = needed.max(snap(other.y + other.height + ARRANGE_GAP_PX - y));
                }
            }
        }
        if needed <= shift {
            break;
        }
        shift = needed;
    }
    for card in targets {
        let (x, y) = positions[card.identity.as_str()];
        let position = board
            .positions
            .entry(card.identity.clone())
            .or_insert_with(|| VaultBoardPosition {
                x: 0.0,
                y: 0.0,
                parent_frame_id: None,
                extra: Default::default(),
            });
        position.x = f64::from(x);
        position.y = f64::from(y + shift);
    }
    board
}

fn snap(value: f32) -> f32 {
    (value / 24.0).ceil() * 24.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(id: &str, kind: &str, x: f32, y: f32) -> ProjectedCard {
        ProjectedCard {
            identity: id.into(),
            kind: kind.into(),
            title: id.into(),
            subtitle: String::new(),
            x,
            y,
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
    fn position(board: &VaultBoard, id: &str) -> (f64, f64) {
        let p = &board.positions[id];
        (p.x, p.y)
    }
    #[test]
    fn groups_categories_and_lays_out_navigation_even_with_cycles() {
        let cards = vec![
            card("page:a", "page", 0.0, 0.0),
            card("page:b", "page", 0.0, 0.0),
            card("page:c", "page", 0.0, 0.0),
            card("component:x", "component", 0.0, 0.0),
            card("asset:x", "asset", 0.0, 0.0),
        ];
        let links = vec![
            ("page:a".into(), "page:b".into()),
            ("page:b".into(), "page:c".into()),
            ("page:c".into(), "page:a".into()),
        ];
        let result = compute_board_arrangement(
            &cards,
            &[],
            VaultBoard::default(),
            &links,
            &links,
            Some("page:a"),
        );
        let (a, b, c) = (
            position(&result, "page:a"),
            position(&result, "page:b"),
            position(&result, "page:c"),
        );
        assert!(a.0 < b.0 && b.0 < c.0);
        assert!(position(&result, "component:x").1 >= a.1 + 120.0 + f64::from(GROUP_GAP));
        assert!(
            position(&result, "asset:x").0
                >= position(&result, "component:x").0 + 200.0 + f64::from(GROUP_GAP)
        );
        let again = compute_board_arrangement(
            &cards,
            &[],
            VaultBoard::default(),
            &links,
            &links,
            Some("page:a"),
        );
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::to_value(again).unwrap()
        );
    }
    #[test]
    fn disconnected_pages_use_two_dimensions_and_connections_order_resources() {
        let cards = vec![
            card("page:a", "page", 0.0, 0.0),
            card("page:b", "page", 0.0, 0.0),
            card("page:c", "page", 0.0, 0.0),
            card("page:d", "page", 0.0, 0.0),
            card("component:z", "component", 0.0, 0.0),
            card("component:a", "component", 0.0, 0.0),
        ];
        let connections = vec![
            ("page:a".into(), "component:z".into()),
            ("page:c".into(), "component:a".into()),
        ];
        let result = compute_board_arrangement(
            &cards,
            &[],
            VaultBoard::default(),
            &[],
            &connections,
            Some("page:a"),
        );
        assert_ne!(position(&result, "page:a").0, position(&result, "page:b").0);
        assert_ne!(position(&result, "page:a").1, position(&result, "page:c").1);
        assert!(position(&result, "component:z").0 < position(&result, "component:a").0);
        for (i, left) in cards.iter().enumerate() {
            for right in cards.iter().skip(i + 1) {
                let a = position(&result, &left.identity);
                let b = position(&result, &right.identity);
                assert!(
                    a.0 + f64::from(left.width) <= b.0
                        || b.0 + f64::from(right.width) <= a.0
                        || a.1 + f64::from(left.height) <= b.1
                        || b.1 + f64::from(right.height) <= a.1
                );
            }
        }
    }
    #[test]
    fn selection_avoids_fixed_cards_and_preserves_board_metadata() {
        let cards = vec![
            card("page:a", "page", 0.0, 0.0),
            card("page:b", "page", 400.0, 0.0),
            card("fixed", "asset", 0.0, 0.0),
        ];
        let mut board = VaultBoard::default();
        board.positions.insert(
            "page:a".into(),
            VaultBoardPosition {
                x: 0.0,
                y: 0.0,
                parent_frame_id: Some("frame".into()),
                extra: [("custom".into(), json!(1))].into(),
            },
        );
        let selected = vec!["page:a".into(), "page:b".into()];
        let result = compute_board_arrangement(
            &cards,
            &selected,
            board,
            &[("page:a".into(), "page:b".into())],
            &[],
            Some("page:a"),
        );
        let a = &result.positions["page:a"];
        assert!(a.y >= 160.0);
        assert_eq!(a.parent_frame_id.as_deref(), Some("frame"));
        assert_eq!(a.extra["custom"], json!(1));
        assert!(!result.positions.contains_key("fixed"));
        assert!(result.positions["page:b"].x > a.x);
    }
}
