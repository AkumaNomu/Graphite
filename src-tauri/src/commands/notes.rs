use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::error::{AppError, IpcError};
use crate::notes::{self, CreateNoteInput, StickyNoteRecord, UpdateNoteInput};
use crate::state::AppState;
use crate::window::{MonitorRect, sanitize_window_placement};

fn available_monitor_rects(app: &AppHandle) -> Vec<MonitorRect> {
    app.available_monitors()
        .map(|list| {
            list.into_iter()
                .map(|m| {
                    let pos = m.position();
                    let size = m.size();
                    MonitorRect {
                        x: pos.x,
                        y: pos.y,
                        width: size.width,
                        height: size.height,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn spawn_sticky_note_window_internal(
    app: &AppHandle,
    db: &crate::storage::db::Database,
    note: &StickyNoteRecord,
) -> Result<(), AppError> {
    let win_id = notes::window_id_for_note(&note.id);
    if let Some(existing) = app.get_webview_window(&win_id) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        let _ = notes::set_note_open_state(db, &note.id, true);
        return Ok(());
    }

    let monitors = available_monitor_rects(app);
    let (safe_x, safe_y, safe_w, safe_h) =
        sanitize_window_placement(note.x, note.y, note.width, note.height, 240, 200, &monitors);

    let title = if note.title.trim().is_empty() {
        "Sticky Note".to_string()
    } else {
        format!("Note — {}", note.title.trim())
    };
    let url = format!(
        "index.html?mode=sticky&windowId={win_id}&noteId={}",
        note.id
    );

    let mut builder = WebviewWindowBuilder::new(app, &win_id, WebviewUrl::App(url.into()))
        .title(&title)
        .inner_size(f64::from(safe_w), f64::from(safe_h))
        .min_inner_size(240.0, 200.0)
        .always_on_top(note.always_on_top);

    if let (Some(x), Some(y)) = (safe_x, safe_y) {
        builder = builder.position(f64::from(x), f64::from(y));
    }

    builder.build().map_err(|err| AppError::Infrastructure {
        code: "WINDOW_CREATE_FAILED",
        message: format!("failed to open sticky note window: {err}"),
    })?;

    notes::set_note_open_state(db, &note.id, true)?;
    Ok(())
}

pub fn restore_open_sticky_notes(app: &AppHandle, state: &AppState) {
    let Ok(notes_list) = notes::list_notes(&state.storage.db) else {
        return;
    };

    for note in notes_list {
        if note.is_open
            && !note.archived
            && let Err(err) = spawn_sticky_note_window_internal(app, &state.storage.db, &note)
        {
            log::warn!("Failed to restore sticky note {}: {err}", note.id);
        }
    }
}

pub fn create_and_open_quick_note(
    app: &AppHandle,
    state: &AppState,
    project_id: Option<String>,
) -> Result<StickyNoteRecord, AppError> {
    let note = notes::create_note(
        &state.storage.db,
        CreateNoteInput {
            project_id,
            ..Default::default()
        },
    )?;
    spawn_sticky_note_window_internal(app, &state.storage.db, &note)?;
    notes::get_note(&state.storage.db, &note.id)
}

#[tauri::command]
pub fn list_sticky_notes(state: State<'_, AppState>) -> Result<Vec<StickyNoteRecord>, IpcError> {
    notes::list_notes(&state.storage.db).map_err(IpcError::from)
}

#[tauri::command]
pub fn get_sticky_note(
    state: State<'_, AppState>,
    id: String,
) -> Result<StickyNoteRecord, IpcError> {
    notes::get_note(&state.storage.db, &id).map_err(IpcError::from)
}

#[tauri::command]
pub fn create_sticky_note(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateNoteInput,
    open_window: Option<bool>,
) -> Result<StickyNoteRecord, IpcError> {
    let note = notes::create_note(&state.storage.db, input).map_err(IpcError::from)?;
    if open_window.unwrap_or(true) {
        spawn_sticky_note_window_internal(&app, &state.storage.db, &note)
            .map_err(IpcError::from)?;
    }
    notes::get_note(&state.storage.db, &note.id).map_err(IpcError::from)
}

#[tauri::command]
pub fn update_sticky_note(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateNoteInput,
) -> Result<StickyNoteRecord, IpcError> {
    let updated = notes::update_note(&state.storage.db, input).map_err(IpcError::from)?;
    let win_id = notes::window_id_for_note(&updated.id);
    if let Some(win) = app.get_webview_window(&win_id) {
        let _ = win.set_always_on_top(updated.always_on_top);
        let title = if updated.title.trim().is_empty() {
            "Sticky Note".to_string()
        } else {
            format!("Note — {}", updated.title.trim())
        };
        let _ = win.set_title(&title);
    }
    Ok(updated)
}

#[tauri::command]
pub fn duplicate_sticky_note(
    state: State<'_, AppState>,
    id: String,
) -> Result<StickyNoteRecord, IpcError> {
    notes::duplicate_note(&state.storage.db, &id).map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_sticky_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), IpcError> {
    let win_id = notes::window_id_for_note(&id);
    if let Some(win) = app.get_webview_window(&win_id) {
        let _ = win.close();
    }
    notes::delete_note(&state.storage.db, &id).map_err(IpcError::from)
}

#[tauri::command]
pub fn open_sticky_note_window(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), IpcError> {
    let note = notes::get_note(&state.storage.db, &id).map_err(IpcError::from)?;
    spawn_sticky_note_window_internal(&app, &state.storage.db, &note).map_err(IpcError::from)
}

#[tauri::command]
pub fn close_sticky_note_window(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), IpcError> {
    let win_id = notes::window_id_for_note(&id);
    if let Some(win) = app.get_webview_window(&win_id) {
        let _ = win.close();
    }
    notes::set_note_open_state(&state.storage.db, &id, false).map_err(IpcError::from)
}

#[tauri::command]
pub fn hide_main_window_to_tray(app: AppHandle) -> Result<(), IpcError> {
    if let Some(win) = app.get_webview_window("main") {
        win.hide().map_err(|err| {
            IpcError::from(AppError::internal(format!(
                "failed to hide main window: {err}"
            )))
        })?;
    }
    Ok(())
}
