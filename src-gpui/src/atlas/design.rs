use std::collections::{HashMap, HashSet};

use graphite_core::vault::VaultResource;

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
        if res.kind == "token"
            && let Some(val) = res.value.get("value").and_then(|v| v.as_str())
        {
            map.insert(res.id.clone(), val.to_string());
            map.insert(res.identity.clone(), val.to_string());
        }
    }
    map
}
