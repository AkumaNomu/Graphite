use std::path::PathBuf;

use tauri::State;

use crate::error::IpcError;
use crate::state::AppState;
use serde_json::Value;

use crate::vault::{
    VaultBatchMutationResult, VaultBoard, VaultBoardRead, VaultBoardWrite, VaultCanvasLayout,
    VaultChangeBatch, VaultConflictReview, VaultInitPreview, VaultManifest, VaultMutationResult,
    VaultResourcePatch, VaultSessionState, VaultSnapshot, VaultStagedOperationReview,
};

#[tauri::command]
pub async fn pick_blueprint_vault_directory(
    app: tauri::AppHandle,
) -> Result<Option<String>, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let Some(selected) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(|err| {
        IpcError::from(crate::error::AppError::Application {
            code: "VAULT_DIRECTORY_INVALID",
            message: format!("selected directory is unavailable: {err}"),
        })
    })?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn preview_blueprint_vault_initialization(
    state: State<'_, AppState>,
    root_path: String,
    manifest: VaultManifest,
) -> Result<VaultInitPreview, IpcError> {
    state
        .vaults
        .preview_initialization(&PathBuf::from(root_path), manifest)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn initialize_blueprint_vault(
    state: State<'_, AppState>,
    root_path: String,
    manifest: VaultManifest,
) -> Result<VaultSnapshot, IpcError> {
    state
        .vaults
        .initialize_vault(&PathBuf::from(root_path), manifest)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn open_blueprint_vault(
    state: State<'_, AppState>,
    root_path: String,
) -> Result<VaultSnapshot, IpcError> {
    state
        .vaults
        .open_vault(&PathBuf::from(root_path))
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn get_blueprint_vault_snapshot(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultSnapshot, IpcError> {
    let snapshot = state.vaults.snapshot().map_err(IpcError::from)?;
    if snapshot.handle != handle {
        return Err(IpcError::from(crate::error::AppError::Application {
            code: "INVALID_VAULT_HANDLE",
            message: "The open-vault handle is invalid or expired.".into(),
        }));
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn set_blueprint_entry_page(
    state: State<'_, AppState>,
    handle: String,
    identity: String,
) -> Result<VaultSnapshot, IpcError> {
    state
        .vaults
        .set_entry_page(&handle, &identity)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn close_blueprint_vault(state: State<'_, AppState>, handle: String) -> Result<(), IpcError> {
    state.vaults.close_vault(&handle).map_err(IpcError::from)
}

#[tauri::command]
pub fn poll_blueprint_vault_changes(
    state: State<'_, AppState>,
    handle: String,
) -> Result<Option<VaultChangeBatch>, IpcError> {
    state.vaults.poll_changes(&handle).map_err(IpcError::from)
}

#[tauri::command]
pub fn read_blueprint_resource(
    state: State<'_, AppState>,
    handle: String,
    identity: String,
) -> Result<crate::vault::VaultResource, IpcError> {
    state
        .vaults
        .read_resource(&handle, &identity)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn read_blueprint_asset(
    state: State<'_, AppState>,
    handle: String,
    identity: String,
) -> Result<crate::vault::VaultAssetContent, IpcError> {
    state
        .vaults
        .read_asset(&handle, &identity)
        .map_err(IpcError::from)
}

#[tauri::command]
pub async fn replace_blueprint_asset(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    handle: String,
    identity: String,
    expected_fingerprint: String,
) -> Result<Option<VaultSnapshot>, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let Some(selected_file) = app
        .dialog()
        .file()
        .add_filter(
            "Images and SVG",
            &["svg", "png", "jpg", "jpeg", "webp", "gif"],
        )
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let selected_file = selected_file.into_path().map_err(|err| {
        IpcError::from(crate::error::AppError::Application {
            code: "ASSET_SOURCE_UNAVAILABLE",
            message: format!("selected replacement file is unavailable: {err}"),
        })
    })?;
    state
        .vaults
        .replace_asset(&handle, &identity, &expected_fingerprint, &selected_file)
        .map(Some)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn apply_blueprint_resource_patch(
    state: State<'_, AppState>,
    handle: String,
    identity: String,
    expected_fingerprint: String,
    patch: Value,
    base_resource: Option<Value>,
) -> Result<VaultMutationResult, IpcError> {
    state
        .vaults
        .apply_resource_patch_with_base(
            &handle,
            &identity,
            &expected_fingerprint,
            patch,
            base_resource,
        )
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn apply_blueprint_resource_patches(
    state: State<'_, AppState>,
    handle: String,
    patches: Vec<VaultResourcePatch>,
) -> Result<VaultBatchMutationResult, IpcError> {
    state
        .vaults
        .apply_resource_patches(&handle, patches)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn create_blueprint_page_and_connect(
    state: State<'_, AppState>,
    handle: String,
    resource: Value,
    patch: VaultResourcePatch,
    board: VaultBoard,
    expected_board_fingerprint: Option<String>,
) -> Result<VaultBatchMutationResult, IpcError> {
    state
        .vaults
        .create_page_and_connect(&handle, resource, patch, board, expected_board_fingerprint)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn create_blueprint_component_and_extract(
    state: State<'_, AppState>,
    handle: String,
    resource: Value,
    patch: VaultResourcePatch,
    board: VaultBoard,
    expected_board_fingerprint: Option<String>,
) -> Result<VaultBatchMutationResult, IpcError> {
    state
        .vaults
        .create_component_and_extract(&handle, resource, patch, board, expected_board_fingerprint)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn undo_blueprint_resource_edit(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultMutationResult, IpcError> {
    state
        .vaults
        .undo_resource_edit(&handle)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn redo_blueprint_resource_edit(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultMutationResult, IpcError> {
    state
        .vaults
        .redo_resource_edit(&handle)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn create_blueprint_resource(
    state: State<'_, AppState>,
    handle: String,
    resource: Value,
) -> Result<crate::vault::VaultCreateResourceResult, IpcError> {
    state
        .vaults
        .create_resource(&handle, resource)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_blueprint_resource(
    state: State<'_, AppState>,
    handle: String,
    identity: String,
    expected_fingerprint: String,
) -> Result<VaultSnapshot, IpcError> {
    state
        .vaults
        .delete_resource(&handle, &identity, &expected_fingerprint)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn read_blueprint_board(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultBoardRead, IpcError> {
    state.vaults.read_board(&handle).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_blueprint_board(
    state: State<'_, AppState>,
    handle: String,
    board: VaultBoard,
    expected_fingerprint: Option<String>,
) -> Result<VaultBoardWrite, IpcError> {
    state
        .vaults
        .save_board(&handle, board, expected_fingerprint)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn commit_blueprint_board_arrangement(
    state: State<'_, AppState>,
    handle: String,
    board: VaultBoard,
    expected_fingerprint: Option<String>,
) -> Result<VaultBatchMutationResult, IpcError> {
    state
        .vaults
        .commit_board_arrangement(&handle, board, expected_fingerprint)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn read_blueprint_layout(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultCanvasLayout, IpcError> {
    state.vaults.read_layout(&handle).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_blueprint_layout(
    state: State<'_, AppState>,
    handle: String,
    layout: VaultCanvasLayout,
) -> Result<VaultCanvasLayout, IpcError> {
    state
        .vaults
        .save_layout(&handle, layout)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn read_blueprint_session(
    state: State<'_, AppState>,
    handle: String,
) -> Result<VaultSessionState, IpcError> {
    state.vaults.read_session(&handle).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_blueprint_session(
    state: State<'_, AppState>,
    handle: String,
    session: VaultSessionState,
) -> Result<VaultSessionState, IpcError> {
    state
        .vaults
        .save_session(&handle, session)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn inspect_blueprint_conflict(
    state: State<'_, AppState>,
    handle: String,
    conflict_id: String,
) -> Result<VaultConflictReview, IpcError> {
    state
        .vaults
        .inspect_conflict(&handle, &conflict_id)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn resolve_blueprint_conflict(
    state: State<'_, AppState>,
    handle: String,
    conflict_id: String,
    resolution: String,
    merged_resource: Option<Value>,
) -> Result<VaultMutationResult, IpcError> {
    state
        .vaults
        .resolve_conflict(&handle, &conflict_id, &resolution, merged_resource)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn inspect_blueprint_staged_operation(
    state: State<'_, AppState>,
    handle: String,
    operation_id: String,
    file_index: usize,
) -> Result<VaultStagedOperationReview, IpcError> {
    state
        .vaults
        .inspect_staged_operation(&handle, &operation_id, file_index)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn resolve_blueprint_staged_operation(
    state: State<'_, AppState>,
    handle: String,
    operation_id: String,
    resolution: String,
) -> Result<VaultBatchMutationResult, IpcError> {
    state
        .vaults
        .resolve_staged_operation(&handle, &operation_id, &resolution)
        .map_err(IpcError::from)
}
