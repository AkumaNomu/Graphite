use std::fs;
use std::path::PathBuf;

use graphite_core::documents::{
    WorkspaceTabRecord, load_workspace_session, record_recent_document, save_workspace_session,
};
use graphite_core::initialize;
use graphite_core::storage::paths::AppDirectories;
use graphite_core::ui_preferences::{DocumentWidth, TypesetTypographyPatch, UiPreferencesPatch};

fn temp_profile(name: &str) -> (PathBuf, AppDirectories) {
    let root = std::env::temp_dir().join(format!(
        "graphite_data_compat_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let dirs = AppDirectories::from_roots(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    );
    (root, dirs)
}

#[test]
fn legacy_profile_settings_and_workspace_session_remain_readable_in_gpui() {
    let (root, dirs) = temp_profile("roundtrip");

    // 1. Import preferences from the retired browser host into the shared native profile.
    {
        let state = initialize(dirs.clone()).expect("legacy profile init");
        let snap = state.storage.ui_preferences.snapshot().unwrap();
        assert!(snap.import_available);

        let imported = state
            .storage
            .ui_preferences
            .import_if_absent(UiPreferencesPatch {
                ui_scale: Some(110),
                document_width: Some(DocumentWidth::Wide),
                typeset_typography: Some(TypesetTypographyPatch {
                    font_family: Some("Georgia".to_string()),
                    font_size: Some(18.0),
                    line_height: Some(1.75),
                }),
            })
            .unwrap();
        assert!(!imported.import_available);

        save_workspace_session(
            &state.storage.db,
            &[WorkspaceTabRecord {
                id: "tab-1".to_string(),
                path: Some("C:/docs/notes.mdx".to_string()),
                title: "notes.mdx".to_string(),
                mode: "reading".to_string(),
                sort_order: 0,
                is_active: true,
                pinned: true,
                group_name: None,
            }],
        )
        .unwrap();
        record_recent_document(&state.storage.db, "C:/docs/notes.mdx", "notes.mdx").unwrap();
    }

    // 2. Simulate GPUI startup: reads imported preferences, edits UI scale, preserves tabs.
    {
        let state = initialize(dirs.clone()).expect("gpui-side init");
        let snap = state.storage.ui_preferences.snapshot().unwrap();
        assert!(!snap.import_available);
        assert_eq!(snap.preferences.ui_scale, 110);
        assert_eq!(snap.preferences.document_width, DocumentWidth::Wide);
        assert_eq!(snap.preferences.typeset_typography.font_family, "Georgia");

        let tabs = load_workspace_session(&state.storage.db).unwrap();
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].pinned);

        state
            .storage
            .ui_preferences
            .update(UiPreferencesPatch {
                ui_scale: Some(120),
                ..Default::default()
            })
            .unwrap();
    }

    // 3. A later native startup reads GPUI's updated 120% UI scale.
    {
        let state = initialize(dirs).expect("restart init");
        let snap = state.storage.ui_preferences.snapshot().unwrap();
        assert_eq!(snap.preferences.ui_scale, 120);
        assert_eq!(snap.preferences.document_width, DocumentWidth::Wide);
    }

    let _ = fs::remove_dir_all(&root);
}
