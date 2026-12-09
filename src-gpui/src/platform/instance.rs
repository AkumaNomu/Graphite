use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "linux")]
use graphite_core::local_protocol::linux_socket_path;
#[cfg(windows)]
use graphite_core::local_protocol::pipe_name_for_current_user;
use graphite_core::local_protocol::{
    LOCAL_IPC_SCHEMA_VERSION, LocalIpcCommand, LocalIpcRequest, LocalIpcResponse,
};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::core::HSTRING;

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: HANDLE,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

pub enum InstanceAcquisition {
    Primary(SingleInstanceGuard),
    SecondaryForwarded,
}

/// Acquires the per-user Windows single-instance mutex before initializing storage.
/// If another Graphite instance (GPUI or Tauri bridge) already owns the mutex or
/// answers on the per-user named pipe, forwards any CLI open paths and exits cleanly.
pub fn acquire_or_forward(args: &[OsString]) -> Result<InstanceAcquisition, String> {
    let open_paths = extract_open_paths(args);

    #[cfg(windows)]
    {
        let username: String = std::env::var("USERNAME")
            .unwrap_or_else(|_| "user".to_string())
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let mutex_name = HSTRING::from(format!("Local\\GraphiteSingleInstance-{username}"));
        let handle = unsafe { CreateMutexW(None, false, &mutex_name) }
            .map_err(|err| format!("failed to create single-instance mutex: {err}"))?;
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

        if already_exists {
            unsafe {
                let _ = CloseHandle(handle);
            }
            forward_to_running_instance(&open_paths);
            return Ok(InstanceAcquisition::SecondaryForwarded);
        }

        // Probe the existing Tauri v1 named pipe in case a pre-bridge Tauri instance is running.
        if probe_pipe_alive() {
            unsafe {
                let _ = CloseHandle(handle);
            }
            forward_to_running_instance(&open_paths);
            return Ok(InstanceAcquisition::SecondaryForwarded);
        }

        Ok(InstanceAcquisition::Primary(SingleInstanceGuard { handle }))
    }

    #[cfg(not(windows))]
    {
        if probe_pipe_alive() {
            forward_to_running_instance(&open_paths);
            return Ok(InstanceAcquisition::SecondaryForwarded);
        }
        Ok(InstanceAcquisition::Primary(SingleInstanceGuard {}))
    }
}

pub fn extract_open_paths(args: &[OsString]) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for raw in args.iter().skip(1) {
        let s = raw.to_string_lossy();
        if s.starts_with('-') {
            continue;
        }
        let path = PathBuf::from(raw);
        if path.exists() {
            paths.push(path);
        }
    }
    paths
}

fn next_request_id() -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("gpui-fwd-{ts}")
}

fn probe_pipe_alive() -> bool {
    let req = LocalIpcRequest {
        schema_version: LOCAL_IPC_SCHEMA_VERSION,
        request_id: next_request_id(),
        command: LocalIpcCommand::Status,
    };
    send_pipe_request(&req).is_some_and(|resp| resp.ok)
}

fn forward_to_running_instance(paths: &[PathBuf]) {
    if paths.is_empty() {
        let _ = send_pipe_request(&LocalIpcRequest {
            schema_version: LOCAL_IPC_SCHEMA_VERSION,
            request_id: next_request_id(),
            command: LocalIpcCommand::Status,
        });
        return;
    }

    for path in paths {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        let _ = send_pipe_request(&LocalIpcRequest {
            schema_version: LOCAL_IPC_SCHEMA_VERSION,
            request_id: next_request_id(),
            command: LocalIpcCommand::OpenDocument {
                path: abs.display().to_string(),
            },
        });
    }
}

pub fn send_pipe_request(req: &LocalIpcRequest) -> Option<LocalIpcResponse> {
    #[cfg(windows)]
    {
        let pipe = pipe_name_for_current_user();
        let mut file = OpenOptions::new().read(true).write(true).open(&pipe).ok()?;
        let mut payload = serde_json::to_string(req).ok()?;
        payload.push('\n');
        file.write_all(payload.as_bytes()).ok()?;
        file.flush().ok()?;

        let mut reader = BufReader::new(file);
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).ok()?;
        if bytes == 0 {
            return None;
        }
        serde_json::from_str::<LocalIpcResponse>(line.trim()).ok()
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::net::UnixStream;
        use std::time::Duration;

        let sock = linux_socket_path()?;
        let mut stream = UnixStream::connect(&sock).ok()?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let mut payload = serde_json::to_string(req).ok()?;
        payload.push('\n');
        stream.write_all(payload.as_bytes()).ok()?;
        stream.flush().ok()?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).ok()?;
        if bytes == 0 {
            return None;
        }
        serde_json::from_str::<LocalIpcResponse>(line.trim()).ok()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = req;
        None
    }
}
