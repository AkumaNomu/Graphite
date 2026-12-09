use std::path::Path;
use std::process::Command;

use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::backup::{self, BackupExportSummary, MaintenanceSummary, RestoreSummary};
use crate::error::{AppError, IpcError};
use crate::state::AppState;
use crate::storage::PersistenceStatus;
use crate::storage::settings::{AppSettings, SettingsPatch};
use graphite_core::ui_preferences::{UiPreferencesPatch, UiPreferencesSnapshot};

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppDirectoryTarget {
    #[default]
    Data,
    Config,
    Documents,
    Templates,
    Diagrams,
    Inbox,
    Backups,
    Cache,
    Logs,
}

fn open_directory_in_os(path: &Path) -> Result<(), AppError> {
    if !path.is_dir() {
        return Err(AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!("directory '{}' does not exist", path.display()),
        });
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|err| AppError::Infrastructure {
                code: "EXPLORER_LAUNCH_FAILED",
                message: format!("failed to open directory '{}': {err}", path.display()),
            })?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open").arg(path).spawn().map_err(|err| {
            AppError::internal(format!(
                "failed to open directory '{}': {err}",
                path.display()
            ))
        })?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: format!(
                "opening directory '{}' is only supported on Windows in this release",
                path.display()
            ),
        })
    }
}

#[tauri::command]
pub fn get_persistence_status(state: State<'_, AppState>) -> Result<PersistenceStatus, IpcError> {
    state.storage.persistence_status().map_err(|err| {
        log::error!("get_persistence_status failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, IpcError> {
    state.storage.settings.get().map_err(|err| {
        log::error!("get_settings failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<AppSettings, IpcError> {
    let shortcut_changed = patch.quick_capture_shortcut.is_some();
    let updated = state.storage.settings.update(patch).map_err(|err| {
        log::warn!("update_settings failed: {err}");
        IpcError::from(err)
    })?;

    if shortcut_changed {
        let _ = app.global_shortcut().unregister_all();
        if let Err(err) = app
            .global_shortcut()
            .register(updated.quick_capture_shortcut.as_str())
        {
            let msg = format!(
                "Could not register quick-capture shortcut '{}': {err}",
                updated.quick_capture_shortcut
            );
            log::warn!("{msg}");
            state.set_shortcut_warning(Some(msg));
        } else {
            state.set_shortcut_warning(None);
        }
    }

    Ok(updated)
}

#[tauri::command]
pub fn get_shortcut_warning(state: State<'_, AppState>) -> Option<String> {
    state.shortcut_warning()
}

#[tauri::command]
pub fn open_app_directory(
    state: State<'_, AppState>,
    target: Option<AppDirectoryTarget>,
) -> Result<(), IpcError> {
    let dir = match target.unwrap_or_default() {
        AppDirectoryTarget::Data => &state.storage.paths.data_dir,
        AppDirectoryTarget::Config => &state.storage.paths.config_dir,
        AppDirectoryTarget::Documents => &state.storage.paths.documents_dir,
        AppDirectoryTarget::Templates => &state.storage.paths.templates_dir,
        AppDirectoryTarget::Diagrams => &state.storage.paths.diagrams_dir,
        AppDirectoryTarget::Inbox => &state.storage.paths.inbox_dir,
        AppDirectoryTarget::Backups => &state.storage.paths.backups_dir,
        AppDirectoryTarget::Cache => &state.storage.paths.cache_dir,
        AppDirectoryTarget::Logs => &state.storage.paths.logs_dir,
    };

    open_directory_in_os(dir).map_err(|err| {
        log::error!("open_app_directory failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn export_workspace_backup(
    state: State<'_, AppState>,
    destination: Option<String>,
) -> Result<BackupExportSummary, IpcError> {
    backup::export_workspace_bundle(
        &state.storage.db,
        &state.storage.settings,
        &state.storage.paths,
        destination.as_deref(),
    )
    .map_err(|err| {
        log::error!("export_workspace_backup failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn restore_workspace_backup(
    state: State<'_, AppState>,
    bundle_path: String,
) -> Result<RestoreSummary, IpcError> {
    backup::restore_workspace_bundle(
        &state.storage.db,
        &state.storage.settings,
        &state.storage.paths,
        &bundle_path,
    )
    .map_err(|err| {
        log::error!("restore_workspace_backup failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn run_storage_maintenance(state: State<'_, AppState>) -> Result<MaintenanceSummary, IpcError> {
    backup::run_cache_and_log_maintenance(&state.storage.db, &state.storage.paths).map_err(|err| {
        log::error!("run_storage_maintenance failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn get_ui_preferences(state: State<'_, AppState>) -> Result<UiPreferencesSnapshot, IpcError> {
    state.storage.ui_preferences.snapshot().map_err(|err| {
        log::error!("get_ui_preferences failed: {err}");
        IpcError::from(err)
    })
}

#[tauri::command]
pub fn update_ui_preferences(
    state: State<'_, AppState>,
    patch: UiPreferencesPatch,
    import_only_if_absent: Option<bool>,
) -> Result<UiPreferencesSnapshot, IpcError> {
    let result = if import_only_if_absent.unwrap_or(false) {
        state.storage.ui_preferences.import_if_absent(patch)
    } else {
        state.storage.ui_preferences.update(patch)
    };
    result.map_err(|err| {
        log::warn!("update_ui_preferences failed: {err}");
        IpcError::from(err)
    })
}
