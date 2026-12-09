use std::borrow::Cow;
use std::path::Path;

use gpui::App;
use graphite_core::error::AppError;
use graphite_core::fonts::{CustomFont, FontCatalog, catalog, import_font};

pub const MAX_FONT_FILE_BYTES: u64 = 15 * 1024 * 1024;

pub fn load_font_catalog(data_dir: &Path) -> Result<FontCatalog, AppError> {
    catalog(data_dir)
}

pub fn import_and_register_font(
    source: &Path,
    data_dir: &Path,
    cx: &mut App,
) -> Result<CustomFont, AppError> {
    let custom = import_font(source, data_dir)?;
    register_custom_font_into_gpui(&custom, cx)?;
    Ok(custom)
}

/// Decodes a custom font file (TTF/OTF directly, or WOFF/WOFF2 via `wuff` to SFNT)
/// without modifying the installed file on disk.
pub fn decode_font_to_sfnt(path: &Path, format: &str) -> Result<Vec<u8>, AppError> {
    let meta = std::fs::metadata(path).map_err(|err| AppError::Infrastructure {
        code: "FONT_READ_ERROR",
        message: format!("failed to inspect font '{}': {err}", path.display()),
    })?;
    if meta.len() > MAX_FONT_FILE_BYTES {
        return Err(AppError::validation(
            "font file exceeds the 15 MiB size limit",
        ));
    }
    let bytes = std::fs::read(path).map_err(|err| AppError::Infrastructure {
        code: "FONT_READ_ERROR",
        message: format!("failed to read font '{}': {err}", path.display()),
    })?;

    match format.to_ascii_lowercase().as_str() {
        "ttf" | "otf" => Ok(bytes),
        "woff" => wuff::decompress_woff1(&bytes).map_err(|err| AppError::Application {
            code: "INVALID_WOFF",
            message: format!("failed to decode WOFF font: {err:?}"),
        }),
        "woff2" => wuff::decompress_woff2(&bytes).map_err(|err| AppError::Application {
            code: "INVALID_WOFF2",
            message: format!("failed to decode WOFF2 font: {err:?}"),
        }),
        other => Err(AppError::validation(format!(
            "unsupported font format '{other}'"
        ))),
    }
}

pub fn register_custom_font_into_gpui(font: &CustomFont, cx: &mut App) -> Result<(), AppError> {
    let sfnt = decode_font_to_sfnt(Path::new(&font.path), &font.format)?;
    cx.text_system()
        .add_fonts(vec![Cow::Owned(sfnt)])
        .map_err(|err| AppError::Infrastructure {
            code: "FONT_REGISTER_ERROR",
            message: format!("failed to register font '{}': {err}", font.family),
        })
}
