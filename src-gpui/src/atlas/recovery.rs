use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct ThreeWayMergeResult {
    pub merged: Value,
    pub conflicts: Vec<String>,
}

/// Conservative three-way object merge (`conflictMergeCore` port).
/// Disjoint field changes merge automatically; overlapping changes record conflict keys;
/// arrays are treated atomically.
pub fn merge_resource_values(base: &Value, ours: &Value, theirs: &Value) -> ThreeWayMergeResult {
    let (Some(b), Some(o), Some(t)) = (base.as_object(), ours.as_object(), theirs.as_object())
    else {
        if ours == theirs {
            return ThreeWayMergeResult {
                merged: ours.clone(),
                conflicts: Vec::new(),
            };
        }
        return ThreeWayMergeResult {
            merged: ours.clone(),
            conflicts: vec!["<root>".to_string()],
        };
    };

    let mut keys = std::collections::BTreeSet::new();
    for k in b.keys().chain(o.keys()).chain(t.keys()) {
        keys.insert(k.clone());
    }

    let mut merged = Map::new();
    let mut conflicts = Vec::new();
    for k in keys {
        let bv = b.get(&k);
        let ov = o.get(&k);
        let tv = t.get(&k);
        if ov == tv {
            if let Some(v) = ov {
                merged.insert(k, v.clone());
            }
        } else if ov == bv {
            if let Some(v) = tv {
                merged.insert(k, v.clone());
            }
        } else if tv == bv {
            if let Some(v) = ov {
                merged.insert(k, v.clone());
            }
        } else {
            conflicts.push(k.clone());
            if let Some(v) = ov {
                merged.insert(k, v.clone());
            }
        }
    }

    ThreeWayMergeResult {
        merged: Value::Object(merged),
        conflicts,
    }
}
