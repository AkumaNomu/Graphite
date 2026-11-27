use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::storage::atomic;

pub const CURRENT_SETTINGS_VERSION: u32 = 1;
pub const MIN_WINDOW_WIDTH: u32 = 640;
pub const MIN_WINDOW_HEIGHT: u32 = 420;
pub const MAX_WINDOW_WIDTH: u32 = 7680;
pub const MAX_WINDOW_HEIGHT: u32 = 4320;
pub const MIN_WINDOW_POS: i32 = -16384;
pub const MAX_WINDOW_POS: i32 = 16384;

/// Theme appearance preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingWidth {
    Narrow,
    #[default]
    Medium,
    Wide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutPreferences {
    pub sidebar_collapsed: bool,
    pub sidebar_width: u32,
    pub density: UiDensity,
    pub reading_width: ReadingWidth,
    pub editor_font_size: u32,
}

impl Default for LayoutPreferences {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            sidebar_width: 216,
            density: UiDensity::Comfortable,
            reading_width: ReadingWidth::Medium,
            editor_font_size: 14,
        }
    }
}

impl LayoutPreferences {
    pub fn clamped(self) -> Self {
        Self {
            sidebar_collapsed: self.sidebar_collapsed,
            sidebar_width: self.sidebar_width.clamp(170, 360),
            density: self.density,
            reading_width: self.reading_width,
            editor_font_size: self.editor_font_size.clamp(12, 22),
        }
    }
}

/// Persisted main window placement and size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowGeometry {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: 960,
            height: 640,
            maximized: false,
        }
    }
}

impl WindowGeometry {
    /// Clamps coordinates and dimensions into safe desktop bounds.
    pub fn clamped(self) -> Self {
        Self {
            x: self.x.map(|v| v.clamp(MIN_WINDOW_POS, MAX_WINDOW_POS)),
            y: self.y.map(|v| v.clamp(MIN_WINDOW_POS, MAX_WINDOW_POS)),
            width: self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH),
            height: self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT),
            maximized: self.maximized,
        }
    }
}

/// Typed application settings stored as JSON in the config directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub appearance: AppearanceMode,
    pub window: WindowGeometry,
    pub last_active_view: String,
    pub quick_capture_shortcut: String,
    pub close_to_tray: bool,
    pub notify_on_inbox: bool,
    pub notify_high_priority_only: bool,
    pub preferred_editor_path: Option<String>,
    pub layout: LayoutPreferences,
    pub shortcuts: BTreeMap<String, String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SETTINGS_VERSION,
            appearance: AppearanceMode::System,
            window: WindowGeometry::default(),
            last_active_view: "home".to_string(),
            quick_capture_shortcut: "Alt+Shift+N".to_string(),
            close_to_tray: true,
            notify_on_inbox: true,
            notify_high_priority_only: false,
            preferred_editor_path: None,
            layout: LayoutPreferences::default(),
            shortcuts: BTreeMap::new(),
        }
    }
}

/// Partial validated update payload from the frontend.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub appearance: Option<AppearanceMode>,
    pub window: Option<WindowGeometry>,
    pub last_active_view: Option<String>,
    pub quick_capture_shortcut: Option<String>,
    pub close_to_tray: Option<bool>,
    pub notify_on_inbox: Option<bool>,
    pub notify_high_priority_only: Option<bool>,
    pub preferred_editor_path: Option<Option<String>>,
    pub layout: Option<LayoutPreferences>,
    pub shortcuts: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsLoadStatus {
    Loaded,
    CreatedDefault,
    MigratedVersion,
    RecoveredFromCorruption,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsStatusReport {
    pub status: SettingsLoadStatus,
    pub warning: Option<String>,
    pub preserved_corrupted_path: Option<String>,
}

/// Validates and normalizes `AppSettings`.
pub fn validate_settings(settings: AppSettings) -> Result<AppSettings, AppError> {
    let last_active_view = settings.last_active_view.trim().to_string();
    if last_active_view.is_empty() {
        return Err(AppError::validation("lastActiveView cannot be empty"));
    }
    if last_active_view.len() > 64 || last_active_view.chars().any(char::is_control) {
        return Err(AppError::validation(
            "lastActiveView contains invalid characters or exceeds 64 characters",
        ));
    }

    let window = &settings.window;
    if window.width < MIN_WINDOW_WIDTH || window.width > MAX_WINDOW_WIDTH {
        return Err(AppError::validation(format!(
            "window width must be between {MIN_WINDOW_WIDTH} and {MAX_WINDOW_WIDTH}"
        )));
    }
    if window.height < MIN_WINDOW_HEIGHT || window.height > MAX_WINDOW_HEIGHT {
        return Err(AppError::validation(format!(
            "window height must be between {MIN_WINDOW_HEIGHT} and {MAX_WINDOW_HEIGHT}"
        )));
    }

    let quick_capture_shortcut = settings.quick_capture_shortcut.trim().to_string();
    if quick_capture_shortcut.len() > 64 || quick_capture_shortcut.chars().any(char::is_control) {
        return Err(AppError::validation(
            "quickCaptureShortcut contains invalid characters or exceeds 64 characters",
        ));
    }

    let mut clean_shortcuts = BTreeMap::new();
    for (action_id, combo) in settings.shortcuts {
        let key = action_id.trim().to_string();
        let val = combo.trim().to_string();
        if key.is_empty() || key.len() > 64 || key.chars().any(char::is_control) {
            return Err(AppError::validation(
                "shortcut action identifier is invalid",
            ));
        }
        if val.is_empty() || val.len() > 64 || val.chars().any(char::is_control) {
            return Err(AppError::validation(format!(
                "shortcut binding for '{key}' is invalid"
            )));
        }
        clean_shortcuts.insert(key, val);
    }

    Ok(AppSettings {
        schema_version: CURRENT_SETTINGS_VERSION,
        appearance: settings.appearance,
        window: settings.window.clamped(),
        last_active_view,
        quick_capture_shortcut: if quick_capture_shortcut.is_empty() {
            "Alt+Shift+N".to_string()
        } else {
            quick_capture_shortcut
        },
        close_to_tray: settings.close_to_tray,
        notify_on_inbox: settings.notify_on_inbox,
        notify_high_priority_only: settings.notify_high_priority_only,
        preferred_editor_path: settings
            .preferred_editor_path
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        layout: settings.layout.clamped(),
        shortcuts: clean_shortcuts,
    })
}

/// Thread-safe persistent settings manager backed by an atomic JSON file.
pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<AppSettings>,
    load_report: SettingsStatusReport,
}

impl SettingsStore {
    pub fn load_or_initialize(path: PathBuf) -> Result<Self, AppError> {
        let (settings, load_report) = load_or_recover_settings(&path)?;
        Ok(Self {
            path,
            current: Mutex::new(settings),
            load_report,
        })
    }

    pub fn get(&self) -> Result<AppSettings, AppError> {
        self.current
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| AppError::internal("settings lock poisoned"))
    }

    pub fn load_report(&self) -> SettingsStatusReport {
        self.load_report.clone()
    }

    pub fn update(&self, patch: SettingsPatch) -> Result<AppSettings, AppError> {
        let mut guard = self
            .current
            .lock()
            .map_err(|_| AppError::internal("settings lock poisoned"))?;

        let mut next = guard.clone();
        if let Some(appearance) = patch.appearance {
            next.appearance = appearance;
        }
        if let Some(window) = patch.window {
            next.window = window;
        }
        if let Some(last_active_view) = patch.last_active_view {
            next.last_active_view = last_active_view;
        }
        if let Some(shortcut) = patch.quick_capture_shortcut {
            next.quick_capture_shortcut = shortcut;
        }
        if let Some(close_to_tray) = patch.close_to_tray {
            next.close_to_tray = close_to_tray;
        }
        if let Some(notify_on_inbox) = patch.notify_on_inbox {
            next.notify_on_inbox = notify_on_inbox;
        }
        if let Some(notify_high) = patch.notify_high_priority_only {
            next.notify_high_priority_only = notify_high;
        }
        if let Some(editor_opt) = patch.preferred_editor_path {
            next.preferred_editor_path = editor_opt;
        }
        if let Some(layout) = patch.layout {
            next.layout = layout;
        }
        if let Some(shortcuts) = patch.shortcuts {
            next.shortcuts = shortcuts;
        }

        let validated = validate_settings(next)?;
        write_settings_atomic(&self.path, &validated)?;
        *guard = validated.clone();
        Ok(validated)
    }

    pub fn replace_all(&self, next: AppSettings) -> Result<AppSettings, AppError> {
        let mut guard = self
            .current
            .lock()
            .map_err(|_| AppError::internal("settings lock poisoned"))?;
        let validated = validate_settings(next)?;
        write_settings_atomic(&self.path, &validated)?;
        *guard = validated.clone();
        Ok(validated)
    }

    pub fn update_window_geometry(&self, geometry: WindowGeometry) -> Result<(), AppError> {
        let mut guard = self
            .current
            .lock()
            .map_err(|_| AppError::internal("settings lock poisoned"))?;

        let clamped = geometry.clamped();
        if guard.window == clamped {
            return Ok(());
        }

        let mut next = guard.clone();
        next.window = clamped;
        write_settings_atomic(&self.path, &next)?;
        *guard = next;
        Ok(())
    }
}

fn write_settings_atomic(path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    let json = serde_json::to_vec_pretty(settings)
        .map_err(|err| AppError::internal(format!("failed to serialize settings: {err}")))?;
    atomic::write_atomic(path, &json)
}

fn load_or_recover_settings(path: &Path) -> Result<(AppSettings, SettingsStatusReport), AppError> {
    if !path.exists() {
        let defaults = AppSettings::default();
        write_settings_atomic(path, &defaults)?;
        return Ok((
            defaults,
            SettingsStatusReport {
                status: SettingsLoadStatus::CreatedDefault,
                warning: None,
                preserved_corrupted_path: None,
            },
        ));
    }

    let raw = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "SETTINGS_READ_ERROR",
                message: format!("failed to read settings file '{}': {err}", path.display()),
            });
        }
    };

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawProbe {
        schema_version: Option<u32>,
    }

    let parsed_version = serde_json::from_str::<RawProbe>(&raw)
        .ok()
        .and_then(|p| p.schema_version);

    match serde_json::from_str::<AppSettings>(&raw)
        .map_err(|e| AppError::validation(e.to_string()))
        .and_then(|mut s| {
            // Normalize invalid/missing last_active_view on disk rather than crashing startup.
            if s.last_active_view.trim().is_empty() {
                s.last_active_view = "home".to_string();
            }
            s.window = s.window.clamped();
            validate_settings(s)
        }) {
        Ok(valid) => {
            let needs_migration = parsed_version != Some(CURRENT_SETTINGS_VERSION);
            if needs_migration {
                write_settings_atomic(path, &valid)?;
                Ok((
                    valid,
                    SettingsStatusReport {
                        status: SettingsLoadStatus::MigratedVersion,
                        warning: Some(format!(
                            "Migrated settings schema from {:?} to v{CURRENT_SETTINGS_VERSION}.",
                            parsed_version
                        )),
                        preserved_corrupted_path: None,
                    },
                ))
            } else {
                Ok((
                    valid,
                    SettingsStatusReport {
                        status: SettingsLoadStatus::Loaded,
                        warning: None,
                        preserved_corrupted_path: None,
                    },
                ))
            }
        }
        Err(reason) => {
            let preserved = atomic::preserve_corrupted_file(path)?;
            let defaults = AppSettings::default();
            write_settings_atomic(path, &defaults)?;
            log::warn!(
                "Recovered corrupted settings file to '{}': {reason}",
                preserved.display()
            );
            Ok((
                defaults,
                SettingsStatusReport {
                    status: SettingsLoadStatus::RecoveredFromCorruption,
                    warning: Some(format!(
                        "Settings file was invalid ({reason}); preserved backup and restored defaults."
                    )),
                    preserved_corrupted_path: Some(preserved.display().to_string()),
                },
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_settings_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "graphite_settings_test_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn creates_default_settings_and_reloads_on_restart() {
        let path = temp_settings_path("init_reload");
        let store1 = SettingsStore::load_or_initialize(path.clone()).unwrap();
        assert_eq!(
            store1.load_report().status,
            SettingsLoadStatus::CreatedDefault
        );

        let updated = store1
            .update(SettingsPatch {
                appearance: Some(AppearanceMode::Dark),
                last_active_view: Some("diagnostics".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(updated.appearance, AppearanceMode::Dark);
        assert_eq!(updated.last_active_view, "diagnostics");

        let store2 = SettingsStore::load_or_initialize(path.clone()).unwrap();
        assert_eq!(store2.load_report().status, SettingsLoadStatus::Loaded);
        assert_eq!(store2.get().unwrap().appearance, AppearanceMode::Dark);
        assert_eq!(store2.get().unwrap().last_active_view, "diagnostics");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn recovers_corrupted_settings_without_deleting_file() {
        let path = temp_settings_path("corrupted");
        fs::write(&path, b"{ not valid json !!!").unwrap();

        let store = SettingsStore::load_or_initialize(path.clone()).unwrap();
        let report = store.load_report();
        assert_eq!(report.status, SettingsLoadStatus::RecoveredFromCorruption);
        let backup = report
            .preserved_corrupted_path
            .expect("corrupted file path should be recorded");
        assert!(Path::new(&backup).exists());
        assert_eq!(store.get().unwrap(), AppSettings::default());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn migrates_outdated_partial_settings() {
        let path = temp_settings_path("outdated");
        fs::write(&path, br#"{"appearance":"light"}"#).unwrap();

        let store = SettingsStore::load_or_initialize(path.clone()).unwrap();
        assert_eq!(
            store.load_report().status,
            SettingsLoadStatus::MigratedVersion
        );
        let loaded = store.get().unwrap();
        assert_eq!(loaded.schema_version, CURRENT_SETTINGS_VERSION);
        assert_eq!(loaded.appearance, AppearanceMode::Light);
        assert_eq!(loaded.last_active_view, "home");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rejects_invalid_patch_values() {
        let path = temp_settings_path("invalid_patch");
        let store = SettingsStore::load_or_initialize(path.clone()).unwrap();

        let err = store
            .update(SettingsPatch {
                last_active_view: Some("   ".to_string()),
                ..Default::default()
            })
            .expect_err("blank view id should fail validation");
        assert_eq!(err.code(), "INVALID_INPUT");

        let err_win = store
            .update(SettingsPatch {
                window: Some(WindowGeometry {
                    width: 100,
                    ..WindowGeometry::default()
                }),
                ..Default::default()
            })
            .expect_err("too-small width should fail validation");
        assert_eq!(err_win.code(), "INVALID_INPUT");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
