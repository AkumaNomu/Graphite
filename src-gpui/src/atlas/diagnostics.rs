use std::collections::HashSet;

use graphite_core::vault::VaultSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Advisory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasDiagnosticItem {
    pub code: String,
    pub message: String,
    pub severity: DiagnosticSeverity,
    pub relative_path: String,
    pub resource_identity: Option<String>,
    pub staged_operation_id: Option<String>,
    pub is_recovery: bool,
}

/// Combines core vault diagnostics with behavioral checks (entry route, orphan pages,
/// broken flow/state references) and sorts recovery items first.
pub fn collect_atlas_diagnostics(snapshot: &VaultSnapshot) -> Vec<AtlasDiagnosticItem> {
    let mut items = Vec::new();
    let known_ids: HashSet<&str> = snapshot
        .resources
        .iter()
        .map(|r| r.identity.as_str())
        .collect();

    for d in &snapshot.diagnostics {
        let is_recovery =
            d.code.contains("STAGED") || d.code.contains("RECOVERY") || d.recovery_id.is_some();
        let severity = if is_recovery
            || d.code.contains("ERROR")
            || d.code.contains("BROKEN")
            || d.code.contains("INVALID")
        {
            DiagnosticSeverity::Error
        } else {
            DiagnosticSeverity::Advisory
        };
        items.push(AtlasDiagnosticItem {
            code: d.code.clone(),
            message: d.message.clone(),
            severity,
            relative_path: d.relative_path.clone(),
            resource_identity: d.resource_identity.clone(),
            staged_operation_id: d.recovery_id.clone(),
            is_recovery,
        });
    }

    let pages: Vec<_> = snapshot
        .resources
        .iter()
        .filter(|r| r.kind == "page")
        .collect();
    if !pages.is_empty() && snapshot.entry.is_none() {
        items.push(AtlasDiagnosticItem {
            code: "MISSING_ENTRY_PAGE".to_string(),
            message: "Vault has pages but no entry page is configured in vault.json.".to_string(),
            severity: DiagnosticSeverity::Advisory,
            relative_path: "vault.json".to_string(),
            resource_identity: pages.first().map(|p| p.identity.clone()),
            staged_operation_id: None,
            is_recovery: false,
        });
    }

    for res in &snapshot.resources {
        if res.kind == "flow"
            && let Some(steps) = res.value.get("steps").and_then(|v| v.as_array())
        {
            for step in steps {
                if let Some(target) = step.get("target").and_then(|v| v.as_str()) {
                    let normalized = if target.contains(':') {
                        target.to_string()
                    } else {
                        format!("page:{target}")
                    };
                    if !known_ids.contains(normalized.as_str()) {
                        items.push(AtlasDiagnosticItem {
                            code: "BROKEN_FLOW_TARGET".to_string(),
                            message: format!(
                                "Flow '{}' references missing target '{}'.",
                                res.name, normalized
                            ),
                            severity: DiagnosticSeverity::Error,
                            relative_path: res.relative_path.clone(),
                            resource_identity: Some(res.identity.clone()),
                            staged_operation_id: None,
                            is_recovery: false,
                        });
                    }
                }
            }
        }
        if res.kind == "page"
            && !matches!(
                res.value.get("presentation").and_then(|v| v.as_str()),
                Some("overlay" | "loading" | "error" | "unauthorized" | "maintenance")
            )
            && res
                .value
                .get("route")
                .and_then(|v| v.as_str())
                .is_none_or(|r| r.trim().is_empty())
        {
            items.push(AtlasDiagnosticItem {
                code: "PAGE_MISSING_ROUTE".to_string(),
                message: format!("Page '{}' has no route defined.", res.name),
                severity: DiagnosticSeverity::Advisory,
                relative_path: res.relative_path.clone(),
                resource_identity: Some(res.identity.clone()),
                staged_operation_id: None,
                is_recovery: false,
            });
        }
    }

    items.sort_by_key(|item| {
        let priority = if item.is_recovery {
            0u8
        } else if item.severity == DiagnosticSeverity::Error {
            1
        } else if item.code != "UNUSED_RESOURCE" {
            2
        } else {
            3
        };
        (priority, item.code.clone(), item.relative_path.clone())
    });
    items
}
