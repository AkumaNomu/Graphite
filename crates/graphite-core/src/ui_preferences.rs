use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::storage::atomic;
use crate::storage::settings::{SettingsLoadStatus, SettingsStatusReport};

pub const CURRENT_UI_PREFERENCES_VERSION: u32 = 1;
pub const SUPPORTED_UI_SCALES: [u32; 4] = [90, 100, 110, 120];
pub const DEFAULT_UI_SCALE: u32 = 100;
pub const DEFAULT_TYPESET_FONT_FAMILY: &str = "Source Serif 4";
pub const DEFAULT_TYPESET_FONT_SIZE: f64 = 16.0;
pub const MIN_TYPESET_FONT_SIZE: f64 = 12.0;
pub const MAX_TYPESET_FONT_SIZE: f64 = 24.0;
pub const DEFAULT_TYPESET_LINE_HEIGHT: f64 = 1.65;
pub const MIN_TYPESET_LINE_HEIGHT: f64 = 1.3;
pub const MAX_TYPESET_LINE_HEIGHT: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentWidth {
    Narrow,
    #[default]
    Standard,
    Wide,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TypesetTypographyPreferences {
    pub font_family: String,
    pub font_size: f64,
    pub line_height: f64,
}

impl Default for TypesetTypographyPreferences {
    fn default() -> Self {
        Self {
            font_family: DEFAULT_TYPESET_FONT_FAMILY.to_string(),
            font_size: DEFAULT_TYPESET_FONT_SIZE,
            line_height: DEFAULT_TYPESET_LINE_HEIGHT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiPreferences {
    pub schema_version: u32,
    pub ui_scale: u32,
    pub document_width: DocumentWidth,
    pub typeset_typography: TypesetTypographyPreferences,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_UI_PREFERENCES_VERSION,
            ui_scale: DEFAULT_UI_SCALE,
            document_width: DocumentWidth::Standard,
            typeset_typography: TypesetTypographyPreferences::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypesetTypographyPatch {
    pub font_family: Option<String>,
    pub font_size: Option<f64>,
    pub line_height: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPreferencesPatch {
    pub ui_scale: Option<u32>,
    pub document_width: Option<DocumentWidth>,
    pub typeset_typography: Option<TypesetTypographyPatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPreferencesSnapshot {
    pub preferences: UiPreferences,
    pub import_available: bool,
    pub status_report: SettingsStatusReport,
}

pub fn validate_ui_scale(value: u32) -> Result<u32, AppError> {
    if SUPPORTED_UI_SCALES.contains(&value) {
        Ok(value)
    } else {
        Err(AppError::validation(format!(
            "uiScale must be one of {:?}",
            SUPPORTED_UI_SCALES
        )))
    }
}

pub fn validate_typography(
    typography: TypesetTypographyPreferences,
) -> Result<TypesetTypographyPreferences, AppError> {
    let family = typography
        .font_family
        .replace(['\\', '"', '\r', '\n'], " ")
        .trim()
        .to_string();
    if family.is_empty() {
        return Err(AppError::validation("fontFamily cannot be empty"));
    }
    if family.len() > 128 || family.chars().any(char::is_control) {
        return Err(AppError::validation(
            "fontFamily contains invalid characters or exceeds 128 characters",
        ));
    }
    if !typography.font_size.is_finite()
        || typography.font_size < MIN_TYPESET_FONT_SIZE
        || typography.font_size > MAX_TYPESET_FONT_SIZE
    {
        return Err(AppError::validation(format!(
            "fontSize must be between {MIN_TYPESET_FONT_SIZE} and {MAX_TYPESET_FONT_SIZE}"
        )));
    }
    if !typography.line_height.is_finite()
        || typography.line_height < MIN_TYPESET_LINE_HEIGHT
        || typography.line_height > MAX_TYPESET_LINE_HEIGHT
    {
        return Err(AppError::validation(format!(
            "lineHeight must be between {MIN_TYPESET_LINE_HEIGHT} and {MAX_TYPESET_LINE_HEIGHT}"
        )));
    }
    Ok(TypesetTypographyPreferences {
        font_family: family,
        font_size: typography.font_size,
        line_height: typography.line_height,
    })
}

pub fn validate_ui_preferences(prefs: UiPreferences) -> Result<UiPreferences, AppError> {
    Ok(UiPreferences {
        schema_version: CURRENT_UI_PREFERENCES_VERSION,
        ui_scale: validate_ui_scale(prefs.ui_scale)?,
        document_width: prefs.document_width,
        typeset_typography: validate_typography(prefs.typeset_typography)?,
    })
}

struct UiPreferencesInner {
    preferences: UiPreferences,
    import_available: bool,
}

/// Thread-safe store for shared UI preferences (`ui-preferences.json`).
pub struct UiPreferencesStore {
    path: PathBuf,
    inner: Mutex<UiPreferencesInner>,
    load_report: SettingsStatusReport,
}

impl UiPreferencesStore {
    pub fn load_or_initialize(path: PathBuf) -> Result<Self, AppError> {
        let (preferences, import_available, load_report) = load_or_recover_ui_preferences(&path)?;
        Ok(Self {
            path,
            inner: Mutex::new(UiPreferencesInner {
                preferences,
                import_available,
            }),
            load_report,
        })
    }

    pub fn snapshot(&self) -> Result<UiPreferencesSnapshot, AppError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::internal("ui preferences lock poisoned"))?;
        Ok(UiPreferencesSnapshot {
            preferences: guard.preferences.clone(),
            import_available: guard.import_available,
            status_report: self.load_report.clone(),
        })
    }

    pub fn get(&self) -> Result<UiPreferences, AppError> {
        self.inner
            .lock()
            .map(|guard| guard.preferences.clone())
            .map_err(|_| AppError::internal("ui preferences lock poisoned"))
    }

    pub fn load_report(&self) -> SettingsStatusReport {
        self.load_report.clone()
    }

    /// Updates one or more fields atomically under the store lock.
    pub fn update(&self, patch: UiPreferencesPatch) -> Result<UiPreferencesSnapshot, AppError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::internal("ui preferences lock poisoned"))?;
        let next = apply_patch(&guard.preferences, patch)?;
        write_ui_preferences_atomic(&self.path, &next)?;
        guard.preferences = next.clone();
        guard.import_available = false;
        Ok(UiPreferencesSnapshot {
            preferences: next,
            import_available: false,
            status_report: self.load_report.clone(),
        })
    }

    /// Imports legacy browser preferences only if the shared file was absent on startup.
    pub fn import_if_absent(
        &self,
        patch: UiPreferencesPatch,
    ) -> Result<UiPreferencesSnapshot, AppError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::internal("ui preferences lock poisoned"))?;
        if !guard.import_available {
            return Ok(UiPreferencesSnapshot {
                preferences: guard.preferences.clone(),
                import_available: false,
                status_report: self.load_report.clone(),
            });
        }
        let next = apply_patch(&guard.preferences, patch)?;
        write_ui_preferences_atomic(&self.path, &next)?;
        guard.preferences = next.clone();
        guard.import_available = false;
        Ok(UiPreferencesSnapshot {
            preferences: next,
            import_available: false,
            status_report: self.load_report.clone(),
        })
    }
}

fn apply_patch(
    current: &UiPreferences,
    patch: UiPreferencesPatch,
) -> Result<UiPreferences, AppError> {
    let mut next = current.clone();
    if let Some(scale) = patch.ui_scale {
        next.ui_scale = scale;
    }
    if let Some(width) = patch.document_width {
        next.document_width = width;
    }
    if let Some(typo) = patch.typeset_typography {
        if let Some(family) = typo.font_family {
            next.typeset_typography.font_family = family;
        }
        if let Some(size) = typo.font_size {
            next.typeset_typography.font_size = size;
        }
        if let Some(line_height) = typo.line_height {
            next.typeset_typography.line_height = line_height;
        }
    }
    validate_ui_preferences(next)
}

fn write_ui_preferences_atomic(path: &Path, prefs: &UiPreferences) -> Result<(), AppError> {
    let json = serde_json::to_vec_pretty(prefs)
        .map_err(|err| AppError::internal(format!("failed to serialize ui preferences: {err}")))?;
    atomic::write_atomic(path, &json)
}

fn load_or_recover_ui_preferences(
    path: &Path,
) -> Result<(UiPreferences, bool, SettingsStatusReport), AppError> {
    if !path.exists() {
        return Ok((
            UiPreferences::default(),
            true,
            SettingsStatusReport {
                status: SettingsLoadStatus::CreatedDefault,
                warning: None,
                preserved_corrupted_path: None,
            },
        ));
    }

    let raw = fs::read_to_string(path).map_err(|err| AppError::Infrastructure {
        code: "SETTINGS_READ_ERROR",
        message: format!(
            "failed to read ui preferences file '{}': {err}",
            path.display()
        ),
    })?;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawProbe {
        schema_version: Option<u32>,
    }

    let parsed_version = serde_json::from_str::<RawProbe>(&raw)
        .ok()
        .and_then(|p| p.schema_version);

    match serde_json::from_str::<UiPreferences>(&raw)
        .map_err(|e| AppError::validation(e.to_string()))
        .and_then(validate_ui_preferences)
    {
        Ok(valid) => {
            if parsed_version != Some(CURRENT_UI_PREFERENCES_VERSION) {
                write_ui_preferences_atomic(path, &valid)?;
                Ok((
                    valid,
                    false,
                    SettingsStatusReport {
                        status: SettingsLoadStatus::MigratedVersion,
                        warning: Some(format!(
                            "Migrated UI preferences schema from {:?} to v{CURRENT_UI_PREFERENCES_VERSION}.",
                            parsed_version
                        )),
                        preserved_corrupted_path: None,
                    },
                ))
            } else {
                Ok((
                    valid,
                    false,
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
            let defaults = UiPreferences::default();
            write_ui_preferences_atomic(path, &defaults)?;
            log::warn!(
                "Recovered corrupted ui-preferences file to '{}': {reason}",
                preserved.display()
            );
            Ok((
                defaults,
                false,
                SettingsStatusReport {
                    status: SettingsLoadStatus::RecoveredFromCorruption,
                    warning: Some(format!(
                        "UI preferences file was invalid ({reason}); preserved backup and restored defaults."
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

    fn temp_prefs_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "graphite_ui_prefs_test_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("ui-preferences.json")
    }

    #[test]
    fn missing_file_enables_import_and_shared_file_wins_after_write() {
        let path = temp_prefs_path("import");
        let store = UiPreferencesStore::load_or_initialize(path.clone()).unwrap();
        let snap = store.snapshot().unwrap();
        assert!(snap.import_available);
        assert_eq!(snap.preferences.ui_scale, 100);

        let imported = store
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
        assert_eq!(imported.preferences.ui_scale, 110);
        assert_eq!(imported.preferences.document_width, DocumentWidth::Wide);
        assert_eq!(
            imported.preferences.typeset_typography.font_family,
            "Georgia"
        );

        // Reloading sees existing file and disables import.
        let reloaded = UiPreferencesStore::load_or_initialize(path.clone()).unwrap();
        let reloaded_snap = reloaded.snapshot().unwrap();
        assert!(!reloaded_snap.import_available);
        assert_eq!(reloaded_snap.preferences.ui_scale, 110);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn preserves_corrupt_file_and_restores_defaults() {
        let path = temp_prefs_path("corrupt");
        fs::write(&path, "{ invalid json").unwrap();

        let store = UiPreferencesStore::load_or_initialize(path.clone()).unwrap();
        let snap = store.snapshot().unwrap();
        assert!(!snap.import_available);
        assert_eq!(
            snap.status_report.status,
            SettingsLoadStatus::RecoveredFromCorruption
        );
        let preserved = snap.status_report.preserved_corrupted_path.unwrap();
        assert!(Path::new(&preserved).exists());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert!(validate_ui_scale(105).is_err());
        assert!(
            validate_typography(TypesetTypographyPreferences {
                font_family: " ".to_string(),
                font_size: 16.0,
                line_height: 1.65,
            })
            .is_err()
        );
        assert!(
            validate_typography(TypesetTypographyPreferences {
                font_family: "Segoe UI".to_string(),
                font_size: 30.0,
                line_height: 1.65,
            })
            .is_err()
        );
        assert!(
            validate_typography(TypesetTypographyPreferences {
                font_family: "Segoe UI".to_string(),
                font_size: 16.0,
                line_height: 2.5,
            })
            .is_err()
        );
    }
}
