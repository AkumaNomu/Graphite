use std::path::{Path, PathBuf};

use graphite_core::documents::{
    DocumentFileData, LineEnding, PdfBytesData, SaveDocumentRequest, SavedDocumentMeta,
    read_pdf_bytes, read_text_document, resolve_contained_relative_path, save_text_document,
};
use graphite_core::error::AppError;

pub const NEW_MARKDOWN_EXTENSION: &str = "mdx";

pub fn open_text_file(path: &Path) -> Result<DocumentFileData, AppError> {
    read_text_document(&path.display().to_string())
}

pub fn open_pdf_file(path: &Path) -> Result<PdfBytesData, AppError> {
    read_pdf_bytes(&path.display().to_string())
}

pub fn open_relative_file(
    base_doc_path: &Path,
    relative_path: &str,
) -> Result<DocumentFileData, AppError> {
    let resolved =
        resolve_contained_relative_path(&base_doc_path.display().to_string(), relative_path)?;
    read_text_document(&resolved.display().to_string())
}

pub fn save_text_file(
    path: &Path,
    content: &str,
    expected_fingerprint: Option<&str>,
    line_ending: LineEnding,
    has_bom: bool,
    overwrite_conflict: bool,
) -> Result<SavedDocumentMeta, AppError> {
    save_text_document(SaveDocumentRequest {
        path: path.display().to_string(),
        content: content.to_string(),
        expected_fingerprint: expected_fingerprint.map(|s| s.to_string()),
        line_ending,
        has_bom,
        overwrite_conflict: Some(overwrite_conflict),
    })
}

pub fn default_new_document_name(index: usize) -> String {
    format!("Untitled-{index}.{NEW_MARKDOWN_EXTENSION}")
}

pub fn is_accepted_document_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mdx" | "md" | "markdown" | "mdown" | "mkd" | "txt" | "json" | "pdf"
    )
}

pub fn canonicalize_for_open(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
