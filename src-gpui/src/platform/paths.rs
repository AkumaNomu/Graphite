use std::path::{Path, PathBuf};

use graphite_core::error::AppError;
use graphite_core::storage::paths::AppDirectories;

const APP_IDENTIFIER: &str = "com.graphite.app";

/// Resolves the Windows Known Folders matching Tauri's `com.graphite.app` layout:
/// - Roaming AppData for `config` and `data`
/// - Local AppData for `cache` and `logs`
/// - System temp directory for `temp`
pub fn resolve_windows_app_directories() -> Result<AppDirectories, AppError> {
    let roaming = known_folder_roaming_app_data()?;
    let local = known_folder_local_app_data()?;
    let temp_root = std::env::temp_dir();

    Ok(AppDirectories::from_roots(
        roaming.join(APP_IDENTIFIER),
        roaming.join(APP_IDENTIFIER),
        local.join(APP_IDENTIFIER),
        local.join(APP_IDENTIFIER).join("logs"),
        temp_root,
    ))
}

/// Resolves an isolated profile root for automated tests.
pub fn isolated_test_directories(root: &Path) -> AppDirectories {
    AppDirectories::from_roots(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    )
}

#[cfg(windows)]
fn known_folder_roaming_app_data() -> Result<PathBuf, AppError> {
    use windows::Win32::UI::Shell::FOLDERID_RoamingAppData;
    resolve_known_folder(&FOLDERID_RoamingAppData, "RoamingAppData")
}

#[cfg(windows)]
fn known_folder_local_app_data() -> Result<PathBuf, AppError> {
    use windows::Win32::UI::Shell::FOLDERID_LocalAppData;
    resolve_known_folder(&FOLDERID_LocalAppData, "LocalAppData")
}

#[cfg(windows)]
fn resolve_known_folder(folder_id: &windows::core::GUID, label: &str) -> Result<PathBuf, AppError> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{KF_FLAG_CREATE, SHGetKnownFolderPath};

    unsafe {
        let raw = SHGetKnownFolderPath(folder_id, KF_FLAG_CREATE, None).map_err(|err| {
            AppError::Infrastructure {
                code: "STORAGE_DIR_ERROR",
                message: format!("failed to resolve Windows {label} folder: {err}"),
            }
        })?;
        let path_str = raw.to_string().map_err(|err| AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!("invalid UTF-16 path for {label}: {err}"),
        });
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(path_str?))
    }
}

#[cfg(not(windows))]
fn resolve_xdg_dir(env_key: &str, home_fallback_rel: &str) -> Result<PathBuf, AppError> {
    if let Some(val) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(val));
    }
    let home = std::env::var_os("HOME").ok_or_else(|| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: format!("failed to resolve {env_key} and HOME is unset"),
    })?;
    Ok(PathBuf::from(home).join(home_fallback_rel))
}

/// Resolves platform application directories (Windows Known Folders or Linux XDG directories).
pub fn resolve_platform_app_directories() -> Result<AppDirectories, AppError> {
    #[cfg(windows)]
    {
        resolve_windows_app_directories()
    }
    #[cfg(not(windows))]
    {
        let config_root = resolve_xdg_dir("XDG_CONFIG_HOME", ".config")?;
        let data_root = resolve_xdg_dir("XDG_DATA_HOME", ".local/share")?;
        let cache_root = resolve_xdg_dir("XDG_CACHE_HOME", ".cache")?;
        let temp_root = std::env::temp_dir();

        Ok(AppDirectories::from_roots(
            config_root.join(APP_IDENTIFIER),
            data_root.join(APP_IDENTIFIER),
            cache_root.join(APP_IDENTIFIER),
            data_root.join(APP_IDENTIFIER).join("logs"),
            temp_root,
        ))
    }
}

#[cfg(not(windows))]
fn known_folder_roaming_app_data() -> Result<PathBuf, AppError> {
    resolve_xdg_dir("XDG_DATA_HOME", ".local/share")
}

#[cfg(not(windows))]
fn known_folder_local_app_data() -> Result<PathBuf, AppError> {
    resolve_xdg_dir("XDG_CACHE_HOME", ".cache")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_directories_match_tauri_app_identifier() {
        let dirs = resolve_windows_app_directories().expect("resolves Windows Known Folders");
        assert!(dirs.config_dir.ends_with(APP_IDENTIFIER));
        assert!(dirs.data_dir.ends_with(APP_IDENTIFIER));
        assert!(dirs.cache_dir.ends_with(APP_IDENTIFIER));
        assert!(
            dirs.logs_dir
                .ends_with(Path::new(APP_IDENTIFIER).join("logs"))
        );
        assert_eq!(dirs.settings_path, dirs.config_dir.join("settings.json"));
        assert_eq!(
            dirs.ui_preferences_path,
            dirs.config_dir.join("ui-preferences.json")
        );
        assert_eq!(dirs.database_path, dirs.data_dir.join("graphite.db"));
    }
}
