use std::path::Path;

use graphite_core::documents::read_document_image_asset;
use graphite_core::error::AppError;

pub fn load_local_document_image(doc_path: &Path, relative_src: &str) -> Result<String, AppError> {
    read_document_image_asset(&doc_path.display().to_string(), relative_src)
}
