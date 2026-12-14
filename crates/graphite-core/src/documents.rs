use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::storage::atomic;
use crate::storage::db::{Database, Migration, map_query_err};
use crate::storage::util;

pub const MAX_OPEN_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const LARGE_FILE_BYTES: u64 = 512 * 1024;
pub const MAX_ASSET_BYTES: u64 = 15 * 1024 * 1024;
pub const MAX_PDF_DOCUMENT_BYTES: u64 = 30 * 1024 * 1024;

pub const DOCUMENTS_MIGRATIONS: [Migration; 3] = [
    Migration {
        version: 1,
        name: "create_documents_workspace_tables",
        sql: "
        CREATE TABLE IF NOT EXISTS recent_documents (
            path TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            last_opened_at TEXT NOT NULL,
            open_count INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE IF NOT EXISTS workspace_tabs (
            id TEXT PRIMARY KEY,
            path TEXT,
            title TEXT NOT NULL,
            mode TEXT NOT NULL DEFAULT 'reading',
            sort_order INTEGER NOT NULL,
            is_active INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS document_recovery (
            tab_id TEXT PRIMARY KEY,
            path TEXT,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            line_ending TEXT NOT NULL,
            has_bom INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS standalone_windows (
            window_id TEXT PRIMARY KEY,
            doc_path TEXT NOT NULL,
            title TEXT NOT NULL,
            x INTEGER,
            y INTEGER,
            width INTEGER NOT NULL,
            height INTEGER NOT NULL,
            always_on_top INTEGER NOT NULL DEFAULT 0,
            mode TEXT NOT NULL DEFAULT 'reading',
            updated_at TEXT NOT NULL
        );
    ",
    },
    Migration {
        version: 2,
        name: "pin_document_workspace_tabs",
        sql: "ALTER TABLE workspace_tabs ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
    },
    Migration {
        version: 3,
        name: "group_document_workspace_tabs",
        sql: "ALTER TABLE workspace_tabs ADD COLUMN group_name TEXT;",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentFileData {
    pub path: String,
    pub title: String,
    pub content: String,
    pub line_ending: LineEnding,
    pub mixed_line_endings: bool,
    pub has_bom: bool,
    pub fingerprint: String,
    pub byte_len: u64,
    pub modified_ms: u64,
    pub read_only: bool,
    pub is_large: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDocumentData {
    pub path: String,
    pub title: String,
    pub data_uri: String,
    pub fingerprint: String,
    pub byte_len: u64,
    pub modified_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDocumentRequest {
    pub path: String,
    pub content: String,
    pub line_ending: LineEnding,
    pub has_bom: bool,
    pub expected_fingerprint: Option<String>,
    pub overwrite_conflict: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDocumentMeta {
    pub path: String,
    pub title: String,
    pub fingerprint: String,
    pub byte_len: u64,
    pub modified_ms: u64,
    pub line_ending: LineEnding,
    pub has_bom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentStatusCheck {
    pub exists: bool,
    pub fingerprint: Option<String>,
    pub modified_ms: Option<u64>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDocumentEntry {
    pub path: String,
    pub title: String,
    pub last_opened_at: String,
    pub open_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTabRecord {
    pub id: String,
    pub path: Option<String>,
    pub title: String,
    pub mode: String,
    pub sort_order: i64,
    pub is_active: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryDraftRecord {
    pub tab_id: String,
    pub path: Option<String>,
    pub title: String,
    pub content: String,
    pub line_ending: LineEnding,
    pub has_bom: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandaloneWindowRecord {
    pub window_id: String,
    pub doc_path: String,
    pub title: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub always_on_top: bool,
    pub mode: String,
}

pub fn apply_migrations(db: &Database) -> Result<u32, AppError> {
    db.apply_migrations("documents", &DOCUMENTS_MIGRATIONS)
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn file_modified_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn compute_fingerprint(bytes: &[u8], meta: &fs::Metadata) -> String {
    format!(
        "{}:{}:{}",
        bytes.len(),
        file_modified_ms(meta),
        fnv1a_hex(bytes)
    )
}

fn detect_line_ending(text: &str) -> LineEnding {
    let crlf_count = text.matches("\r\n").count();
    let total_lf = text.matches('\n').count();
    if crlf_count > 0 && crlf_count * 2 >= total_lf {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

fn has_mixed_or_unsupported_line_endings(text: &str) -> bool {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count().saturating_sub(crlf);
    let carriage_returns = text.matches('\r').count().saturating_sub(crlf);
    carriage_returns > 0 || (crlf > 0 && lf > 0)
}

fn normalize_to_lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn apply_line_ending(text_lf: &str, ending: LineEnding) -> String {
    let normalized = text_lf.replace("\r\n", "\n");
    match ending {
        LineEnding::Lf => normalized,
        LineEnding::Crlf => normalized.replace('\n', "\r\n"),
    }
}

pub fn validate_document_path(raw: &str) -> Result<PathBuf, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(AppError::validation("document path cannot be empty"));
    }
    Ok(PathBuf::from(trimmed))
}

fn map_fs_error(action: &str, path: &Path, err: std::io::Error) -> AppError {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::NotFound => AppError::Application {
            code: "FILE_NOT_FOUND",
            message: format!("document '{}' does not exist", path.display()),
        },
        ErrorKind::PermissionDenied => AppError::Application {
            code: "PERMISSION_DENIED",
            message: format!("permission denied while {action} '{}'", path.display()),
        },
        _ => AppError::Infrastructure {
            code: "STORAGE_IO_ERROR",
            message: format!("failed while {action} '{}': {err}", path.display()),
        },
    }
}

/// Reads a UTF-8 text/Markdown file while detecting BOM, line endings, and fingerprint.
pub fn read_text_document(raw_path: &str) -> Result<DocumentFileData, AppError> {
    let path = validate_document_path(raw_path)?;
    let meta = fs::metadata(&path).map_err(|e| map_fs_error("inspecting", &path, e))?;

    if !meta.is_file() {
        return Err(AppError::validation(format!(
            "'{}' is not a regular file",
            path.display()
        )));
    }

    if meta.len() > MAX_OPEN_FILE_BYTES {
        return Err(AppError::Application {
            code: "FILE_TOO_LARGE",
            message: format!(
                "'{}' ({} bytes) exceeds the {} MB direct-open limit",
                path.display(),
                meta.len(),
                MAX_OPEN_FILE_BYTES / (1024 * 1024)
            ),
        });
    }

    let bytes = fs::read(&path).map_err(|e| map_fs_error("reading", &path, e))?;
    let fingerprint = compute_fingerprint(&bytes, &meta);
    let modified_ms = file_modified_ms(&meta);

    let text = String::from_utf8(bytes).map_err(|_| AppError::Application {
        code: "INVALID_ENCODING",
        message: format!("'{}' is not valid UTF-8 text", path.display()),
    })?;

    let (has_bom, stripped) = match text.strip_prefix('\u{FEFF}') {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };

    let line_ending = detect_line_ending(stripped);
    let mixed_line_endings = has_mixed_or_unsupported_line_endings(stripped);
    let content = normalize_to_lf(stripped);
    let canonical = fs::canonicalize(&path).unwrap_or(path);
    let title = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();

    Ok(DocumentFileData {
        path: canonical.display().to_string(),
        title,
        content,
        line_ending,
        mixed_line_endings,
        has_bom,
        fingerprint,
        byte_len: meta.len(),
        modified_ms,
        read_only: meta.permissions().readonly(),
        is_large: meta.len() > LARGE_FILE_BYTES,
    })
}

/// Bounded, signature-checked PDF bytes for native desktop readers.
#[derive(Debug, Clone)]
pub struct PdfBytesData {
    pub path: String,
    pub title: String,
    pub bytes: Vec<u8>,
    pub fingerprint: String,
    pub byte_len: u64,
    pub modified_ms: u64,
}

/// Loads bounded, signature-checked PDF bytes from disk.
pub fn read_pdf_bytes(raw_path: &str) -> Result<PdfBytesData, AppError> {
    let path = validate_document_path(raw_path)?;
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    {
        return Err(AppError::validation("document is not a PDF file"));
    }
    let meta = fs::metadata(&path).map_err(|e| map_fs_error("inspecting", &path, e))?;
    if !meta.is_file() {
        return Err(AppError::validation("PDF path is not a regular file"));
    }
    if meta.len() > MAX_PDF_DOCUMENT_BYTES {
        return Err(AppError::Application {
            code: "PDF_TOO_LARGE",
            message: format!(
                "PDF exceeds the {} MB reader limit",
                MAX_PDF_DOCUMENT_BYTES / (1024 * 1024)
            ),
        });
    }
    let bytes = fs::read(&path).map_err(|e| map_fs_error("reading PDF", &path, e))?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(AppError::Application {
            code: "INVALID_PDF",
            message: "file does not have a valid PDF signature".to_string(),
        });
    }
    let canonical = fs::canonicalize(&path).unwrap_or(path);
    let title = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Document.pdf")
        .to_string();
    let fingerprint = compute_fingerprint(&bytes, &meta);
    Ok(PdfBytesData {
        path: canonical.display().to_string(),
        title,
        bytes,
        fingerprint,
        byte_len: meta.len(),
        modified_ms: file_modified_ms(&meta),
    })
}

/// Loads a bounded, signature-checked PDF as a data URI for the embedded reader.
pub fn read_pdf_document(raw_path: &str) -> Result<PdfDocumentData, AppError> {
    let pdf = read_pdf_bytes(raw_path)?;
    Ok(PdfDocumentData {
        path: pdf.path,
        title: pdf.title,
        data_uri: format!("data:application/pdf;base64,{}", encode_base64(&pdf.bytes)),
        fingerprint: pdf.fingerprint,
        byte_len: pdf.byte_len,
        modified_ms: pdf.modified_ms,
    })
}

/// Atomically writes a document while preserving encoding/line endings and detecting conflicts.
pub fn save_text_document(req: SaveDocumentRequest) -> Result<SavedDocumentMeta, AppError> {
    let path = validate_document_path(&req.path)?;
    let overwrite_conflict = req.overwrite_conflict.unwrap_or(false);

    let existing_meta = match fs::metadata(&path) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if !overwrite_conflict && req.expected_fingerprint.is_some() {
                return Err(map_fs_error("checking", &path, error));
            }
            None
        }
        Err(error) => return Err(map_fs_error("checking", &path, error)),
    };
    if let Some(existing_meta) = existing_meta {
        if !existing_meta.is_file() {
            return Err(AppError::validation(format!(
                "target '{}' is not a regular file",
                path.display()
            )));
        }

        if existing_meta.permissions().readonly() {
            return Err(AppError::Application {
                code: "READ_ONLY_FILE",
                message: format!(
                    "'{}' is read-only and cannot be overwritten",
                    path.display()
                ),
            });
        }

        if !overwrite_conflict && let Some(expected) = req.expected_fingerprint.as_deref() {
            let current_bytes = fs::read(&path).map_err(|e| map_fs_error("checking", &path, e))?;
            let current_fp = compute_fingerprint(&current_bytes, &existing_meta);
            if current_fp != expected {
                return Err(AppError::Application {
                    code: "EXTERNAL_CONFLICT",
                    message: format!(
                        "'{}' was modified externally since it was opened",
                        path.display()
                    ),
                });
            }
        }
    }

    let formatted = apply_line_ending(&req.content, req.line_ending);
    let mut out_bytes = Vec::with_capacity(formatted.len() + 3);
    if req.has_bom {
        out_bytes.extend_from_slice("\u{FEFF}".as_bytes());
    }
    out_bytes.extend_from_slice(formatted.as_bytes());

    atomic::write_atomic(&path, &out_bytes)?;

    let meta = fs::metadata(&path).map_err(|e| map_fs_error("stat after save", &path, e))?;
    let canonical = fs::canonicalize(&path).unwrap_or(path);
    let title = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();

    Ok(SavedDocumentMeta {
        path: canonical.display().to_string(),
        title,
        fingerprint: compute_fingerprint(&out_bytes, &meta),
        byte_len: meta.len(),
        modified_ms: file_modified_ms(&meta),
        line_ending: req.line_ending,
        has_bom: req.has_bom,
    })
}

pub fn check_document_status(raw_path: &str) -> Result<DocumentStatusCheck, AppError> {
    let path = validate_document_path(raw_path)?;
    match fs::metadata(&path) {
        Ok(meta) if meta.is_file() => {
            let bytes = fs::read(&path).map_err(|e| map_fs_error("checking", &path, e))?;
            Ok(DocumentStatusCheck {
                exists: true,
                fingerprint: Some(compute_fingerprint(&bytes, &meta)),
                modified_ms: Some(file_modified_ms(&meta)),
                read_only: meta.permissions().readonly(),
            })
        }
        Ok(_) => Err(AppError::validation("target path is not a file")),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(DocumentStatusCheck {
            exists: false,
            fingerprint: None,
            modified_ms: None,
            read_only: false,
        }),
        Err(err) => Err(map_fs_error("checking", &path, err)),
    }
}

pub fn rename_document_file(old_raw: &str, new_raw: &str) -> Result<String, AppError> {
    let old_path = validate_document_path(old_raw)?;
    let new_path = validate_document_path(new_raw)?;

    if !old_path.is_file() {
        return Err(AppError::Application {
            code: "FILE_NOT_FOUND",
            message: format!("source document '{}' does not exist", old_path.display()),
        });
    }

    if new_path.exists() {
        return Err(AppError::Application {
            code: "FILE_EXISTS",
            message: format!("destination '{}' already exists", new_path.display()),
        });
    }

    fs::rename(&old_path, &new_path).map_err(|e| map_fs_error("renaming", &old_path, e))?;
    let canonical = fs::canonicalize(&new_path).unwrap_or(new_path);
    Ok(canonical.display().to_string())
}

/// Resolves a relative local path against a base document path, ensuring it stays within
/// the base document's directory tree.
pub fn resolve_contained_relative_path(
    base_doc_raw: &str,
    relative_raw: &str,
) -> Result<PathBuf, AppError> {
    let base_doc = validate_document_path(base_doc_raw)?;
    let rel_trimmed = relative_raw.trim();
    if rel_trimmed.is_empty() || rel_trimmed.contains('\0') {
        return Err(AppError::validation("relative path cannot be empty"));
    }

    let rel_path = Path::new(rel_trimmed);
    if rel_path.is_absolute() || matches!(rel_path.components().next(), Some(Component::Prefix(_)))
    {
        return Err(AppError::Application {
            code: "UNSAFE_PATH",
            message: "absolute paths are not permitted in relative document links".to_string(),
        });
    }

    let base_dir = base_doc
        .parent()
        .ok_or_else(|| AppError::validation("base document has no parent directory"))?;
    let canonical_base =
        fs::canonicalize(base_dir).map_err(|e| map_fs_error("resolving base dir", base_dir, e))?;
    let candidate = canonical_base.join(rel_path);
    let canonical_target = fs::canonicalize(&candidate)
        .map_err(|e| map_fs_error("resolving relative asset", &candidate, e))?;

    if !canonical_target.starts_with(&canonical_base) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: format!(
                "path '{}' escapes document directory '{}'",
                rel_trimmed,
                canonical_base.display()
            ),
        });
    }

    Ok(canonical_target)
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);

        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Safely loads a local image asset as a base64 `data:` URI after containment & size checks.
pub fn read_document_image_asset(
    base_doc_raw: &str,
    relative_raw: &str,
) -> Result<String, AppError> {
    let target = resolve_contained_relative_path(base_doc_raw, relative_raw)?;
    let meta = fs::metadata(&target).map_err(|e| map_fs_error("inspecting asset", &target, e))?;
    if !meta.is_file() {
        return Err(AppError::validation("asset path is not a file"));
    }
    if meta.len() > MAX_ASSET_BYTES {
        return Err(AppError::Application {
            code: "ASSET_TOO_LARGE",
            message: format!("asset '{}' exceeds 15 MB limit", target.display()),
        });
    }

    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => {
            return Err(AppError::Application {
                code: "UNSUPPORTED_ASSET_TYPE",
                message: format!("unsupported image extension '.{ext}'"),
            });
        }
    };

    let bytes = fs::read(&target).map_err(|e| map_fs_error("reading asset", &target, e))?;
    Ok(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

// --- SQLite persistence helpers (feature-owned queries) ---

pub fn record_recent_document(db: &Database, path: &str, title: &str) -> Result<(), AppError> {
    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "
            INSERT INTO recent_documents (path, title, last_opened_at, open_count)
            VALUES (?1, ?2, ?3, 1)
            ON CONFLICT(path) DO UPDATE SET
                title = excluded.title,
                last_opened_at = excluded.last_opened_at,
                open_count = recent_documents.open_count + 1
            ",
            params![path, title, now],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_recent_documents(
    db: &Database,
    limit: usize,
) -> Result<Vec<RecentDocumentEntry>, AppError> {
    let clamped_limit = i64::try_from(limit.clamp(1, 50)).unwrap_or(20);
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT path, title, last_opened_at, open_count
                 FROM recent_documents
                 ORDER BY last_opened_at DESC
                 LIMIT ?1",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([clamped_limit], |row| {
                Ok(RecentDocumentEntry {
                    path: row.get(0)?,
                    title: row.get(1)?,
                    last_opened_at: row.get(2)?,
                    open_count: row.get(3)?,
                })
            })
            .map_err(map_query_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn save_workspace_session(db: &Database, tabs: &[WorkspaceTabRecord]) -> Result<(), AppError> {
    let now = util::utc_now_rfc3339();
    db.with_tx(|tx| {
        tx.execute("DELETE FROM workspace_tabs", [])
            .map_err(map_query_err)?;

        for tab in tabs {
            tx.execute(
                "INSERT INTO workspace_tabs (id, path, title, mode, sort_order, is_active, pinned, group_name, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    tab.id,
                    tab.path,
                    tab.title,
                    tab.mode,
                    tab.sort_order,
                    i32::from(tab.is_active),
                    i32::from(tab.pinned),
                    tab.group_name,
                    now
                ],
            )
            .map_err(map_query_err)?;
        }
        Ok(())
    })
}

pub fn load_workspace_session(db: &Database) -> Result<Vec<WorkspaceTabRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, path, title, mode, sort_order, is_active, pinned, group_name
                 FROM workspace_tabs
                 ORDER BY sort_order ASC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                let active: i32 = row.get(5)?;
                let pinned: i32 = row.get(6)?;
                Ok(WorkspaceTabRecord {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    title: row.get(2)?,
                    mode: row.get(3)?,
                    sort_order: row.get(4)?,
                    is_active: active != 0,
                    pinned: pinned != 0,
                    group_name: row.get(7)?,
                })
            })
            .map_err(map_query_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn save_recovery_draft(
    db: &Database,
    tab_id: &str,
    path: Option<&str>,
    title: &str,
    content: &str,
    line_ending: LineEnding,
    has_bom: bool,
) -> Result<(), AppError> {
    let now = util::utc_now_rfc3339();
    let ending_str = match line_ending {
        LineEnding::Lf => "lf",
        LineEnding::Crlf => "crlf",
    };
    db.with_conn(|conn| {
        conn.execute(
            "
            INSERT INTO document_recovery (tab_id, path, title, content, line_ending, has_bom, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(tab_id) DO UPDATE SET
                path = excluded.path,
                title = excluded.title,
                content = excluded.content,
                line_ending = excluded.line_ending,
                has_bom = excluded.has_bom,
                updated_at = excluded.updated_at
            ",
            params![
                tab_id,
                path,
                title,
                content,
                ending_str,
                i32::from(has_bom),
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn delete_recovery_draft(db: &Database, tab_id: &str) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM document_recovery WHERE tab_id = ?1", [tab_id])
            .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_recovery_drafts(db: &Database) -> Result<Vec<RecoveryDraftRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT tab_id, path, title, content, line_ending, has_bom, updated_at
                 FROM document_recovery
                 ORDER BY updated_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                let ending: String = row.get(4)?;
                let bom: i32 = row.get(5)?;
                Ok(RecoveryDraftRecord {
                    tab_id: row.get(0)?,
                    path: row.get(1)?,
                    title: row.get(2)?,
                    content: row.get(3)?,
                    line_ending: if ending == "crlf" {
                        LineEnding::Crlf
                    } else {
                        LineEnding::Lf
                    },
                    has_bom: bom != 0,
                    updated_at: row.get(6)?,
                })
            })
            .map_err(map_query_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn upsert_standalone_window(
    db: &Database,
    record: &StandaloneWindowRecord,
) -> Result<(), AppError> {
    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "
            INSERT INTO standalone_windows
                (window_id, doc_path, title, x, y, width, height, always_on_top, mode, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(window_id) DO UPDATE SET
                doc_path = excluded.doc_path,
                title = excluded.title,
                x = excluded.x,
                y = excluded.y,
                width = excluded.width,
                height = excluded.height,
                always_on_top = excluded.always_on_top,
                mode = excluded.mode,
                updated_at = excluded.updated_at
            ",
            params![
                record.window_id,
                record.doc_path,
                record.title,
                record.x,
                record.y,
                record.width,
                record.height,
                i32::from(record.always_on_top),
                record.mode,
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn delete_standalone_window(db: &Database, window_id: &str) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute(
            "DELETE FROM standalone_windows WHERE window_id = ?1",
            [window_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_standalone_windows(db: &Database) -> Result<Vec<StandaloneWindowRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT window_id, doc_path, title, x, y, width, height, always_on_top, mode
                 FROM standalone_windows
                 ORDER BY updated_at ASC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                let aot: i32 = row.get(7)?;
                Ok(StandaloneWindowRecord {
                    window_id: row.get(0)?,
                    doc_path: row.get(1)?,
                    title: row.get(2)?,
                    x: row.get(3)?,
                    y: row.get(4)?,
                    width: row.get(5)?,
                    height: row.get(6)?,
                    always_on_top: aot != 0,
                    mode: row.get(8)?,
                })
            })
            .map_err(map_query_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("graphite_docs_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preserves_bom_crlf_and_detects_external_conflicts() {
        let dir = temp_workspace("bom_conflict");
        let file = dir.join("note.md");
        fs::write(&file, "\u{FEFF}# Hello\r\nLine 2\r\n").unwrap();

        let opened = read_text_document(file.to_str().unwrap()).unwrap();
        assert!(opened.has_bom);
        assert_eq!(opened.line_ending, LineEnding::Crlf);
        assert_eq!(opened.content, "# Hello\nLine 2\n");

        // External write changes file behind the editor's back.
        fs::write(&file, "\u{FEFF}# Changed externally\r\n").unwrap();

        let conflict = save_text_document(SaveDocumentRequest {
            path: opened.path.clone(),
            content: "# Local edit\n".to_string(),
            line_ending: opened.line_ending,
            has_bom: opened.has_bom,
            expected_fingerprint: Some(opened.fingerprint.clone()),
            overwrite_conflict: Some(false),
        })
        .expect_err("must reject stale fingerprint");
        assert_eq!(conflict.code(), "EXTERNAL_CONFLICT");

        // Explicit overwrite succeeds and preserves BOM + CRLF.
        let saved = save_text_document(SaveDocumentRequest {
            path: opened.path,
            content: "# Local edit\nLine B\n".to_string(),
            line_ending: LineEnding::Crlf,
            has_bom: true,
            expected_fingerprint: Some(opened.fingerprint),
            overwrite_conflict: Some(true),
        })
        .unwrap();
        assert_eq!(saved.line_ending, LineEnding::Crlf);
        assert!(saved.has_bom);

        let raw_bytes = fs::read(&file).unwrap();
        assert!(raw_bytes.starts_with("\u{FEFF}".as_bytes()));
        assert_eq!(
            String::from_utf8(raw_bytes).unwrap(),
            "\u{FEFF}# Local edit\r\nLine B\r\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flags_mixed_and_bare_carriage_return_line_endings() {
        let dir = temp_workspace("mixed_line_endings");
        let file = dir.join("mixed.md");
        fs::write(&file, "one\r\ntwo\nthree\r\n").unwrap();
        let opened = read_text_document(file.to_str().unwrap()).unwrap();
        assert!(opened.mixed_line_endings);
        assert_eq!(opened.content, "one\ntwo\nthree\n");

        fs::write(&file, "one\rtwo\r").unwrap();
        let opened = read_text_document(file.to_str().unwrap()).unwrap();
        assert!(opened.mixed_line_endings);

        fs::write(&file, "one\ntwo\n").unwrap();
        let opened = read_text_document(file.to_str().unwrap()).unwrap();
        assert!(!opened.mixed_line_endings);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checked_save_does_not_recreate_a_deleted_file() {
        let dir = temp_workspace("deleted_before_save");
        let file = dir.join("note.md");
        fs::write(&file, "# Before\n").unwrap();
        let opened = read_text_document(file.to_str().unwrap()).unwrap();
        fs::remove_file(&file).unwrap();

        let error = save_text_document(SaveDocumentRequest {
            path: opened.path,
            content: "# Edit\n".into(),
            expected_fingerprint: Some(opened.fingerprint),
            line_ending: opened.line_ending,
            has_bom: opened.has_bom,
            overwrite_conflict: Some(false),
        })
        .unwrap_err();
        assert_eq!(error.code(), "FILE_NOT_FOUND");
        assert!(!file.exists());
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn blocks_asset_path_traversal_and_resolves_local_png() {
        let dir = temp_workspace("assets");
        let docs = dir.join("docs");
        let imgs = docs.join("images");
        fs::create_dir_all(&imgs).unwrap();
        let doc_file = docs.join("readme.md");
        let img_file = imgs.join("dot.png");
        let secret_file = dir.join("secret.png");

        fs::write(&doc_file, "# Doc").unwrap();
        fs::write(&img_file, [0x89, 0x50, 0x4e, 0x47]).unwrap();
        fs::write(&secret_file, [0x89, 0x50, 0x4e, 0x47]).unwrap();

        let data_uri =
            read_document_image_asset(doc_file.to_str().unwrap(), "images/dot.png").unwrap();
        assert!(data_uri.starts_with("data:image/png;base64,"));

        let traversal = read_document_image_asset(doc_file.to_str().unwrap(), "../secret.png")
            .expect_err("traversal outside doc directory must fail");
        assert_eq!(traversal.code(), "PATH_TRAVERSAL_BLOCKED");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn persists_recent_docs_session_tabs_and_recovery_drafts() {
        let dir = temp_workspace("sqlite");
        let db = Database::open(dir.join("graphite.db"), dir.join("backups")).unwrap();
        apply_migrations(&db).unwrap();

        record_recent_document(&db, "C:\\docs\\a.md", "a.md").unwrap();
        let recent = list_recent_documents(&db, 10).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].title, "a.md");

        save_workspace_session(
            &db,
            &[WorkspaceTabRecord {
                id: "tab_1".to_string(),
                path: Some("C:\\docs\\a.md".to_string()),
                title: "a.md".to_string(),
                mode: "split".to_string(),
                sort_order: 0,
                is_active: true,
                pinned: false,
                group_name: Some("Research".to_string()),
            }],
        )
        .unwrap();
        let tabs = load_workspace_session(&db).unwrap();
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].mode, "split");
        assert_eq!(tabs[0].group_name.as_deref(), Some("Research"));

        save_recovery_draft(
            &db,
            "tab_1",
            Some("C:\\docs\\a.md"),
            "a.md",
            "# Unsaved",
            LineEnding::Lf,
            false,
        )
        .unwrap();
        assert_eq!(list_recovery_drafts(&db).unwrap().len(), 1);
        delete_recovery_draft(&db, "tab_1").unwrap();
        assert_eq!(list_recovery_drafts(&db).unwrap().len(), 0);

        let _ = fs::remove_dir_all(&dir);
    }
}
