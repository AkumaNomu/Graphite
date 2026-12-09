use graphite_core::vault::VaultResource;
use serde_json::Value;

use crate::atlas::presentation::AtlasLens;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteEntryKind {
    Lens(AtlasLens),
    Command(&'static str),
    Resource(String),
    CompositionRow {
        resource_identity: String,
        row_id: String,
    },
}

#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub search_text: String,
    pub kind: PaletteEntryKind,
}

fn collect_composition_entries(
    resource: &VaultResource,
    nodes: &[Value],
    entries: &mut Vec<PaletteEntry>,
) {
    for node in nodes {
        let row_id = node.get("id").and_then(Value::as_str).unwrap_or("").trim();
        let row_label = node
            .get("label")
            .or_else(|| node.get("name"))
            .or_else(|| node.get("text"))
            .or_else(|| node.get("component"))
            .or_else(|| node.get("type"))
            .and_then(Value::as_str)
            .unwrap_or(row_id)
            .trim();
        if !row_id.is_empty() && !row_label.is_empty() {
            entries.push(PaletteEntry {
                id: format!("row:{}:{}", resource.identity, row_id),
                label: format!("{} · {}", resource.name, row_label),
                detail: format!(
                    "Element in {} ({})",
                    resource.identity, resource.relative_path
                ),
                search_text: format!(
                    "{} {} {} {} {}",
                    resource.name, resource.identity, resource.relative_path, row_id, row_label
                )
                .to_ascii_lowercase(),
                kind: PaletteEntryKind::CompositionRow {
                    resource_identity: resource.identity.clone(),
                    row_id: row_id.to_string(),
                },
            });
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            collect_composition_entries(resource, children, entries);
        }
    }
}

pub fn build_palette_entries(resources: &[VaultResource], query: &str) -> Vec<PaletteEntry> {
    let q = query.trim().to_ascii_lowercase();
    let mut entries: Vec<PaletteEntry> = AtlasLens::ALL
        .into_iter()
        .map(|lens| {
            let label = format!("Lens: {}", lens.label());
            let detail = format!("Filter board to {} lens", lens.label());
            let search_text = format!("{label} {detail}").to_ascii_lowercase();
            PaletteEntry {
                id: lens.palette_id().to_string(),
                label,
                detail,
                search_text,
                kind: PaletteEntryKind::Lens(lens),
            }
        })
        .collect();

    let commands: [(&str, &str, &str, &'static str); 14] = [
        (
            "cmd:fit",
            "Fit All Cards",
            "Center and zoom to fit the board",
            "fit",
        ),
        (
            "cmd:arrange",
            "Arrange Board",
            "Layered arrange cards on the board",
            "arrange",
        ),
        (
            "cmd:undo",
            "Undo",
            "Undo last vault resource or board edit",
            "undo",
        ),
        ("cmd:redo", "Redo", "Redo last undone edit", "redo"),
        (
            "cmd:minimap",
            "Toggle Minimap",
            "Show or hide board minimap",
            "toggle_minimap",
        ),
        (
            "cmd:focus-subgraph",
            "Toggle Focus Subgraph",
            "Isolate selected card neighborhood",
            "toggle_focus_subgraph",
        ),
        (
            "cmd:new-page",
            "Create Page",
            "Add a new page resource",
            "new_page",
        ),
        (
            "cmd:new-overlay",
            "Create Overlay Page",
            "Add a new overlay presentation page",
            "new_overlay",
        ),
        (
            "cmd:new-component",
            "Create Component",
            "Add a new reusable component",
            "new_component",
        ),
        (
            "cmd:new-flow",
            "Create Flow",
            "Add a new user/system flow",
            "new_flow",
        ),
        (
            "cmd:new-token",
            "Create Design Token",
            "Add a new design token",
            "new_token",
        ),
        (
            "cmd:new-model",
            "Create Data Model",
            "Add a new schema model",
            "new_model",
        ),
        (
            "cmd:new-endpoint",
            "Create Endpoint",
            "Add a new API endpoint",
            "new_endpoint",
        ),
        (
            "cmd:new-skill",
            "Create Skill",
            "Add a new project Markdown skill",
            "new_skill",
        ),
    ];
    for (id, label, detail, cmd) in commands {
        entries.push(PaletteEntry {
            id: id.to_string(),
            label: label.to_string(),
            detail: detail.to_string(),
            search_text: format!("{label} {detail} {cmd}").to_ascii_lowercase(),
            kind: PaletteEntryKind::Command(cmd),
        });
    }

    for res in resources {
        entries.push(PaletteEntry {
            id: res.identity.clone(),
            label: res.name.clone(),
            detail: format!("{} · {}", res.identity, res.relative_path),
            search_text: format!(
                "{} {} {} {}",
                res.name, res.identity, res.kind, res.relative_path
            )
            .to_ascii_lowercase(),
            kind: PaletteEntryKind::Resource(res.identity.clone()),
        });
        if let Some(nodes) = res
            .value
            .get("children")
            .or_else(|| res.value.get("composition"))
            .and_then(Value::as_array)
        {
            collect_composition_entries(res, nodes, &mut entries);
        }
        if let Some(templates) = res.value.get("templates").and_then(Value::as_array) {
            collect_composition_entries(res, templates, &mut entries);
        }
    }

    if !q.is_empty() {
        entries.retain(|e| e.search_text.contains(&q));
    }
    entries.truncate(48);
    entries
}
