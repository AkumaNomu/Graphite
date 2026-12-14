use std::collections::BTreeMap;
use std::sync::Arc;

use graphite_core::error::AppError;
use graphite_core::state::AppState;
use graphite_core::storage::settings::{AppSettings, ReadingWidth, SettingsPatch, UiDensity};
use graphite_core::ui_preferences::{
    DocumentWidth, TypesetTypographyPatch, UiPreferences, UiPreferencesPatch,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Appearance,
    Project,
    Typeset,
    Shortcuts,
    System,
    Integrations,
    Storage,
}

impl SettingsCategory {
    pub const ALL: [SettingsCategory; 7] = [
        SettingsCategory::Appearance,
        SettingsCategory::Project,
        SettingsCategory::Typeset,
        SettingsCategory::Shortcuts,
        SettingsCategory::System,
        SettingsCategory::Integrations,
        SettingsCategory::Storage,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Interface & Trace",
            Self::Project => "Project",
            Self::Typeset => "Ink & reading",
            Self::Shortcuts => "Shortcuts",
            Self::System => "System & tray",
            Self::Integrations => "Integrations",
            Self::Storage => "Storage & index",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Appearance => "Shared interface scale and Trace display controls.",
            Self::Project => "Settings for the open Graphite project.",
            Self::Typeset => "Ink typography and document width.",
            Self::Shortcuts => "Global and workspace keyboard bindings.",
            Self::System => "Tray behavior and notifications.",
            Self::Integrations => "External editor preferences.",
            Self::Storage => "Search index, backups, and storage paths.",
        }
    }
}

pub struct SettingsPreferencesController {
    state: Arc<AppState>,
}

impl SettingsPreferencesController {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    pub fn app_settings(&self) -> AppSettings {
        self.state.storage.settings.get().unwrap_or_default()
    }

    pub fn ui_preferences(&self) -> UiPreferences {
        self.state.storage.ui_preferences.get().unwrap_or_default()
    }

    pub fn set_ui_scale(&self, scale: u32) -> Result<UiPreferences, AppError> {
        self.state
            .storage
            .ui_preferences
            .update(UiPreferencesPatch {
                ui_scale: Some(scale),
                ..Default::default()
            })
            .map(|s| s.preferences)
    }

    pub fn set_document_width(&self, width: DocumentWidth) -> Result<UiPreferences, AppError> {
        let compat = match width {
            DocumentWidth::Narrow => ReadingWidth::Narrow,
            DocumentWidth::Standard => ReadingWidth::Medium,
            DocumentWidth::Wide | DocumentWidth::Full => ReadingWidth::Wide,
        };
        let mut layout = self.app_settings().layout;
        layout.reading_width = compat;
        let _ = self.state.storage.settings.update(SettingsPatch {
            layout: Some(layout),
            ..Default::default()
        });
        self.state
            .storage
            .ui_preferences
            .update(UiPreferencesPatch {
                document_width: Some(width),
                ..Default::default()
            })
            .map(|s| s.preferences)
    }

    pub fn set_typography(&self, patch: TypesetTypographyPatch) -> Result<UiPreferences, AppError> {
        self.state
            .storage
            .ui_preferences
            .update(UiPreferencesPatch {
                typeset_typography: Some(patch),
                ..Default::default()
            })
            .map(|s| s.preferences)
    }

    pub fn set_density(&self, density: UiDensity) -> Result<AppSettings, AppError> {
        let mut layout = self.app_settings().layout;
        layout.density = density;
        self.state.storage.settings.update(SettingsPatch {
            layout: Some(layout),
            ..Default::default()
        })
    }

    pub fn set_editor_font_size(&self, size_px: u32) -> Result<AppSettings, AppError> {
        let mut layout = self.app_settings().layout;
        layout.editor_font_size = size_px.clamp(12, 22);
        self.state.storage.settings.update(SettingsPatch {
            layout: Some(layout),
            ..Default::default()
        })
    }

    pub fn set_sidebar_width(&self, width_px: u32) -> Result<AppSettings, AppError> {
        let mut layout = self.app_settings().layout;
        layout.sidebar_width = width_px.clamp(170, 360);
        self.state.storage.settings.update(SettingsPatch {
            layout: Some(layout),
            ..Default::default()
        })
    }

    pub fn set_close_to_tray(&self, close_to_tray: bool) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            close_to_tray: Some(close_to_tray),
            ..Default::default()
        })
    }

    pub fn set_notify_on_inbox(&self, notify: bool) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            notify_on_inbox: Some(notify),
            ..Default::default()
        })
    }

    pub fn set_notify_high_priority_only(&self, high_only: bool) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            notify_high_priority_only: Some(high_only),
            ..Default::default()
        })
    }

    pub fn set_preferred_editor(&self, path: Option<String>) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            preferred_editor_path: Some(path),
            ..Default::default()
        })
    }

    pub fn set_shortcuts(
        &self,
        shortcuts: BTreeMap<String, String>,
    ) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            shortcuts: Some(shortcuts),
            ..Default::default()
        })
    }

    pub fn set_quick_capture_shortcut(&self, combo: String) -> Result<AppSettings, AppError> {
        self.state.storage.settings.update(SettingsPatch {
            quick_capture_shortcut: Some(combo),
            ..Default::default()
        })
    }
}
