use graphite_core::vault::VaultResource;

#[derive(Debug, Clone)]
pub struct ResourcePickerOption {
    pub identity: String,
    pub label: String,
    pub kind: String,
    pub route: Option<String>,
}

pub fn filter_picker_options(
    resources: &[VaultResource],
    allowed_kinds: &[&str],
    query: &str,
) -> Vec<ResourcePickerOption> {
    let q = query.trim().to_ascii_lowercase();
    resources
        .iter()
        .filter(|r| allowed_kinds.is_empty() || allowed_kinds.contains(&r.kind.as_str()))
        .filter(|r| {
            q.is_empty()
                || r.name.to_ascii_lowercase().contains(&q)
                || r.identity.to_ascii_lowercase().contains(&q)
        })
        .map(|r| ResourcePickerOption {
            identity: r.identity.clone(),
            label: r.name.clone(),
            kind: r.kind.clone(),
            route: r
                .value
                .get("route")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        })
        .collect()
}
