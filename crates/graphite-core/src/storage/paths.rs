use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::AppError;

/// Resolved platform-aware directories owned by Graphite.
#[derive(Debug, Clone)]
pub struct AppDirectories {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub documents_dir: PathBuf,
    pub templates_dir: PathBuf,
    pub diagrams_dir: PathBuf,
    pub inbox_dir: PathBuf,
    pub inbox_store_dir: PathBuf,
    pub inbox_quarantine_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub database_path: PathBuf,
    pub settings_path: PathBuf,
    pub ui_preferences_path: PathBuf,
}

impl AppDirectories {
    /// Builds derived subpaths from base OS directories resolved by Tauri.
    pub fn from_roots(
        config_dir: PathBuf,
        data_dir: PathBuf,
        cache_dir: PathBuf,
        logs_dir: PathBuf,
        temp_root: PathBuf,
    ) -> Self {
        let documents_dir = data_dir.join("documents");
        let templates_dir = data_dir.join("templates");
        let diagrams_dir = data_dir.join("diagrams");
        let inbox_dir = data_dir.join("inbox");
        let inbox_store_dir = data_dir.join("inbox_store");
        let inbox_quarantine_dir = data_dir.join("inbox_quarantine");
        let backups_dir = data_dir.join("backups");
        let temp_dir = temp_root.join("graphite");
        let database_path = data_dir.join("graphite.db");
        let settings_path = config_dir.join("settings.json");
        let ui_preferences_path = config_dir.join("ui-preferences.json");

        Self {
            config_dir,
            data_dir,
            documents_dir,
            templates_dir,
            diagrams_dir,
            inbox_dir,
            inbox_store_dir,
            inbox_quarantine_dir,
            backups_dir,
            cache_dir,
            logs_dir,
            temp_dir,
            database_path,
            settings_path,
            ui_preferences_path,
        }
    }

    /// Creates all application directories and verifies basic writeability.
    pub fn ensure_all(&self) -> Result<(), AppError> {
        let dirs: [(&str, &Path); 12] = [
            ("config", &self.config_dir),
            ("data", &self.data_dir),
            ("documents", &self.documents_dir),
            ("templates", &self.templates_dir),
            ("diagrams", &self.diagrams_dir),
            ("inbox", &self.inbox_dir),
            ("inbox_store", &self.inbox_store_dir),
            ("inbox_quarantine", &self.inbox_quarantine_dir),
            ("backups", &self.backups_dir),
            ("cache", &self.cache_dir),
            ("logs", &self.logs_dir),
            ("temp", &self.temp_dir),
        ];

        for (label, path) in dirs {
            fs::create_dir_all(path).map_err(|err| AppError::Infrastructure {
                code: "STORAGE_DIR_ERROR",
                message: format!(
                    "failed to initialize {label} directory '{}': {err}",
                    path.display()
                ),
            })?;
        }

        Ok(())
    }

    pub fn to_dto(&self) -> AppPathsDto {
        AppPathsDto {
            config_dir: self.config_dir.display().to_string(),
            data_dir: self.data_dir.display().to_string(),
            documents_dir: self.documents_dir.display().to_string(),
            templates_dir: self.templates_dir.display().to_string(),
            diagrams_dir: self.diagrams_dir.display().to_string(),
            inbox_dir: self.inbox_dir.display().to_string(),
            backups_dir: self.backups_dir.display().to_string(),
            cache_dir: self.cache_dir.display().to_string(),
            logs_dir: self.logs_dir.display().to_string(),
            temp_dir: self.temp_dir.display().to_string(),
            database_path: self.database_path.display().to_string(),
            settings_path: self.settings_path.display().to_string(),
        }
    }
}

/// Serializable directory summary exposed to Diagnostics and Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPathsDto {
    pub config_dir: String,
    pub data_dir: String,
    pub documents_dir: String,
    pub templates_dir: String,
    pub diagrams_dir: String,
    pub inbox_dir: String,
    pub backups_dir: String,
    pub cache_dir: String,
    pub logs_dir: String,
    pub temp_dir: String,
    pub database_path: String,
    pub settings_path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_separated_directories_and_creates_them() {
        let base = std::env::temp_dir().join(format!("graphite_paths_test_{}", std::process::id()));
        let dirs = AppDirectories::from_roots(
            base.join("config"),
            base.join("data"),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );

        dirs.ensure_all().expect("directories should initialize");
        assert!(dirs.config_dir.is_dir());
        assert!(dirs.data_dir.is_dir());
        assert!(dirs.documents_dir.is_dir());
        assert!(dirs.templates_dir.is_dir());
        assert!(dirs.backups_dir.is_dir());
        assert!(dirs.cache_dir.is_dir());
        assert!(dirs.logs_dir.is_dir());
        assert!(dirs.temp_dir.is_dir());
        assert_eq!(dirs.database_path, dirs.data_dir.join("graphite.db"));
        assert_eq!(dirs.settings_path, dirs.config_dir.join("settings.json"));

        let _ = fs::remove_dir_all(&base);
    }
}
