use serde_json::{Map, Value, json};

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
            if !matches!(presentation, "page" | "overlay") {
                return Err("Presentation must be page or overlay.".into());
            }
            patch.insert(field.into(), json!(presentation));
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
        assert!(build_inline_edit_patch(&resource, "states", "{}").is_err());
    }
}
