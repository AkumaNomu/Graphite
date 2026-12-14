use serde_json::{Map, Value, json};

pub const PAGE_TYPE_OPTIONS: &[(&str, &str)] = &[
    ("page", "Page"),
    ("not-found", "404"),
    ("error", "Error"),
    ("loading", "Loading"),
    ("unauthorized", "Auth Gate"),
    ("maintenance", "Offline"),
    ("redirect", "Redirect"),
    ("overlay", "Overlay"),
];

pub fn is_valid_page_presentation(presentation: &str) -> bool {
    matches!(
        presentation,
        "page"
            | "overlay"
            | "not-found"
            | "error"
            | "loading"
            | "unauthorized"
            | "maintenance"
            | "redirect"
    )
}

pub fn is_route_free_presentation(presentation: &str) -> bool {
    matches!(presentation, "overlay" | "loading")
}

pub fn page_presentation_badge(presentation: &str) -> Option<&'static str> {
    match presentation {
        "overlay" => Some("OVERLAY"),
        "not-found" => Some("404"),
        "error" => Some("ERROR"),
        "loading" => Some("LOADING"),
        "unauthorized" => Some("AUTH"),
        "maintenance" => Some("OFFLINE"),
        "redirect" => Some("REDIRECT"),
        _ => None,
    }
}

pub fn page_presentation_route_hint(presentation: &str) -> &'static str {
    match presentation {
        "overlay" | "loading" => "Route-free page type",
        "not-found" => "Fallback route (/*, *, /404, or /prefix/*)",
        "redirect" => "Source route or wildcard (/old/*)",
        "error" => "Optional route (e.g. /500, /error) or route-free",
        "unauthorized" => "Optional route (e.g. /401, /403) or route-free",
        "maintenance" => "Optional route (e.g. /maintenance) or route-free",
        _ => "Path starting with / (e.g. /settings)",
    }
}

pub fn build_inline_edit_patch(resource: &Value, field: &str, text: &str) -> Result<Value, String> {
    let mut patch = Map::new();
    match field {
        "name" => {
            let name = text.trim();
            if name.is_empty() {
                return Err("Name is required.".into());
            }
            patch.insert(field.into(), json!(name));
        }
        "route" => {
            let route = text.trim();
            patch.insert(
                field.into(),
                if route.is_empty() {
                    Value::Null
                } else {
                    json!(route)
                },
            );
        }
        "presentation" => {
            let presentation = text.trim();
            if !is_valid_page_presentation(presentation) {
                return Err(
                    "Presentation must be page, overlay, not-found, error, loading, unauthorized, maintenance, or redirect."
                        .into(),
                );
            }
            patch.insert(field.into(), json!(presentation));
            if is_route_free_presentation(presentation) {
                patch.insert("route".into(), Value::Null);
            }
        }
        "access" => {
            let access = text.trim();
            if !matches!(access, "" | "public" | "authenticated" | "restricted") {
                return Err("Access must be public, authenticated, or restricted.".into());
            }
            patch.insert(
                field.into(),
                json!(if access.is_empty() { "public" } else { access }),
            );
        }
        "purpose" => {
            patch.insert(field.into(), json!(text.trim()));
        }
        "instructions" => {
            let lines = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if resource.get("prompts").is_some_and(Value::is_array)
                || resource.get("instructions").is_none()
            {
                patch.insert("prompts".into(), json!(lines));
            } else {
                patch.insert("instructions".into(), json!(text.trim()));
            }
        }
        "states" | "interactions" => {
            let value = parse_json_of_kind(text, "array", Value::is_array)?;
            patch.insert(field.into(), value);
        }
        "props" => {
            let value = parse_json_of_kind(text, "object", Value::is_object)?;
            patch.insert(field.into(), value);
        }
        "variants" => {
            let value = parse_json_of_kind(text, "array", Value::is_array)?;
            patch.insert(field.into(), value);
        }
        "children" | "composition" => {
            let value = parse_json_of_kind(text, "array", Value::is_array)?;
            let key = if resource.get("children").is_some() {
                "children"
            } else {
                "composition"
            };
            patch.insert(key.into(), value);
        }
        other if other.starts_with("variant:") && other.ends_with(":name") => {
            let idx_str = &other["variant:".len()..other.len() - ":name".len()];
            let index: usize = idx_str
                .parse()
                .map_err(|_| "Invalid variant index.".to_string())?;
            let name = text.trim();
            if name.is_empty() {
                return Err("Variant name is required.".into());
            }
            let mut variants = resource
                .get("variants")
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| "Variants list not found.".to_string())?;
            let Some(item) = variants.get_mut(index).and_then(Value::as_object_mut) else {
                return Err("Variant no longer exists.".into());
            };
            item.insert("name".into(), json!(name));
            patch.insert("variants".into(), Value::Array(variants));
        }
        other
            if (other.starts_with("children:") || other.starts_with("composition:"))
                && other.ends_with(":name") =>
        {
            let (key, rest) = if let Some(rest) = other.strip_prefix("children:") {
                ("children", rest)
            } else {
                ("composition", &other["composition:".len()..])
            };
            let idx_str = &rest[..rest.len() - ":name".len()];
            let index: usize = idx_str
                .parse()
                .map_err(|_| "Invalid composition index.".to_string())?;
            let name = text.trim();
            if name.is_empty() {
                return Err("Element name is required.".into());
            }
            let mut items = resource
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| "Composition list not found.".to_string())?;
            let Some(item) = items.get_mut(index).and_then(Value::as_object_mut) else {
                return Err("Element no longer exists.".into());
            };
            item.insert("name".into(), json!(name));
            if item.get("component").is_none()
                && let Some(props) = item.get_mut("props").and_then(Value::as_object_mut)
                && props.get("text").is_some_and(Value::is_string)
            {
                props.insert("text".into(), json!(name));
            }
            patch.insert(key.into(), Value::Array(items));
        }
        field if field.starts_with("state-name:") || field.starts_with("state-summary:") => {
            let (is_name, idx_str) = if let Some(rest) = field.strip_prefix("state-name:") {
                (true, rest)
            } else {
                (false, field.strip_prefix("state-summary:").unwrap_or(""))
            };
            let index: usize = idx_str
                .parse()
                .map_err(|_| "Invalid state index.".to_string())?;
            let mut items = resource
                .get("states")
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| "States list not found.".to_string())?;
            let Some(slot) = items.get_mut(index) else {
                return Err("State no longer exists.".into());
            };
            let trimmed = text.trim();
            if is_name {
                if trimmed.is_empty() {
                    return Err("State name is required.".into());
                }
                let slug_base: String = trimmed
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
                    .split('-')
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join("-");
                let new_id = if slug_base.is_empty() {
                    format!("state-{}", index + 1)
                } else {
                    slug_base
                };
                match slot {
                    Value::Object(map) => {
                        map.insert("id".into(), json!(new_id));
                        map.insert("name".into(), json!(trimmed));
                    }
                    _ => {
                        *slot = json!({
                            "id": new_id,
                            "name": trimmed,
                        });
                    }
                }
            } else {
                match slot {
                    Value::Object(map) => {
                        if trimmed.is_empty() {
                            map.remove("summary");
                        } else {
                            map.insert("summary".into(), json!(trimmed));
                        }
                    }
                    Value::String(existing) => {
                        let existing_id = existing.clone();
                        let mut obj = Map::new();
                        obj.insert("id".into(), json!(existing_id));
                        obj.insert("name".into(), json!(existing));
                        if !trimmed.is_empty() {
                            obj.insert("summary".into(), json!(trimmed));
                        }
                        *slot = Value::Object(obj);
                    }
                    _ => {}
                }
            }
            patch.insert("states".into(), Value::Array(items));
        }
        "state-of-label" => {
            let mut state_of = resource
                .get("stateOf")
                .and_then(Value::as_object)
                .cloned()
                .ok_or_else(|| "Page is not linked as a state of another page.".to_string())?;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                state_of.remove("label");
            } else {
                state_of.insert("label".into(), json!(trimmed));
            }
            patch.insert("stateOf".into(), Value::Object(state_of));
        }
        "route-config" => {
            let value = parse_json_of_kind(text, "object", Value::is_object)?;
            for key in [
                "pathParams",
                "queryParams",
                "redirects",
                "data",
                "requires",
                "requirements",
            ] {
                if let Some(value) = value.get(key) {
                    patch.insert(key.into(), value.clone());
                } else if resource.get(key).is_some() {
                    patch.insert(key.into(), json!([]));
                }
            }
        }
        field => {
            let current = resource
                .get(field)
                .ok_or_else(|| "This property is no longer available.".to_string())?;
            let value = match current {
                Value::String(_) => json!(text),
                Value::Number(_) => {
                    let value = serde_json::from_str::<Value>(text)
                        .map_err(|_| "Enter a valid number.".to_string())?;
                    if !value.is_number() {
                        return Err("Enter a valid number.".into());
                    }
                    value
                }
                Value::Bool(_) => match text.trim() {
                    "true" => json!(true),
                    "false" => json!(false),
                    _ => return Err("Enter true or false.".into()),
                },
                Value::Array(_) => parse_json_of_kind(text, "array", Value::is_array)?,
                Value::Object(_) => parse_json_of_kind(text, "object", Value::is_object)?,
                Value::Null => serde_json::from_str(text)
                    .map_err(|_| "Enter a valid JSON value.".to_string())?,
            };
            patch.insert(field.into(), value);
        }
    }
    Ok(Value::Object(patch))
}

fn parse_json_of_kind(
    text: &str,
    kind: &str,
    accepts: fn(&Value) -> bool,
) -> Result<Value, String> {
    let value =
        serde_json::from_str::<Value>(text).map_err(|_| format!("Enter a valid JSON {kind}."))?;
    if !accepts(&value) {
        return Err(format!("Value must be a JSON {kind}."));
    }
    Ok(value)
}

pub fn build_page_metadata_patch(
    name: &str,
    route: Option<&str>,
    purpose: Option<&str>,
    access: Option<&str>,
) -> Value {
    let mut patch = Map::new();
    patch.insert("name".to_string(), json!(name.trim()));
    if let Some(r) = route {
        let trimmed = r.trim();
        if trimmed.is_empty() {
            patch.insert("route".to_string(), Value::Null);
        } else {
            patch.insert("route".to_string(), json!(trimmed));
        }
    }
    if let Some(p) = purpose {
        patch.insert("purpose".to_string(), json!(p.trim()));
    }
    if let Some(a) = access {
        patch.insert("access".to_string(), json!(a.trim()));
    }
    Value::Object(patch)
}

pub fn build_page_connection_patch(
    page: &Value,
    row_id: &str,
    target_id: &str,
    overlay: bool,
) -> Result<Value, String> {
    fn add_action(
        nodes: &mut [Value],
        row_id: &str,
        action: &Value,
        matches: &mut usize,
    ) -> Result<(), String> {
        for node in nodes {
            if node.get("id").and_then(Value::as_str) == Some(row_id) {
                *matches += 1;
                let obj = node.as_object_mut().ok_or("Invalid composition row")?;
                if obj.contains_key("action")
                    || obj.contains_key("component")
                    || obj.contains_key("actionBindings")
                {
                    return Err("This row already has an action or a component binding.".into());
                }
                obj.insert("action".into(), action.clone());
            }
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                add_action(children, row_id, action, matches)?;
            }
        }
        Ok(())
    }
    if page
        .get("interactions")
        .is_some_and(|value| !value.is_array())
    {
        return Err("Invalid page interactions.".into());
    }
    if page
        .get("interactions")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                item.get("source").and_then(Value::as_str) == Some(row_id)
                    || item
                        .get("sourcePath")
                        .and_then(Value::as_array)
                        .is_some_and(|path| path.iter().any(|part| part.as_str() == Some(row_id)))
            })
        })
    {
        return Err("This row already has an interaction.".into());
    }
    let key = if page.get("children").is_some() {
        "children"
    } else {
        "composition"
    };
    let mut children = page.get(key).cloned().ok_or("Page has no composition")?;
    let nodes = children.as_array_mut().ok_or("Invalid page composition")?;
    let mut matches = 0;
    let action = json!({ "type": if overlay { "open" } else { "navigate" }, "target": { "kind": "page", "id": target_id } });
    add_action(nodes, row_id, &action, &mut matches)?;
    if matches != 1 {
        return Err("The source row must have a unique, explicit ID.".into());
    }
    Ok(json!({ (key): children }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connects_only_unique_unbound_rows_and_preserves_other_content() {
        let page = json!({"children":[{"id":"section","children":[{"id":"button","type":"button","name":"Go"}]}]});
        let patch = build_page_connection_patch(&page, "button", "settings", false).unwrap();
        assert_eq!(patch["children"][0]["children"][0]["name"], "Go");
        assert_eq!(
            patch["children"][0]["children"][0]["action"]["target"]["id"],
            "settings"
        );
        let duplicate = json!({"children":[{"id":"button"},{"id":"button"}]});
        assert!(build_page_connection_patch(&duplicate, "button", "settings", false).is_err());
        let bound = json!({"children":[{"id":"button"}],"interactions":[{"source":"button","action":{"type":"submit"}}]});
        assert!(build_page_connection_patch(&bound, "button", "settings", false).is_err());
        let component = json!({"children":[{"id":"button","component":{"id":"shared"}}]});
        assert!(build_page_connection_patch(&component, "button", "settings", false).is_err());
    }

    #[test]
    fn inline_edits_validate_and_patch_one_property() {
        let resource = json!({
            "name": "Home",
            "route": "/",
            "presentation": "page",
            "access": "public",
            "states": [],
            "children": [{"id":"title"}],
            "count": 2,
            "active": true
        });

        assert_eq!(
            build_inline_edit_patch(&resource, "name", "  Landing  ").unwrap(),
            json!({"name":"Landing"})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "route", " ").unwrap(),
            json!({"route":null})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "children", "[]").unwrap(),
            json!({"children":[]})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "count", "3").unwrap(),
            json!({"count":3})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "active", "false").unwrap(),
            json!({"active":false})
        );
        assert!(build_inline_edit_patch(&resource, "name", " ").is_err());
        assert!(build_inline_edit_patch(&resource, "presentation", "modal").is_err());
        assert_eq!(
            build_inline_edit_patch(&resource, "presentation", "not-found").unwrap(),
            json!({"presentation":"not-found"})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "presentation", "loading").unwrap(),
            json!({"presentation":"loading","route":null})
        );
        assert_eq!(
            build_inline_edit_patch(&resource, "presentation", "overlay").unwrap(),
            json!({"presentation":"overlay","route":null})
        );
        assert!(build_inline_edit_patch(&resource, "states", "{}").is_err());
    }
}
