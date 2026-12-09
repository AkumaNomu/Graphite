use std::path::Path;
use std::process::Command;

use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::documents::{
    self, DocumentFileData, DocumentStatusCheck, LineEnding, PdfDocumentData, RecentDocumentEntry,
    RecoveryDraftRecord, SaveDocumentRequest, SavedDocumentMeta, StandaloneWindowRecord,
    WorkspaceTabRecord,
};
use crate::error::{AppError, IpcError};
use crate::state::AppState;
use crate::window::{VIEWER_WINDOW_PREFIX, validate_managed_window_id};

fn sanitize_window_suffix(raw: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in raw.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn spawn_viewer_window_internal(
    app: &AppHandle,
    record: &StandaloneWindowRecord,
) -> Result<(), AppError> {
    if let Some(existing) = app.get_webview_window(&record.window_id) {
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = format!("index.html?mode=viewer&windowId={}", record.window_id);
    let mut builder =
        WebviewWindowBuilder::new(app, &record.window_id, WebviewUrl::App(url.into()))
            .title(&record.title)
            .inner_size(
                f64::from(record.width.max(480)),
                f64::from(record.height.max(360)),
            )
            .min_inner_size(480.0, 360.0)
            .always_on_top(record.always_on_top);

    if let (Some(x), Some(y)) = (record.x, record.y) {
        builder = builder.position(f64::from(x), f64::from(y));
    }

    builder.build().map_err(|err| AppError::Infrastructure {
        code: "WINDOW_CREATE_FAILED",
        message: format!("failed to create standalone viewer window: {err}"),
    })?;

    Ok(())
}

pub fn restore_standalone_windows(app: &AppHandle, state: &AppState) {
    let Ok(records) = documents::list_standalone_windows(&state.storage.db) else {
        return;
    };

    for record in records {
        if !Path::new(&record.doc_path).is_file() {
            let _ = documents::delete_standalone_window(&state.storage.db, &record.window_id);
            continue;
        }
        if let Err(err) = spawn_viewer_window_internal(app, &record) {
            log::warn!(
                "Failed to restore standalone viewer {}: {err}",
                record.window_id
            );
        }
    }
}

#[tauri::command]
pub fn open_document_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<DocumentFileData, IpcError> {
    let doc = documents::read_text_document(&path).map_err(|err| {
        log::warn!("open_document_file failed: {err}");
        IpcError::from(err)
    })?;

    if let Err(err) = documents::record_recent_document(&state.storage.db, &doc.path, &doc.title) {
        log::warn!("Failed to record recent document: {err}");
    }

    Ok(doc)
}

#[tauri::command]
pub fn open_pdf_document(
    state: State<'_, AppState>,
    path: String,
) -> Result<PdfDocumentData, IpcError> {
    let doc = documents::read_pdf_document(&path).map_err(|err| {
        log::warn!("open_pdf_document failed: {err}");
        IpcError::from(err)
    })?;
    if let Err(err) = documents::record_recent_document(&state.storage.db, &doc.path, &doc.title) {
        log::warn!("Failed to record recent PDF: {err}");
    }
    Ok(doc)
}

#[tauri::command]
pub fn open_relative_document_file(
    state: State<'_, AppState>,
    base_doc_path: String,
    relative_path: String,
) -> Result<DocumentFileData, IpcError> {
    let resolved = documents::resolve_contained_relative_path(&base_doc_path, &relative_path)
        .map_err(IpcError::from)?;
    let doc =
        documents::read_text_document(&resolved.display().to_string()).map_err(IpcError::from)?;

    if let Err(err) = documents::record_recent_document(&state.storage.db, &doc.path, &doc.title) {
        log::warn!("Failed to record recent document: {err}");
    }

    Ok(doc)
}

#[tauri::command]
pub fn save_document_file(
    state: State<'_, AppState>,
    request: SaveDocumentRequest,
) -> Result<SavedDocumentMeta, IpcError> {
    let saved = documents::save_text_document(request).map_err(|err| {
        log::warn!("save_document_file failed: {err}");
        IpcError::from(err)
    })?;

    if let Err(err) =
        documents::record_recent_document(&state.storage.db, &saved.path, &saved.title)
    {
        log::warn!("Failed to record recent document after save: {err}");
    }

    Ok(saved)
}

#[tauri::command]
pub fn check_document_file_status(path: String) -> Result<DocumentStatusCheck, IpcError> {
    documents::check_document_status(&path).map_err(IpcError::from)
}

#[tauri::command]
pub fn rename_document_file(
    state: State<'_, AppState>,
    old_path: String,
    new_path: String,
) -> Result<String, IpcError> {
    let updated = documents::rename_document_file(&old_path, &new_path).map_err(IpcError::from)?;
    let title = Path::new(&updated)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled");
    let _ = documents::record_recent_document(&state.storage.db, &updated, title);
    Ok(updated)
}

#[tauri::command]
pub fn reveal_document_in_explorer(path: String) -> Result<(), IpcError> {
    let validated = documents::validate_document_path(&path).map_err(IpcError::from)?;
    let canonical = std::fs::canonicalize(&validated).map_err(|err| {
        IpcError::from(AppError::Application {
            code: "FILE_NOT_FOUND",
            message: format!("cannot reveal '{}': {err}", validated.display()),
        })
    })?;

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(format!("/select,{}", canonical.display()))
            .spawn()
            .map_err(|err| {
                IpcError::from(AppError::internal(format!(
                    "failed to launch Explorer: {err}"
                )))
            })?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let parent = canonical
            .parent()
            .ok_or_else(|| IpcError::from(AppError::validation("file has no parent directory")))?;
        Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|err| {
                IpcError::from(AppError::internal(format!(
                    "failed to open directory: {err}"
                )))
            })?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = canonical;
        Err(IpcError::from(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: "revealing files is only supported on Windows in this release".to_string(),
        }))
    }
}

#[tauri::command]
pub fn open_document_externally(path: String) -> Result<(), IpcError> {
    let validated = documents::validate_document_path(&path).map_err(IpcError::from)?;
    let canonical = std::fs::canonicalize(&validated).map_err(|err| {
        IpcError::from(AppError::Application {
            code: "FILE_NOT_FOUND",
            message: format!("cannot open '{}': {err}", validated.display()),
        })
    })?;
    if !canonical.is_file() {
        return Err(IpcError::from(AppError::validation(
            "only existing files can be opened externally",
        )));
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&canonical)
            .spawn()
            .map_err(|err| {
                IpcError::from(AppError::internal(format!(
                    "failed to open external application: {err}"
                )))
            })?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&canonical)
            .spawn()
            .map_err(|err| {
                IpcError::from(AppError::internal(format!("failed to open file: {err}")))
            })?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = canonical;
        Err(IpcError::from(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: "external file launch is only supported on Windows in this release"
                .to_string(),
        }))
    }
}

#[tauri::command]
pub fn read_document_asset(
    base_doc_path: String,
    relative_path: String,
) -> Result<String, IpcError> {
    documents::read_document_image_asset(&base_doc_path, &relative_path).map_err(IpcError::from)
}

#[tauri::command]
pub fn list_recent_documents(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<RecentDocumentEntry>, IpcError> {
    documents::list_recent_documents(&state.storage.db, limit.unwrap_or(15)).map_err(IpcError::from)
}

#[tauri::command]
pub fn load_workspace_session(
    state: State<'_, AppState>,
) -> Result<Vec<WorkspaceTabRecord>, IpcError> {
    documents::load_workspace_session(&state.storage.db).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_workspace_session(
    state: State<'_, AppState>,
    tabs: Vec<WorkspaceTabRecord>,
) -> Result<(), IpcError> {
    documents::save_workspace_session(&state.storage.db, &tabs).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_recovery_draft(
    state: State<'_, AppState>,
    tab_id: String,
    path: Option<String>,
    title: String,
    content: String,
    line_ending: LineEnding,
    has_bom: bool,
) -> Result<(), IpcError> {
    documents::save_recovery_draft(
        &state.storage.db,
        &tab_id,
        path.as_deref(),
        &title,
        &content,
        line_ending,
        has_bom,
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_recovery_draft(state: State<'_, AppState>, tab_id: String) -> Result<(), IpcError> {
    documents::delete_recovery_draft(&state.storage.db, &tab_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn list_recovery_drafts(
    state: State<'_, AppState>,
) -> Result<Vec<RecoveryDraftRecord>, IpcError> {
    documents::list_recovery_drafts(&state.storage.db).map_err(IpcError::from)
}

pub fn open_standalone_viewer_from_service(
    app: &AppHandle,
    state: &AppState,
    doc_path: &str,
    always_on_top: Option<bool>,
) -> Result<StandaloneWindowRecord, AppError> {
    let doc = documents::read_text_document(doc_path)?;
    let window_id = format!(
        "{VIEWER_WINDOW_PREFIX}{}",
        sanitize_window_suffix(&doc.path)
    );

    let existing = documents::list_standalone_windows(&state.storage.db)?
        .into_iter()
        .find(|w| w.window_id == window_id);

    let record = match existing {
        Some(mut prev) => {
            if let Some(aot) = always_on_top {
                prev.always_on_top = aot;
            }
            prev.title = format!("Graphite — {}", doc.title);
            prev
        }
        None => StandaloneWindowRecord {
            window_id,
            doc_path: doc.path,
            title: format!("Graphite — {}", doc.title),
            x: None,
            y: None,
            width: 860,
            height: 680,
            always_on_top: always_on_top.unwrap_or(false),
            mode: "reading".to_string(),
        },
    };

    documents::upsert_standalone_window(&state.storage.db, &record)?;
    spawn_viewer_window_internal(app, &record)?;
    Ok(record)
}

#[tauri::command]
pub fn open_standalone_viewer(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_path: String,
    always_on_top: Option<bool>,
) -> Result<StandaloneWindowRecord, IpcError> {
    open_standalone_viewer_from_service(&app, &state, &doc_path, always_on_top)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn get_standalone_window_config(
    state: State<'_, AppState>,
    window_id: String,
) -> Result<StandaloneWindowRecord, IpcError> {
    let valid = validate_managed_window_id(Some(&window_id)).map_err(IpcError::from)?;
    documents::list_standalone_windows(&state.storage.db)
        .map_err(IpcError::from)?
        .into_iter()
        .find(|w| w.window_id == valid)
        .ok_or_else(|| {
            IpcError::from(AppError::Application {
                code: "WINDOW_NOT_FOUND",
                message: format!("no standalone viewer record for '{valid}'"),
            })
        })
}

#[tauri::command]
pub fn close_standalone_viewer_record(
    state: State<'_, AppState>,
    window_id: String,
) -> Result<(), IpcError> {
    let valid = validate_managed_window_id(Some(&window_id)).map_err(IpcError::from)?;
    documents::delete_standalone_window(&state.storage.db, &valid).map_err(IpcError::from)
}
