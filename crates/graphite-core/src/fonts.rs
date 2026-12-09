use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::AppError;

const MAX_FONT_BYTES: u64 = 30 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomFont {
    pub family: String,
    pub path: String,
    pub format: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontCatalog {
    pub installed: Vec<String>,
    pub custom: Vec<CustomFont>,
}

pub fn catalog(app_data: &Path) -> Result<FontCatalog, AppError> {
    let mut families = HashMap::<String, String>::new();
    for root in system_font_roots() {
        visit_font_directory(&root, 0, &mut |path| {
            if let Some(family) = read_font_family(path) {
                families.entry(family.to_lowercase()).or_insert(family);
            }
        });
    }

    let font_dir = app_data.join("fonts");
    let mut custom = Vec::new();
    if font_dir.exists() {
        let entries = fs::read_dir(&font_dir).map_err(|err| io_error("FONT_SCAN_FAILED", err))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(format) = supported_format(&path) else {
                continue;
            };
            if let Some(family) = read_font_family(&path) {
                families
                    .entry(family.to_lowercase())
                    .or_insert(family.clone());
                custom.push(CustomFont {
                    family,
                    path: path.display().to_string(),
                    format: format.to_string(),
                });
            }
        }
    }

    let mut installed: Vec<_> = families.into_values().collect();
    installed.sort_by_key(|name| name.to_lowercase());
    custom.sort_by_key(|font| font.family.to_lowercase());
    Ok(FontCatalog { installed, custom })
}

pub fn import_font(source: &Path, app_data: &Path) -> Result<CustomFont, AppError> {
    let source = fs::canonicalize(source).map_err(|err| io_error("FONT_FILE_INVALID", err))?;
    let format = supported_format(&source)
        .ok_or_else(|| AppError::validation("font must be a TTF, OTF, WOFF, or WOFF2 file"))?;
    let metadata = fs::metadata(&source).map_err(|err| io_error("FONT_FILE_INVALID", err))?;
    if !metadata.is_file() || metadata.len() > MAX_FONT_BYTES {
        return Err(AppError::validation("font file must be at most 30 MB"));
    }
    let bytes = fs::read(&source).map_err(|err| io_error("FONT_FILE_INVALID", err))?;
    if !valid_font_signature(&bytes, format) {
        return Err(AppError::validation("font file signature is invalid"));
    }
    let family = read_font_family_from_bytes(&bytes)
        .or_else(|| {
            source
                .file_stem()
                .and_then(|name| name.to_str())
                .map(str::to_string)
        })
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| AppError::validation("font family name could not be read"))?;

    let font_dir = app_data.join("fonts");
    fs::create_dir_all(&font_dir).map_err(|err| io_error("FONT_STORE_FAILED", err))?;
    let safe_stem: String = family
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let destination = font_dir.join(format!("{safe_stem}-{nonce}.{format}"));
    fs::write(&destination, bytes).map_err(|err| io_error("FONT_STORE_FAILED", err))?;

    Ok(CustomFont {
        family,
        path: destination.display().to_string(),
        format: format.to_string(),
    })
}

fn system_font_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(windows) = std::env::var_os("WINDIR") {
            roots.push(PathBuf::from(windows).join("Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            roots.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        roots.extend([
            PathBuf::from("/System/Library/Fonts"),
            PathBuf::from("/Library/Fonts"),
        ]);
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        roots.extend([
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ]);
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(&home).join(".local/share/fonts"));
            roots.push(PathBuf::from(home).join(".fonts"));
        }
    }
    roots
}

fn visit_font_directory(root: &Path, depth: u8, visitor: &mut impl FnMut(&Path)) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_font_directory(&path, depth + 1, visitor);
        } else if supported_format(&path).is_some() {
            visitor(&path);
        }
    }
}

fn supported_format(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "ttf" => Some("ttf"),
        "otf" => Some("otf"),
        "woff" => Some("woff"),
        "woff2" => Some("woff2"),
        _ => None,
    }
}

fn valid_font_signature(bytes: &[u8], format: &str) -> bool {
    match format {
        "ttf" => bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) || bytes.starts_with(b"true"),
        "otf" => bytes.starts_with(b"OTTO"),
        "woff" => bytes.starts_with(b"wOFF"),
        "woff2" => bytes.starts_with(b"wOF2"),
        _ => false,
    }
}

fn read_font_family(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() > MAX_FONT_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    read_font_family_from_bytes(&bytes).or_else(|| {
        path.file_stem()
            .and_then(|name| name.to_str())
            .map(str::to_string)
    })
}

fn read_font_family_from_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"wOF2") {
        return None;
    }
    let table = if bytes.starts_with(b"wOFF") {
        let count = read_u16(bytes, 12)? as usize;
        let mut found = None;
        for index in 0..count {
            let record = 44usize.checked_add(index.checked_mul(20)?)?;
            if bytes.get(record..record + 4)? == b"name" {
                let offset = read_u32(bytes, record + 4)? as usize;
                let compressed = read_u32(bytes, record + 8)?;
                let original = read_u32(bytes, record + 12)?;
                if compressed == original {
                    found = bytes.get(offset..offset.checked_add(original as usize)?);
                }
                break;
            }
        }
        found?
    } else {
        let count = read_u16(bytes, 4)? as usize;
        let mut found = None;
        for index in 0..count {
            let record = 12usize.checked_add(index.checked_mul(16)?)?;
            if bytes.get(record..record + 4)? == b"name" {
                let offset = read_u32(bytes, record + 8)? as usize;
                let length = read_u32(bytes, record + 12)? as usize;
                found = bytes.get(offset..offset.checked_add(length)?);
                break;
            }
        }
        found?
    };
    parse_name_table(table)
}

fn parse_name_table(table: &[u8]) -> Option<String> {
    let count = read_u16(table, 2)? as usize;
    let strings = read_u16(table, 4)? as usize;
    let mut candidates = Vec::new();
    for index in 0..count {
        let record = 6usize.checked_add(index.checked_mul(12)?)?;
        let platform = read_u16(table, record)?;
        let language = read_u16(table, record + 4)?;
        let name_id = read_u16(table, record + 6)?;
        if name_id != 1 && name_id != 16 {
            continue;
        }
        let length = read_u16(table, record + 8)? as usize;
        let offset = strings.checked_add(read_u16(table, record + 10)? as usize)?;
        let value = table.get(offset..offset.checked_add(length)?)?;
        let decoded = if platform == 0 || platform == 3 {
            let words: Vec<u16> = value
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&words).ok()?
        } else {
            String::from_utf8_lossy(value).into_owned()
        }
        .trim_matches('\0')
        .trim()
        .to_string();
        if !decoded.is_empty() {
            candidates.push((name_id == 16, language == 0x0409, decoded));
        }
    }
    candidates.sort_by_key(|(typographic, english, _)| (!typographic, !english));
    candidates.into_iter().next().map(|(_, _, name)| name)
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn io_error(code: &'static str, error: io::Error) -> AppError {
    AppError::Infrastructure {
        code,
        message: format!("font operation failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_mismatched_font_signatures() {
        assert!(valid_font_signature(b"wOF2font", "woff2"));
        assert!(!valid_font_signature(b"not a font", "ttf"));
    }

    #[test]
    fn recognizes_supported_font_extensions_case_insensitively() {
        assert_eq!(supported_format(Path::new("Inter.TTF")), Some("ttf"));
        assert_eq!(supported_format(Path::new("Inter.woff2")), Some("woff2"));
        assert_eq!(supported_format(Path::new("readme.txt")), None);
    }
}
