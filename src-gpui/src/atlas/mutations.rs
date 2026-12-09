use serde_json::Value;

/// Parses and validates a raw JSON field editor submission, protecting `id` and `kind`
/// from accidental mutation.
pub fn parse_resource_fields_json(
    raw_json: &str,
    expected_id: &str,
    expected_kind: &str,
) -> Result<Value, String> {
    let parsed: Value =
        serde_json::from_str(raw_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let obj = parsed
        .as_object()
        .ok_or_else(|| "Resource fields must be a JSON object.".to_string())?;
    if let Some(id) = obj.get("id").and_then(|v| v.as_str())
        && id != expected_id
    {
        return Err("Resource identity 'id' cannot be changed here.".to_string());
    }
    if let Some(kind) = obj.get("kind").and_then(|v| v.as_str())
        && kind != expected_kind
    {
        return Err("Resource 'kind' cannot be changed here.".to_string());
    }
    Ok(parsed)
}
