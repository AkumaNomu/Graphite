use serde::Deserialize;
use tauri::State;

use crate::error::IpcError;
use crate::state::AppState;
use crate::templates::{self, TemplateDefinition, TemplateLoadReport};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTemplateRequest {
    pub definition: TemplateDefinition,
    pub expected_revision: Option<u32>,
    #[serde(default)]
    pub create_only: bool,
}

#[tauri::command]
pub fn list_user_templates(state: State<'_, AppState>) -> Result<TemplateLoadReport, IpcError> {
    templates::list_user_templates(&state.storage.db, &state.storage.paths.templates_dir)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn get_user_template(
    state: State<'_, AppState>,
    id: String,
) -> Result<TemplateDefinition, IpcError> {
    templates::get_user_template(&state.storage.paths.templates_dir, &id).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_user_template(
    state: State<'_, AppState>,
    request: SaveTemplateRequest,
) -> Result<TemplateDefinition, IpcError> {
    templates::save_user_template(
        &state.storage.db,
        &state.storage.paths.templates_dir,
        request.definition,
        request.expected_revision,
        request.create_only,
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_user_template(state: State<'_, AppState>, id: String) -> Result<(), IpcError> {
    templates::delete_user_template(&state.storage.db, &state.storage.paths.templates_dir, &id)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn import_template_json(
    state: State<'_, AppState>,
    raw_json: String,
    override_id: Option<String>,
) -> Result<TemplateDefinition, IpcError> {
    templates::import_template_json(
        &state.storage.db,
        &state.storage.paths.templates_dir,
        &raw_json,
        override_id.as_deref(),
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn export_template_json(state: State<'_, AppState>, id: String) -> Result<String, IpcError> {
    templates::export_template_json(&state.storage.paths.templates_dir, &id).map_err(IpcError::from)
}

#[tauri::command]
pub fn validate_template_definition_cmd(
    definition: TemplateDefinition,
) -> Result<TemplateDefinition, IpcError> {
    templates::validate_template_definition(&definition).map_err(IpcError::from)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPreferenceRequest {
    pub template_id: String,
    pub favorite: Option<bool>,
    pub archived: Option<bool>,
    #[serde(default)]
    pub mark_used: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveStudioDraftRequest {
    pub draft_id: String,
    pub base_template_id: Option<String>,
    pub draft_json: String,
}

#[tauri::command]
pub fn list_template_preferences(
    state: State<'_, AppState>,
) -> Result<Vec<templates::TemplatePreferenceRecord>, IpcError> {
    templates::list_template_preferences(&state.storage.db).map_err(IpcError::from)
}

#[tauri::command]
pub fn set_template_preference(
    state: State<'_, AppState>,
    request: SetPreferenceRequest,
) -> Result<templates::TemplatePreferenceRecord, IpcError> {
    templates::set_template_preference(
        &state.storage.db,
        &request.template_id,
        request.favorite,
        request.archived,
        request.mark_used,
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn list_studio_drafts(
    state: State<'_, AppState>,
) -> Result<Vec<templates::StudioDraftRecord>, IpcError> {
    templates::list_studio_drafts(&state.storage.db).map_err(IpcError::from)
}

#[tauri::command]
pub fn save_studio_draft(
    state: State<'_, AppState>,
    request: SaveStudioDraftRequest,
) -> Result<templates::StudioDraftRecord, IpcError> {
    templates::save_studio_draft(
        &state.storage.db,
        &request.draft_id,
        request.base_template_id.as_deref(),
        &request.draft_json,
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_studio_draft(state: State<'_, AppState>, draft_id: String) -> Result<(), IpcError> {
    templates::delete_studio_draft(&state.storage.db, &draft_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn check_template_references(
    state: State<'_, AppState>,
    template_id: String,
) -> Result<templates::TemplateReferenceSummary, IpcError> {
    templates::check_template_references(&state.storage.db, &template_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn export_generated_source_file(
    destination: String,
    content: String,
) -> Result<String, IpcError> {
    templates::export_generated_source_file(&destination, &content).map_err(IpcError::from)
}
