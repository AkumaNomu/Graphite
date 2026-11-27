use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::documents;
use crate::error::{AppError, IpcError};
use crate::state::AppState;
use crate::window::{self, WindowInfo};

fn resolve_managed_window(
    app: &AppHandle,
    window_id: Option<&str>,
) -> Result<WebviewWindow, AppError> {
    let valid_id = window::validate_managed_window_id(window_id)?;
    app.get_webview_window(&valid_id)
        .ok_or_else(|| AppError::internal(format!("window '{valid_id}' is not available")))
}

fn map_tauri_window_err(context: &str, err: tauri::Error) -> AppError {
    AppError::internal(format!("{context}: {err}"))
}

/// Returns state metadata for a managed window (`main` or `viewer_<id>`).
#[tauri::command]
pub fn get_window_info(app: AppHandle, window_id: Option<String>) -> Result<WindowInfo, IpcError> {
    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(|err| {
        log::error!("get_window_info failed: {err}");
        IpcError::from(err)
    })?;

    let label = win.label().to_string();
    let kind = window::window_kind_for_id(&label);

    let info = (|| -> Result<WindowInfo, AppError> {
        Ok(WindowInfo {
            id: label,
            kind,
            title: win
                .title()
                .map_err(|e| map_tauri_window_err("failed to read window title", e))?,
            visible: win
                .is_visible()
                .map_err(|e| map_tauri_window_err("failed to read window visibility", e))?,
            focused: win
                .is_focused()
                .map_err(|e| map_tauri_window_err("failed to read window focus", e))?,
            maximized: win
                .is_maximized()
                .map_err(|e| map_tauri_window_err("failed to read window maximize state", e))?,
            minimized: win
                .is_minimized()
                .map_err(|e| map_tauri_window_err("failed to read window minimize state", e))?,
        })
    })();

    info.map_err(|err| {
        log::error!("get_window_info failed: {err}");
        IpcError::from(err)
    })
}

/// Updates the title of a managed window.
#[tauri::command]
pub fn set_window_title(
    app: AppHandle,
    window_id: Option<String>,
    title: String,
) -> Result<(), IpcError> {
    let validated_title = window::validate_window_title(&title).map_err(|err| {
        log::warn!("set_window_title rejected input: {err}");
        IpcError::from(err)
    })?;

    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(|err| {
        log::error!("set_window_title failed to resolve window: {err}");
        IpcError::from(err)
    })?;

    win.set_title(&validated_title).map_err(|err| {
        let app_err = map_tauri_window_err("failed to set window title", err);
        log::error!("set_window_title failed: {app_err}");
        IpcError::from(app_err)
    })
}

/// Toggles always-on-top on a standalone viewer window and persists the preference.
#[tauri::command]
pub fn set_window_always_on_top(
    app: AppHandle,
    state: State<'_, AppState>,
    window_id: String,
    always_on_top: bool,
) -> Result<(), IpcError> {
    let valid_id = window::validate_managed_window_id(Some(&window_id)).map_err(IpcError::from)?;
    let win = resolve_managed_window(&app, Some(&valid_id)).map_err(IpcError::from)?;

    win.set_always_on_top(always_on_top)
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to set always-on-top", e)))?;

    if valid_id.starts_with(window::VIEWER_WINDOW_PREFIX)
        && let Ok(mut records) = documents::list_standalone_windows(&state.storage.db)
        && let Some(mut rec) = records.drain(..).find(|r| r.window_id == valid_id)
    {
        rec.always_on_top = always_on_top;
        let _ = documents::upsert_standalone_window(&state.storage.db, &rec);
    }

    Ok(())
}

/// Initiates native desktop window dragging for custom undecorated window chrome.
#[tauri::command]
pub fn window_start_dragging(app: AppHandle, window_id: Option<String>) -> Result<(), IpcError> {
    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(IpcError::from)?;
    win.start_dragging()
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to start window drag", e)))
}

/// Minimizes the target managed window.
#[tauri::command]
pub fn window_minimize(app: AppHandle, window_id: Option<String>) -> Result<(), IpcError> {
    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(IpcError::from)?;
    win.minimize()
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to minimize window", e)))
}

/// Toggles maximized/restored state of the target managed window and returns the new maximized state.
#[tauri::command]
pub fn window_toggle_maximize(app: AppHandle, window_id: Option<String>) -> Result<bool, IpcError> {
    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(IpcError::from)?;
    let was_maximized = win
        .is_maximized()
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to query window maximize", e)))?;
    if was_maximized {
        win.unmaximize()
            .map_err(|e| IpcError::from(map_tauri_window_err("failed to restore window", e)))?;
    } else {
        win.maximize()
            .map_err(|e| IpcError::from(map_tauri_window_err("failed to maximize window", e)))?;
    }
    win.is_maximized()
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to read window maximize", e)))
}

/// Requests closing the target managed window cleanly.
#[tauri::command]
pub fn window_close(app: AppHandle, window_id: Option<String>) -> Result<(), IpcError> {
    let win = resolve_managed_window(&app, window_id.as_deref()).map_err(IpcError::from)?;
    win.close()
        .map_err(|e| IpcError::from(map_tauri_window_err("failed to close window", e)))
}
