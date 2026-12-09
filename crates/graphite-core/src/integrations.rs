use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::AppError;

/// Validates a web URL (`http://` or `https://`) without control characters or whitespace.
pub fn validate_http_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
        || !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
    {
        return Err(AppError::validation(
            "URL must be a valid http:// or https:// address without whitespace",
        ));
    }
    Ok(trimmed.to_string())
}

/// Validates an optional configured editor executable path.
pub fn validate_editor_executable(raw: &str) -> Result<PathBuf, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(AppError::validation(
            "editor executable path cannot be empty",
        ));
    }

    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        if !path.is_file() {
            return Err(AppError::Application {
                code: "EDITOR_NOT_FOUND",
                message: format!("configured editor '{}' does not exist", path.display()),
            });
        }
        return Ok(path);
    }

    // Allow bare known editor executable names without shell interpolation.
    let allowed_names = ["code", "code.cmd", "code.exe", "notepad.exe", "cursor.exe"];
    if allowed_names
        .iter()
        .any(|name| name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(path);
    }

    Err(AppError::Application {
        code: "UNSUPPORTED_EDITOR_PATH",
        message: "editor path must be an existing executable file or recognized editor command"
            .to_string(),
    })
}

pub fn open_directory_in_terminal(dir_raw: &str) -> Result<(), AppError> {
    let canonical =
        std::fs::canonicalize(Path::new(dir_raw.trim())).map_err(|err| AppError::Application {
            code: "DIRECTORY_NOT_FOUND",
            message: format!("directory '{}' does not exist: {err}", dir_raw.trim()),
        })?;
    if !canonical.is_dir() {
        return Err(AppError::validation("target path must be a directory"));
    }

    #[cfg(target_os = "windows")]
    {
        if Command::new("wt.exe")
            .arg("-d")
            .arg(&canonical)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }

        Command::new("powershell.exe")
            .arg("-NoExit")
            .current_dir(&canonical)
            .spawn()
            .map_err(|err| AppError::internal(format!("failed to launch terminal: {err}")))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("gnome-terminal")
            .current_dir(&canonical)
            .spawn()
            .map_err(|err| AppError::internal(format!("failed to launch terminal: {err}")))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: "terminal integration is only supported on Windows in this release"
                .to_string(),
        })
    }
}

pub fn open_directory_in_editor(
    dir_raw: &str,
    configured_editor: Option<&str>,
) -> Result<(), AppError> {
    let canonical =
        std::fs::canonicalize(Path::new(dir_raw.trim())).map_err(|err| AppError::Application {
            code: "DIRECTORY_NOT_FOUND",
            message: format!("directory '{}' does not exist: {err}", dir_raw.trim()),
        })?;
    if !canonical.is_dir() {
        return Err(AppError::validation("target path must be a directory"));
    }

    let editor = match configured_editor {
        Some(raw) if !raw.trim().is_empty() => validate_editor_executable(raw)?,
        _ => PathBuf::from(if cfg!(target_os = "windows") {
            "code.cmd"
        } else {
            "code"
        }),
    };

    Command::new(&editor)
        .arg(&canonical)
        .spawn()
        .map_err(|err| AppError::Application {
            code: "EDITOR_LAUNCH_FAILED",
            message: format!(
                "failed to launch editor '{}': {err}. Configure preferred editor in Settings.",
                editor.display()
            ),
        })?;
    Ok(())
}

pub fn open_url_in_browser(raw_url: &str) -> Result<(), AppError> {
    let validated = validate_http_url(raw_url)?;

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&validated)
            .spawn()
            .map_err(|err| AppError::internal(format!("failed to open URL: {err}")))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&validated)
            .spawn()
            .map_err(|err| AppError::internal(format!("failed to open URL: {err}")))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = validated;
        Err(AppError::Application {
            code: "UNSUPPORTED_PLATFORM",
            message: "URL launch is only supported on Windows in this release".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_http_urls_and_editor_paths() {
        assert_eq!(
            validate_http_url("  https://github.com/org/repo  ").as_deref(),
            Ok("https://github.com/org/repo")
        );
        assert!(validate_http_url("javascript:alert(1)").is_err());
        assert!(validate_http_url("https://example.com/a b").is_err());

        assert!(validate_editor_executable("code.cmd").is_ok());
        assert!(validate_editor_executable("unknown_evil_cmd && calc").is_err());
    }
}
