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

    let mut yaml_end = 0;
    let closing_len = after_open.split_inclusive('\n').find_map(|line| {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            Some(line.len())
        } else {
            yaml_end += line.len();
            None
        }
    })?;
    let yaml_block = &after_open[..yaml_end];
    let body_start_offset = source.len() - after_open.len() + yaml_end + closing_len;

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

    #[test]
    fn closes_only_at_a_complete_delimiter_line() {
        let markdown = "\u{feff}---\r\ntitle: Example\r\n---continued\r\n---\r\n# Body";
        let parsed = parse_frontmatter(markdown).unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Example"));
        assert_eq!(&markdown[parsed.body_start_offset..], "# Body");
        assert!(parse_frontmatter("---\n---continued\n# Body").is_none());
    }

    #[test]
    fn accepts_empty_frontmatter_and_closing_delimiter_at_eof() {
        let parsed = parse_frontmatter("---\n---\n# Body").unwrap();
        assert!(parsed.fields.is_empty());
        assert_eq!(parsed.body_start_offset, 8);
        assert_eq!(parse_frontmatter("---\n---").unwrap().body_start_offset, 7);
    }
}
