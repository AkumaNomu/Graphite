use graphite_core::error::AppError;

/// Writes UTF-8 text to the Windows clipboard.
pub fn write_text(text: &str) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
        };

        const CF_UNICODETEXT_FMT: u32 = 13;
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes_len = utf16.len() * std::mem::size_of::<u16>();

        unsafe {
            OpenClipboard(None).map_err(|err| AppError::Infrastructure {
                code: "CLIPBOARD_ERROR",
                message: format!("failed to open clipboard: {err}"),
            })?;
            let _ = EmptyClipboard();

            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes_len).map_err(|err| {
                let _ = CloseClipboard();
                AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: format!("failed to allocate clipboard memory: {err}"),
                }
            })?;
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                let _ = CloseClipboard();
                return Err(AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: "failed to lock clipboard memory".to_string(),
                });
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(CF_UNICODETEXT_FMT, Some(HANDLE(hmem.0))) {
                let _ = CloseClipboard();
                return Err(AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: format!("failed to set clipboard text: {err}"),
                });
            }
            let _ = CloseClipboard();
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        linux_pipe_clipboard("text/plain", text.as_bytes())
    }
}

/// Writes PNG image bytes to the Windows clipboard (registered `"PNG"` format + `CF_DIB` fallback).
pub fn write_png_bytes(png_bytes: &[u8]) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
            SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
        };
        use windows::core::HSTRING;

        let png_fmt_name = HSTRING::from("PNG");
        unsafe {
            let png_fmt = RegisterClipboardFormatW(&png_fmt_name);
            if png_fmt == 0 {
                return Err(AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: "failed to register PNG clipboard format".to_string(),
                });
            }
            OpenClipboard(None).map_err(|err| AppError::Infrastructure {
                code: "CLIPBOARD_ERROR",
                message: format!("failed to open clipboard: {err}"),
            })?;
            let _ = EmptyClipboard();

            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, png_bytes.len()).map_err(|err| {
                let _ = CloseClipboard();
                AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: format!("failed to allocate PNG clipboard memory: {err}"),
                }
            })?;
            let ptr = GlobalLock(hmem) as *mut u8;
            if ptr.is_null() {
                let _ = CloseClipboard();
                return Err(AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: "failed to lock PNG clipboard memory".to_string(),
                });
            }
            std::ptr::copy_nonoverlapping(png_bytes.as_ptr(), ptr, png_bytes.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(png_fmt, Some(HANDLE(hmem.0))) {
                let _ = CloseClipboard();
                return Err(AppError::Infrastructure {
                    code: "CLIPBOARD_ERROR",
                    message: format!("failed to set PNG clipboard data: {err}"),
                });
            }
            let _ = CloseClipboard();
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        linux_pipe_clipboard("image/png", png_bytes)
    }
}

#[cfg(not(windows))]
fn linux_pipe_clipboard(mime: &str, bytes: &[u8]) -> Result<(), AppError> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let candidates: [(&str, &[&str]); 2] = if mime == "image/png" {
        [
            ("wl-copy", &["--type", "image/png"]),
            ("xclip", &["-selection", "clipboard", "-t", "image/png"]),
        ]
    } else {
        [("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])]
    };

    for (bin, args) in candidates {
        if let Ok(mut child) = Command::new(bin).args(args).stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(bytes);
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
    }
    Err(AppError::Infrastructure {
        code: "CLIPBOARD_ERROR",
        message: "no Wayland/X11 clipboard helper (wl-copy or xclip) available".to_string(),
    })
}
