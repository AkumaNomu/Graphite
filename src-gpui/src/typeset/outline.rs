use crate::typeset::document_model::OutlineHeading;

#[derive(Debug, Clone)]
pub struct OutlineState {
    pub open: bool,
    pub headings: Vec<OutlineHeading>,
    pub active_slug: Option<String>,
}

impl Default for OutlineState {
    fn default() -> Self {
        Self {
            open: false,
            headings: Vec::new(),
            active_slug: None,
        }
    }
}
