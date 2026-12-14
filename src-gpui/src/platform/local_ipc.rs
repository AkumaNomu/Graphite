use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use graphite_core::diagnostics::{AppMetadata, collect_runtime_diagnostics};
#[cfg(target_os = "linux")]
use graphite_core::local_protocol::linux_socket_path;
use graphite_core::local_protocol::{
    LOCAL_IPC_SCHEMA_VERSION, LocalIpcCommand, LocalIpcResponse, parse_and_validate_request,
};
#[cfg(windows)]
use graphite_core::local_protocol::{MAX_PIPE_FRAME_BYTES, pipe_name_for_current_user};
use graphite_core::state::AppState;
use graphite_core::{notes, projects};

/// UI-thread action dispatched by the local IPC server and awaited for completion.
#[derive(Debug)]
pub enum UiIpcAction {
    FocusMain,
    OpenDocument(String),
    ViewDocument(String),
    OpenNote(String),
    OpenProject(String),
}

pub struct UiIpcEnvelope {
    pub action: UiIpcAction,
    pub reply: mpsc::SyncSender<Result<serde_json::Value, (String, String)>>,
}

pub struct LocalIpcServer {
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LocalIpcServer {
    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Wake up any blocking ConnectNamedPipe by briefly connecting as client.
        #[cfg(windows)]
        {
            let pipe = pipe_name_for_current_user();
            let _ = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&pipe);
        }
        #[cfg(target_os = "linux")]
        if let Some(sock) = linux_socket_path() {
            let _ = std::os::unix::net::UnixStream::connect(&sock);
            let _ = std::fs::remove_file(&sock);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LocalIpcServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Binds the per-user Windows named pipe (`\\.\pipe\graphite-v01-<user>`) synchronously
/// before admitting secondary processes, then serves v1 requests on a background thread.
#[cfg(windows)]
pub fn start_local_ipc_server(
    state: Arc<AppState>,
    ui_tx: mpsc::Sender<UiIpcEnvelope>,
    wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> Result<LocalIpcServer, String> {
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    let pipe_name = pipe_name_for_current_user();
    let pipe_wide = HSTRING::from(&pipe_name);
    let first_handle = unsafe {
        CreateNamedPipeW(
            &pipe_wide,
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            8,
            MAX_PIPE_FRAME_BYTES as u32,
            MAX_PIPE_FRAME_BYTES as u32,
            0,
            None,
        )
    };
    if first_handle == INVALID_HANDLE_VALUE {
        return Err(format!("failed to bind named pipe '{pipe_name}'"));
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = Arc::clone(&shutdown);
    let raw_first = first_handle.0 as usize;

    let thread = thread::spawn(move || {
        let mut current_handle = HANDLE(raw_first as *mut std::ffi::c_void);
        loop {
            if shutdown_clone.load(Ordering::SeqCst) {
                unsafe {
                    let _ = windows::Win32::Foundation::CloseHandle(current_handle);
                }
                break;
            }

            let connected = unsafe { ConnectNamedPipe(current_handle, None) };
            let is_connected = connected.is_ok()
                || unsafe { windows::Win32::Foundation::GetLastError() } == ERROR_PIPE_CONNECTED;

            if shutdown_clone.load(Ordering::SeqCst) {
                unsafe {
                    let _ = DisconnectNamedPipe(current_handle);
                    let _ = windows::Win32::Foundation::CloseHandle(current_handle);
                }
                break;
            }

            if is_connected {
                handle_pipe_client(current_handle, &state, &ui_tx, &*wake_ui);
                unsafe {
                    let _ = DisconnectNamedPipe(current_handle);
                }
            }

            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(current_handle);
            }

            if shutdown_clone.load(Ordering::SeqCst) {
                break;
            }

            current_handle = unsafe {
                CreateNamedPipeW(
                    &pipe_wide,
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    8,
                    MAX_PIPE_FRAME_BYTES as u32,
                    MAX_PIPE_FRAME_BYTES as u32,
                    0,
                    None,
                )
            };
            if current_handle == INVALID_HANDLE_VALUE {
                break;
            }
        }
    });

    Ok(LocalIpcServer {
        shutdown,
        thread: Some(thread),
    })
}

#[cfg(windows)]
fn handle_pipe_client(
    handle: windows::Win32::Foundation::HANDLE,
    state: &Arc<AppState>,
    ui_tx: &mpsc::Sender<UiIpcEnvelope>,
    wake_ui: &(dyn Fn() + Send + Sync),
) {
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::DuplicateHandle;
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut dup = windows::Win32::Foundation::HANDLE::default();
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &mut dup,
            0,
            false,
            windows::Win32::Foundation::DUPLICATE_SAME_ACCESS,
        )
    };
    if ok.is_err() {
        return;
    }

    let mut file = unsafe { File::from_raw_handle(dup.0) };
    let mut reader = BufReader::new(match file.try_clone() {
        Ok(f) => f,
        Err(_) => return,
    });

    let mut raw_line = String::new();
    if reader.read_line(&mut raw_line).is_err() {
        return;
    }

    let response = match parse_and_validate_request(raw_line.trim()) {
        Ok(req) => execute_ipc_command(&req.request_id, req.command, state, ui_tx, wake_ui),
        Err(err) => LocalIpcResponse {
            schema_version: LOCAL_IPC_SCHEMA_VERSION,
            request_id: "unknown".to_string(),
            ok: false,
            code: Some(err.code().to_string()),
            message: Some(err.to_string()),
            data: None,
        },
    };

    if let Ok(mut json) = serde_json::to_string(&response) {
        json.push('\n');
        let _ = file.write_all(json.as_bytes());
        let _ = file.flush();
    }
}

fn dispatch_to_ui(
    action: UiIpcAction,
    ui_tx: &mpsc::Sender<UiIpcEnvelope>,
    wake_ui: &(dyn Fn() + Send + Sync),
) -> Result<serde_json::Value, (String, String)> {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    ui_tx
        .send(UiIpcEnvelope {
            action,
            reply: reply_tx,
        })
        .map_err(|_| {
            (
                "UI_UNAVAILABLE".to_string(),
                "Graffiti UI thread is unavailable".to_string(),
            )
        })?;
    wake_ui();
    reply_rx.recv().map_err(|_| {
        (
            "UI_TIMEOUT".to_string(),
            "Graffiti UI did not acknowledge the IPC action".to_string(),
        )
    })?
}

fn execute_ipc_command(
    request_id: &str,
    command: LocalIpcCommand,
    state: &Arc<AppState>,
    ui_tx: &mpsc::Sender<UiIpcEnvelope>,
    wake_ui: &(dyn Fn() + Send + Sync),
) -> LocalIpcResponse {
    let ok_resp = |data: serde_json::Value| LocalIpcResponse {
        schema_version: LOCAL_IPC_SCHEMA_VERSION,
        request_id: request_id.to_string(),
        ok: true,
        code: None,
        message: None,
        data: Some(data),
    };
    let err_resp = |code: &str, message: String| LocalIpcResponse {
        schema_version: LOCAL_IPC_SCHEMA_VERSION,
        request_id: request_id.to_string(),
        ok: false,
        code: Some(code.to_string()),
        message: Some(message),
        data: None,
    };

    let endpoint_label = {
        #[cfg(windows)]
        {
            pipe_name_for_current_user()
        }
        #[cfg(target_os = "linux")]
        {
            linux_socket_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "unix-socket-unavailable".to_string())
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            "local-ipc".to_string()
        }
    };

    match command {
        LocalIpcCommand::Status => ok_resp(serde_json::json!({
            "running": true,
            "runtime": "gpui",
            "pipeName": endpoint_label,
            "pid": std::process::id(),
        })),
        LocalIpcCommand::Diagnostics => {
            let persistence = state.storage.persistence_status().ok();
            let diag = collect_runtime_diagnostics(
                &state.diagnostics,
                &AppMetadata {
                    name: "Graffiti".to_string(),
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    tauri_version: "not applicable".to_string(),
                },
            );
            match diag {
                Ok(d) => ok_resp(serde_json::json!({
                    "runtime": d,
                    "persistence": persistence,
                    "shortcutWarning": state.shortcut_warning(),
                })),
                Err(e) => err_resp(e.code(), e.to_string()),
            }
        }
        LocalIpcCommand::OpenDocument { path } => {
            match dispatch_to_ui(UiIpcAction::OpenDocument(path), ui_tx, wake_ui) {
                Ok(data) => ok_resp(data),
                Err((code, msg)) => err_resp(&code, msg),
            }
        }
        LocalIpcCommand::ViewDocument { path } => {
            match dispatch_to_ui(UiIpcAction::ViewDocument(path), ui_tx, wake_ui) {
                Ok(data) => ok_resp(data),
                Err((code, msg)) => err_resp(&code, msg),
            }
        }
        LocalIpcCommand::NoteCreate {
            title,
            text,
            project_id,
        } => {
            match notes::create_note(
                &state.storage.db,
                notes::CreateNoteInput {
                    title,
                    content: Some(text),
                    color: None,
                    project_id,
                    always_on_top: None,
                },
            ) {
                Ok(note) => {
                    let _ = dispatch_to_ui(UiIpcAction::OpenNote(note.id.clone()), ui_tx, wake_ui);
                    ok_resp(serde_json::json!(note))
                }
                Err(e) => err_resp(e.code(), e.to_string()),
            }
        }
        LocalIpcCommand::ProjectList => match projects::list_projects(&state.storage.db) {
            Ok(list) => ok_resp(serde_json::json!(list)),
            Err(e) => err_resp(e.code(), e.to_string()),
        },
        LocalIpcCommand::ProjectOpen { project_id } => {
            match projects::get_project(&state.storage.db, &project_id) {
                Ok(proj) => {
                    let _ =
                        dispatch_to_ui(UiIpcAction::OpenProject(proj.id.clone()), ui_tx, wake_ui);
                    ok_resp(serde_json::json!(proj))
                }
                Err(e) => err_resp(e.code(), e.to_string()),
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn start_local_ipc_server(
    state: Arc<AppState>,
    ui_tx: mpsc::Sender<UiIpcEnvelope>,
    wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> Result<LocalIpcServer, String> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::os::unix::net::UnixListener;

    let Some(path) = linux_socket_path() else {
        return Err("XDG_RUNTIME_DIR is not set; Linux local IPC disabled".to_string());
    };

    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            let stale = std::fs::symlink_metadata(&path)
                .is_ok_and(|meta| meta.file_type().is_socket())
                && matches!(
                    std::os::unix::net::UnixStream::connect(&path),
                    Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused
                );
            if !stale || std::fs::remove_file(&path).is_err() {
                return Err(format!(
                    "Linux IPC socket already in use: {}",
                    path.display()
                ));
            }
            UnixListener::bind(&path)
                .map_err(|e| format!("failed to bind Linux IPC socket: {e}"))?
        }
        Err(err) => return Err(format!("failed to bind Linux IPC socket: {err}")),
    };

    if let Err(err) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("failed to secure Linux IPC socket: {err}"));
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = Arc::clone(&shutdown);
    let path_for_cleanup = path.clone();

    let thread = thread::spawn(move || {
        for stream in listener.incoming() {
            if shutdown_clone.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => continue,
            });
            let mut raw_line = String::new();
            if reader.read_line(&mut raw_line).is_err() {
                continue;
            }
            let response = match parse_and_validate_request(raw_line.trim()) {
                Ok(req) => {
                    execute_ipc_command(&req.request_id, req.command, &state, &ui_tx, &*wake_ui)
                }
                Err(err) => LocalIpcResponse {
                    schema_version: LOCAL_IPC_SCHEMA_VERSION,
                    request_id: "unknown".to_string(),
                    ok: false,
                    code: Some(err.code().to_string()),
                    message: Some(err.to_string()),
                    data: None,
                },
            };
            if let Ok(mut json) = serde_json::to_string(&response) {
                json.push('\n');
                let _ = stream.write_all(json.as_bytes());
                let _ = stream.flush();
            }
        }
        let _ = std::fs::remove_file(&path_for_cleanup);
    });

    Ok(LocalIpcServer {
        shutdown,
        thread: Some(thread),
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn start_local_ipc_server(
    _state: Arc<AppState>,
    _ui_tx: mpsc::Sender<UiIpcEnvelope>,
    _wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> Result<LocalIpcServer, String> {
    Ok(LocalIpcServer {
        shutdown: Arc::new(AtomicBool::new(false)),
        thread: None,
    })
}
