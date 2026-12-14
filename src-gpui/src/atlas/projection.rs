use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use graphite_core::vault::{
    VaultBoard, VaultBoardFrame, VaultBoardPreferences, VaultPageMode, VaultResource, VaultSnapshot,
};

use crate::atlas::design::{
    DesignCardPreview, collect_token_map, extract_design_card_preview, is_design_resource,
};
use crate::atlas::page_flow::{
    PageFlowNode, PageFlowWire, derive_page_flow_wires, extract_page_flow_node,
};
use crate::atlas::presentation::{AtlasLens, resource_matches_lens};
use crate::atlas::session::TraceViewportMode;
use crate::atlas::skills::is_skill_resource;

pub const CARD_WIDTH_STANDARD: f32 = 240.0;
pub const CARD_WIDTH_COMPONENT: f32 = 220.0;
pub const CARD_WIDTH_WIDE: f32 = 240.0;
pub const CARD_BASE_HEIGHT: f32 = 132.0;
pub const CARD_ROW_HEIGHT: f32 = 26.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WireKind {
    Navigation,
    Composition,
    Data,
}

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
    pub design_preview: Option<Arc<DesignCardPreview>>,
    pub frame_id: Option<String>,
    pub is_global: bool,
    pub global_badges: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedWire {
    pub id: String,
    pub from_identity: String,
    pub from_row: Option<String>,
    pub to_identity: String,
    pub label: Option<String>,
    pub wire_kind: WireKind,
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
    selected: &HashSet<String>,
) -> ProjectedGraph {
    project_graph_with_viewport(
        snapshot,
        board,
        lens,
        preferences,
        selected,
        TraceViewportMode::Desktop,
    )
}

/// Projects vault resources and board preferences using the active Desktop or Mobile page frame mode.
pub fn project_graph_with_viewport(
    snapshot: &VaultSnapshot,
    board: &VaultBoard,
    lens: AtlasLens,
    preferences: &VaultBoardPreferences,
    _selected: &HashSet<String>,
    viewport_mode: TraceViewportMode,
) -> ProjectedGraph {
    let entry_id = snapshot.entry.as_deref();

    let components: HashMap<&str, &VaultResource> = snapshot
        .resources
        .iter()
        .filter(|r| r.kind == "component")
        .map(|r| (r.identity.as_str(), r))
        .collect();
    let token_map = collect_token_map(&snapshot.resources);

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

    // Detect global layout components: components referenced by >= 60% of visible pages (at least 3).
    let visible_pages: Vec<&VaultResource> = resources
        .iter()
        .copied()
        .filter(|r| r.kind == "page")
        .collect();
    let visible_component_names: HashMap<&str, &str> = resources
        .iter()
        .filter(|r| r.kind == "component")
        .map(|r| (r.identity.as_str(), r.name.as_str()))
        .collect();
    let mut component_page_counts: HashMap<&str, usize> = HashMap::new();
    let mut page_component_refs: HashMap<&str, Vec<&str>> = HashMap::new();
    for page in &visible_pages {
        let mut seen = HashSet::new();
        let reverse = snapshot
            .reverse_references
            .get(&page.identity)
            .into_iter()
            .flatten();
        for target in page.references.iter().chain(reverse) {
            if visible_component_names.contains_key(target.as_str()) && seen.insert(target.as_str())
            {
                *component_page_counts.entry(target.as_str()).or_default() += 1;
                page_component_refs
                    .entry(page.identity.as_str())
                    .or_default()
                    .push(target.as_str());
            }
        }
    }
    let page_count = visible_pages.len();
    let global_component_ids: HashSet<&str> = component_page_counts
        .into_iter()
        .filter(|&(_, count)| page_count >= 3 && count >= 3 && count * 5 >= page_count * 3)
        .map(|(id, _)| id)
        .collect();

    let compact = matches!(preferences.page_mode, VaultPageMode::Compact);
    let mut cards = Vec::with_capacity(resources.len());
    let base_y = if global_component_ids.is_empty() {
        72.0
    } else {
        216.0
    };
    let mut col_y: [f32; 3] = [base_y, base_y, base_y];
    let mut global_x = 72.0_f32;
    let mut has_global_frame_members = false;
    let snap24 = |v: f32| (v / 24.0).round() * 24.0;
    for res in &resources {
        let card_kind = if is_skill_resource(res) {
            "skill".to_string()
        } else {
            res.kind.clone()
        };
        let is_global = global_component_ids.contains(res.identity.as_str());
        let mut frame_id = frame_member_map.get(res.identity.as_str()).cloned();
        if is_global && frame_id.is_none() {
            frame_id = Some("__global-layout".to_string());
            has_global_frame_members = true;
        }
        let mut global_badges: Vec<String> = if res.kind == "page" {
            page_component_refs
                .get(res.identity.as_str())
                .into_iter()
                .flatten()
                .filter(|id| global_component_ids.contains(**id))
                .filter_map(|id| {
                    visible_component_names
                        .get(*id)
                        .map(|name| (*name).to_string())
                })
                .collect()
        } else {
            Vec::new()
        };
        global_badges.sort();
        global_badges.dedup();

        let design_preview = if is_design_resource(res) {
            Some(Arc::new(extract_design_card_preview(res, &token_map)))
        } else {
            None
        };
        let is_color_token = design_preview.as_ref().is_some_and(|p| p.is_color_token);
        let is_typography_token = design_preview
            .as_ref()
            .is_some_and(|p| p.is_typography_token);

        let is_mobile = viewport_mode == TraceViewportMode::Mobile;
        let width = if is_color_token {
            if compact { 140.0 } else { 200.0 }
        } else if is_typography_token {
            if compact { 220.0 } else { 320.0 }
        } else if res.kind == "page" {
            if compact {
                if is_mobile { 176.0 } else { 208.0 }
            } else if is_mobile {
                208.0
            } else {
                280.0
            }
        } else if compact {
            200.0
        } else if res.kind == "component" {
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
        let height = if is_color_token {
            if compact { 140.0 } else { 200.0 }
        } else if is_typography_token {
            if compact { 96.0 } else { 288.0 }
        } else if compact {
            if res.kind == "component" {
                64.0
            } else if res.kind == "page" && is_mobile {
                92.0
            } else if res.kind == "page" {
                84.0
            } else {
                72.0
            }
        } else if res.kind == "page" {
            if is_mobile {
                (106.0 + (row_count as f32) * 25.0).max(248.0)
            } else {
                (94.0 + (row_count as f32) * 25.0).max(176.0)
            }
        } else if res.kind == "component" {
            74.0
        } else if let Some(preview) = &design_preview {
            let has_meta = preview.font_family.is_some() || preview.corner_radius.is_some();
            if has_meta { 174.0 } else { 142.0 }
        } else if matches!(res.kind.as_str(), "token" | "theme") {
            132.0
        } else {
            CARD_BASE_HEIGHT
        };

        let (x, y) = if let Some(&(bx, by)) = pos_map.get(res.identity.as_str()) {
            (snap24(bx), snap24(by))
        } else if is_global {
            let x = snap24(global_x);
            global_x += width + 24.0;
            (x, 72.0)
        } else {
            let lane = match res.kind.as_str() {
                "page" => 0,
                "endpoint" | "flow" | "relationship" => 1,
                _ => 2,
            };
            let lane_step = if compact {
                248.0
            } else if is_mobile {
                276.0
            } else {
                348.0
            };
            let x = 72.0 + (lane as f32) * lane_step;
            let y = snap24(col_y[lane]);
            col_y[lane] = snap24(y + height + if compact { 16.0 } else { 24.0 });
            (x, y)
        };

        let subtitle = if res.kind == "page" {
            if let Some(parent_id) = page_flow.as_ref().and_then(|p| p.state_of_page.as_deref()) {
                let parent_name = snapshot
                    .resources
                    .iter()
                    .find(|r| r.identity == parent_id)
                    .map(|r| r.name.as_str())
                    .unwrap_or(parent_id);
                let trigger = page_flow
                    .as_ref()
                    .and_then(|p| p.state_trigger.as_deref())
                    .unwrap_or("action");
                let trig_tag = if trigger == "api" { "API" } else { "Click" };
                match page_flow.as_ref().and_then(|p| p.state_label.as_deref()) {
                    Some(lbl) => format!("State of {parent_name} · {trig_tag}: {lbl}"),
                    None => format!("State of {parent_name} · {trig_tag}"),
                }
            } else {
                page_flow
                    .as_ref()
                    .and_then(|p| p.route.clone())
                    .unwrap_or_else(|| "overlay".to_string())
            }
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
        } else if res.kind == "theme" {
            let count = res
                .value
                .get("tokens")
                .and_then(|v| v.as_object())
                .map_or(0, |m| m.len());
            if count > 0 {
                format!("{count} {}", if count == 1 { "token" } else { "tokens" })
            } else {
                "Theme palette".to_string()
            }
        } else if res.kind == "token" {
            let ty = res
                .value
                .get("type")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("token");
            let mut chars = ty.chars();
            let category = match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "Token".to_string(),
            };
            let val = res
                .value
                .get("value")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty());
            match val {
                Some(v) => format!("{category} · {v}"),
                None => category,
            }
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
            kind: card_kind,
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
            design_preview,
            frame_id,
            is_global,
            global_badges,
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
            wire_kind: WireKind::Navigation,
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
                let Some(&target_kind) = targets.get(target.as_str()) else {
                    continue;
                };
                if global_component_ids.contains(target.as_str()) {
                    continue;
                }
                if seen.insert(target) {
                    let wire_kind = match target_kind {
                        "data" | "model" | "endpoint" => WireKind::Data,
                        _ => WireKind::Composition,
                    };
                    wires.push(ProjectedWire {
                        id: format!("reference-{}->{target}", page.identity),
                        from_identity: page.identity.clone(),
                        from_row: None,
                        to_identity: target.clone(),
                        label: None,
                        wire_kind,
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
                wire_kind: WireKind::Navigation,
                is_overlay: false,
                is_conditional: false,
                is_relationship: true,
                is_dependency: false,
            });
        }
    }

    let mut frames = board.frames.clone();
    if has_global_frame_members && !frames.iter().any(|f| f.id == "__global-layout") {
        frames.insert(
            0,
            VaultBoardFrame {
                id: "__global-layout".into(),
                name: "Global Layout".into(),
                x: 48.0,
                y: 24.0,
                width: 480.0,
                height: 120.0,
                parent_frame_id: None,
                extra: Default::default(),
            },
        );
    }

    ProjectedGraph {
        cards,
        wires,
        frames,
    }
}
