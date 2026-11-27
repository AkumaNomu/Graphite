use tauri::State;

use crate::diagrams::{self, DiagramDocumentRecord, DiagramListReport};
use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn list_diagrams(state: State<'_, AppState>) -> Result<DiagramListReport, IpcError> {
    diagrams::list_diagrams(&state.storage.db, &state.storage.paths.diagrams_dir)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn save_diagram(
    state: State<'_, AppState>,
    record: DiagramDocumentRecord,
) -> Result<DiagramDocumentRecord, IpcError> {
    diagrams::save_diagram(&state.storage.db, &state.storage.paths.diagrams_dir, record)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_diagram(state: State<'_, AppState>, id: String) -> Result<(), IpcError> {
    diagrams::delete_diagram(&state.storage.db, &state.storage.paths.diagrams_dir, &id)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn export_diagram_binary(destination: String, bytes: Vec<u8>) -> Result<String, IpcError> {
    diagrams::write_diagram_export_bytes(&destination, &bytes).map_err(IpcError::from)
}
