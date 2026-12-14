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

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCardPreview {
    pub colors: Vec<(String, u32)>,
    pub font_family: Option<String>,
    pub corner_radius: Option<f32>,
    pub token_count: usize,
    pub is_color_token: bool,
    pub color_hex: Option<String>,
    pub is_typography_token: bool,
}

fn collect_hex_colors(
    value: &Value,
    label_hint: &str,
    tokens: &HashMap<String, String>,
    out: &mut Vec<(String, u32)>,
) {
    if out.len() >= 6 {
        return;
    }
    match value {
        Value::String(raw) => {
            let resolved = resolve_token_value(raw, tokens).unwrap_or_else(|_| raw.clone());
            if let Some(rgb) = design_color(&resolved) {
                out.push((label_hint.to_string(), rgb));
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if matches!(k.as_str(), "kind" | "id" | "name") {
                    continue;
                }
                collect_hex_colors(v, k, tokens, out);
                if out.len() >= 6 {
                    break;
                }
            }
        }
        _ => {}
    }
}

fn find_string_field<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let obj = value.as_object()?;
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return Some(s.trim());
        }
    }
    for v in obj.values() {
        if let Some(found) = find_string_field(v, keys) {
            return Some(found);
        }
    }
    None
}

fn find_number_field(value: &Value, keys: &[&str]) -> Option<f32> {
    let obj = value.as_object()?;
    for key in keys {
        if let Some(n) = obj.get(*key).and_then(Value::as_f64) {
            return Some(n as f32);
        }
        if let Some(s) = obj.get(*key).and_then(Value::as_str)
            && let Ok(n) = s.trim().trim_end_matches("px").trim().parse::<f32>()
        {
            return Some(n);
        }
    }
    for v in obj.values() {
        if let Some(found) = find_number_field(v, keys) {
            return Some(found);
        }
    }
    None
}

pub fn extract_design_card_preview(
    resource: &VaultResource,
    tokens: &HashMap<String, String>,
) -> DesignCardPreview {
    let mut colors = Vec::new();
    collect_hex_colors(&resource.value, &resource.name, tokens, &mut colors);

    let token_type = resource
        .value
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);

    let mut font_family = find_string_field(
        &resource.value,
        &[
            "fontFamily",
            "font",
            "headingFont",
            "bodyFont",
            "displayFont",
            "monoFont",
        ],
    )
    .map(str::to_owned);
    if font_family.is_none()
        && token_type.as_deref() == Some("typography")
        && let Some(raw) = resource.value.get("value").and_then(Value::as_str)
        && !raw.trim().is_empty()
    {
        font_family = Some(raw.trim().to_string());
    }

    let corner_radius = find_number_field(
        &resource.value,
        &["cornerRadius", "borderRadius", "radius", "roundedness"],
    );

    let token_count = design_preview_fields(resource).len();
    let is_color_token = resource.kind == "token"
        && (token_type.as_deref() == Some("color")
            || (!colors.is_empty() && font_family.is_none()));
    let color_hex = if is_color_token {
        colors.first().map(|(_, rgb)| format!("#{:06X}", rgb))
    } else {
        None
    };
    let is_typography_token = resource.kind == "token"
        && (token_type.as_deref() == Some("typography")
            || (font_family.is_some() && colors.is_empty()));

    DesignCardPreview {
        colors,
        font_family,
        corner_radius,
        token_count,
        is_color_token,
        color_hex,
        is_typography_token,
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
