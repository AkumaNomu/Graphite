pub mod backup;
pub mod diagnostics;
pub mod diagrams;
pub mod document_edits;
pub mod documents;
pub mod error;
pub mod fonts;
pub mod inbox;
pub mod integrations;
pub mod local_protocol;
pub mod logging;
pub mod notes;
pub mod projects;
pub mod search;
pub mod state;
pub mod storage;
pub mod templates;
pub mod ui_preferences;
pub mod vault;
pub mod window;

use error::AppError;
use state::AppState;
use storage::StorageService;
use storage::paths::AppDirectories;

/// Initializes the storage and domain services for a desktop host.
pub fn initialize(dirs: AppDirectories) -> Result<AppState, AppError> {
    let storage = StorageService::initialize(dirs)?;
    logging::attach_log_dir(&storage.paths.logs_dir);

    documents::apply_migrations(&storage.db)?;
    projects::apply_migrations(&storage.db)?;
    notes::apply_migrations(&storage.db)?;
    inbox::apply_migrations(&storage.db)?;
    search::apply_migrations(&storage.db)?;
    templates::apply_migrations(&storage.db)?;
    diagrams::apply_migrations(&storage.db)?;

    if let Err(err) = search::rebuild_search_index(&storage.db, &storage.paths) {
        log::warn!("Initial search index build error: {err}");
    }
    if let Some(warning) = storage.settings.load_report().warning {
        log::warn!("Settings recovery notice: {warning}");
    }
    if let Some(warning) = storage.ui_preferences.load_report().warning {
        log::warn!("UI preferences recovery notice: {warning}");
    }

    Ok(AppState::new(storage))
}
