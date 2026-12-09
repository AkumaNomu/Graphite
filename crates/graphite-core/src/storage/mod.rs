pub mod atomic;
pub mod db;
pub mod paths;
pub mod settings;
pub mod util;

use serde::Serialize;

use crate::error::AppError;
use crate::ui_preferences::UiPreferencesStore;
use db::{Database, DatabaseStatus};
use paths::{AppDirectories, AppPathsDto};
use settings::{SettingsStatusReport, SettingsStore};

/// Consolidated persistence health and directory information.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistenceStatus {
    pub paths: AppPathsDto,
    pub database: DatabaseStatus,
    pub settings_status: SettingsStatusReport,
}

/// Root storage service owning resolved paths, SQLite database, and atomic settings store.
pub struct StorageService {
    pub paths: AppDirectories,
    pub db: Database,
    pub settings: SettingsStore,
    pub ui_preferences: UiPreferencesStore,
}

impl StorageService {
    pub fn initialize(paths: AppDirectories) -> Result<Self, AppError> {
        paths.ensure_all()?;
        let db = Database::open(paths.database_path.clone(), paths.backups_dir.clone())?;
        let settings = SettingsStore::load_or_initialize(paths.settings_path.clone())?;
        let ui_preferences =
            UiPreferencesStore::load_or_initialize(paths.ui_preferences_path.clone())?;

        Ok(Self {
            paths,
            db,
            settings,
            ui_preferences,
        })
    }

    pub fn persistence_status(&self) -> Result<PersistenceStatus, AppError> {
        Ok(PersistenceStatus {
            paths: self.paths.to_dto(),
            database: self.db.status()?,
            settings_status: self.settings.load_report(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use settings::SettingsLoadStatus;

    #[test]
    fn initializes_restarts_and_reports_directory_errors() {
        let root =
            std::env::temp_dir().join(format!("graphite_storage_svc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let dirs = AppDirectories::from_roots(
            root.join("config"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("temp"),
        );

        let svc1 = StorageService::initialize(dirs.clone()).expect("first init succeeds");
        let st1 = svc1.persistence_status().unwrap();
        assert_eq!(
            st1.settings_status.status,
            SettingsLoadStatus::CreatedDefault
        );
        assert_eq!(st1.database.core_schema_version, 1);
        drop(svc1);

        let svc2 = StorageService::initialize(dirs).expect("second init succeeds");
        let st2 = svc2.persistence_status().unwrap();
        assert_eq!(st2.settings_status.status, SettingsLoadStatus::Loaded);
        drop(svc2);

        // Passing a file where a directory is expected produces a clear STORAGE_DIR_ERROR.
        let file_blocker = root.join("not_a_dir");
        fs::write(&file_blocker, b"blocker").unwrap();
        let bad_dirs = AppDirectories::from_roots(
            file_blocker.join("config"),
            root.join("data2"),
            root.join("cache2"),
            root.join("logs2"),
            root.join("temp2"),
        );
        let err = match StorageService::initialize(bad_dirs) {
            Ok(_) => panic!("blocked directory should fail"),
            Err(err) => err,
        };
        assert_eq!(err.code(), "STORAGE_DIR_ERROR");

        let _ = fs::remove_dir_all(&root);
    }
}
