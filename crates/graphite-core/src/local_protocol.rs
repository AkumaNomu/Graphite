use serde::{Deserialize, Serialize};

use crate::error::AppError;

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

/// Computes the per-user Linux Unix domain socket path in `XDG_RUNTIME_DIR`.
#[cfg(target_os = "linux")]
pub fn linux_socket_path() -> Option<std::path::PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(std::path::PathBuf::from(runtime).join("graphite-v01.sock"))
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

