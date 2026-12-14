use std::collections::{HashMap, HashSet};

use graphite_core::vault::VaultResource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFlowRow {
    pub row_id: String,
    pub label: String,
    pub element_kind: String,
    pub depth: usize,
    pub has_children: bool,
    pub component_ref: Option<String>,
    pub nav_target: Option<String>,
    pub is_conditional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFlowWire {
    pub from_page: String,
    pub from_row: Option<String>,
    pub to_page: String,
    pub label: Option<String>,
    pub is_overlay: bool,
    pub is_conditional: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageFlowNode {
    pub identity: String,
    pub title: String,
    pub route: Option<String>,
    pub is_entry: bool,
    pub is_overlay: bool,
    pub presentation: String,
    pub state_of_page: Option<String>,
    pub state_trigger: Option<String>,
    pub state_label: Option<String>,
    pub rows: Vec<PageFlowRow>,
}

/// Extracts structured page-flow rows and outgoing navigation/overlay wires
/// from a `page` resource's JSON value, resolving component-instance actions.
pub fn extract_page_flow_node(
    resource: &VaultResource,
    entry_page_id: Option<&str>,
    components: &HashMap<&str, &VaultResource>,
) -> PageFlowNode {
    let is_entry = entry_page_id == Some(resource.identity.as_str());
    let route = resource
        .value
        .get("route")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let presentation = resource
        .value
        .get("presentation")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("page")
        .to_string();
    let is_overlay = route.is_none()
        && resource
            .value
            .get("kind")
            .and_then(|v| v.as_str())
            .is_some_and(|k| k == "page")
        && presentation == "overlay";

    let mut rows = Vec::new();
    let mut interactions_by_source: HashMap<String, (Option<String>, bool)> = HashMap::new();

    if let Some(interactions) = resource
        .value
        .get("interactions")
        .and_then(|v| v.as_array())
    {
        for inter in interactions {
            let source = inter
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if source.is_empty() {
                continue;
            }
            let is_conditional = inter.get("condition").is_some();
            let nav_target = extract_action_target(inter.get("action"));
            interactions_by_source.insert(source.to_string(), (nav_target, is_conditional));
        }
    }

    let root_items = resource
        .value
        .get("children")
        .or_else(|| resource.value.get("composition"))
        .and_then(|v| v.as_array());
    if let Some(items) = root_items {
        collect_composition_rows(items, 0, &interactions_by_source, components, &mut rows);
    }

    let state_of = resource.value.get("stateOf").and_then(|v| v.as_object());
    let state_of_page = state_of
        .and_then(|obj| obj.get("page"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let state_trigger = state_of
        .and_then(|obj| obj.get("trigger"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let state_label = state_of
        .and_then(|obj| obj.get("label"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);

    PageFlowNode {
        identity: resource.identity.clone(),
        title: resource.name.clone(),
        route,
        is_entry,
        is_overlay,
        presentation,
        state_of_page,
        state_trigger,
        state_label,
        rows,
    }
}

fn extract_target_identity(val: Option<&serde_json::Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str()
        && !s.is_empty()
    {
        return Some(if s.contains(':') {
            s.to_string()
        } else {
            format!("page:{s}")
        });
    }
    if let Some(obj) = v.as_object() {
        let id = obj.get("id").and_then(|x| x.as_str())?;
        let kind = obj.get("kind").and_then(|x| x.as_str()).unwrap_or("page");
        if !id.is_empty() {
            return Some(format!("{kind}:{id}"));
        }
    }
    None
}

fn extract_action_target(action: Option<&serde_json::Value>) -> Option<String> {
    let obj = action?.as_object()?;
    for key in ["to", "target", "destination", "page"] {
        if let Some(id) = extract_target_identity(obj.get(key)) {
            return Some(id);
        }
    }
    None
}

fn first_component_nav_target(
    comp_id: &str,
    components: &HashMap<&str, &VaultResource>,
    depth: usize,
) -> Option<String> {
    if depth > 4 {
        return None;
    }
    let key = if comp_id.contains(':') {
        comp_id.to_string()
    } else {
        format!("component:{comp_id}")
    };
    let comp = components.get(key.as_str())?;
    let items = comp
        .value
        .get("children")
        .or_else(|| comp.value.get("composition"))
        .and_then(|v| v.as_array())?;
    find_nav_in_items(items, components, depth + 1)
}

fn find_nav_in_items(
    items: &[serde_json::Value],
    components: &HashMap<&str, &VaultResource>,
    depth: usize,
) -> Option<String> {
    for item in items {
        if let Some(target) = extract_action_target(item.get("action")) {
            return Some(target);
        }
        if let Some(comp_id) = extract_component_id(item.get("component"))
            && let Some(target) = first_component_nav_target(&comp_id, components, depth)
        {
            return Some(target);
        }
        if let Some(children) = item.get("children").and_then(|v| v.as_array())
            && let Some(target) = find_nav_in_items(children, components, depth)
        {
            return Some(target);
        }
    }
    None
}

fn extract_component_id(val: Option<&serde_json::Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    v.as_object()
        .and_then(|o| o.get("id"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
}

fn collect_composition_rows(
    items: &[serde_json::Value],
    depth: usize,
    interactions: &HashMap<String, (Option<String>, bool)>,
    components: &HashMap<&str, &VaultResource>,
    out: &mut Vec<PageFlowRow>,
) {
    for (idx, item) in items.iter().enumerate() {
        let row_id = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("row-{depth}-{idx}"));
        let component_ref = extract_component_id(item.get("component"));
        let label = item
            .get("label")
            .or_else(|| item.get("name"))
            .or_else(|| item.get("text"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                component_ref.as_deref().map(|comp_id| {
                    let key = format!("component:{comp_id}");
                    components
                        .get(key.as_str())
                        .or_else(|| components.get(comp_id))
                        .map(|comp| comp.name.clone())
                        .unwrap_or_else(|| comp_id.to_string())
                })
            })
            .unwrap_or_else(|| "Element".to_string());
        let element_kind = if component_ref.is_some() {
            "component".to_string()
        } else {
            item.get("type")
                .or_else(|| item.get("kind"))
                .and_then(|v| v.as_str())
                .unwrap_or("block")
                .to_string()
        };
        let children = item.get("children").and_then(|v| v.as_array());
        let has_children = children.is_some_and(|c| !c.is_empty());

        let (mut nav_target, mut is_conditional) =
            interactions.get(&row_id).cloned().unwrap_or((None, false));

        if nav_target.is_none() {
            nav_target = extract_action_target(item.get("action"));
            if item.get("condition").is_some() {
                is_conditional = true;
            }
        }
        if nav_target.is_none()
            && let Some(comp_id) = &component_ref
        {
            nav_target = first_component_nav_target(comp_id, components, 0);
        }

        out.push(PageFlowRow {
            row_id,
            label,
            element_kind,
            depth,
            has_children,
            component_ref,
            nav_target,
            is_conditional,
        });

        if let Some(child_arr) = children {
            collect_composition_rows(child_arr, depth + 1, interactions, components, out);
        }
    }
}

/// Derives directed page-flow wires across all pages in a snapshot.
pub fn derive_page_flow_wires(
    pages: &[&VaultResource],
    entry_page_id: Option<&str>,
    components: &HashMap<&str, &VaultResource>,
) -> Vec<PageFlowWire> {
    let overlay_ids: HashSet<String> = pages
        .iter()
        .filter_map(|p| {
            let node = extract_page_flow_node(p, entry_page_id, components);
            node.is_overlay.then_some(node.identity)
        })
        .collect();

    let mut wires = Vec::new();
    for page in pages {
        let node = extract_page_flow_node(page, entry_page_id, components);
        for row in node.rows {
            if let Some(target) = row.nav_target {
                let target_id = if target.contains(':') {
                    target
                } else {
                    format!("page:{target}")
                };
                let is_overlay = overlay_ids.contains(&target_id);
                wires.push(PageFlowWire {
                    from_page: node.identity.clone(),
                    from_row: Some(row.row_id),
                    to_page: target_id,
                    label: Some(row.label),
                    is_overlay,
                    is_conditional: row.is_conditional,
                });
            }
        }
        if let Some(parent_page) = node.state_of_page {
            let trigger_kind = node.state_trigger.as_deref().unwrap_or("action");
            let is_api = trigger_kind == "api";
            let prefix = if is_api { "API" } else { "Click" };
            let wire_label = match node.state_label.as_deref().map(str::trim) {
                Some(lbl) if !lbl.is_empty() => {
                    if !is_api && lbl.to_ascii_lowercase().starts_with("click") {
                        lbl.to_string()
                    } else {
                        format!("{prefix}: {lbl}")
                    }
                }
                _ => {
                    if is_api {
                        "API state".to_string()
                    } else {
                        "Button state".to_string()
                    }
                }
            };
            wires.push(PageFlowWire {
                from_page: parent_page,
                from_row: None,
                to_page: node.identity.clone(),
                label: Some(wire_label),
                is_overlay: false,
                is_conditional: is_api,
            });
        }
    }
    wires
}
