#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use graphite_core::initialize;
    use graphite_core::storage::settings::{ReadingWidth, UiDensity};
    use graphite_core::ui_preferences::{DocumentWidth, TypesetTypographyPatch};

    use crate::platform::paths::isolated_test_directories;
    use crate::settings::fonts::decode_font_to_sfnt;
    use crate::settings::preferences::SettingsPreferencesController;

    #[test]
    fn settings_and_ui_preferences_roundtrip_independently() {
        let root =
            std::env::temp_dir().join(format!("graphite_gpui_settings_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dirs = isolated_test_directories(&root);
        let state = Arc::new(initialize(dirs).expect("init core"));

        let ctrl = SettingsPreferencesController::new(Arc::clone(&state));
        let updated_ui = ctrl.set_ui_scale(110).unwrap();
        assert_eq!(updated_ui.ui_scale, 110);

        let updated_width = ctrl.set_document_width(DocumentWidth::Wide).unwrap();
        assert_eq!(updated_width.document_width, DocumentWidth::Wide);
        assert_eq!(ctrl.app_settings().layout.reading_width, ReadingWidth::Wide);

        let updated_standard = ctrl.set_document_width(DocumentWidth::Standard).unwrap();
        assert_eq!(updated_standard.document_width, DocumentWidth::Standard);
        assert_eq!(
            ctrl.app_settings().layout.reading_width,
            ReadingWidth::Medium
        );

        let updated_typo = ctrl
            .set_typography(TypesetTypographyPatch {
                font_family: Some("Georgia".to_string()),
                font_size: Some(18.0),
                line_height: Some(1.75),
            })
            .unwrap();
        assert_eq!(updated_typo.typeset_typography.font_family, "Georgia");

        let updated_app = ctrl.set_density(UiDensity::Compact).unwrap();
        assert_eq!(updated_app.layout.density, UiDensity::Compact);

        let updated_font = ctrl.set_editor_font_size(18).unwrap();
        assert_eq!(updated_font.layout.editor_font_size, 18);

        let updated_sidebar = ctrl.set_sidebar_width(280).unwrap();
        assert_eq!(updated_sidebar.layout.sidebar_width, 280);

        let updated_prio = ctrl.set_notify_high_priority_only(true).unwrap();
        assert!(updated_prio.notify_high_priority_only);

        let mut sc = std::collections::BTreeMap::new();
        sc.insert("command_palette".to_string(), "Ctrl+Shift+P".to_string());
        let updated_sc = ctrl.set_shortcuts(sc).unwrap();
        assert_eq!(
            updated_sc
                .shortcuts
                .get("command_palette")
                .map(String::as_str),
            Some("Ctrl+Shift+P")
        );

        let updated_global = ctrl
            .set_quick_capture_shortcut("Ctrl+Alt+N".to_string())
            .unwrap();
        assert_eq!(updated_global.quick_capture_shortcut, "Ctrl+Alt+N");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_invalid_woff_and_unsupported_font_formats() {
        let root = std::env::temp_dir().join(format!("graphite_gpui_font_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let bad_woff = root.join("bad.woff2");
        fs::write(&bad_woff, b"not-a-woff2").unwrap();
        assert!(decode_font_to_sfnt(&bad_woff, "woff2").is_err());
        assert!(decode_font_to_sfnt(&bad_woff, "svg").is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
