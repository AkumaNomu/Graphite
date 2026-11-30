mod backup;
mod commands;
mod diagnostics;
mod diagrams;
mod documents;
mod error;
mod inbox;
mod integrations;
mod local_ipc;
mod logging;
mod notes;
mod projects;
mod search;
mod state;
mod storage;
mod templates;
mod vault;
mod window;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use state::AppState;
use storage::StorageService;
use storage::paths::AppDirectories;
use storage::settings::WindowGeometry;
use window::{MonitorRect, sanitize_window_placement};

fn resolve_app_directories(app: &AppHandle) -> Result<AppDirectories, error::AppError> {
    let path_resolver = app.path();
    let config_dir =
        path_resolver
            .app_config_dir()
            .map_err(|err| error::AppError::Infrastructure {
                code: "STORAGE_DIR_ERROR",
                message: format!("failed to resolve config directory: {err}"),
            })?;
    let data_dir = path_resolver
        .app_data_dir()
        .map_err(|err| error::AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!("failed to resolve data directory: {err}"),
        })?;
    let cache_dir =
        path_resolver
            .app_cache_dir()
            .map_err(|err| error::AppError::Infrastructure {
                code: "STORAGE_DIR_ERROR",
                message: format!("failed to resolve cache directory: {err}"),
            })?;
    let logs_dir = path_resolver
        .app_log_dir()
        .map_err(|err| error::AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!("failed to resolve logs directory: {err}"),
        })?;
    let temp_root = path_resolver
        .temp_dir()
        .unwrap_or_else(|_| std::env::temp_dir());

    Ok(AppDirectories::from_roots(
        config_dir, data_dir, cache_dir, logs_dir, temp_root,
    ))
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(window::MAIN_WINDOW_ID) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[cfg(target_os = "windows")]
fn disable_webview_autofill(app: &AppHandle) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings9;
    use windows_core::Interface;

    if let Some(window) = app.get_webview_window(window::MAIN_WINDOW_ID)
        && let Err(err) = window.with_webview(|webview| unsafe {
            let settings = webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings9>());
            match settings {
                Ok(settings) => {
                    if let Err(err) = settings.SetIsGeneralAutofillEnabled(false) {
                        log::warn!("Could not disable WebView autofill: {err}");
                    }
                }
                Err(err) => log::warn!("Could not access WebView autofill settings: {err}"),
            }
        })
    {
        log::warn!("Could not configure WebView autofill: {err}");
    }
}

fn apply_saved_window_geometry(app: &AppHandle, geom: &WindowGeometry) {
    let Some(win) = app.get_webview_window(window::MAIN_WINDOW_ID) else {
        return;
    };

    let monitors: Vec<MonitorRect> = app
        .available_monitors()
        .map(|list| {
            list.into_iter()
                .map(|m| MonitorRect {
                    x: m.position().x,
                    y: m.position().y,
                    width: m.size().width,
                    height: m.size().height,
                })
                .collect()
        })
        .unwrap_or_default();

    let clamped = geom.clone().clamped();
    let (safe_x, safe_y, safe_w, safe_h) = sanitize_window_placement(
        clamped.x,
        clamped.y,
        clamped.width,
        clamped.height,
        640,
        420,
        &monitors,
    );

    if let Err(err) = win.set_size(PhysicalSize::new(safe_w, safe_h)) {
        log::warn!("Failed to restore window size: {err}");
    }

    if let (Some(x), Some(y)) = (safe_x, safe_y)
        && let Err(err) = win.set_position(PhysicalPosition::new(x, y))
    {
        log::warn!("Failed to restore window position: {err}");
    }

    if clamped.maximized
        && let Err(err) = win.maximize()
    {
        log::warn!("Failed to restore maximized window state: {err}");
    }
}

fn capture_and_save_window_geometry(app: &AppHandle) {
    let Some(win) = app.get_webview_window(window::MAIN_WINDOW_ID) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) {
        return;
    }

    let maximized = win.is_maximized().unwrap_or(false);
    let state = app.state::<AppState>();

    let next_geometry = if maximized {
        let existing = state
            .storage
            .settings
            .get()
            .map(|s| s.window)
            .unwrap_or_default();
        WindowGeometry {
            maximized: true,
            ..existing
        }
    } else {
        let Ok(size) = win.inner_size() else {
            return;
        };
        let pos = win.outer_position().ok();
        WindowGeometry {
            x: pos.map(|p| p.x),
            y: pos.map(|p| p.y),
            width: size.width,
            height: size.height,
            maximized: false,
        }
    };

    if let Err(err) = state.storage.settings.update_window_geometry(next_geometry) {
        log::warn!("Failed to persist window geometry: {err}");
    }
}

fn capture_and_save_viewer_geometry(app: &AppHandle, label: &str) {
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) {
        return;
    }

    let state = app.state::<AppState>();
    let Ok(records) = documents::list_standalone_windows(&state.storage.db) else {
        return;
    };
    let Some(mut record) = records.into_iter().find(|r| r.window_id == label) else {
        return;
    };

    if let Ok(size) = win.inner_size() {
        record.width = size.width.max(480);
        record.height = size.height.max(360);
    }
    if let Ok(pos) = win.outer_position() {
        record.x = Some(pos.x);
        record.y = Some(pos.y);
    }
    let _ = documents::upsert_standalone_window(&state.storage.db, &record);
}

fn capture_and_save_sticky_geometry(app: &AppHandle, label: &str) {
    let Some(note_id) = notes::note_id_from_window_id(label) else {
        return;
    };
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) {
        return;
    }

    let Ok(size) = win.inner_size() else {
        return;
    };
    let pos = win.outer_position().ok();
    let state = app.state::<AppState>();
    let _ = notes::update_note_geometry(
        &state.storage.db,
        note_id,
        pos.map(|p| p.x),
        pos.map(|p| p.y),
        size.width,
        size.height,
    );
}

fn setup_tray_icon(app: &AppHandle) -> Result<(), tauri::Error> {
    let open_item = MenuItem::with_id(app, "tray_open", "Open Workspace", true, None::<&str>)?;
    let quick_note_item =
        MenuItem::with_id(app, "tray_quick_note", "New Quick Note", true, None::<&str>)?;
    let view_notes_item = MenuItem::with_id(app, "tray_notes", "View Notes", true, None::<&str>)?;
    let exit_item = MenuItem::with_id(app, "tray_exit", "Exit Graphite", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&open_item, &quick_note_item, &view_notes_item, &exit_item],
    )?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Graphite")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray_open" => show_main_window(app),
            "tray_quick_note" => {
                let state = app.state::<AppState>();
                if let Err(err) = commands::notes::create_and_open_quick_note(app, &state, None) {
                    log::error!("Tray quick note failed: {err}");
                }
            }
            "tray_notes" => {
                show_main_window(app);
                let _ = app.emit("graphite://navigate", "notes");
            }
            "tray_exit" => {
                let state = app.state::<AppState>();
                state.mark_exiting();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    log::info!("Starting Graphite desktop runtime");

    // Single-instance & file-association forwarding before booting WebView2.
    let startup_file_arg = std::env::args()
        .nth(1)
        .filter(|arg| !arg.starts_with('-') && std::path::Path::new(arg).is_file());

    if let Some(ref file_path) = startup_file_arg {
        let req = local_ipc::LocalIpcRequest {
            schema_version: local_ipc::LOCAL_IPC_SCHEMA_VERSION,
            request_id: storage::util::generate_id("open"),
            command: local_ipc::LocalIpcCommand::OpenDocument {
                path: file_path.clone(),
            },
        };
        if let Some(resp) = local_ipc::try_send_to_existing_instance(&req)
            && resp.ok
        {
            log::info!("Forwarded startup document to running Graphite instance");
            return;
        }
    } else {
        // Focus existing instance if launched interactively without arguments while already running.
        let probe = local_ipc::LocalIpcRequest {
            schema_version: local_ipc::LOCAL_IPC_SCHEMA_VERSION,
            request_id: storage::util::generate_id("probe"),
            command: local_ipc::LocalIpcCommand::Status,
        };
        if local_ipc::try_send_to_existing_instance(&probe).is_some() {
            log::info!("Existing Graphite instance detected; exiting duplicate launch");
            return;
        }
    }

    let debounce_pending = Arc::new(AtomicBool::new(false));

    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        let state = app.state::<AppState>();
                        if let Err(err) =
                            commands::notes::create_and_open_quick_note(app, &state, None)
                        {
                            log::error!("Global quick capture failed: {err}");
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle();
            let dirs = resolve_app_directories(handle).map_err(|err| {
                log::error!("Directory resolution failed: {err}");
                err
            })?;
            let storage = StorageService::initialize(dirs).map_err(|err| {
                log::error!("Storage initialization failed: {err}");
                err
            })?;
            logging::attach_log_dir(&storage.paths.logs_dir);
            documents::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Documents migration failed: {err}");
                err
            })?;
            projects::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Projects migration failed: {err}");
                err
            })?;
            notes::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Notes migration failed: {err}");
                err
            })?;
            inbox::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Inbox migration failed: {err}");
                err
            })?;
            search::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Search migration failed: {err}");
                err
            })?;
            templates::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Templates migration failed: {err}");
                err
            })?;
            diagrams::apply_migrations(&storage.db).map_err(|err| {
                log::error!("Diagrams migration failed: {err}");
                err
            })?;
            if let Err(err) = search::rebuild_search_index(&storage.db, &storage.paths) {
                log::warn!("Initial search index build error: {err}");
            }

            if let Some(warning) = storage.settings.load_report().warning {
                log::warn!("Settings recovery notice: {warning}");
            }

            let settings_snapshot = storage.settings.get().unwrap_or_default();
            apply_saved_window_geometry(handle, &settings_snapshot.window);
            #[cfg(target_os = "windows")]
            disable_webview_autofill(handle);
            show_main_window(handle);

            let state = AppState::new(storage);

            if let Err(err) = handle
                .global_shortcut()
                .register(settings_snapshot.quick_capture_shortcut.as_str())
            {
                let msg = format!(
                    "Quick-capture shortcut '{}' could not be registered (conflict or unsupported): {err}",
                    settings_snapshot.quick_capture_shortcut
                );
                log::warn!("{msg}");
                state.set_shortcut_warning(Some(msg));
            }

            if let Err(err) = setup_tray_icon(handle) {
                log::warn!("System tray initialization failed: {err}");
            }

            commands::documents::restore_standalone_windows(handle, &state);
            commands::notes::restore_open_sticky_notes(handle, &state);
            app.manage(state);
            local_ipc::start_local_ipc_server(handle.clone());

            if let Some(file_path) = startup_file_arg {
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    let _ = h.emit("graphite://open-document", file_path);
                });
            }
            Ok(())
        })
        .on_window_event(move |win, event| {
            let label = win.label().to_string();

            if label == window::MAIN_WINDOW_ID {
                match event {
                    WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                        if !debounce_pending.swap(true, Ordering::AcqRel) {
                            let flag = Arc::clone(&debounce_pending);
                            let handle = win.app_handle().clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(450));
                                flag.store(false, Ordering::Release);
                                capture_and_save_window_geometry(&handle);
                            });
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        capture_and_save_window_geometry(win.app_handle());
                        let state = win.app_handle().state::<AppState>();
                        let close_to_tray = state
                            .storage
                            .settings
                            .get()
                            .map(|s| s.close_to_tray)
                            .unwrap_or(false);
                        if close_to_tray && !state.is_exiting() {
                            api.prevent_close();
                            let _ = win.hide();
                        }
                    }
                    _ => {}
                }
            } else if label.starts_with(window::VIEWER_WINDOW_PREFIX) {
                match event {
                    WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                        capture_and_save_viewer_geometry(win.app_handle(), &label);
                    }
                    WindowEvent::CloseRequested { .. } => {
                        let state = win.app_handle().state::<AppState>();
                        let _ = documents::delete_standalone_window(&state.storage.db, &label);
                    }
                    _ => {}
                }
            } else if label.starts_with(window::STICKY_WINDOW_PREFIX) {
                match event {
                    WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                        capture_and_save_sticky_geometry(win.app_handle(), &label);
                    }
                    WindowEvent::CloseRequested { .. } => {
                        capture_and_save_sticky_geometry(win.app_handle(), &label);
                        if let Some(note_id) = notes::note_id_from_window_id(&label) {
                            let state = win.app_handle().state::<AppState>();
                            let _ = notes::set_note_open_state(&state.storage.db, note_id, false);
                        }
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::diagnostics::get_runtime_diagnostics,
            commands::window::get_window_info,
            commands::window::set_window_title,
            commands::window::set_window_always_on_top,
            commands::window::window_start_dragging,
            commands::window::window_minimize,
            commands::window::window_toggle_maximize,
            commands::window::window_close,
            commands::storage::get_persistence_status,
            commands::storage::get_settings,
            commands::storage::update_settings,
            commands::storage::get_shortcut_warning,
            commands::storage::open_app_directory,
            commands::storage::export_workspace_backup,
            commands::storage::restore_workspace_backup,
            commands::storage::run_storage_maintenance,
            commands::documents::open_document_file,
            commands::documents::open_relative_document_file,
            commands::documents::save_document_file,
            commands::documents::check_document_file_status,
            commands::documents::rename_document_file,
            commands::documents::reveal_document_in_explorer,
            commands::documents::open_document_externally,
            commands::documents::read_document_asset,
            commands::documents::list_recent_documents,
            commands::documents::load_workspace_session,
            commands::documents::save_workspace_session,
            commands::documents::save_recovery_draft,
            commands::documents::delete_recovery_draft,
            commands::documents::list_recovery_drafts,
            commands::documents::open_standalone_viewer,
            commands::documents::get_standalone_window_config,
            commands::documents::close_standalone_viewer_record,
            commands::projects::list_projects,
            commands::projects::create_project,
            commands::projects::update_project,
            commands::projects::reorder_projects,
            commands::projects::delete_project,
            commands::projects::add_project_directory,
            commands::projects::remove_project_directory,
            commands::projects::list_project_resources,
            commands::projects::add_project_resource,
            commands::projects::toggle_project_resource_pinned,
            commands::projects::remove_project_resource,
            commands::projects::list_project_tasks,
            commands::projects::create_project_task,
            commands::projects::update_project_task,
            commands::projects::delete_project_task,
            commands::projects::list_project_activity,
            commands::projects::browse_project_directory,
            commands::projects::reveal_project_directory,
            commands::projects::open_project_in_terminal,
            commands::projects::open_project_in_editor,
            commands::projects::open_project_url,
            commands::notes::list_sticky_notes,
            commands::notes::get_sticky_note,
            commands::notes::create_sticky_note,
            commands::notes::update_sticky_note,
            commands::notes::duplicate_sticky_note,
            commands::notes::delete_sticky_note,
            commands::notes::open_sticky_note_window,
            commands::notes::close_sticky_note_window,
            commands::notes::hide_main_window_to_tray,
            commands::search::search_workspace,
            commands::search::rebuild_search_index,
            commands::search::get_search_index_status,
            commands::templates::list_user_templates,
            commands::templates::get_user_template,
            commands::templates::save_user_template,
            commands::templates::delete_user_template,
            commands::templates::import_template_json,
            commands::templates::export_template_json,
            commands::templates::validate_template_definition_cmd,
            commands::templates::list_template_preferences,
            commands::templates::set_template_preference,
            commands::templates::list_studio_drafts,
            commands::templates::save_studio_draft,
            commands::templates::delete_studio_draft,
            commands::templates::check_template_references,
            commands::templates::export_generated_source_file,
            commands::diagrams::list_diagrams,
            commands::diagrams::save_diagram,
            commands::diagrams::delete_diagram,
            commands::diagrams::export_diagram_binary,
            commands::vault::pick_blueprint_vault_directory,
            commands::vault::preview_blueprint_vault_initialization,
            commands::vault::initialize_blueprint_vault,
            commands::vault::open_blueprint_vault,
            commands::vault::get_blueprint_vault_snapshot,
            commands::vault::set_blueprint_entry_page,
            commands::vault::close_blueprint_vault,
            commands::vault::poll_blueprint_vault_changes,
            commands::vault::read_blueprint_resource,
            commands::vault::read_blueprint_asset,
            commands::vault::replace_blueprint_asset,
            commands::vault::apply_blueprint_resource_patch,
            commands::vault::apply_blueprint_resource_patches,
            commands::vault::create_blueprint_page_and_connect,
            commands::vault::create_blueprint_component_and_extract,
            commands::vault::undo_blueprint_resource_edit,
            commands::vault::redo_blueprint_resource_edit,
            commands::vault::create_blueprint_resource,
            commands::vault::delete_blueprint_resource,
            commands::vault::read_blueprint_layout,
            commands::vault::read_blueprint_board,
            commands::vault::save_blueprint_board,
            commands::vault::save_blueprint_layout,
            commands::vault::read_blueprint_session,
            commands::vault::save_blueprint_session,
            commands::vault::inspect_blueprint_conflict,
            commands::vault::resolve_blueprint_conflict,
            commands::vault::inspect_blueprint_staged_operation,
            commands::vault::resolve_blueprint_staged_operation,
        ])
        .run(tauri::generate_context!())
    {
        log::error!("Tauri application exited with error: {err}");
        std::process::exit(1);
    }
}
