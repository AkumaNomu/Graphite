use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Markdown,
    PlainText,
    Json,
    Pdf,
}

#[derive(Debug, Clone)]
pub struct TypesetTab {
    pub id: String,
    pub path: Option<PathBuf>,
    pub title: String,
    pub kind: DocumentKind,
    pub pinned: bool,
    pub dirty: bool,
    pub content: String,
    pub saved_content: String,
    pub fingerprint: Option<String>,
    pub line_ending: graphite_core::documents::LineEnding,
    pub mixed_line_endings: bool,
    pub has_bom: bool,
    pub scroll_offset: f32,
    pub external_conflict: bool,
    pub group_name: Option<String>,
}

impl TypesetTab {
    pub fn is_markdown(&self) -> bool {
        self.kind == DocumentKind::Markdown
    }

    pub fn is_pdf(&self) -> bool {
        self.kind == DocumentKind::Pdf
    }
}

/// Inserts or updates a tab while preserving pin-first ordering (`pinned` tabs before unpinned).
pub fn normalize_pin_order(tabs: &mut Vec<TypesetTab>) {
    let mut pinned = Vec::new();
    let mut unpinned = Vec::new();
    for tab in tabs.drain(..) {
        if tab.pinned {
            pinned.push(tab);
        } else {
            unpinned.push(tab);
        }
    }
    tabs.extend(pinned);
    tabs.extend(unpinned);
}

pub fn classify_document_kind(path: &std::path::Path) -> DocumentKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => DocumentKind::Pdf,
        "md" | "mdx" | "markdown" | "mdown" | "mkd" => DocumentKind::Markdown,
        "json" => DocumentKind::Json,
        _ => DocumentKind::PlainText,
    }
}

/// Returns the wrapped tab index after moving by `delta`.
pub fn cycle_tab_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let base = current.unwrap_or(0) as isize;
    Some((base + delta).rem_euclid(len as isize) as usize)
}

/// Clamps a remembered tab position so it can be reinserted into the current list.
pub fn reopen_insert_index(index: usize, len: usize) -> usize {
    index.min(len)
}

/// Normalizes a user-provided group name, returning `None` for blank strings.
pub fn normalize_group_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Collects unique group names in order of appearance across tabs and explicit empty groups.
pub fn collect_group_names(tabs: &[TypesetTab], empty_groups: &[String]) -> Vec<String> {
    let mut groups = Vec::new();
    for tab in tabs {
        if let Some(name) = tab.group_name.as_deref().and_then(normalize_group_name)
            && !groups.iter().any(|existing| existing == &name)
        {
            groups.push(name);
        }
    }
    for name in empty_groups {
        if let Some(normalized) = normalize_group_name(name)
            && !groups.iter().any(|existing| existing == &normalized)
        {
            groups.push(normalized);
        }
    }
    groups
}

/// Filters opened tabs by title, file path, or group name.
pub fn filter_tabs<'a>(tabs: &'a [TypesetTab], query: &str) -> Vec<&'a TypesetTab> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return tabs.iter().collect();
    }
    tabs.iter()
        .filter(|tab| {
            tab.title.to_ascii_lowercase().contains(&q)
                || tab
                    .path
                    .as_ref()
                    .is_some_and(|p| p.display().to_string().to_ascii_lowercase().contains(&q))
                || tab
                    .group_name
                    .as_deref()
                    .is_some_and(|g| g.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_tab_index_wraps_and_handles_empty_lists() {
        assert_eq!(cycle_tab_index(None, 0, 1), None);
        assert_eq!(cycle_tab_index(Some(0), 3, 1), Some(1));
        assert_eq!(cycle_tab_index(Some(2), 3, 1), Some(0));
        assert_eq!(cycle_tab_index(Some(0), 3, -1), Some(2));
        assert_eq!(cycle_tab_index(None, 3, -1), Some(2));
    }

    #[test]
    fn reopen_insert_index_clamps_to_current_length() {
        assert_eq!(reopen_insert_index(0, 0), 0);
        assert_eq!(reopen_insert_index(4, 2), 2);
        assert_eq!(reopen_insert_index(1, 2), 1);
    }

    #[test]
    fn markdown_extensions_share_the_ink_document_kind() {
        for extension in ["md", "mdx", "markdown", "mdown", "mkd", "MDX"] {
            assert_eq!(
                classify_document_kind(std::path::Path::new(&format!("note.{extension}"))),
                DocumentKind::Markdown,
                "extension {extension}"
            );
        }
        assert_eq!(
            classify_document_kind(std::path::Path::new("note.txt")),
            DocumentKind::PlainText
        );
        assert_eq!(
            classify_document_kind(std::path::Path::new("note.json")),
            DocumentKind::Json
        );
        assert_eq!(
            classify_document_kind(std::path::Path::new("note.pdf")),
            DocumentKind::Pdf
        );
    }

    #[test]
    fn collects_and_filters_tab_groups() {
        assert_eq!(normalize_group_name("   "), None);
        assert_eq!(normalize_group_name(" Research "), Some("Research".into()));

        let make = |id: &str, title: &str, group: Option<&str>| TypesetTab {
            id: id.into(),
            path: Some(PathBuf::from(format!("docs/{title}"))),
            title: title.into(),
            kind: DocumentKind::Markdown,
            pinned: false,
            dirty: false,
            content: String::new(),
            saved_content: String::new(),
            fingerprint: None,
            line_ending: graphite_core::documents::LineEnding::Lf,
            mixed_line_endings: false,
            has_bom: false,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: group.map(str::to_string),
        };
        let tabs = vec![
            make("1", "alpha.md", Some("Research")),
            make("2", "beta.md", None),
            make("3", "gamma.md", Some("Research")),
        ];
        let groups = collect_group_names(&tabs, &["Notes".into(), "Research".into()]);
        assert_eq!(groups, vec!["Research".to_string(), "Notes".to_string()]);
        assert_eq!(filter_tabs(&tabs, "res").len(), 2);
        assert_eq!(filter_tabs(&tabs, "beta").len(), 1);
        assert_eq!(filter_tabs(&tabs, "").len(), 3);
    }
}
