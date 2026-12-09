use graphite_core::vault::VaultResource;

#[derive(Debug, Clone)]
pub struct SkillSummary {
    pub identity: String,
    pub name: String,
    pub description: String,
}

pub fn is_skill_resource(resource: &VaultResource) -> bool {
    resource.kind == "documentation"
        && (resource.value.get("category").and_then(|v| v.as_str()) == Some("skill")
            || resource.relative_path.starts_with("skills/")
            || resource.id.starts_with("skill-"))
}

pub fn extract_skills(resources: &[VaultResource]) -> Vec<SkillSummary> {
    resources
        .iter()
        .filter(|r| is_skill_resource(r))
        .map(|r| SkillSummary {
            identity: r.identity.clone(),
            name: r.name.clone(),
            description: r
                .value
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        })
        .collect()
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
        let skills = extract_skills(&[
            resource("documentation", "a", "docs/a.md", "skill"),
            resource("documentation", "b", "skills/b.md", ""),
            resource("documentation", "skill-c", "docs/c.md", ""),
            resource("documentation", "other", "docs/other.md", ""),
            resource("skill", "skill-old", "skills/old.md", "skill"),
        ]);
        assert_eq!(skills.len(), 3);
    }
}
