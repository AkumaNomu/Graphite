use tauri::{AppHandle, Manager};

use crate::error::{AppError, IpcError};
use crate::fonts::{self, CustomFont, FontCatalog};

#[tauri::command]
pub fn get_font_catalog(app: AppHandle) -> Result<FontCatalog, IpcError> {
    let app_data = app.path().app_data_dir().map_err(|err| {
        IpcError::from(AppError::Infrastructure {
            code: "FONT_SCAN_FAILED",
            message: format!("could not locate Graphite font storage: {err}"),
        })
    })?;
    fonts::catalog(&app_data).map_err(IpcError::from)
}

#[tauri::command]
pub fn import_font_file(app: AppHandle, path: String) -> Result<CustomFont, IpcError> {
    let app_data = app.path().app_data_dir().map_err(|err| {
        IpcError::from(AppError::Infrastructure {
            code: "FONT_STORE_FAILED",
            message: format!("could not locate Graphite font storage: {err}"),
        })
    })?;
    fonts::import_font(std::path::Path::new(&path), &app_data).map_err(IpcError::from)
}
