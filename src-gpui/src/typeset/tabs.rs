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
    pub has_bom: bool,
    pub scroll_offset: f32,
    pub external_conflict: bool,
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
}
