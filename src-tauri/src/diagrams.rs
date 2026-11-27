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

pub const DIAGRAM_SCHEMA_VERSION: u32 = 1;
pub const MAX_DIAGRAM_FILE_BYTES: u64 = 1024 * 1024;
pub const MAX_EXPORT_BINARY_BYTES: usize = 10 * 1024 * 1024;

pub const DIAGRAMS_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_diagram_metadata",
    sql: "
        CREATE TABLE IF NOT EXISTS diagram_metadata (
            id TEXT PRIMARY KEY,
            schema_version INTEGER NOT NULL,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            family TEXT NOT NULL,
            node_count INTEGER NOT NULL DEFAULT 0,
            edge_count INTEGER NOT NULL DEFAULT 0,
            file_path TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
    ",
}];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramDocumentRecord {
    pub schema_version: u32,
    pub id: String,
    pub revision: u32,
    pub name: String,
    pub family: String,
    #[serde(default)]
    pub orientation: String,
    #[serde(default)]
    pub nodes: Vec<Value>,
    #[serde(default)]
    pub edges: Vec<Value>,
    #[serde(default)]
    pub groups: Vec<Value>,
    #[serde(default)]
    pub layout: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mermaid_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guided_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramRecoveryWarning {
    pub file_path: String,
    pub code: String,
    pub message: String,
    pub preserved_corrupted_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramListReport {
    pub diagrams: Vec<DiagramDocumentRecord>,
    pub warnings: Vec<DiagramRecoveryWarning>,
}

pub fn apply_migrations(db: &Database) -> Result<(), AppError> {
    let _ = db.apply_migrations("diagrams", &DIAGRAMS_MIGRATIONS)?;
    Ok(())
}

pub fn validate_diagram_id(id: &str) -> Result<String, AppError> {
    let trimmed = id.trim();
    if trimmed.len() < 3
        || trimmed.len() > 80
        || trimmed.starts_with('.')
        || trimmed.ends_with('.')
        || trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::Application {
            code: "INVALID_DIAGRAM_ID",
            message: "diagram id must be 3..=80 safe lowercase ASCII characters".to_string(),
        });
    }
    Ok(trimmed.to_string())
}

pub fn validate_diagram_record(
    record: &DiagramDocumentRecord,
) -> Result<DiagramDocumentRecord, AppError> {
    if record.schema_version != DIAGRAM_SCHEMA_VERSION {
        return Err(AppError::Application {
            code: "UNSUPPORTED_DIAGRAM_SCHEMA",
            message: format!(
                "unsupported diagram schemaVersion {}; expected {DIAGRAM_SCHEMA_VERSION}",
                record.schema_version
            ),
        });
    }
    let id = validate_diagram_id(&record.id)?;
    let name = record.name.trim().to_string();
    if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err(AppError::validation(
            "diagram name must be 1..=120 non-control characters",
        ));
    }
    if record.nodes.len() > 1000 || record.edges.len() > 2500 {
        return Err(AppError::validation(
            "diagram exceeds safety limit of 1000 nodes or 2500 edges",
        ));
    }
    let mut clean = record.clone();
    clean.id = id;
    clean.name = name;
    clean.revision = record.revision.max(1);
    Ok(clean)
}

fn diagram_file_path(diagrams_dir: &Path, id: &str) -> PathBuf {
    diagrams_dir.join(format!("{id}.json"))
}

pub fn list_diagrams(db: &Database, diagrams_dir: &Path) -> Result<DiagramListReport, AppError> {
    fs::create_dir_all(diagrams_dir).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: format!(
            "failed to create diagrams dir '{}': {err}",
            diagrams_dir.display()
        ),
    })?;

    let mut diagrams = Vec::new();
    let mut warnings = Vec::new();
    let mut seen = HashSet::new();

    let mut entries: Vec<PathBuf> = fs::read_dir(diagrams_dir)
        .map_err(|err| AppError::Infrastructure {
            code: "DIAGRAM_DIR_READ_FAILED",
            message: err.to_string(),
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
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_DIAGRAM_FILE_BYTES {
            warnings.push(DiagramRecoveryWarning {
                file_path: path.display().to_string(),
                code: "DIAGRAM_TOO_LARGE".to_string(),
                message: "diagram file exceeds 1 MiB limit".to_string(),
                preserved_corrupted_path: None,
            });
            continue;
        }

        let parsed = fs::read_to_string(&path)
            .map_err(|e| AppError::Infrastructure {
                code: "DIAGRAM_READ_FAILED",
                message: e.to_string(),
            })
            .and_then(|raw| {
                serde_json::from_str::<DiagramDocumentRecord>(&raw)
                    .map_err(|e| AppError::Application {
                        code: "DIAGRAM_INVALID_JSON",
                        message: e.to_string(),
                    })
                    .and_then(|rec| validate_diagram_record(&rec))
            });

        match parsed {
            Ok(rec) => {
                if seen.insert(rec.id.clone()) {
                    diagrams.push(rec);
                }
            }
            Err(err) => {
                let preserved = atomic::preserve_corrupted_file(&path)
                    .ok()
                    .map(|p| p.display().to_string());
                warnings.push(DiagramRecoveryWarning {
                    file_path: path.display().to_string(),
                    code: err.code().to_string(),
                    message: err.message().to_string(),
                    preserved_corrupted_path: preserved,
                });
            }
        }
    }

    db.with_tx(|tx| {
        tx.execute("DELETE FROM diagram_metadata", [])
            .map_err(map_query_err)?;
        for d in &diagrams {
            let file_path = diagram_file_path(diagrams_dir, &d.id);
            let updated_at = d.updated_at.clone().unwrap_or_else(util::utc_now_rfc3339);
            tx.execute(
                "INSERT INTO diagram_metadata (id, schema_version, revision, name, family, node_count, edge_count, file_path, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    d.id,
                    d.schema_version,
                    d.revision,
                    d.name,
                    d.family,
                    d.nodes.len() as i64,
                    d.edges.len() as i64,
                    file_path.display().to_string(),
                    updated_at
                ],
            )
            .map_err(map_query_err)?;
        }
        Ok(())
    })?;

    Ok(DiagramListReport { diagrams, warnings })
}

pub fn save_diagram(
    db: &Database,
    diagrams_dir: &Path,
    record: DiagramDocumentRecord,
) -> Result<DiagramDocumentRecord, AppError> {
    fs::create_dir_all(diagrams_dir).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: err.to_string(),
    })?;
    let mut clean = validate_diagram_record(&record)?;
    let path = diagram_file_path(diagrams_dir, &clean.id);
    let now = util::utc_now_rfc3339();
    if path.is_file()
        && let Ok(raw) = fs::read_to_string(&path)
        && let Ok(existing) = serde_json::from_str::<DiagramDocumentRecord>(&raw)
    {
        clean.revision = existing.revision.saturating_add(1);
    }
    clean.updated_at = Some(now.clone());

    let serialized = serde_json::to_vec_pretty(&clean)
        .map_err(|err| AppError::internal(format!("failed to serialize diagram: {err}")))?;
    if serialized.len() as u64 > MAX_DIAGRAM_FILE_BYTES {
        return Err(AppError::validation("diagram exceeds 1 MiB limit"));
    }
    atomic::write_atomic(&path, &serialized)?;

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO diagram_metadata (id, schema_version, revision, name, family, node_count, edge_count, file_path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                schema_version = excluded.schema_version,
                revision = excluded.revision,
                name = excluded.name,
                family = excluded.family,
                node_count = excluded.node_count,
                edge_count = excluded.edge_count,
                file_path = excluded.file_path,
                updated_at = excluded.updated_at",
            params![
                clean.id,
                clean.schema_version,
                clean.revision,
                clean.name,
                clean.family,
                clean.nodes.len() as i64,
                clean.edges.len() as i64,
                path.display().to_string(),
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    Ok(clean)
}

pub fn delete_diagram(db: &Database, diagrams_dir: &Path, id: &str) -> Result<(), AppError> {
    let valid_id = validate_diagram_id(id)?;
    let path = diagram_file_path(diagrams_dir, &valid_id);
    if path.is_file() {
        fs::remove_file(&path).map_err(|err| AppError::Infrastructure {
            code: "DIAGRAM_DELETE_FAILED",
            message: err.to_string(),
        })?;
    }
    db.with_conn(|conn| {
        conn.execute(
            "DELETE FROM diagram_metadata WHERE id = ?1",
            params![valid_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn write_diagram_export_bytes(destination: &str, bytes: &[u8]) -> Result<String, AppError> {
    let trimmed = destination.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("export path cannot be empty"));
    }
    if bytes.len() > MAX_EXPORT_BINARY_BYTES {
        return Err(AppError::validation("exported asset exceeds 10 MiB limit"));
    }
    let path = Path::new(trimmed);
    atomic::write_atomic(path, bytes)?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_reloads_and_recovers_corrupted_diagram_files() {
        let root = std::env::temp_dir().join(format!("graphite_diag_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("diagrams");
        let db = Database::open(root.join("graphite.db"), root.join("backups")).expect("db");
        apply_migrations(&db).expect("migrations");

        let rec = DiagramDocumentRecord {
            schema_version: DIAGRAM_SCHEMA_VERSION,
            id: "diag.architecture.flow".to_string(),
            revision: 1,
            name: "Architecture Flow".to_string(),
            family: "flowchart".to_string(),
            orientation: "LR".to_string(),
            nodes: vec![serde_json::json!({ "id": "n1", "label": "UI" })],
            edges: vec![],
            groups: vec![],
            layout: serde_json::json!({ "snapToGrid": true }),
            mermaid_source: None,
            guided_data: None,
            updated_at: None,
        };

        let saved = save_diagram(&db, &dir, rec).expect("save");
        assert_eq!(saved.revision, 1);

        let updated = save_diagram(&db, &dir, saved.clone()).expect("rev 2");
        assert_eq!(updated.revision, 2);

        fs::write(dir.join("broken.json"), "{ invalid").expect("corrupt file");
        let report = list_diagrams(&db, &dir).expect("list recovers");
        assert_eq!(report.diagrams.len(), 1);
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].preserved_corrupted_path.is_some());

        delete_diagram(&db, &dir, "diag.architecture.flow").expect("delete");
        assert!(list_diagrams(&db, &dir).expect("empty").diagrams.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
