use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

use graphite_core::vault::{VaultInventory, is_resource_identity, is_safe_relative_path};
use serde::Deserialize;

const MAX_PLAN_BYTES: u64 = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BlueprintPlan {
    schema_version: u32,
    intent: String,
    changes: Vec<Change>,
    #[serde(default)]
    verification: Vec<String>,
    #[serde(default)]
    questions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Change {
    action: Action,
    identity: String,
    summary: String,
    relative_path: Option<String>,
    references: Option<Vec<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Add,
    Edit,
    Remove,
}

pub fn preview_plan(
    root: &Path,
    inventory: &VaultInventory,
    path: &Path,
) -> Result<String, String> {
    let mut raw = String::new();
    File::open(path)
        .and_then(|file| file.take(MAX_PLAN_BYTES + 1).read_to_string(&mut raw))
        .map_err(|error| format!("Could not read blueprint proposal: {error}"))?;
    if raw.len() as u64 > MAX_PLAN_BYTES {
        return Err("Blueprint proposal exceeds 1 MiB.".into());
    }
    let plan: BlueprintPlan = serde_json::from_str(&raw)
        .map_err(|error| format!("Invalid blueprint proposal: {error}"))?;
    let root = root
        .canonicalize()
        .map_err(|error| format!("Could not resolve the vault root: {error}"))?;
    render_plan(&root, inventory, &plan)
}

fn render_plan(
    root: &Path,
    inventory: &VaultInventory,
    plan: &BlueprintPlan,
) -> Result<String, String> {
    if plan.schema_version != 1 || plan.intent.trim().is_empty() || plan.changes.is_empty() {
        return Err("A proposal needs schemaVersion 1, an intent, and at least one change.".into());
    }
    let existing: BTreeMap<_, _> = inventory
        .resources
        .iter()
        .map(|resource| (resource.identity.as_str(), resource))
        .collect();
    let mut proposed = BTreeMap::new();
    let mut occupied_paths = BTreeSet::new();
    let mut additions_by_path = BTreeMap::<_, usize>::new();
    for change in &plan.changes {
        let id = change.identity.as_str();
        if !is_resource_identity(id) || change.summary.trim().is_empty() {
            return Err(format!("Change '{id}' needs a valid identity and summary."));
        }
        if proposed.insert(id, change).is_some() {
            return Err(format!("Multiple changes refer to '{id}'."));
        }
        if change.action == Action::Add {
            if existing.contains_key(id) {
                return Err(format!("Cannot add '{id}': it already exists."));
            }
            let path = change.relative_path.as_deref().unwrap_or_default();
            if !is_safe_relative_path(path) || !path.ends_with(".json") {
                return Err(format!(
                    "Add '{id}' needs a vault-relative JSON source path."
                ));
            }
            let key = addition_path_key(path);
            if addition_targets_existing_file(root, path)? {
                occupied_paths.insert(key.clone());
            }
            *additions_by_path.entry(key).or_default() += 1;
        } else if !existing.contains_key(id) || change.relative_path.is_some() {
            return Err(format!(
                "Edit or remove '{id}' needs an existing resource identity without a source path override."
            ));
        }
    }
    for change in &plan.changes {
        if change.action == Action::Remove && change.references.is_some() {
            return Err(format!(
                "Remove '{}' cannot declare outgoing references.",
                change.identity
            ));
        }
        for target in change.references.iter().flatten() {
            let found = proposed.get(target.as_str()).map_or_else(
                || existing.contains_key(target.as_str()),
                |change| change.action != Action::Remove,
            );
            if !found {
                return Err(format!(
                    "'{}' proposes an unavailable target '{target}'.",
                    change.identity
                ));
            }
        }
    }
    let is_removed = |id: &str| {
        proposed
            .get(id)
            .is_some_and(|change| change.action == Action::Remove)
    };
    if let Some(entry) = &inventory.manifest.entry
        && is_removed(entry)
    {
        return Err(format!(
            "Cannot remove '{entry}' while it is the vault entry in graphite.json."
        ));
    }
    for resource in &inventory.resources {
        let owner = resource.identity.as_str();
        if is_removed(owner) {
            continue;
        }
        let references = proposed
            .get(owner)
            .and_then(|change| change.references.as_ref())
            .unwrap_or(&resource.references);
        if let Some(target) = references.iter().find(|target| is_removed(target)) {
            return Err(format!(
                "'{owner}' still references '{target}'. Include an edit to its outgoing references before removing '{target}'."
            ));
        }
    }

    let mut output = format!(
        "# Blueprint proposal\n\nVault: {}\n\n## Intent\n\n{}\n\n## Changes\n",
        markdown_text(&inventory.manifest.name),
        markdown_text(&plan.intent),
    );
    for change in &plan.changes {
        let action = match change.action {
            Action::Add => "Add",
            Action::Edit => "Edit",
            Action::Remove => "Remove",
        };
        let current = existing.get(change.identity.as_str());
        let path = change
            .relative_path
            .as_deref()
            .or_else(|| current.map(|resource| resource.relative_path.as_str()))
            .unwrap_or_default();
        let _ = write!(
            output,
            "\n### {action} {}\n\nSource: {}\n\n{}\n",
            markdown_text(&change.identity),
            markdown_text(path),
            markdown_text(&change.summary)
        );
        if change.action == Action::Add {
            let key = addition_path_key(path);
            if occupied_paths.contains(&key) {
                let _ = writeln!(
                    output,
                    "- Source file already exists. Confirm how the new resource will be added to it."
                );
            }
            if additions_by_path.get(&key).is_some_and(|count| *count > 1) {
                let _ = writeln!(
                    output,
                    "- This proposal adds multiple resources at this path. Confirm how they will share the file."
                );
            }
        }
        if let Some(references) = &change.references {
            let after: BTreeSet<_> = references.iter().map(String::as_str).collect();
            let before: BTreeSet<_> = current
                .into_iter()
                .flat_map(|resource| resource.references.iter().map(String::as_str))
                .collect();
            for id in after.difference(&before) {
                let _ = writeln!(output, "- Add reference to {}", markdown_text(id));
            }
            for id in before.difference(&after) {
                let _ = writeln!(output, "- Remove reference to {}", markdown_text(id));
            }
        }
    }
    for (heading, items) in [
        ("Verification", &plan.verification),
        ("Open questions", &plan.questions),
    ] {
        if items.is_empty() {
            continue;
        }
        let _ = write!(output, "\n## {heading}\n\n");
        for item in items {
            let _ = writeln!(output, "- {}", markdown_text(item));
        }
    }
    Ok(output)
}

fn addition_path_key(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_owned()
    }
}

fn addition_targets_existing_file(root: &Path, path: &str) -> Result<bool, String> {
    let mut segments = path.split('/').peekable();
    let mut current = root.to_owned();
    while let Some(segment) = segments.next() {
        current.push(segment);
        let metadata = match fs::symlink_metadata(&current) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format!("Could not inspect proposal path '{path}': {error}")),
        };
        if metadata.file_type().is_symlink() {
            return Err(format!("Proposal path '{path}' crosses a symbolic link."));
        }
        if segments.peek().is_none() && metadata.is_file() {
            return Ok(true);
        }
        if segments.peek().is_none() || !metadata.is_dir() {
            return Err(format!(
                "Proposal path '{path}' conflicts with an existing file or directory."
            ));
        }
        let directory = current
            .canonicalize()
            .map_err(|error| format!("Could not resolve proposal path '{path}': {error}"))?;
        if !directory.starts_with(root) {
            return Err(format!("Proposal path '{path}' leaves the vault."));
        }
    }
    Ok(false)
}

fn markdown_text(input: &str) -> String {
    let mut output = String::new();
    for (index, word) in input.split_whitespace().enumerate() {
        if index > 0 {
            output.push(' ');
        }
        for character in word.chars() {
            if matches!(
                character,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '#' | '!' | '$'
            ) {
                output.push('\\');
            }
            output.push(character);
        }
    }
    output
}
