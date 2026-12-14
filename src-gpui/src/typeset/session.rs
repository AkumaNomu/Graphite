use std::path::PathBuf;

use graphite_core::documents::{
    LineEnding, WorkspaceTabRecord, list_recent_documents, list_recovery_drafts,
    load_workspace_session, save_workspace_session,
};
use graphite_core::storage::db::Database;

use crate::typeset::tabs::{TypesetTab, classify_document_kind, normalize_pin_order};

pub fn load_persisted_tabs(db: &Database) -> (Vec<TypesetTab>, Option<String>) {
    let records = load_workspace_session(db).unwrap_or_default();
    let active_id = records
        .iter()
        .find(|record| record.is_active)
        .map(|record| record.id.clone());
    let mut tabs = Vec::new();
    for rec in records {
        let Some(raw_path) = rec.path else {
            continue;
        };
        let pb = PathBuf::from(&raw_path);
        if !pb.is_file() {
            continue;
        }
        let kind = classify_document_kind(&pb);
        let (content, fingerprint, line_ending, mixed_line_endings, has_bom) =
            if kind == crate::typeset::tabs::DocumentKind::Pdf {
                (String::new(), None, LineEnding::Lf, false, false)
            } else {
                let Ok(doc) = crate::typeset::files::open_text_file(&pb) else {
                    continue;
                };
                (
                    doc.content,
                    Some(doc.fingerprint),
                    doc.line_ending,
                    doc.mixed_line_endings,
                    doc.has_bom,
                )
            };
        tabs.push(TypesetTab {
            id: rec.id,
            path: Some(pb),
            title: rec.title,
            kind,
            pinned: rec.pinned,
            dirty: false,
            saved_content: content.clone(),
            content,
            fingerprint,
            line_ending,
            mixed_line_endings,
            has_bom,
            scroll_offset: 0.0,
            external_conflict: false,
            group_name: rec
                .group_name
                .and_then(|g| crate::typeset::tabs::normalize_group_name(&g)),
        });
    }
    if let Ok(drafts) = list_recovery_drafts(db) {
        for draft in drafts {
            tabs.retain(|tab| tab.id != draft.tab_id);
            tabs.push(TypesetTab {
                id: draft.tab_id,
                path: None,
                title: format!("Recovered {}", draft.title),
                kind: draft
                    .path
                    .as_deref()
                    .map(|p| classify_document_kind(std::path::Path::new(p)))
                    .unwrap_or(crate::typeset::tabs::DocumentKind::Markdown),
                pinned: false,
                dirty: true,
                saved_content: String::new(),
                content: draft.content,
                fingerprint: None,
                line_ending: draft.line_ending,
                mixed_line_endings: false,
                has_bom: draft.has_bom,
                scroll_offset: 0.0,
                external_conflict: false,
                group_name: None,
            });
        }
    }
    normalize_pin_order(&mut tabs);
    let active_id = active_id.filter(|id| tabs.iter().any(|tab| &tab.id == id));
    (tabs, active_id)
}

pub fn persist_tabs(db: &Database, tabs: &[TypesetTab], active_id: Option<&str>) {
    let records: Vec<WorkspaceTabRecord> = tabs
        .iter()
        .enumerate()
        .filter_map(|(idx, t)| {
            let p = t.path.as_ref()?;
            Some(WorkspaceTabRecord {
                id: t.id.clone(),
                path: Some(p.display().to_string()),
                title: t.title.clone(),
                mode: "reading".to_string(),
                sort_order: idx as i64,
                is_active: active_id == Some(t.id.as_str()),
                pinned: t.pinned,
                group_name: t.group_name.clone(),
            })
        })
        .collect();
    let _ = save_workspace_session(db, &records);
}

pub fn recent_document_paths(db: &Database) -> Vec<(String, String)> {
    list_recent_documents(db, 12)
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.path, r.title))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphite_core::documents::{save_recovery_draft, save_workspace_session};
    use graphite_core::storage::paths::AppDirectories;

    #[test]
    fn restores_encoding_fingerprints_and_recovery_without_overwriting_original() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "graphite-gpui-draft-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("document.md");
        std::fs::write(&path, b"\xef\xbb\xbfhello\r\n").unwrap();
        let dirs = AppDirectories::from_roots(
            root.join("config"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("temp"),
        );
        let state = graphite_core::initialize(dirs).unwrap();
        let db = &state.storage.db;
        save_workspace_session(
            db,
            &[WorkspaceTabRecord {
                id: "tab".into(),
                path: Some(path.display().to_string()),
                title: "document.md".into(),
                mode: "reading".into(),
                sort_order: 0,
                is_active: true,
                pinned: false,
                group_name: Some("Notes".into()),
            }],
        )
        .unwrap();
        let (restored, active_id) = load_persisted_tabs(db);
        assert_eq!(active_id.as_deref(), Some("tab"));
        let second_path = root.join("second.md");
        std::fs::write(&second_path, "second").unwrap();
        let mut records = load_workspace_session(db).unwrap();
        records[0].is_active = false;
        records.push(WorkspaceTabRecord {
            id: "second".into(),
            path: Some(second_path.display().to_string()),
            title: "second.md".into(),
            mode: "reading".into(),
            sort_order: 1,
            is_active: true,
            pinned: false,
            group_name: None,
        });
        save_workspace_session(db, &records).unwrap();
        let (tabs, active) = load_persisted_tabs(db);
        assert_eq!(tabs.len(), 2);
        assert_eq!(active.as_deref(), Some("second"));
        records.pop();
        records[0].is_active = true;
        save_workspace_session(db, &records).unwrap();
        assert_eq!(restored[0].content, "hello\n");
        assert_eq!(restored[0].line_ending, LineEnding::Crlf);
        assert!(restored[0].has_bom);
        let fingerprint = restored[0].fingerprint.as_deref().unwrap();
        std::fs::write(&path, b"external\r\n").unwrap();
        assert!(
            crate::typeset::files::save_text_file(
                &path,
                "draft",
                Some(fingerprint),
                LineEnding::Crlf,
                true,
                false
            )
            .is_err()
        );
        save_recovery_draft(
            db,
            "tab",
            Some(&path.display().to_string()),
            "document.md",
            "draft",
            LineEnding::Crlf,
            true,
        )
        .unwrap();
        let (recovered, _) = load_persisted_tabs(db);
        assert_eq!(recovered.len(), 1);
        assert!(recovered[0].path.is_none());
        assert_eq!(recovered[0].content, "draft");
        assert_eq!(std::fs::read(&path).unwrap(), b"external\r\n");
    }
}
