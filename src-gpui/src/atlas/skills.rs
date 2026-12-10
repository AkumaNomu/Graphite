use std::cell::RefCell;

use gpui::AnyElement;
use graphite_core::ui_preferences::UiPreferences;
use graphite_core::vault::VaultResource;

use crate::app::theme::GraphiteTheme;
use crate::typeset::reader::{
    ReaderCallbacks, TypesetDocumentCache, render_document_blocks_cached,
};

#[derive(Default)]
pub struct SkillPreview {
    cache: RefCell<Option<(String, String, TypesetDocumentCache)>>,
}

impl SkillPreview {
    pub fn render(
        &self,
        resource: &VaultResource,
        markdown: &str,
        prefs: &UiPreferences,
        theme: &GraphiteTheme,
        callbacks: &ReaderCallbacks,
    ) -> AnyElement {
        let mut slot = self.cache.borrow_mut();
        if let Some((title, content, cache)) = slot.as_ref()
            && title == &resource.name
            && content == markdown
            && cache.tab_id == resource.identity
        {
            return render_document_blocks_cached(
                cache,
                prefs.document_width,
                &prefs.typeset_typography,
                prefs.ui_scale,
                theme,
                callbacks,
            );
        }
        let cache = TypesetDocumentCache::build(&resource.identity, markdown, &resource.name, None);
        let preview = render_document_blocks_cached(
            &cache,
            prefs.document_width,
            &prefs.typeset_typography,
            prefs.ui_scale,
            theme,
            callbacks,
        );
        *slot = Some((resource.name.clone(), markdown.to_owned(), cache));
        preview
    }
}

pub fn is_skill_resource(resource: &VaultResource) -> bool {
    resource.kind == "documentation"
        && (resource.value.get("category").and_then(|v| v.as_str()) == Some("skill")
            || resource.relative_path.starts_with("skills/")
            || resource.id.starts_with("skill-"))
}

pub fn skill_content(resource: &VaultResource) -> &str {
    resource
        .value
        .get(skill_content_field(resource))
        .and_then(|value| value.as_str())
        .unwrap_or("")
}

pub fn skill_content_field(resource: &VaultResource) -> &'static str {
    if resource
        .value
        .get("content")
        .is_some_and(|value| value.is_string())
        || !resource
            .value
            .get("markdown")
            .is_some_and(|value| value.is_string())
    {
        "content"
    } else {
        "markdown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_only_documentation_matching_skill_conventions() {
        let resource = |kind: &str, id: &str, path: &str, category: &str| VaultResource {
            identity: format!("{kind}:{id}"),
            kind: kind.into(),
            id: id.into(),
            name: id.into(),
            relative_path: path.into(),
            value: serde_json::json!({"category": category}),
            references: vec![],
            fingerprint: String::new(),
            stale: false,
        };
        let resources = [
            resource("documentation", "a", "docs/a.md", "skill"),
            resource("documentation", "b", "skills/b.md", ""),
            resource("documentation", "skill-c", "docs/c.md", ""),
            resource("documentation", "other", "docs/other.md", ""),
            resource("skill", "skill-old", "skills/old.md", "skill"),
        ];
        assert_eq!(resources.iter().filter(|r| is_skill_resource(r)).count(), 3);
    }

    #[test]
    fn uses_the_existing_markdown_field_for_older_skills() {
        let mut resource = VaultResource {
            identity: "documentation:skill-workflow".into(),
            kind: "documentation".into(),
            id: "skill-workflow".into(),
            name: "Workflow".into(),
            relative_path: "skills/workflow.json".into(),
            value: serde_json::json!({"markdown": "**Existing rules**"}),
            references: vec![],
            fingerprint: String::new(),
            stale: false,
        };
        assert_eq!(skill_content_field(&resource), "markdown");
        assert_eq!(skill_content(&resource), "**Existing rules**");
        resource.value["content"] = serde_json::json!("");
        assert_eq!(skill_content_field(&resource), "content");
        assert_eq!(skill_content(&resource), "");
    }
}
