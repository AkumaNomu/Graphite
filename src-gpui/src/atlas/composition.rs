use serde_json::{Map, Value, json};

/// Inserts a new element into a page or component `composition` array at the top level or inside a parent row.
pub fn add_composition_element(
    composition: &[Value],
    parent_id: Option<&str>,
    element_id: &str,
    element_type: &str,
    label: &str,
    component_ref: Option<&str>,
) -> Result<Vec<Value>, &'static str> {
    let mut item = Map::new();
    item.insert("id".to_string(), json!(element_id));
    item.insert("type".to_string(), json!(element_type));
    item.insert("label".to_string(), json!(label));
    if let Some(comp) = component_ref.filter(|s| !s.is_empty()) {
        item.insert("component".to_string(), json!(comp));
    }
    let new_node = Value::Object(item);

    let mut next = composition.to_vec();
    match parent_id {
        None => {
            next.push(new_node);
            Ok(next)
        }
        Some(pid) => {
            if insert_into_parent(&mut next, pid, new_node) {
                Ok(next)
            } else {
                Err("PARENT_ROW_NOT_FOUND")
            }
        }
    }
}

fn insert_into_parent(nodes: &mut [Value], parent_id: &str, child: Value) -> bool {
    for node in nodes.iter_mut() {
        if let Some(obj) = node.as_object_mut() {
            if obj.get("id").and_then(|v| v.as_str()) == Some(parent_id) {
                let children = obj
                    .entry("children")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Some(arr) = children.as_array_mut() {
                    arr.push(child);
                    return true;
                }
                return false;
            }
            if let Some(arr) = obj.get_mut("children").and_then(|v| v.as_array_mut())
                && insert_into_parent(arr, parent_id, child.clone())
            {
                return true;
            }
        }
    }
    false
}

/// Moves a composition element up or down within its sibling array.
pub fn reorder_composition_element(
    composition: &[Value],
    element_id: &str,
    delta: isize,
) -> Vec<Value> {
    let mut next = composition.to_vec();
    reorder_in_slice(&mut next, element_id, delta);
    next
}

fn reorder_in_slice(nodes: &mut [Value], element_id: &str, delta: isize) -> bool {
    if let Some(pos) = nodes
        .iter()
        .position(|n| n.get("id").and_then(|v| v.as_str()) == Some(element_id))
    {
        let target =
            (pos as isize + delta).clamp(0, nodes.len().saturating_sub(1) as isize) as usize;
        if target != pos {
            nodes.swap(pos, target);
        }
        return true;
    }
    for node in nodes.iter_mut() {
        if let Some(arr) = node.get_mut("children").and_then(|v| v.as_array_mut())
            && reorder_in_slice(arr, element_id, delta)
        {
            return true;
        }
    }
    false
}

/// Removes a composition element (and its subtree) by ID.
pub fn remove_composition_element(composition: &[Value], element_id: &str) -> Vec<Value> {
    let mut next = Vec::with_capacity(composition.len());
    for node in composition {
        if node.get("id").and_then(|v| v.as_str()) == Some(element_id) {
            continue;
        }
        let mut cloned = node.clone();
        if let Some(obj) = cloned.as_object_mut()
            && let Some(children) = obj.get("children").and_then(|v| v.as_array())
        {
            let filtered = remove_composition_element(children, element_id);
            obj.insert("children".to_string(), Value::Array(filtered));
        }
        next.push(cloned);
    }
    next
}
