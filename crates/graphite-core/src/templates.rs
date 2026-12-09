use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppError;
use crate::storage::atomic;
use crate::storage::db::{Database, Migration, map_query_err};
use crate::storage::util;

pub const TEMPLATE_SCHEMA_VERSION: u32 = 1;
pub const MAX_TEMPLATE_FILE_BYTES: u64 = 512 * 1024;
pub const MAX_INPUT_FIELDS: usize = 64;
pub const MAX_TEMPLATE_TAGS: usize = 32;

pub const TEMPLATES_MIGRATIONS: [Migration; 2] = [
    Migration {
        version: 1,
        name: "create_template_metadata",
        sql: "
        CREATE TABLE IF NOT EXISTS template_metadata (
            id TEXT PRIMARY KEY,
            schema_version INTEGER NOT NULL,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL,
            category TEXT NOT NULL,
            tags_json TEXT NOT NULL DEFAULT '[]',
            output_kind TEXT NOT NULL,
            source TEXT NOT NULL,
            file_path TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
    ",
    },
    Migration {
        version: 2,
        name: "create_template_studio_drafts_and_prefs",
        sql: "
        CREATE TABLE IF NOT EXISTS template_studio_drafts (
            draft_id TEXT PRIMARY KEY,
            base_template_id TEXT,
            draft_json TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS template_preferences (
            template_id TEXT PRIMARY KEY,
            favorite INTEGER NOT NULL DEFAULT 0,
            archived INTEGER NOT NULL DEFAULT 0,
            last_used_at TEXT
        );
    ",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateCategory {
    Document,
    Plan,
    Study,
    Diagram,
    Math,
    Chart,
    Algorithm,
    Custom,
}

impl TemplateCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Plan => "plan",
            Self::Study => "study",
            Self::Diagram => "diagram",
            Self::Math => "math",
            Self::Chart => "chart",
            Self::Algorithm => "algorithm",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateSourceKind {
    Builtin,
    User,
    Imported,
}

impl TemplateSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::User => "user",
            Self::Imported => "imported",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOutputKind {
    Markdown,
    Mermaid,
    Latex,
    DiagramJson,
    ChartJson,
    AlgorithmConfig,
    Svg,
}

impl TemplateOutputKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Mermaid => "mermaid",
            Self::Latex => "latex",
            Self::DiagramJson => "diagram_json",
            Self::ChartJson => "chart_json",
            Self::AlgorithmConfig => "algorithm_config",
            Self::Svg => "svg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOutputMode {
    DeclarativeText,
    StructuredJson,
    DeclarativeSvg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateOutputDefinition {
    pub kind: TemplateOutputKind,
    pub mode: TemplateOutputMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplatePreviewConfig {
    pub sample_inputs: serde_json::Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateDefinition {
    pub schema_version: u32,
    pub id: String,
    pub revision: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub category: TemplateCategory,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_author")]
    pub author: String,
    pub source: TemplateSourceKind,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub inputs: Vec<Value>,
    pub output: TemplateOutputDefinition,
    #[serde(default)]
    pub preview: TemplatePreviewConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

fn default_author() -> String {
    "User".to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRecoveryWarning {
    pub file_path: String,
    pub code: String,
    pub message: String,
    pub preserved_corrupted_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateLoadReport {
    pub templates: Vec<TemplateDefinition>,
    pub warnings: Vec<TemplateRecoveryWarning>,
}

pub fn apply_migrations(db: &Database) -> Result<(), AppError> {
    let _ = db.apply_migrations("templates", &TEMPLATES_MIGRATIONS)?;
    Ok(())
}

pub fn validate_template_id(id: &str) -> Result<String, AppError> {
    let trimmed = id.trim();
    if trimmed.len() < 3 || trimmed.len() > 80 {
        return Err(AppError::Application {
            code: "INVALID_TEMPLATE_ID",
            message: "template id must be between 3 and 80 characters".to_string(),
        });
    }
    if trimmed.starts_with('.') || trimmed.ends_with('.') || trimmed.contains("..") {
        return Err(AppError::Application {
            code: "INVALID_TEMPLATE_ID",
            message: "template id contains unsafe dot sequence".to_string(),
        });
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::Application {
            code: "INVALID_TEMPLATE_ID",
            message:
                "template id may contain only lowercase ASCII letters, digits, '.', '_', or '-'"
                    .to_string(),
        });
    }
    Ok(trimmed.to_string())
}

fn ensure_mutable_user_id(id: &str, def: &TemplateDefinition) -> Result<(), AppError> {
    if id.starts_with("builtin.") || def.source == TemplateSourceKind::Builtin || def.read_only {
        return Err(AppError::Application {
            code: "BUILTIN_READ_ONLY",
            message: format!(
                "built-in template '{id}' is read-only; duplicate it to a new user template ID first"
            ),
        });
    }
    Ok(())
}

fn validate_field_key(key: &str) -> Result<(), AppError> {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return Err(AppError::validation("input field key cannot be empty"));
    };
    if !first.is_ascii_alphabetic() || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(AppError::validation(format!(
            "invalid input field key '{key}'; must start with ASCII letter and use [a-zA-Z0-9_]"
        )));
    }
    if key.len() > 64 {
        return Err(AppError::validation(format!(
            "input field key '{key}' exceeds 64 characters"
        )));
    }
    Ok(())
}

pub fn validate_template_definition(
    def: &TemplateDefinition,
) -> Result<TemplateDefinition, AppError> {
    if def.schema_version != TEMPLATE_SCHEMA_VERSION {
        return Err(AppError::Application {
            code: "UNSUPPORTED_TEMPLATE_SCHEMA",
            message: format!(
                "unsupported template schemaVersion {}; expected {TEMPLATE_SCHEMA_VERSION}",
                def.schema_version
            ),
        });
    }

    let id = validate_template_id(&def.id)?;
    if def.revision == 0 {
        return Err(AppError::validation("template revision must be >= 1"));
    }

    let name = def.name.trim().to_string();
    if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err(AppError::validation(
            "template name must be 1..=120 non-control characters",
        ));
    }

    let description = def.description.trim().to_string();
    if description.len() > 2000 {
        return Err(AppError::validation(
            "template description exceeds 2000 characters",
        ));
    }

    if def.tags.len() > MAX_TEMPLATE_TAGS {
        return Err(AppError::validation(format!(
            "template tags exceed maximum of {MAX_TEMPLATE_TAGS}"
        )));
    }
    let clean_tags: Vec<String> = def
        .tags
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t.len() <= 48 && !t.chars().any(char::is_control))
        .collect();

    if def.inputs.len() > MAX_INPUT_FIELDS {
        return Err(AppError::validation(format!(
            "template inputs exceed maximum of {MAX_INPUT_FIELDS}"
        )));
    }

    let mut seen_keys = HashSet::new();
    for raw_field in &def.inputs {
        let Some(obj) = raw_field.as_object() else {
            return Err(AppError::validation(
                "each template input must be an object",
            ));
        };
        let key = obj
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("template input missing string 'key'"))?;
        validate_field_key(key)?;
        if !seen_keys.insert(key.to_string()) {
            return Err(AppError::validation(format!(
                "duplicate template input field key '{key}'"
            )));
        }

        let field_type = obj
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation(format!("input '{key}' missing string 'type'")))?;
        if !matches!(
            field_type,
            "text"
                | "multiline"
                | "number"
                | "boolean"
                | "enum"
                | "color"
                | "list"
                | "record"
                | "table"
                | "asset_ref"
        ) {
            return Err(AppError::validation(format!(
                "unsupported input type '{field_type}' for field '{key}'"
            )));
        }
    }

    // Validate output mode compatibility
    match (def.output.kind, def.output.mode) {
        (
            TemplateOutputKind::Markdown | TemplateOutputKind::Mermaid | TemplateOutputKind::Latex,
            TemplateOutputMode::DeclarativeText,
        ) => {
            let body = def.output.template.as_deref().unwrap_or("");
            if body.is_empty() || body.len() > 200_000 {
                return Err(AppError::validation(
                    "declarative text template output body must be non-empty and <= 200 KiB",
                ));
            }
        }
        (
            TemplateOutputKind::DiagramJson
            | TemplateOutputKind::ChartJson
            | TemplateOutputKind::AlgorithmConfig,
            TemplateOutputMode::StructuredJson,
        )
        | (TemplateOutputKind::Svg, TemplateOutputMode::DeclarativeSvg) => {
            if def.output.spec.is_none() {
                return Err(AppError::validation(
                    "structured template output requires 'output.spec' definition",
                ));
            }
        }
        _ => {
            return Err(AppError::validation(format!(
                "incompatible template output kind '{}' and mode '{:?}'",
                def.output.kind.as_str(),
                def.output.mode
            )));
        }
    }

    let mut normalized = def.clone();
    normalized.id = id;
    normalized.name = name;
    normalized.description = description;
    normalized.tags = clean_tags;
    normalized.author = if def.author.trim().is_empty() {
        default_author()
    } else {
        def.author.trim().to_string()
    };
    Ok(normalized)
}

fn template_file_path(templates_dir: &Path, id: &str) -> PathBuf {
    templates_dir.join(format!("{id}.json"))
}

fn upsert_template_metadata(
    db: &Database,
    def: &TemplateDefinition,
    file_path: &Path,
) -> Result<(), AppError> {
    let tags_json = serde_json::to_string(&def.tags).unwrap_or_else(|_| "[]".to_string());
    let updated_at = def.updated_at.clone().unwrap_or_else(util::utc_now_rfc3339);
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO template_metadata
                (id, schema_version, revision, name, description, category, tags_json, output_kind, source, file_path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                schema_version = excluded.schema_version,
                revision = excluded.revision,
                name = excluded.name,
                description = excluded.description,
                category = excluded.category,
                tags_json = excluded.tags_json,
                output_kind = excluded.output_kind,
                source = excluded.source,
                file_path = excluded.file_path,
                updated_at = excluded.updated_at",
            params![
                def.id,
                def.schema_version,
                def.revision,
                def.name,
                def.description,
                def.category.as_str(),
                tags_json,
                def.output.kind.as_str(),
                def.source.as_str(),
                file_path.display().to_string(),
                updated_at,
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_user_templates(
    db: &Database,
    templates_dir: &Path,
) -> Result<TemplateLoadReport, AppError> {
    fs::create_dir_all(templates_dir).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: format!(
            "failed to create templates directory '{}': {err}",
            templates_dir.display()
        ),
    })?;

    let mut templates = Vec::new();
    let mut warnings = Vec::new();
    let mut seen_ids = HashSet::new();

    let mut entries: Vec<PathBuf> = fs::read_dir(templates_dir)
        .map_err(|err| AppError::Infrastructure {
            code: "TEMPLATE_DIR_READ_FAILED",
            message: format!("failed to scan '{}': {err}", templates_dir.display()),
        })?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    entries.sort();

    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") || name.contains(".corrupted.") {
            continue;
        }

        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(err) => {
                warnings.push(TemplateRecoveryWarning {
                    file_path: path.display().to_string(),
                    code: "TEMPLATE_READ_ERROR".to_string(),
                    message: format!("failed to inspect template file: {err}"),
                    preserved_corrupted_path: None,
                });
                continue;
            }
        };
        if meta.len() > MAX_TEMPLATE_FILE_BYTES {
            warnings.push(TemplateRecoveryWarning {
                file_path: path.display().to_string(),
                code: "TEMPLATE_TOO_LARGE".to_string(),
                message: "template file exceeds 512 KiB size limit".to_string(),
                preserved_corrupted_path: None,
            });
            continue;
        }

        let parsed = fs::read_to_string(&path)
            .map_err(|err| AppError::Infrastructure {
                code: "TEMPLATE_READ_ERROR",
                message: err.to_string(),
            })
            .and_then(|raw| {
                serde_json::from_str::<TemplateDefinition>(&raw)
                    .map_err(|err| AppError::Application {
                        code: "TEMPLATE_INVALID_JSON",
                        message: err.to_string(),
                    })
                    .and_then(|def| {
                        let valid = validate_template_definition(&def)?;
                        ensure_mutable_user_id(&valid.id, &valid)?;
                        Ok(valid)
                    })
            });

        match parsed {
            Ok(def) => {
                if !seen_ids.insert(def.id.clone()) {
                    warnings.push(TemplateRecoveryWarning {
                        file_path: path.display().to_string(),
                        code: "DUPLICATE_TEMPLATE_ID".to_string(),
                        message: format!("duplicate template id '{}' ignored", def.id),
                        preserved_corrupted_path: None,
                    });
                    continue;
                }
                templates.push(def);
            }
            Err(err) => {
                let preserved = atomic::preserve_corrupted_file(&path)
                    .ok()
                    .map(|p| p.display().to_string());
                warnings.push(TemplateRecoveryWarning {
                    file_path: path.display().to_string(),
                    code: err.code().to_string(),
                    message: err.message().to_string(),
                    preserved_corrupted_path: preserved,
                });
            }
        }
    }

    // Reconcile SQLite index cleanly from portable files on disk.
    db.with_tx(|tx| {
        tx.execute("DELETE FROM template_metadata", [])
            .map_err(map_query_err)?;
        for def in &templates {
            let file_path = template_file_path(templates_dir, &def.id);
            let tags_json = serde_json::to_string(&def.tags).unwrap_or_else(|_| "[]".to_string());
            let updated_at = def
                .updated_at
                .clone()
                .unwrap_or_else(util::utc_now_rfc3339);
            tx.execute(
                "INSERT INTO template_metadata
                    (id, schema_version, revision, name, description, category, tags_json, output_kind, source, file_path, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    def.id,
                    def.schema_version,
                    def.revision,
                    def.name,
                    def.description,
                    def.category.as_str(),
                    tags_json,
                    def.output.kind.as_str(),
                    def.source.as_str(),
                    file_path.display().to_string(),
                    updated_at,
                ],
            )
            .map_err(map_query_err)?;
        }
        Ok(())
    })?;

    Ok(TemplateLoadReport {
        templates,
        warnings,
    })
}

pub fn get_user_template(templates_dir: &Path, id: &str) -> Result<TemplateDefinition, AppError> {
    let valid_id = validate_template_id(id)?;
    let path = template_file_path(templates_dir, &valid_id);
    let raw = fs::read_to_string(&path).map_err(|err| AppError::Application {
        code: "TEMPLATE_NOT_FOUND",
        message: format!("template '{valid_id}' could not be read: {err}"),
    })?;
    let def: TemplateDefinition =
        serde_json::from_str(&raw).map_err(|err| AppError::Application {
            code: "TEMPLATE_INVALID_JSON",
            message: format!("template '{valid_id}' JSON is invalid: {err}"),
        })?;
    validate_template_definition(&def)
}

pub fn save_user_template(
    db: &Database,
    templates_dir: &Path,
    definition: TemplateDefinition,
    expected_revision: Option<u32>,
    create_only: bool,
) -> Result<TemplateDefinition, AppError> {
    fs::create_dir_all(templates_dir).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: format!(
            "failed to create templates directory '{}': {err}",
            templates_dir.display()
        ),
    })?;

    let mut clean = validate_template_definition(&definition)?;
    ensure_mutable_user_id(&clean.id, &clean)?;

    let path = template_file_path(templates_dir, &clean.id);
    let now = util::utc_now_rfc3339();

    if path.exists() {
        if create_only {
            return Err(AppError::Application {
                code: "DUPLICATE_TEMPLATE_ID",
                message: format!("a template with id '{}' already exists", clean.id),
            });
        }
        let existing = get_user_template(templates_dir, &clean.id)?;
        if let Some(expected) = expected_revision
            && existing.revision != expected
        {
            return Err(AppError::Application {
                code: "TEMPLATE_REVISION_CONFLICT",
                message: format!(
                    "template '{}' is at revision {}, expected {expected}",
                    clean.id, existing.revision
                ),
            });
        }
        clean.revision = existing.revision.saturating_add(1);
        clean.created_at = existing.created_at.or_else(|| Some(now.clone()));
    } else {
        clean.revision = clean.revision.max(1);
        clean.created_at = Some(clean.created_at.clone().unwrap_or_else(|| now.clone()));
    }
    clean.updated_at = Some(now);

    let json = serde_json::to_vec_pretty(&clean)
        .map_err(|err| AppError::internal(format!("failed to serialize template: {err}")))?;
    if json.len() as u64 > MAX_TEMPLATE_FILE_BYTES {
        return Err(AppError::validation(
            "serialized template exceeds 512 KiB limit",
        ));
    }

    atomic::write_atomic(&path, &json)?;
    upsert_template_metadata(db, &clean, &path)?;
    Ok(clean)
}

pub fn delete_user_template(db: &Database, templates_dir: &Path, id: &str) -> Result<(), AppError> {
    let valid_id = validate_template_id(id)?;
    if valid_id.starts_with("builtin.") {
        return Err(AppError::Application {
            code: "BUILTIN_READ_ONLY",
            message: format!("built-in template '{valid_id}' cannot be deleted"),
        });
    }

    let path = template_file_path(templates_dir, &valid_id);
    if !path.is_file() {
        return Err(AppError::Application {
            code: "TEMPLATE_NOT_FOUND",
            message: format!("template '{valid_id}' was not found"),
        });
    }

    fs::remove_file(&path).map_err(|err| AppError::Infrastructure {
        code: "TEMPLATE_DELETE_FAILED",
        message: format!("failed to delete template '{valid_id}': {err}"),
    })?;

    db.with_conn(|conn| {
        conn.execute(
            "DELETE FROM template_metadata WHERE id = ?1",
            params![valid_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn import_template_json(
    db: &Database,
    templates_dir: &Path,
    raw_json: &str,
    override_id: Option<&str>,
) -> Result<TemplateDefinition, AppError> {
    if raw_json.len() as u64 > MAX_TEMPLATE_FILE_BYTES {
        return Err(AppError::validation(
            "imported template JSON exceeds 512 KiB size limit",
        ));
    }

    let mut def: TemplateDefinition =
        serde_json::from_str(raw_json).map_err(|err| AppError::Application {
            code: "TEMPLATE_INVALID_JSON",
            message: format!("invalid template JSON: {err}"),
        })?;

    if let Some(new_id) = override_id.map(str::trim).filter(|s| !s.is_empty()) {
        def.id = new_id.to_string();
    }
    def.source = TemplateSourceKind::Imported;
    def.read_only = false;

    save_user_template(db, templates_dir, def, None, true)
}

pub fn export_template_json(templates_dir: &Path, id: &str) -> Result<String, AppError> {
    let def = get_user_template(templates_dir, id)?;
    serde_json::to_string_pretty(&def)
        .map_err(|err| AppError::internal(format!("failed to serialize template export: {err}")))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplatePreferenceRecord {
    pub template_id: String,
    pub favorite: bool,
    pub archived: bool,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioDraftRecord {
    pub draft_id: String,
    pub base_template_id: Option<String>,
    pub draft_json: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateReferenceSummary {
    pub template_id: String,
    pub draft_references: u32,
}

pub fn list_template_preferences(db: &Database) -> Result<Vec<TemplatePreferenceRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT template_id, favorite, archived, last_used_at
                 FROM template_preferences",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                let fav: i64 = row.get(1)?;
                let arch: i64 = row.get(2)?;
                Ok(TemplatePreferenceRecord {
                    template_id: row.get(0)?,
                    favorite: fav != 0,
                    archived: arch != 0,
                    last_used_at: row.get(3)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn set_template_preference(
    db: &Database,
    template_id: &str,
    favorite: Option<bool>,
    archived: Option<bool>,
    mark_used: bool,
) -> Result<TemplatePreferenceRecord, AppError> {
    let valid_id = validate_template_id(template_id)?;
    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        let existing: Option<(i64, i64, Option<String>)> = conn
            .query_row(
                "SELECT favorite, archived, last_used_at FROM template_preferences WHERE template_id = ?1",
                params![valid_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok();

        let next_fav = favorite.unwrap_or_else(|| existing.as_ref().is_some_and(|e| e.0 != 0));
        let next_arch = archived.unwrap_or_else(|| existing.as_ref().is_some_and(|e| e.1 != 0));
        let next_used = if mark_used {
            Some(now)
        } else {
            existing.and_then(|e| e.2)
        };

        conn.execute(
            "INSERT INTO template_preferences (template_id, favorite, archived, last_used_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(template_id) DO UPDATE SET
                favorite = excluded.favorite,
                archived = excluded.archived,
                last_used_at = excluded.last_used_at",
            params![
                valid_id,
                if next_fav { 1 } else { 0 },
                if next_arch { 1 } else { 0 },
                next_used
            ],
        )
        .map_err(map_query_err)?;

        Ok(TemplatePreferenceRecord {
            template_id: valid_id,
            favorite: next_fav,
            archived: next_arch,
            last_used_at: next_used,
        })
    })
}

pub fn list_studio_drafts(db: &Database) -> Result<Vec<StudioDraftRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT draft_id, base_template_id, draft_json, updated_at
                 FROM template_studio_drafts
                 ORDER BY updated_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(StudioDraftRecord {
                    draft_id: row.get(0)?,
                    base_template_id: row.get(1)?,
                    draft_json: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn save_studio_draft(
    db: &Database,
    draft_id: &str,
    base_template_id: Option<&str>,
    draft_json: &str,
) -> Result<StudioDraftRecord, AppError> {
    let valid_draft_id = validate_template_id(draft_id)?;
    if draft_json.len() as u64 > MAX_TEMPLATE_FILE_BYTES {
        return Err(AppError::validation("studio draft exceeds 512 KiB limit"));
    }
    let now = util::utc_now_rfc3339();
    let base_clean = base_template_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO template_studio_drafts (draft_id, base_template_id, draft_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(draft_id) DO UPDATE SET
                base_template_id = excluded.base_template_id,
                draft_json = excluded.draft_json,
                updated_at = excluded.updated_at",
            params![valid_draft_id, base_clean, draft_json, now],
        )
        .map_err(map_query_err)?;
        Ok(StudioDraftRecord {
            draft_id: valid_draft_id,
            base_template_id: base_clean,
            draft_json: draft_json.to_string(),
            updated_at: now,
        })
    })
}

pub fn delete_studio_draft(db: &Database, draft_id: &str) -> Result<(), AppError> {
    let valid_id = validate_template_id(draft_id)?;
    db.with_conn(|conn| {
        conn.execute(
            "DELETE FROM template_studio_drafts WHERE draft_id = ?1",
            params![valid_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn check_template_references(
    db: &Database,
    template_id: &str,
) -> Result<TemplateReferenceSummary, AppError> {
    let valid_id = validate_template_id(template_id)?;
    let draft_references: u32 = db.with_conn(|conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM template_studio_drafts WHERE base_template_id = ?1",
            params![valid_id],
            |row| row.get(0),
        )
        .map_err(map_query_err)
    })?;
    Ok(TemplateReferenceSummary {
        template_id: valid_id,
        draft_references,
    })
}

pub fn export_generated_source_file(destination: &str, content: &str) -> Result<String, AppError> {
    let trimmed = destination.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "export destination path cannot be empty",
        ));
    }
    if content.len() > 2 * 1024 * 1024 {
        return Err(AppError::validation(
            "generated source exceeds 2 MiB export limit",
        ));
    }
    let path = Path::new(trimmed);
    atomic::write_atomic(path, content.as_bytes())?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_markdown_template(id: &str) -> TemplateDefinition {
        TemplateDefinition {
            schema_version: TEMPLATE_SCHEMA_VERSION,
            id: id.to_string(),
            revision: 1,
            name: "Custom Study Sheet".to_string(),
            description: "Reusable study template".to_string(),
            category: TemplateCategory::Study,
            tags: vec!["study".to_string(), "notes".to_string()],
            author: "Tester".to_string(),
            source: TemplateSourceKind::User,
            read_only: false,
            inputs: vec![serde_json::json!({
                "key": "topic",
                "label": "Topic",
                "type": "text",
                "required": true,
                "defaultValue": "Binary Search"
            })],
            output: TemplateOutputDefinition {
                kind: TemplateOutputKind::Markdown,
                mode: TemplateOutputMode::DeclarativeText,
                template: Some("# {{topic}}\n".to_string()),
                spec: None,
            },
            preview: TemplatePreviewConfig::default(),
            created_at: None,
            updated_at: None,
        }
    }

    fn setup_env(label: &str) -> (PathBuf, Database, PathBuf) {
        let root = std::env::temp_dir().join(format!("{label}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let templates_dir = root.join("templates");
        let db = Database::open(root.join("graphite.db"), root.join("backups")).expect("db");
        apply_migrations(&db).expect("migrations");
        (root, db, templates_dir)
    }

    #[test]
    fn saves_reloads_detects_revision_conflicts_and_protects_builtins() {
        let (root, db, templates_dir) = setup_env("graphite_tpl_crud");

        // Built-in ID must be rejected as read-only
        let builtin_attempt = sample_markdown_template("builtin.doc.project-overview");
        let err = save_user_template(&db, &templates_dir, builtin_attempt, None, true)
            .expect_err("builtin must fail");
        assert_eq!(err.code(), "BUILTIN_READ_ONLY");

        // Save user template rev 1
        let saved = save_user_template(
            &db,
            &templates_dir,
            sample_markdown_template("usr.study.sheet"),
            None,
            true,
        )
        .expect("initial save");
        assert_eq!(saved.revision, 1);

        // Duplicate create_only rejected
        let dup = save_user_template(
            &db,
            &templates_dir,
            sample_markdown_template("usr.study.sheet"),
            None,
            true,
        )
        .expect_err("duplicate rejected");
        assert_eq!(dup.code(), "DUPLICATE_TEMPLATE_ID");

        // Update with matching expectedRevision=1 increments to 2
        let mut updated_input = saved.clone();
        updated_input.name = "Updated Study Sheet".to_string();
        let rev2 = save_user_template(&db, &templates_dir, updated_input.clone(), Some(1), false)
            .expect("rev 2");
        assert_eq!(rev2.revision, 2);

        // Stale update with expectedRevision=1 fails cleanly
        let conflict = save_user_template(&db, &templates_dir, updated_input, Some(1), false)
            .expect_err("stale revision must conflict");
        assert_eq!(conflict.code(), "TEMPLATE_REVISION_CONFLICT");

        // Export & re-import with override ID works portably
        let exported = export_template_json(&templates_dir, "usr.study.sheet").expect("export");
        let imported =
            import_template_json(&db, &templates_dir, &exported, Some("usr.study.sheet_copy"))
                .expect("import copy");
        assert_eq!(imported.source, TemplateSourceKind::Imported);
        assert_eq!(imported.revision, 2);

        let report = list_user_templates(&db, &templates_dir).expect("list");
        assert_eq!(report.templates.len(), 2);
        assert!(report.warnings.is_empty());

        delete_user_template(&db, &templates_dir, "usr.study.sheet_copy").expect("delete");
        assert_eq!(
            list_user_templates(&db, &templates_dir)
                .expect("list")
                .templates
                .len(),
            1
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preserves_corrupted_template_files_and_rejects_unsupported_schema() {
        let (root, db, templates_dir) = setup_env("graphite_tpl_recovery");
        fs::create_dir_all(&templates_dir).expect("dir");

        let corrupt_path = templates_dir.join("broken.json");
        fs::write(&corrupt_path, "{ not valid json").expect("write broken");

        let bad_schema = serde_json::json!({
            "schemaVersion": 99,
            "id": "usr.future.schema",
            "revision": 1,
            "name": "Future Template",
            "category": "document",
            "source": "user",
            "output": { "kind": "markdown", "mode": "declarative_text", "template": "# Hi" }
        });
        let future_path = templates_dir.join("usr.future.schema.json");
        fs::write(&future_path, bad_schema.to_string()).expect("write bad schema");

        let report = list_user_templates(&db, &templates_dir).expect("scan recovers");
        assert!(report.templates.is_empty());
        assert_eq!(report.warnings.len(), 2);
        assert!(
            report
                .warnings
                .iter()
                .all(|w| w.preserved_corrupted_path.is_some())
        );
        assert!(!corrupt_path.exists());

        let preserved_count = fs::read_dir(&templates_dir)
            .expect("read dir")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupted."))
            .count();
        assert_eq!(preserved_count, 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn persists_studio_drafts_preferences_and_reference_counts() {
        let (root, db, _templates_dir) = setup_env("graphite_tpl_studio_meta");

        let pref = set_template_preference(
            &db,
            "builtin.doc.project-overview",
            Some(true),
            Some(false),
            true,
        )
        .expect("pref saved");
        assert!(pref.favorite);
        assert!(!pref.archived);
        assert!(pref.last_used_at.is_some());
        assert_eq!(list_template_preferences(&db).expect("prefs").len(), 1);

        let draft = save_studio_draft(
            &db,
            "draft.sample",
            Some("usr.study.sheet"),
            "{ \"partial\": true }",
        )
        .expect("draft saved");
        assert_eq!(draft.draft_id, "draft.sample");
        assert_eq!(list_studio_drafts(&db).expect("drafts").len(), 1);

        let refs = check_template_references(&db, "usr.study.sheet").expect("refs");
        assert_eq!(refs.draft_references, 1);

        delete_studio_draft(&db, "draft.sample").expect("delete draft");
        assert!(list_studio_drafts(&db).expect("empty").is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
