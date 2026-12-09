use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterData {
    pub title: Option<String>,
    pub fields: BTreeMap<String, String>,
    pub body_start_offset: usize,
}

/// Extracts YAML-style frontmatter (`---` ... `---`) at the start of a Markdown/MDX document.
pub fn parse_frontmatter(source: &str) -> Option<FrontmatterData> {
    let trimmed = source.strip_prefix('\u{feff}').unwrap_or(source);
    let after_open = if let Some(rest) = trimmed.strip_prefix("---\r\n") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("---\n") {
        rest
    } else {
        return None;
    };

    let close_idx = after_open
        .find("\n---")
        .or_else(|| after_open.find("\r\n---"))?;
    let yaml_block = &after_open[..close_idx];
    let after_close = &after_open[close_idx..];
    let nl_after = after_close
        .strip_prefix("\r\n---")
        .or_else(|| after_close.strip_prefix("\n---"))
        .unwrap_or("");
    let body_rest = nl_after
        .strip_prefix("\r\n")
        .or_else(|| nl_after.strip_prefix('\n'))
        .unwrap_or(nl_after);
    let body_start_offset = source.len().saturating_sub(body_rest.len());

    let mut fields = BTreeMap::new();
    let mut title = None;
    let mut list_key: Option<String> = None;
    for line in yaml_block.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if let (Some(key), Some(item)) = (list_key.as_ref(), l.strip_prefix("- ")) {
                let item = item.trim().trim_matches('"').trim_matches('\'');
                if let Some(value) = fields.get_mut(key) {
                    let value: &mut String = value;
                    if !value.is_empty() {
                        value.push_str(", ");
                    }
                    value.push_str(item);
                }
            }
            continue;
        }
        list_key = None;
        if let Some((k, v)) = l.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            if val.is_empty() {
                list_key = Some(key.clone());
            }
            if key == "title" && !val.is_empty() {
                title = Some(val.clone());
            }
            fields.insert(key, val);
        }
    }

    Some(FrontmatterData {
        title,
        fields,
        body_start_offset,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_frontmatter;

    #[test]
    fn reads_multiline_lists_without_treating_items_as_keys() {
        let parsed =
            parse_frontmatter("---\ntitle: Example\ntags:\n  - rust\n  - 'ui: gpui'\n---\nBody")
                .unwrap();
        assert_eq!(
            parsed.fields.get("tags").map(String::as_str),
            Some("rust, ui: gpui")
        );
        assert!(!parsed.fields.contains_key("- 'ui"));
    }
}
