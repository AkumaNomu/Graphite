use std::path::Path;
use std::process::Command;

use graphite_core::error::AppError;
use graphite_core::integrations::validate_http_url;

/// Opens a directory in the OS file manager (`explorer.exe` on Windows, `xdg-open` on Linux).
pub fn open_directory(path: &Path) -> Result<(), AppError> {
    if !path.is_dir() {
        return Err(AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!("directory '{}' does not exist", path.display()),
        });
    }
    #[cfg(windows)]
    let cmd_res = Command::new("explorer.exe").arg(path).spawn();
    #[cfg(not(windows))]
    let cmd_res = Command::new("xdg-open").arg(path).spawn();

    cmd_res.map_err(|err| AppError::Infrastructure {
        code: "EXPLORER_LAUNCH_FAILED",
        message: format!("failed to open directory '{}': {err}", path.display()),
    })?;
    Ok(())
}

/// Reveals a specific file in the OS file manager.
pub fn reveal_file(path: &Path) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        let arg = format!("/select,{}", path.display());
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map_err(|err| AppError::Infrastructure {
                code: "EXPLORER_LAUNCH_FAILED",
                message: format!("failed to reveal '{}': {err}", path.display()),
            })?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let dir = path.parent().unwrap_or(path);
        open_directory(dir)
    }
}

/// Opens a file with the user's configured external editor or the OS default handler.
pub fn open_file_externally(path: &Path, preferred_editor: Option<&str>) -> Result<(), AppError> {
    if let Some(editor) = preferred_editor.map(str::trim).filter(|s| !s.is_empty()) {
        Command::new(editor)
            .arg(path)
            .spawn()
            .map_err(|err| AppError::Infrastructure {
                code: "EXTERNAL_OPEN_FAILED",
                message: format!("failed to launch external editor '{editor}': {err}"),
            })?;
        return Ok(());
    }

    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::HSTRING;

        let op = HSTRING::from("open");
        let file = HSTRING::from(path.as_os_str());
        let res = unsafe { ShellExecuteW(None, &op, &file, None, None, SW_SHOWNORMAL) };
        if (res.0 as isize) <= 32 {
            return Err(AppError::Infrastructure {
                code: "EXTERNAL_OPEN_FAILED",
                message: format!("Windows could not open '{}'", path.display()),
            });
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|err| AppError::Infrastructure {
                code: "EXTERNAL_OPEN_FAILED",
                message: format!("xdg-open failed for '{}': {err}", path.display()),
            })?;
        Ok(())
    }
}

/// Opens an `http://` or `https://` URL through the OS handler after link-policy validation.
pub fn open_external_url(raw_url: &str) -> Result<(), AppError> {
    let validated = validate_http_url(raw_url)?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::HSTRING;

        let op = HSTRING::from("open");
        let target = HSTRING::from(validated.as_str());
        let res = unsafe { ShellExecuteW(None, &op, &target, None, None, SW_SHOWNORMAL) };
        if (res.0 as isize) <= 32 {
            return Err(AppError::Infrastructure {
                code: "EXTERNAL_URL_FAILED",
                message: format!("Windows could not open '{validated}'"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(&validated)
            .spawn()
            .map_err(|err| AppError::Infrastructure {
                code: "EXTERNAL_URL_FAILED",
                message: format!("xdg-open failed for '{validated}': {err}"),
            })?;
        Ok(())
    }
}
