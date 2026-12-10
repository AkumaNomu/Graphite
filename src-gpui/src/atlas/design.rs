use std::collections::{HashMap, HashSet};

use graphite_core::vault::VaultResource;
use serde_json::Value;

pub fn is_design_resource(resource: &VaultResource) -> bool {
    matches!(
        resource.kind.as_str(),
        "theme" | "token" | "tokenCollection" | "tokens"
    )
}

pub fn design_preview_fields(resource: &VaultResource) -> Vec<(&str, &Value)> {
    let Some(fields) = resource.value.as_object() else {
        return vec![("value", &resource.value)];
    };
    let mut preview = Vec::new();
    for (label, value) in fields {
        match label.as_str() {
            "kind" | "id" | "name" => {}
            "tokens" | "palette" => {
                if let Some(children) = value.as_object() {
                    preview.extend(children.iter().map(|(key, value)| (key.as_str(), value)));
                }
            }
            label => preview.push((label, value)),
        }
    }
    preview
}

pub fn design_color(value: &str) -> Option<u32> {
    let hex = value.trim().strip_prefix('#')?;
    let channels = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        3 => {
            let red = (channels >> 8) * 17;
            let green = ((channels >> 4) & 15) * 17;
            let blue = (channels & 15) * 17;
            Some((red << 16) | (green << 8) | blue)
        }
        6 => Some(channels),
        _ => None,
    }
}

/// Resolves token alias chains (e.g. `"{color.bg}"` or `"token:bg"`) with cycle protection.
pub fn resolve_token_value(
    raw_value: &str,
    tokens: &HashMap<String, String>,
) -> Result<String, &'static str> {
    let mut current = raw_value.trim().to_string();
    let mut visited = HashSet::new();
    for _ in 0..16 {
        if !visited.insert(current.clone()) {
            return Err("TOKEN_ALIAS_CYCLE");
        }
        let next_key = if current.starts_with('{') && current.ends_with('}') && current.len() > 2 {
            Some(current[1..current.len() - 1].trim().to_string())
        } else if let Some(rest) = current.strip_prefix("token:") {
            Some(rest.trim().to_string())
        } else {
            None
        };
        match next_key {
            Some(key) => {
                if let Some(resolved) = tokens.get(&key) {
                    current = resolved.clone();
                } else {
                    return Ok(current);
                }
            }
            None => return Ok(current),
        }
    }
    Err("TOKEN_ALIAS_DEPTH")
}

pub fn collect_token_map(resources: &[VaultResource]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for res in resources {
        if res.kind != "token" {
            continue;
        }
        let alias = res.value.get("alias").and_then(token_alias);
        let value = alias.or_else(|| {
            res.value
                .get("value")
                .unwrap_or(&res.value)
                .as_str()
                .map(str::to_owned)
        });
        if let Some(value) = value {
            map.insert(res.id.clone(), value.clone());
            map.insert(res.identity.clone(), value);
        }
    }
    map
}

pub fn token_alias(value: &Value) -> Option<String> {
    match value {
        Value::String(id) if id.starts_with("token:") => Some(id.clone()),
        Value::String(id) => Some(format!("token:{id}")),
        Value::Object(_) if value.get("kind")?.as_str()? == "token" => {
            Some(format!("token:{}", value.get("id")?.as_str()?))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resource(kind: &str, id: &str, value: Value) -> VaultResource {
        VaultResource {
            identity: format!("{kind}:{id}"),
            kind: kind.into(),
            id: id.into(),
            name: id.into(),
            relative_path: "design.json".into(),
            value,
            references: Vec::new(),
            fingerprint: String::new(),
            stale: false,
        }
    }

    #[test]
    fn design_preview_reads_custom_theme_fields_and_aliases() {
        let theme = resource(
            "theme",
            "research-dashboard",
            json!({
                "id": "research-dashboard",
                "tokens": { "surface.stale": "token:surface.warning" },
                "palette": { "alert": "#f81" },
                "cornerRadius": 13.5,
            }),
        );
        let resources = [
            resource(
                "token",
                "surface.warning",
                json!({"alias":{"kind":"token","id":"base.amber"}}),
            ),
            resource("token", "base.amber", json!("#FF8811")),
        ];
        let tokens = collect_token_map(&resources);
        assert!(is_design_resource(&theme));
        let fields = design_preview_fields(&theme);
        assert_eq!(fields.len(), 3);
        let alias = fields
            .iter()
            .find(|(label, _)| *label == "surface.stale")
            .unwrap()
            .1;
        let resolved = resolve_token_value(alias.as_str().unwrap(), &tokens).unwrap();
        assert_eq!(design_color(&resolved), design_color("#f81"));
        assert_eq!(design_color("13.5"), None);
    }
}
