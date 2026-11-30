#[cfg(windows)]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands;
use crate::diagnostics::{self, AppMetadata};
use crate::documents;
use crate::error::AppError;
use crate::notes::{self, CreateNoteInput};
use crate::projects;
use crate::state::AppState;

pub const LOCAL_IPC_SCHEMA_VERSION: u32 = 1;
pub const MAX_PIPE_FRAME_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum LocalIpcCommand {
    Status,
    Diagnostics,
    OpenDocument {
        path: String,
    },
    ViewDocument {
        path: String,
    },
    NoteCreate {
        title: Option<String>,
        text: String,
        project_id: Option<String>,
    },
    ProjectList,
    ProjectOpen {
        project_id: String,
    },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LocalIpcRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub command: LocalIpcCommand,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LocalIpcResponse {
    pub schema_version: u32,
    pub request_id: String,
    pub ok: bool,
    pub code: Option<String>,
    pub message: Option<String>,
    pub data: Option<serde_json::Value>,
}

impl LocalIpcResponse {
    pub fn success(request_id: String, data: serde_json::Value) -> Self {
        Self {
            schema_version: LOCAL_IPC_SCHEMA_VERSION,
            request_id,
            ok: true,
            code: None,
            message: None,
            data: Some(data),
        }
    }

    pub fn error(request_id: String, code: &str, message: impl Into<String>) -> Self {
        Self {
            schema_version: LOCAL_IPC_SCHEMA_VERSION,
            request_id,
            ok: false,
            code: Some(code.to_string()),
            message: Some(message.into()),
            data: None,
        }
    }
}

/// Computes a deterministic per-user Windows named pipe path.
#[cfg(windows)]
pub fn pipe_name_for_current_user() -> String {
    let raw_user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "local".to_string());
    let sanitized: String = raw_user
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!(r"\\.\pipe\graphite-v01-{sanitized}")
}

/// Validates and parses a bounded JSON line into a `LocalIpcRequest`.
pub fn parse_and_validate_request(raw_line: &str) -> Result<LocalIpcRequest, AppError> {
    if raw_line.len() > MAX_PIPE_FRAME_BYTES {
        return Err(AppError::Application {
            code: "REQUEST_TOO_LARGE",
            message: format!("IPC request exceeds {MAX_PIPE_FRAME_BYTES} byte limit"),
        });
    }

    let req: LocalIpcRequest = serde_json::from_str(raw_line)
        .map_err(|err| AppError::validation(format!("invalid local IPC JSON payload: {err}")))?;

    if req.schema_version != LOCAL_IPC_SCHEMA_VERSION {
        return Err(AppError::Application {
            code: "UNSUPPORTED_IPC_VERSION",
            message: format!(
                "unsupported IPC schema_version {}; expected {LOCAL_IPC_SCHEMA_VERSION}",
                req.schema_version
            ),
        });
    }

    if req.request_id.trim().is_empty() || req.request_id.len() > 64 {
        return Err(AppError::validation("request_id must be 1..=64 characters"));
    }

    Ok(req)
}

/// Sends a single request to an already-running Graphite instance over Windows named pipe.
pub fn try_send_to_existing_instance(req: &LocalIpcRequest) -> Option<LocalIpcResponse> {
    #[cfg(windows)]
    let pipe_path = pipe_name_for_current_user();
    #[cfg(windows)]
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe_path)
        .ok()?;
    #[cfg(target_os = "linux")]
    let mut file = {
        let socket = std::os::unix::net::UnixStream::connect(linux_socket_path()?).ok()?;
        socket.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .ok()?;
        socket
    };

    let serialized = serde_json::to_string(req).ok()?;
    writeln!(file, "{serialized}").ok()?;
    file.flush().ok()?;

    let mut reader = BufReader::new(file);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    serde_json::from_str::<LocalIpcResponse>(line.trim()).ok()
}

#[cfg(target_os = "linux")]
fn linux_socket_path() -> Option<std::path::PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(std::path::PathBuf::from(runtime).join("graphite-v01.sock"))
}

fn focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn execute_command(app: &AppHandle, req: LocalIpcRequest) -> LocalIpcResponse {
    let state = app.state::<AppState>();
    let req_id = req.request_id.clone();

    let result: Result<serde_json::Value, AppError> = (|| match req.command {
        LocalIpcCommand::Status => {
            let persistence = state.storage.persistence_status()?;
            Ok(serde_json::json!({
                "running": true,
                "version": app.package_info().version.to_string(),
                "database": persistence.database,
            }))
        }
        LocalIpcCommand::Diagnostics => {
            let package = app.package_info();
            let runtime = diagnostics::collect_runtime_diagnostics(
                &state.diagnostics,
                &AppMetadata {
                    name: package.name.clone(),
                    version: package.version.to_string(),
                    tauri_version: tauri::VERSION.to_string(),
                },
            )?;
            let persistence = state.storage.persistence_status()?;
            Ok(serde_json::json!({
                "runtime": runtime,
                "persistence": persistence,
                "shortcutWarning": state.shortcut_warning(),
            }))
        }
        LocalIpcCommand::OpenDocument { path } => {
            let doc = documents::read_text_document(&path)?;
            let _ = documents::record_recent_document(&state.storage.db, &doc.path, &doc.title);
            focus_main_window(app);
            let _ = app.emit("graphite://open-document", &doc.path);
            Ok(serde_json::json!({ "opened": doc.path, "title": doc.title }))
        }
        LocalIpcCommand::ViewDocument { path } => {
            let doc = documents::read_text_document(&path)?;
            let record = commands::documents::open_standalone_viewer_from_service(
                app, &state, &doc.path, None,
            )?;
            Ok(serde_json::json!(record))
        }
        LocalIpcCommand::NoteCreate {
            title,
            text,
            project_id,
        } => {
            let note = notes::create_note(
                &state.storage.db,
                CreateNoteInput {
                    title,
                    content: Some(text),
                    project_id,
                    ..Default::default()
                },
            )?;
            commands::notes::spawn_sticky_note_window_internal(app, &state.storage.db, &note)?;
            Ok(serde_json::json!(note))
        }
        LocalIpcCommand::ProjectList => {
            let list = projects::list_projects(&state.storage.db)?;
            Ok(serde_json::json!(list))
        }
        LocalIpcCommand::ProjectOpen { project_id } => {
            let proj = projects::get_project(&state.storage.db, &project_id)?;
            focus_main_window(app);
            let _ = app.emit("graphite://open-project", &proj.id);
            Ok(serde_json::json!(proj))
        }
    })();

    match result {
        Ok(data) => LocalIpcResponse::success(req_id, data),
        Err(err) => LocalIpcResponse::error(req_id, err.code(), err.message()),
    }
}

/// Starts the Windows named-pipe local IPC server inside Tauri's async runtime.
pub fn start_local_ipc_server(app: AppHandle) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{FileTypeExt, PermissionsExt};
        use tokio::io::{
            AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as TokioBufReader,
        };
        use tokio::net::UnixListener;

        tauri::async_runtime::spawn(async move {
            let Some(path) = linux_socket_path() else {
                log::warn!("XDG_RUNTIME_DIR is not set; local IPC is unavailable");
                return;
            };
            let listener = match UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                    // Only remove a stale socket, never an arbitrary file or a live listener.
                    let stale = std::fs::symlink_metadata(&path)
                        .is_ok_and(|meta| meta.file_type().is_socket())
                        && matches!(std::os::unix::net::UnixStream::connect(&path), Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused);
                    if !stale || std::fs::remove_file(&path).is_err() {
                        log::warn!("Local IPC socket is already in use: {}", path.display());
                        return;
                    }
                    match UnixListener::bind(&path) {
                        Ok(listener) => listener,
                        Err(err) => {
                            log::warn!("Failed to bind local IPC socket: {err}");
                            return;
                        }
                    }
                }
                Err(err) => {
                    log::warn!("Failed to bind local IPC socket: {err}");
                    return;
                }
            };
            if let Err(err) =
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            {
                log::warn!("Failed to secure local IPC socket: {err}");
                let _ = std::fs::remove_file(&path);
                return;
            }
            loop {
                let (client, _) = match listener.accept().await {
                    Ok(client) => client,
                    Err(err) => {
                        log::warn!("Local IPC accept failed: {err}");
                        break;
                    }
                };
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let (read, mut write) = client.into_split();
                    let mut reader =
                        TokioBufReader::new(read.take((MAX_PIPE_FRAME_BYTES + 1) as u64));
                    let mut line = String::new();
                    let response = match tokio::time::timeout(
                        Duration::from_secs(5),
                        reader.read_line(&mut line),
                    )
                    .await
                    {
                        Ok(Ok(0)) => return,
                        Ok(Ok(_)) => match parse_and_validate_request(&line) {
                            Ok(req) => execute_command(&app, req),
                            Err(err) => LocalIpcResponse::error(
                                "invalid".to_string(),
                                err.code(),
                                err.message(),
                            ),
                        },
                        Ok(Err(err)) => LocalIpcResponse::error(
                            "io_error".to_string(),
                            "IPC_READ_ERROR",
                            err.to_string(),
                        ),
                        Err(_) => LocalIpcResponse::error(
                            "timeout".to_string(),
                            "IPC_TIMEOUT",
                            "Local IPC request timed out after 5 seconds",
                        ),
                    };
                    if let Ok(json) = serde_json::to_string(&response) {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(5),
                            write.write_all(format!("{json}\n").as_bytes()),
                        )
                        .await;
                    }
                });
            }
        });
    }
    #[cfg(target_os = "windows")]
    {
        use tokio::io::{
            AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as TokioBufReader,
        };
        use tokio::net::windows::named_pipe::ServerOptions;

        let pipe_name = pipe_name_for_current_user();
        tauri::async_runtime::spawn(async move {
            let mut server = match ServerOptions::new()
                .first_pipe_instance(true)
                .create(&pipe_name)
            {
                Ok(s) => s,
                Err(err) => {
                    log::warn!("Failed to bind local IPC pipe '{pipe_name}': {err}");
                    return;
                }
            };

            loop {
                if let Err(err) = server.connect().await {
                    log::warn!("Local IPC pipe accept error: {err}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }

                let client = server;
                server = match ServerOptions::new().create(&pipe_name) {
                    Ok(next) => next,
                    Err(err) => {
                        log::error!("Failed to recreate named pipe instance: {err}");
                        break;
                    }
                };

                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let (read_half, mut write_half) = tokio::io::split(client);
                    let mut reader =
                        TokioBufReader::new(read_half.take((MAX_PIPE_FRAME_BYTES + 1) as u64));
                    let mut line = String::new();

                    let read_res =
                        tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
                            .await;

                    let response = match read_res {
                        Ok(Ok(0)) => return,
                        Ok(Ok(_)) => match parse_and_validate_request(&line) {
                            Ok(req) => execute_command(&app_handle, req),
                            Err(err) => LocalIpcResponse::error(
                                "invalid".to_string(),
                                err.code(),
                                err.message(),
                            ),
                        },
                        Ok(Err(err)) => LocalIpcResponse::error(
                            "io_error".to_string(),
                            "IPC_READ_ERROR",
                            err.to_string(),
                        ),
                        Err(_) => LocalIpcResponse::error(
                            "timeout".to_string(),
                            "IPC_TIMEOUT",
                            "Local IPC request timed out after 5 seconds",
                        ),
                    };

                    if let Ok(json) = serde_json::to_string(&response) {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(5),
                            write_half.write_all(format!("{json}\n").as_bytes()),
                        )
                        .await;
                        let _ = write_half.flush().await;
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_request_version_and_frame_size() {
        let valid = r#"{"schema_version":1,"request_id":"req_1","command":{"action":"status"}}"#;
        let parsed = parse_and_validate_request(valid).expect("valid request");
        assert_eq!(parsed.request_id, "req_1");

        let bad_ver = r#"{"schema_version":99,"request_id":"req_1","command":{"action":"status"}}"#;
        assert_eq!(
            parse_and_validate_request(bad_ver).unwrap_err().code(),
            "UNSUPPORTED_IPC_VERSION"
        );

        let oversized = "x".repeat(MAX_PIPE_FRAME_BYTES + 1);
        assert_eq!(
            parse_and_validate_request(&oversized).unwrap_err().code(),
            "REQUEST_TOO_LARGE"
        );
    }

    #[test]
    fn rejects_empty_request_id_and_unknown_actions() {
        let empty_id = r#"{"schema_version":1,"request_id":"   ","command":{"action":"status"}}"#;
        assert!(parse_and_validate_request(empty_id).is_err());

        let unknown = r#"{"schema_version":1,"request_id":"req_2","command":{"action":"send_to_inbox","path":"a.md"}}"#;
        assert!(parse_and_validate_request(unknown).is_err());
    }
}
