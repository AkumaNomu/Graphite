use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use graphite_core::vault::{
    VaultBoard, VaultBoardFrame, VaultBoardPreferences, VaultResource, VaultSnapshot,
};

use crate::atlas::page_flow::{
    PageFlowNode, PageFlowWire, derive_page_flow_wires, extract_page_flow_node,
};
use crate::atlas::presentation::{AtlasLens, resource_matches_lens};

pub const CARD_WIDTH_STANDARD: f32 = 240.0;
pub const CARD_WIDTH_COMPONENT: f32 = 220.0;
pub const CARD_WIDTH_WIDE: f32 = 240.0;
pub const CARD_BASE_HEIGHT: f32 = 132.0;
pub const CARD_ROW_HEIGHT: f32 = 26.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedCard {
    pub identity: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub stale: bool,
    pub read_only: bool,
    pub page_flow: Option<Arc<PageFlowNode>>,
    pub frame_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedWire {
    pub id: String,
    pub from_identity: String,
    pub from_row: Option<String>,
    pub to_identity: String,
    pub label: Option<String>,
    pub is_overlay: bool,
    pub is_conditional: bool,
    pub is_relationship: bool,
    pub is_dependency: bool,
}

#[derive(Debug, Clone)]
pub struct ProjectedGraph {
    pub cards: Vec<ProjectedCard>,
    pub wires: Vec<ProjectedWire>,
    pub frames: Vec<VaultBoardFrame>,
}

/// Projects vault resources and board preferences into positioned cards, frames, and wires.
pub fn project_graph(
    snapshot: &VaultSnapshot,
    board: &VaultBoard,
    lens: AtlasLens,
    preferences: &VaultBoardPreferences,
    _selected: &HashSet<String>,
) -> ProjectedGraph {
    let entry_id = snapshot.entry.as_deref();

    let components: HashMap<&str, &VaultResource> = snapshot
        .resources
        .iter()
        .filter(|r| r.kind == "component")
        .map(|r| (r.identity.as_str(), r))
        .collect();

    let mut pos_map: HashMap<&str, (f32, f32)> = HashMap::new();
    let mut frame_member_map: HashMap<&str, String> = HashMap::new();
    for (identity, p) in &board.positions {
        pos_map.insert(identity.as_str(), (p.x as f32, p.y as f32));
        if let Some(fid) = &p.parent_frame_id {
            frame_member_map.insert(identity.as_str(), fid.clone());
        }
    }

    let mut resources: Vec<&VaultResource> = snapshot
        .resources
        .iter()
        // Flow specs remain available in the resource rail without becoming canvas cards.
        .filter(|r| r.kind != "flow" && resource_matches_lens(r, lens))
        .collect();

    // Deterministic ordering: entry page first, then pages, components, tokens, assets, others, by identity.
    fn rank<'a>(r: &'a VaultResource, entry_id: Option<&str>) -> (u8, &'a str) {
        if entry_id == Some(r.identity.as_str()) {
            (0, &r.identity)
        } else if r.kind == "page" {
            (1, &r.identity)
        } else if r.kind == "component" {
            (2, &r.identity)
        } else if r.kind == "token" || r.kind == "theme" || r.kind == "tokens" {
            (3, &r.identity)
        } else if r.kind == "asset" {
            (4, &r.identity)
        } else {
            (5, &r.identity)
        }
    }
    resources.sort_by(|a, b| rank(a, entry_id).cmp(&rank(b, entry_id)));

    let mut cards = Vec::with_capacity(resources.len());
    let mut col_y: [f32; 3] = [72.0, 72.0, 72.0];
    let snap24 = |v: f32| (v / 24.0).round() * 24.0;
    for res in &resources {
        let frame_id = frame_member_map.get(res.identity.as_str()).cloned();

        let width = if res.kind == "component" {
            CARD_WIDTH_COMPONENT
        } else if res.kind == "asset" || res.kind == "token" || res.kind == "theme" {
            CARD_WIDTH_WIDE
        } else {
            CARD_WIDTH_STANDARD
        };
        let page_flow = if res.kind == "page" {
            Some(Arc::new(extract_page_flow_node(res, entry_id, &components)))
        } else {
            None
        };
        let row_count = page_flow.as_ref().map(|p| p.rows.len().min(8)).unwrap_or(0);
        let height = if res.kind == "page" {
            78.0 + (row_count as f32) * 25.0
        } else if res.kind == "component" {
            74.0
        } else {
            CARD_BASE_HEIGHT
        };

        let (x, y) = if let Some(&(bx, by)) = pos_map.get(res.identity.as_str()) {
            (snap24(bx), snap24(by))
        } else {
            let lane = match res.kind.as_str() {
                "page" => 0,
                "endpoint" | "flow" | "relationship" => 1,
                _ => 2,
            };
            let x = 72.0 + (lane as f32) * 312.0;
            let y = snap24(col_y[lane]);
            col_y[lane] = snap24(y + height + 24.0);
            (x, y)
        };

        let subtitle = if res.kind == "page" {
            page_flow
                .as_ref()
                .and_then(|p| p.route.clone())
                .unwrap_or_else(|| "overlay".to_string())
        } else if res.kind == "component" {
            let count = res
                .value
                .get("children")
                .or_else(|| res.value.get("composition"))
                .and_then(|value| value.as_array())
                .map_or(0, |items| items.len());
            format!("{count} elements")
        } else if res.kind == "endpoint" {
            let method = res
                .value
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let path = res.value.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if !method.is_empty() || !path.is_empty() {
                format!("{} {}", method, path).trim().to_string()
            } else {
                let request = res
                    .value
                    .get("request")
                    .and_then(|v| v.as_object())
                    .map_or(0, |v| v.len());
                let response = res
                    .value
                    .get("response")
                    .and_then(|v| v.as_object())
                    .map_or(0, |v| v.len());
                format!("{request} request · {response} response fields")
            }
        } else if res.kind == "model" {
            let fields = res.value.get("fields").and_then(|v| v.as_object());
            fields.map_or_else(
                || "Schema model".to_string(),
                |fields| {
                    let names = fields
                        .keys()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{} fields · {names}", fields.len())
                },
            )
        } else if res.kind == "data" {
            res.value
                .get("fields")
                .and_then(|v| v.as_object())
                .map(|fields| format!("{} fields", fields.len()))
                .unwrap_or_else(|| "Data resource".to_string())
        } else {
            res.value
                .get("description")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| {
                    res.value
                        .get("sourcePath")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Resource".to_string())
        };

        cards.push(ProjectedCard {
            identity: res.identity.clone(),
            kind: res.kind.clone(),
            title: res.name.clone(),
            subtitle,
            x,
            y,
            width,
            height,
            stale: res.stale,
            read_only: !matches!(
                res.kind.as_str(),
                "page"
                    | "module"
                    | "layout"
                    | "section"
                    | "component"
                    | "instance"
                    | "token"
                    | "tokenCollection"
                    | "theme"
                    | "tokens"
                    | "asset"
                    | "model"
                    | "endpoint"
                    | "requirement"
                    | "flow"
                    | "relationship"
                    | "documentation"
                    | "data"
                    | "state"
                    | "skill"
            ),
            page_flow,
            frame_id,
        });
    }

    let visible_ids: HashSet<&str> = cards.iter().map(|c| c.identity.as_str()).collect();
    let pages: Vec<&VaultResource> = snapshot
        .resources
        .iter()
        .filter(|r| r.kind == "page")
        .collect();
    let flow_wires: Vec<PageFlowWire> = if preferences.navigation {
        derive_page_flow_wires(&pages, entry_id, &components)
    } else {
        Vec::new()
    };

    let mut wires = Vec::new();
    for (idx, fw) in flow_wires.into_iter().enumerate() {
        if !visible_ids.contains(fw.from_page.as_str())
            || !visible_ids.contains(fw.to_page.as_str())
        {
            continue;
        }
        if fw.is_conditional && !preferences.conditions {
            continue;
        }
        wires.push(ProjectedWire {
            id: format!("flow-{idx}-{}->{}", fw.from_page, fw.to_page),
            from_identity: fw.from_page,
            from_row: fw.from_row,
            to_identity: fw.to_page,
            label: fw.label,
            is_overlay: fw.is_overlay,
            is_conditional: fw.is_conditional,
            is_relationship: false,
            is_dependency: false,
        });
    }

    if preferences.components
        || preferences.assets
        || (preferences.navigation
            && resources
                .iter()
                .any(|resource| matches!(resource.kind.as_str(), "data" | "model" | "endpoint")))
    {
        let targets = resources
            .iter()
            .filter(|resource| match resource.kind.as_str() {
                "component" => preferences.components,
                "asset" | "tokenCollection" | "theme" | "token" | "tokens" => preferences.assets,
                "data" | "model" | "endpoint" => preferences.navigation,
                _ => false,
            })
            .map(|resource| (resource.identity.as_str(), resource.kind.as_str()))
            .collect::<HashMap<_, _>>();
        for page in pages
            .iter()
            .filter(|page| visible_ids.contains(page.identity.as_str()))
        {
            let mut seen = HashSet::new();
            let reverse = snapshot
                .reverse_references
                .get(&page.identity)
                .into_iter()
                .flatten();
            for target in page.references.iter().chain(reverse) {
                if !targets.contains_key(target.as_str()) {
                    continue;
                }
                if seen.insert(target) {
                    wires.push(ProjectedWire {
                        id: format!("reference-{}->{target}", page.identity),
                        from_identity: page.identity.clone(),
                        from_row: None,
                        to_identity: target.clone(),
                        label: None,
                        is_overlay: false,
                        is_conditional: false,
                        is_relationship: true,
                        is_dependency: true,
                    });
                }
            }
        }
    }

    for res in snapshot
        .resources
        .iter()
        .filter(|r| r.kind == "relationship")
    {
        let from = res
            .value
            .get("from")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let to = res
            .value
            .get("to")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if visible_ids.contains(from) && visible_ids.contains(to) {
            let label = res
                .value
                .get("relationshipType")
                .or_else(|| res.value.get("type"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            wires.push(ProjectedWire {
                id: res.identity.clone(),
                from_identity: from.to_string(),
                from_row: None,
                to_identity: to.to_string(),
                label,
                is_overlay: false,
                is_conditional: false,
                is_relationship: true,
                is_dependency: false,
            });
        }
    }

    ProjectedGraph {
        cards,
        wires,
        frames: board.frames.clone(),
    }
}
