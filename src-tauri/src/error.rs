use std::fmt;

use serde::{Deserialize, Serialize};

/// High-level category for errors crossing the IPC boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// Expected domain, validation, or user-recoverable error.
    Application,
    /// Unexpected runtime, OS, I/O, or integration failure.
    Infrastructure,
}

/// Structured backend error independent of Tauri transport types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    Application { code: &'static str, message: String },
    Infrastructure { code: &'static str, message: String },
}

impl AppError {
    /// Creates an application-level validation error.
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Application {
            code: "INVALID_INPUT",
            message: message.into(),
        }
    }

    /// Creates an infrastructure-level internal error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Infrastructure {
            code: "INTERNAL_ERROR",
            message: message.into(),
        }
    }

    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Application { .. } => ErrorKind::Application,
            Self::Infrastructure { .. } => ErrorKind::Infrastructure,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Application { code, .. } | Self::Infrastructure { code, .. } => code,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Application { message, .. } | Self::Infrastructure { message, .. } => message,
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code(), self.message())
    }
}

impl std::error::Error for AppError {}

/// Predictable, serializable error payload returned across the Tauri IPC boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub kind: ErrorKind,
    pub code: String,
    pub message: String,
}

impl From<AppError> for IpcError {
    fn from(err: AppError) -> Self {
        Self {
            kind: err.kind(),
            code: err.code().to_string(),
            message: err.message().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_application_error_to_ipc_error() {
        let app_err = AppError::validation("field cannot be empty");
        let ipc_err = IpcError::from(app_err);

        assert_eq!(ipc_err.kind, ErrorKind::Application);
        assert_eq!(ipc_err.code, "INVALID_INPUT");
        assert_eq!(ipc_err.message, "field cannot be empty");
    }

    #[test]
    fn serializes_ipc_error_as_structured_json() {
        let ipc_err = IpcError::from(AppError::internal("runtime unavailable"));
        let json = serde_json::to_value(&ipc_err).expect("IpcError should serialize");

        assert_eq!(json["kind"], "infrastructure");
        assert_eq!(json["code"], "INTERNAL_ERROR");
        assert_eq!(json["message"], "runtime unavailable");
    }
}
