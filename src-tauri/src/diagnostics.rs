use std::time::Instant;

use serde::Serialize;

use crate::error::AppError;

/// Application state owned by the diagnostics module.
#[derive(Debug)]
pub struct DiagnosticsState {
    started_at: Instant,
}

impl Default for DiagnosticsState {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
        }
    }
}

/// Runtime metadata provided by the desktop host layer.
#[derive(Debug, Clone)]
pub struct AppMetadata {
    pub name: String,
    pub version: String,
    pub tauri_version: String,
}

/// Minimal diagnostic payload verifying end-to-end Svelte <-> Rust communication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDiagnostics {
    pub app_name: String,
    pub app_version: String,
    pub os: &'static str,
    pub arch: &'static str,
    pub os_family: &'static str,
    pub tauri_version: String,
    pub build_mode: &'static str,
    pub uptime_ms: u64,
}

/// Validates host metadata and produces runtime diagnostics without Tauri coupling.
pub fn collect_runtime_diagnostics(
    state: &DiagnosticsState,
    metadata: &AppMetadata,
) -> Result<RuntimeDiagnostics, AppError> {
    let app_name = metadata.name.trim();
    if app_name.is_empty() {
        return Err(AppError::validation("application name cannot be empty"));
    }

    let app_version = metadata.version.trim();
    if app_version.is_empty() {
        return Err(AppError::validation("application version cannot be empty"));
    }

    let tauri_version = metadata.tauri_version.trim();
    if tauri_version.is_empty() {
        return Err(AppError::validation("tauri version cannot be empty"));
    }

    let uptime_ms = u64::try_from(state.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);

    Ok(RuntimeDiagnostics {
        app_name: app_name.to_string(),
        app_version: app_version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        os_family: std::env::consts::FAMILY,
        tauri_version: tauri_version.to_string(),
        build_mode: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        uptime_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_valid_runtime_diagnostics() {
        let state = DiagnosticsState::default();
        let meta = AppMetadata {
            name: "Graphite".to_string(),
            version: "0.1.0".to_string(),
            tauri_version: "2.0.0".to_string(),
        };

        let result = collect_runtime_diagnostics(&state, &meta)
            .expect("valid metadata should produce diagnostics");

        assert_eq!(result.app_name, "Graphite");
        assert_eq!(result.app_version, "0.1.0");
        assert_eq!(result.tauri_version, "2.0.0");
        assert_eq!(result.os, std::env::consts::OS);
        assert_eq!(result.arch, std::env::consts::ARCH);
    }

    #[test]
    fn rejects_empty_app_name() {
        let state = DiagnosticsState::default();
        let meta = AppMetadata {
            name: "   ".to_string(),
            version: "0.1.0".to_string(),
            tauri_version: "2.0.0".to_string(),
        };

        let err = collect_runtime_diagnostics(&state, &meta)
            .expect_err("blank app name should fail validation");

        assert_eq!(err.code(), "INVALID_INPUT");
    }
}
