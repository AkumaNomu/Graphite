use std::io::Cursor;

use graphite_core::error::AppError;
use png::{BitDepth, ColorType, Encoder};

use crate::platform::clipboard;

/// Captures the visible client surface of the foreground Graphite window as PNG
/// and writes it to the Windows clipboard (`Ctrl+Shift+Y`).
pub fn capture_visible_to_clipboard() -> Result<(), AppError> {
    let (width, height, rgba) = capture_foreground_client_rgba()?;
    let png_bytes = encode_rgba_png(width, height, &rgba)?;
    clipboard::write_png_bytes(&png_bytes)
}

/// Captures a vertically stitched full-page PNG from pre-rendered tile buffers
/// without moving the user's viewport (`Ctrl+Shift+U`).
pub fn compose_tiles_to_clipboard(width: u32, tiles: Vec<(u32, Vec<u8>)>) -> Result<(), AppError> {
    let total_height: u32 = tiles.iter().map(|(h, _)| *h).sum();
    if width == 0 || total_height == 0 {
        return Err(AppError::validation(
            "cannot compose empty full-page screenshot",
        ));
    }
    let mut combined = Vec::with_capacity((width * total_height * 4) as usize);
    for (tile_h, buf) in tiles {
        let expected = (width * tile_h * 4) as usize;
        if buf.len() == expected {
            combined.extend_from_slice(&buf);
        }
    }
    let png_bytes = encode_rgba_png(width, total_height, &combined)?;
    clipboard::write_png_bytes(&png_bytes)
}

pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, AppError> {
    let mut out = Cursor::new(Vec::new());
    {
        let mut encoder = Encoder::new(&mut out, width, height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|err| AppError::Infrastructure {
                code: "SCREENSHOT_ENCODE_ERROR",
                message: format!("failed to write PNG header: {err}"),
            })?;
        writer
            .write_image_data(rgba)
            .map_err(|err| AppError::Infrastructure {
                code: "SCREENSHOT_ENCODE_ERROR",
                message: format!("failed to encode PNG pixels: {err}"),
            })?;
    }
    Ok(out.into_inner())
}

pub fn crop_rgba_top(width: u32, height: u32, rgba: &[u8], crop_top_px: u32) -> (u32, Vec<u8>) {
    let crop = crop_top_px.min(height.saturating_sub(1));
    let new_h = height - crop;
    let start_byte = (crop * width * 4) as usize;
    let end_byte = ((crop + new_h) * width * 4) as usize;
    let sliced = rgba
        .get(start_byte..end_byte)
        .map(|s| s.to_vec())
        .unwrap_or_else(|| rgba.to_vec());
    (new_h, sliced)
}

#[cfg(windows)]
pub fn capture_foreground_client_rgba() -> Result<(u32, u32, Vec<u8>), AppError> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return Err(AppError::Infrastructure {
                code: "SCREENSHOT_CAPTURE_ERROR",
                message: "no active Graffiti window to capture".to_string(),
            });
        }
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).map_err(|err| AppError::Infrastructure {
            code: "SCREENSHOT_CAPTURE_ERROR",
            message: format!("GetClientRect failed: {err}"),
        })?;
        let width = (rect.right - rect.left).max(1) as u32;
        let height = (rect.bottom - rect.top).max(1) as u32;

        let hdc_screen = GetDC(Some(hwnd));
        if hdc_screen.is_invalid() {
            return Err(AppError::Infrastructure {
                code: "SCREENSHOT_CAPTURE_ERROR",
                message: "GetDC failed".to_string(),
            });
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let hbitmap = CreateCompatibleBitmap(hdc_screen, width as i32, height as i32);
        let old = SelectObject(hdc_mem, hbitmap.into());

        let blt_res = BitBlt(
            hdc_mem,
            0,
            0,
            width as i32,
            height as i32,
            Some(hdc_screen),
            0,
            0,
            SRCCOPY,
        );

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            hdc_mem,
            hbitmap,
            0,
            height,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbitmap.into());
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(Some(hwnd), hdc_screen);

        if blt_res.is_err() || lines == 0 {
            return Err(AppError::Infrastructure {
                code: "SCREENSHOT_CAPTURE_ERROR",
                message: "BitBlt/GetDIBits failed during window capture".to_string(),
            });
        }

        // Convert BGRA -> RGBA
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        Ok((width, height, bgra))
    }
}

#[cfg(not(windows))]
pub fn capture_foreground_client_rgba() -> Result<(u32, u32, Vec<u8>), AppError> {
    Err(AppError::Infrastructure {
        code: "UNSUPPORTED_PLATFORM",
        message: "window capture is only supported on Windows".to_string(),
    })
}
