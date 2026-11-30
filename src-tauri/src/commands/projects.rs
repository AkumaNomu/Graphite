use std::path::Path;
use std::process::Command;

use tauri::State;

use crate::error::{AppError, IpcError};
use crate::integrations;
use crate::projects::{
    self, CreateProjectInput, CreateResourceInput, CreateTaskInput, FileTreeEntry,
    ProjectActivityRecord, ProjectDirectoryEntry, ProjectRecord, ProjectResourceRecord,
    ProjectTaskRecord, UpdateProjectInput, UpdateTaskInput,
};
use crate::state::AppState;

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> Result<Vec<ProjectRecord>, IpcError> {
    projects::list_projects(&state.storage.db).map_err(IpcError::from)
}

#[tauri::command]
pub fn create_project(
    state: State<'_, AppState>,
    input: CreateProjectInput,
) -> Result<ProjectRecord, IpcError> {
    projects::create_project(&state.storage.db, input).map_err(IpcError::from)
}

#[tauri::command]
pub fn update_project(
    state: State<'_, AppState>,
    input: UpdateProjectInput,
) -> Result<ProjectRecord, IpcError> {
    projects::update_project(&state.storage.db, input).map_err(IpcError::from)
}

#[tauri::command]
pub fn reorder_projects(
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), IpcError> {
    projects::reorder_projects(&state.storage.db, &ordered_ids).map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, project_id: String) -> Result<(), IpcError> {
    projects::delete_project(&state.storage.db, &project_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn add_project_directory(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    label: Option<String>,
) -> Result<ProjectDirectoryEntry, IpcError> {
    projects::add_project_directory(&state.storage.db, &project_id, &path, label)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn remove_project_directory(
    state: State<'_, AppState>,
    directory_id: String,
) -> Result<(), IpcError> {
    projects::remove_project_directory(&state.storage.db, &directory_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn list_project_resources(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectResourceRecord>, IpcError> {
    projects::list_resources(&state.storage.db, &project_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn add_project_resource(
    state: State<'_, AppState>,
    input: CreateResourceInput,
) -> Result<ProjectResourceRecord, IpcError> {
    projects::add_resource(&state.storage.db, input).map_err(IpcError::from)
}

#[tauri::command]
pub fn toggle_project_resource_pinned(
    state: State<'_, AppState>,
    resource_id: String,
    pinned: bool,
) -> Result<(), IpcError> {
    projects::toggle_resource_pinned(&state.storage.db, &resource_id, pinned)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn remove_project_resource(
    state: State<'_, AppState>,
    resource_id: String,
) -> Result<(), IpcError> {
    projects::remove_resource(&state.storage.db, &resource_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn list_project_tasks(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectTaskRecord>, IpcError> {
    projects::list_tasks(&state.storage.db, &project_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn create_project_task(
    state: State<'_, AppState>,
    input: CreateTaskInput,
) -> Result<ProjectTaskRecord, IpcError> {
    projects::create_task(&state.storage.db, input).map_err(IpcError::from)
}

#[tauri::command]
pub fn update_project_task(
    state: State<'_, AppState>,
    input: UpdateTaskInput,
) -> Result<ProjectTaskRecord, IpcError> {
    projects::update_task(&state.storage.db, input).map_err(IpcError::from)
}

#[tauri::command]
pub fn delete_project_task(state: State<'_, AppState>, task_id: String) -> Result<(), IpcError> {
    projects::delete_task(&state.storage.db, &task_id).map_err(IpcError::from)
}

#[tauri::command]
pub fn list_project_activity(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<usize>,
) -> Result<Vec<ProjectActivityRecord>, IpcError> {
    projects::list_activity(&state.storage.db, &project_id, limit.unwrap_or(30))
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn browse_project_directory(
    state: State<'_, AppState>,
    project_id: String,
    target_dir: String,
    filter: Option<String>,
) -> Result<Vec<FileTreeEntry>, IpcError> {
    projects::browse_project_directory(
        &state.storage.db,
        &project_id,
        &target_dir,
        filter.as_deref(),
    )
    .map_err(IpcError::from)
}

#[tauri::command]
pub fn reveal_project_directory(path: String) -> Result<(), IpcError> {
    let trimmed = path.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_dir() {
        return Err(IpcError::from(AppError::Application {
            code: "DIRECTORY_NOT_FOUND",
            message: format!("directory '{trimmed}' does not exist"),
        }));
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(trimmed)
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
        Command::new("xdg-open")
            .arg(trimmed)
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
        Err(IpcError::from(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: "revealing directories is only supported on Windows in this release"
                .to_string(),
        }))
    }
}

#[tauri::command]
pub fn open_project_in_terminal(path: String) -> Result<(), IpcError> {
    integrations::open_directory_in_terminal(&path).map_err(IpcError::from)
}

#[tauri::command]
pub fn open_project_in_editor(state: State<'_, AppState>, path: String) -> Result<(), IpcError> {
    let editor = state
        .storage
        .settings
        .get()
        .ok()
        .and_then(|s| s.preferred_editor_path);
    integrations::open_directory_in_editor(&path, editor.as_deref()).map_err(IpcError::from)
}

#[tauri::command]
pub fn open_project_url(url: String) -> Result<(), IpcError> {
    integrations::open_url_in_browser(&url).map_err(IpcError::from)
}
