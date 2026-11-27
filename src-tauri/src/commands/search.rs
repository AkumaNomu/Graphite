use tauri::State;

use crate::error::IpcError;
use crate::search::{self, SearchIndexStatus, SearchResponse};
use crate::state::AppState;

#[tauri::command]
pub fn search_workspace(
    state: State<'_, AppState>,
    query: String,
    kind: Option<String>,
    limit: Option<usize>,
) -> Result<SearchResponse, IpcError> {
    search::search_workspace(
        &state.storage.db,
        &query,
        kind.as_deref(),
        limit.unwrap_or(40),
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn rebuild_search_index(state: State<'_, AppState>) -> Result<SearchIndexStatus, IpcError> {
    search::rebuild_search_index(&state.storage.db, &state.storage.paths).map_err(IpcError::from)
}

#[tauri::command]
pub fn get_search_index_status(state: State<'_, AppState>) -> Result<SearchIndexStatus, IpcError> {
    search::get_search_index_status(&state.storage.db).map_err(IpcError::from)
}
