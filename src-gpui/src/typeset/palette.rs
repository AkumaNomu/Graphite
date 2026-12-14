use crate::typeset::tabs::TypesetTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypesetCommand {
    OpenFile,
    SaveAs,
    ToggleOutline,
    CloseTab,
    ReopenTab,
    NextTab,
    PreviousTab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypesetPaletteKind {
    Command(TypesetCommand),
    Tab(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypesetPaletteEntry {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub kind: TypesetPaletteKind,
}

pub fn build_typeset_palette_entries(
    tabs: &[TypesetTab],
    active_tab_id: Option<&str>,
    query: &str,
) -> Vec<TypesetPaletteEntry> {
    let mut entries = vec![
        command_entry(
            "cmd:open",
            "Open Document…",
            "Ctrl+O",
            TypesetCommand::OpenFile,
        ),
        command_entry(
            "cmd:save-as",
            "Save Document As…",
            "Ctrl+Shift+S",
            TypesetCommand::SaveAs,
        ),
        command_entry(
            "cmd:toggle-outline",
            "Toggle Document Outline",
            "Ctrl+Shift+O",
            TypesetCommand::ToggleOutline,
        ),
        command_entry(
            "cmd:close-tab",
            "Close Document Tab",
            "Ctrl+W",
            TypesetCommand::CloseTab,
        ),
        command_entry(
            "cmd:reopen-tab",
            "Reopen Closed Document",
            "Ctrl+Shift+T",
            TypesetCommand::ReopenTab,
        ),
        command_entry(
            "cmd:next-tab",
            "Next Document Tab",
            "Ctrl+Tab",
            TypesetCommand::NextTab,
        ),
        command_entry(
            "cmd:previous-tab",
            "Previous Document Tab",
            "Ctrl+Shift+Tab",
            TypesetCommand::PreviousTab,
        ),
    ];

    for tab in tabs {
        let active = active_tab_id == Some(tab.id.as_str());
        entries.push(TypesetPaletteEntry {
            id: format!("tab:{}", tab.id),
            label: tab.title.clone(),
            detail: if active {
                "Active document".to_string()
            } else {
                "Switch to document".to_string()
            },
            kind: TypesetPaletteKind::Tab(tab.id.clone()),
        });
    }

    let query = query.trim().to_ascii_lowercase();
    if !query.is_empty() {
        entries.retain(|entry| {
            entry.label.to_ascii_lowercase().contains(&query)
                || entry.detail.to_ascii_lowercase().contains(&query)
        });
    }
    entries.truncate(40);
    entries
}

fn command_entry(
    id: &str,
    label: &str,
    shortcut: &str,
    command: TypesetCommand,
) -> TypesetPaletteEntry {
    TypesetPaletteEntry {
        id: id.to_string(),
        label: label.to_string(),
        detail: shortcut.to_string(),
        kind: TypesetPaletteKind::Command(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeset::tabs::DocumentKind;

    fn tab(id: &str, title: &str) -> TypesetTab {
        TypesetTab {
            id: id.to_string(),
            path: None,
            title: title.to_string(),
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
            group_name: None,
        }
    }

    #[test]
    fn lists_commands_and_tabs_and_filters_by_query() {
        let tabs = vec![tab("tab-1", "Release Notes"), tab("tab-2", "Roadmap")];
        let all = build_typeset_palette_entries(&tabs, Some("tab-2"), "");
        assert!(
            !all.iter().any(
                |entry| ["cmd:save", "cmd:new", "cmd:toggle-mode"].contains(&entry.id.as_str())
            )
        );
        assert!(all.iter().any(|entry| {
            entry.id == "cmd:save-as"
                && entry.kind == TypesetPaletteKind::Command(TypesetCommand::SaveAs)
        }));
        assert!(all.iter().any(|entry| entry.id == "tab:tab-1"));
        assert_eq!(
            all.iter()
                .find(|entry| entry.id == "tab:tab-2")
                .map(|entry| entry.detail.as_str()),
            Some("Active document")
        );

        let notes = build_typeset_palette_entries(&tabs, None, "notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].kind, TypesetPaletteKind::Tab("tab-1".into()));

        let outline = build_typeset_palette_entries(&tabs, None, "outline");
        assert_eq!(outline.len(), 1);
        assert_eq!(
            outline[0].kind,
            TypesetPaletteKind::Command(TypesetCommand::ToggleOutline)
        );
    }
}
