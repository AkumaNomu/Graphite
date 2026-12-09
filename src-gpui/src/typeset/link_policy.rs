use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkClassification {
    Anchor,
    ExternalHttp,
    Mailto,
    LocalRelative,
    Blocked,
}

/// Classifies a Markdown link or image URL according to Graphite's security policy.
pub fn classify_link(href: &str) -> LinkClassification {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return LinkClassification::Blocked;
    }
    if trimmed.starts_with('#') {
        return LinkClassification::Anchor;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return LinkClassification::ExternalHttp;
    }
    if lower.starts_with("mailto:") {
        return LinkClassification::Mailto;
    }
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("file:")
        || lower.starts_with("data:")
    {
        return LinkClassification::Blocked;
    }
    if trimmed.contains(':') || !Path::new(trimmed).is_relative() {
        return LinkClassification::Blocked;
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return LinkClassification::Blocked;
    }
    LinkClassification::LocalRelative
}

pub fn is_permitted_image_data_uri(src: &str) -> bool {
    let lower = src.trim().to_ascii_lowercase();
    lower.starts_with("data:image/png;base64,")
        || lower.starts_with("data:image/jpeg;base64,")
        || lower.starts_with("data:image/webp;base64,")
        || lower.starts_with("data:image/gif;base64,")
}
