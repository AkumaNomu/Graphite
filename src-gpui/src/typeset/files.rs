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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_repeated_saves_advance_fingerprint_and_reject_external_writes() {
        let path = std::env::temp_dir().join(format!("ink-save-{}.mdx", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut file, b"\xef\xbb\xbfStart\r\n").unwrap();
        drop(file);
        let opened = open_text_file(&path).unwrap();
        let mut fingerprint = opened.fingerprint;
        let save = |text: &str, fp: &str| {
            save_text_file(
                &path,
                text,
                Some(fp),
                opened.line_ending,
                opened.has_bom,
                false,
            )
        };
        for text in ["Start!\n", "Start\n", "Star\n"] {
            fingerprint = save(text, &fingerprint).unwrap().fingerprint;
            let disk = open_text_file(&path).unwrap();
            assert_eq!(disk.fingerprint, fingerprint);
            assert_eq!(disk.content, text);
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"\xef\xbb\xbfStar\r\n");
        std::fs::write(&path, "external").unwrap();
        assert_eq!(
            save("local", &fingerprint).unwrap_err().code(),
            "EXTERNAL_CONFLICT"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
        std::fs::remove_file(path).unwrap();
    }
}
