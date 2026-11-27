use tauri::{AppHandle, State};

use crate::diagnostics::{self, AppMetadata, RuntimeDiagnostics};
use crate::error::IpcError;
use crate::state::AppState;

/// Thin IPC handler returning runtime and host diagnostics.
#[tauri::command]
pub fn get_runtime_diagnostics(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeDiagnostics, IpcError> {
    let package = app.package_info();
    let metadata = AppMetadata {
        name: package.name.clone(),
        version: package.version.to_string(),
        tauri_version: tauri::VERSION.to_string(),
    };

    diagnostics::collect_runtime_diagnostics(&state.diagnostics, &metadata).map_err(|err| {
        log::error!("get_runtime_diagnostics failed: {err}");
        IpcError::from(err)
    })
}
