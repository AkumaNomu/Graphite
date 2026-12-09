use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentEditorTab {
    Overview,
    Relations,
    Instructions,
}

pub fn build_component_prop_patch(
    existing_props: Option<&Value>,
    prop_name: &str,
    prop_type: &str,
    required: bool,
) -> Value {
    let mut props = existing_props
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    props.insert(
        prop_name.trim().to_string(),
        json!({
            "type": prop_type,
            "required": required,
        }),
    );
    json!({ "props": Value::Object(props) })
}

/// Validates whether a composition subtree can be extracted into a reusable component.
pub fn validate_component_extraction(
    component_id: &str,
    existing_identities: &[String],
    selected_element: Option<&Value>,
) -> Result<Value, &'static str> {
    let id = component_id.trim();
    if id.is_empty() {
        return Err("EMPTY_COMPONENT_ID");
    }
    let full_id = if id.starts_with("component:") {
        id.to_string()
    } else {
        format!("component:{id}")
    };
    if existing_identities
        .iter()
        .any(|existing| existing == &full_id)
    {
        return Err("DUPLICATE_COMPONENT_ID");
    }
    let elem = selected_element.ok_or("NO_ELEMENT_SELECTED")?;
    let mut comp = Map::new();
    comp.insert("kind".to_string(), json!("component"));
    comp.insert(
        "id".to_string(),
        json!(full_id.trim_start_matches("component:")),
    );
    comp.insert("composition".to_string(), json!([elem.clone()]));
    Ok(Value::Object(comp))
}
