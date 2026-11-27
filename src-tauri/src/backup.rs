use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::logging;
use crate::search;
use crate::storage::atomic;
use crate::storage::db::{Database, map_query_err};
use crate::storage::paths::AppDirectories;
use crate::storage::settings::{AppSettings, SettingsStore, validate_settings};
use crate::storage::util;

pub const BACKUP_SCHEMA_VERSION: u32 = 1;
pub const MAX_BACKUP_BUNDLE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_APP_DOC_EXPORT_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupProjectRow {
    id: String,
    name: String,
    description: String,
    color: Option<String>,
    icon: Option<String>,
    status: String,
    pinned: i64,
    sort_order: i64,
    primary_dir: Option<String>,
    ignored_dirs: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupProjectDirRow {
    id: String,
    project_id: String,
    path: String,
    label: String,
    sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupProjectResourceRow {
    id: String,
    project_id: String,
    kind: String,
    title: String,
    target: String,
    pinned: i64,
    sort_order: i64,
    created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupProjectTaskRow {
    id: String,
    project_id: String,
    title: String,
    description: String,
    completed: i64,
    priority: String,
    due_date: Option<String>,
    created_at: String,
    completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupNoteRow {
    id: String,
    title: String,
    content: String,
    project_id: Option<String>,
    color: String,
    pinned: i64,
    archived: i64,
    is_open: i64,
    x: Option<i64>,
    y: Option<i64>,
    width: i64,
    height: i64,
    always_on_top: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupRecentDocRow {
    path: String,
    title: String,
    last_opened_at: String,
    open_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupAppDocument {
    file_name: String,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceBackupBundle {
    schema_version: u32,
    exported_at: String,
    settings: AppSettings,
    projects: Vec<BackupProjectRow>,
    project_directories: Vec<BackupProjectDirRow>,
    project_resources: Vec<BackupProjectResourceRow>,
    project_tasks: Vec<BackupProjectTaskRow>,
    sticky_notes: Vec<BackupNoteRow>,
    recent_documents: Vec<BackupRecentDocRow>,
    app_documents: Vec<BackupAppDocument>,
    external_linked_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportSummary {
    pub output_path: String,
    pub exported_at: String,
    pub project_count: usize,
    pub task_count: usize,
    pub note_count: usize,
    pub app_document_count: usize,
    pub external_linked_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSummary {
    pub bundle_path: String,
    pub safety_backup_path: String,
    pub projects_imported: usize,
    pub tasks_imported: usize,
    pub notes_imported: usize,
    pub app_documents_restored: usize,
    pub external_linked_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceSummary {
    pub cleared_cache_entries: usize,
    pub pruned_log_files: usize,
    pub indexed_search_items: u32,
}

fn validate_safe_filename(name: &str) -> Result<(), AppError> {
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) if !name.is_empty() && !name.contains(['/', '\\']) => {
            Ok(())
        }
        _ => Err(AppError::validation(format!(
            "unsafe document filename in backup bundle: '{name}'"
        ))),
    }
}

pub fn export_workspace_bundle(
    db: &Database,
    settings_store: &SettingsStore,
    paths: &AppDirectories,
    destination: Option<&str>,
) -> Result<BackupExportSummary, AppError> {
    let settings = settings_store.get()?;
    let mut external_paths = BTreeSet::new();

    let (projects, project_directories, project_resources, project_tasks, sticky_notes, recent_documents) =
        db.with_conn(|conn| {
            let mut projects = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, name, description, color, icon, status, pinned, sort_order,
                                primary_dir, ignored_dirs, created_at, updated_at
                         FROM projects",
                    )
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupProjectRow {
                            id: row.get(0)?,
                            name: row.get(1)?,
                            description: row.get(2)?,
                            color: row.get(3)?,
                            icon: row.get(4)?,
                            status: row.get(5)?,
                            pinned: row.get(6)?,
                            sort_order: row.get(7)?,
                            primary_dir: row.get(8)?,
                            ignored_dirs: row.get(9)?,
                            created_at: row.get(10)?,
                            updated_at: row.get(11)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    let row = item.map_err(map_query_err)?;
                    if let Some(ref p) = row.primary_dir
                        && !p.is_empty()
                    {
                        external_paths.insert(p.clone());
                    }
                    projects.push(row);
                }
            }

            let mut project_directories = Vec::new();
            {
                let mut stmt = conn
                    .prepare("SELECT id, project_id, path, label, sort_order FROM project_directories")
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupProjectDirRow {
                            id: row.get(0)?,
                            project_id: row.get(1)?,
                            path: row.get(2)?,
                            label: row.get(3)?,
                            sort_order: row.get(4)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    let row = item.map_err(map_query_err)?;
                    external_paths.insert(row.path.clone());
                    project_directories.push(row);
                }
            }

            let mut project_resources = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, project_id, kind, title, target, pinned, sort_order, created_at
                         FROM project_resources",
                    )
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupProjectResourceRow {
                            id: row.get(0)?,
                            project_id: row.get(1)?,
                            kind: row.get(2)?,
                            title: row.get(3)?,
                            target: row.get(4)?,
                            pinned: row.get(5)?,
                            sort_order: row.get(6)?,
                            created_at: row.get(7)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    let row = item.map_err(map_query_err)?;
                    if matches!(row.kind.as_str(), "file" | "markdown" | "directory") {
                        external_paths.insert(row.target.clone());
                    }
                    project_resources.push(row);
                }
            }

            let mut project_tasks = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, project_id, title, description, completed, priority, due_date, created_at, completed_at
                         FROM project_tasks",
                    )
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupProjectTaskRow {
                            id: row.get(0)?,
                            project_id: row.get(1)?,
                            title: row.get(2)?,
                            description: row.get(3)?,
                            completed: row.get(4)?,
                            priority: row.get(5)?,
                            due_date: row.get(6)?,
                            created_at: row.get(7)?,
                            completed_at: row.get(8)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    project_tasks.push(item.map_err(map_query_err)?);
                }
            }

            let mut sticky_notes = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, title, content, project_id, color, pinned, archived, is_open,
                                x, y, width, height, always_on_top, created_at, updated_at
                         FROM sticky_notes",
                    )
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupNoteRow {
                            id: row.get(0)?,
                            title: row.get(1)?,
                            content: row.get(2)?,
                            project_id: row.get(3)?,
                            color: row.get(4)?,
                            pinned: row.get(5)?,
                            archived: row.get(6)?,
                            is_open: row.get(7)?,
                            x: row.get(8)?,
                            y: row.get(9)?,
                            width: row.get(10)?,
                            height: row.get(11)?,
                            always_on_top: row.get(12)?,
                            created_at: row.get(13)?,
                            updated_at: row.get(14)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    sticky_notes.push(item.map_err(map_query_err)?);
                }
            }

            let mut recent_documents = Vec::new();
            {
                let mut stmt = conn
                    .prepare("SELECT path, title, last_opened_at, open_count FROM recent_documents")
                    .map_err(map_query_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupRecentDocRow {
                            path: row.get(0)?,
                            title: row.get(1)?,
                            last_opened_at: row.get(2)?,
                            open_count: row.get(3)?,
                        })
                    })
                    .map_err(map_query_err)?;
                for item in rows {
                    let row = item.map_err(map_query_err)?;
                    if !Path::new(&row.path).starts_with(&paths.documents_dir) {
                        external_paths.insert(row.path.clone());
                    }
                    recent_documents.push(row);
                }
            }

            Ok((
                projects,
                project_directories,
                project_resources,
                project_tasks,
                sticky_notes,
                recent_documents,
            ))
        })?;

    let mut app_documents = Vec::new();
    if let Ok(entries) = fs::read_dir(&paths.documents_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_APP_DOC_EXPORT_BYTES {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "md" | "markdown" | "txt")
                && let Ok(content) = fs::read_to_string(&path)
            {
                app_documents.push(BackupAppDocument {
                    file_name: name.to_string(),
                    content,
                });
            }
        }
    }

    let exported_at = util::utc_now_rfc3339();
    let external_linked_paths: Vec<String> = external_paths.into_iter().collect();
    let project_count = projects.len();
    let task_count = project_tasks.len();
    let note_count = sticky_notes.len();
    let app_document_count = app_documents.len();

    let bundle = WorkspaceBackupBundle {
        schema_version: BACKUP_SCHEMA_VERSION,
        exported_at: exported_at.clone(),
        settings,
        projects,
        project_directories,
        project_resources,
        project_tasks,
        sticky_notes,
        recent_documents,
        app_documents,
        external_linked_paths: external_linked_paths.clone(),
    };

    let target_path = match destination.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => PathBuf::from(custom),
        None => {
            let stamp = exported_at.replace(':', "-");
            paths
                .backups_dir
                .join(format!("graphite-export-{stamp}.json"))
        }
    };

    let serialized = serde_json::to_vec_pretty(&bundle)
        .map_err(|err| AppError::internal(format!("failed to serialize backup bundle: {err}")))?;
    atomic::write_atomic(&target_path, &serialized)?;

    Ok(BackupExportSummary {
        output_path: target_path.display().to_string(),
        exported_at,
        project_count,
        task_count,
        note_count,
        app_document_count,
        external_linked_paths,
    })
}

pub fn restore_workspace_bundle(
    db: &Database,
    settings_store: &SettingsStore,
    paths: &AppDirectories,
    bundle_path: &str,
) -> Result<RestoreSummary, AppError> {
    let source = Path::new(bundle_path.trim());
    let meta = fs::metadata(source).map_err(|err| AppError::Application {
        code: "BACKUP_NOT_FOUND",
        message: format!(
            "backup file '{}' could not be read: {err}",
            source.display()
        ),
    })?;
    if !meta.is_file() || meta.len() > MAX_BACKUP_BUNDLE_BYTES {
        return Err(AppError::validation(
            "backup file is missing or exceeds 50 MiB safety limit",
        ));
    }

    let raw = fs::read_to_string(source).map_err(|err| AppError::Infrastructure {
        code: "BACKUP_READ_ERROR",
        message: format!("failed to read backup file '{}': {err}", source.display()),
    })?;
    let bundle: WorkspaceBackupBundle =
        serde_json::from_str(&raw).map_err(|err| AppError::Application {
            code: "BACKUP_INVALID_FORMAT",
            message: format!("invalid backup bundle JSON: {err}"),
        })?;
    if bundle.schema_version != BACKUP_SCHEMA_VERSION {
        return Err(AppError::validation(format!(
            "unsupported backup schema version {}",
            bundle.schema_version
        )));
    }
    for doc in &bundle.app_documents {
        validate_safe_filename(&doc.file_name)?;
    }

    let validated_settings = validate_settings(bundle.settings.clone())?;
    let safety_backup = db.create_safety_backup("pre-restore")?;

    let mut projects_imported = 0_usize;
    let mut tasks_imported = 0_usize;
    let mut notes_imported = 0_usize;

    db.with_tx(|tx| {
        for p in &bundle.projects {
            tx.execute(
                "INSERT INTO projects (id, name, description, color, icon, status, pinned, sort_order, primary_dir, ignored_dirs, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   description = excluded.description,
                   color = excluded.color,
                   icon = excluded.icon,
                   status = excluded.status,
                   pinned = excluded.pinned,
                   sort_order = excluded.sort_order,
                   primary_dir = excluded.primary_dir,
                   ignored_dirs = excluded.ignored_dirs,
                   updated_at = excluded.updated_at",
                params![
                    p.id,
                    p.name,
                    p.description,
                    p.color,
                    p.icon,
                    p.status,
                    p.pinned,
                    p.sort_order,
                    p.primary_dir,
                    p.ignored_dirs,
                    p.created_at,
                    p.updated_at,
                ],
            )
            .map_err(map_query_err)?;
            projects_imported += 1;
        }

        for d in &bundle.project_directories {
            tx.execute(
                "INSERT OR REPLACE INTO project_directories (id, project_id, path, label, sort_order)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![d.id, d.project_id, d.path, d.label, d.sort_order],
            )
            .map_err(map_query_err)?;
        }

        for r in &bundle.project_resources {
            tx.execute(
                "INSERT OR REPLACE INTO project_resources (id, project_id, kind, title, target, pinned, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    r.id,
                    r.project_id,
                    r.kind,
                    r.title,
                    r.target,
                    r.pinned,
                    r.sort_order,
                    r.created_at
                ],
            )
            .map_err(map_query_err)?;
        }

        for t in &bundle.project_tasks {
            tx.execute(
                "INSERT OR REPLACE INTO project_tasks (id, project_id, title, description, completed, priority, due_date, created_at, completed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    t.id,
                    t.project_id,
                    t.title,
                    t.description,
                    t.completed,
                    t.priority,
                    t.due_date,
                    t.created_at,
                    t.completed_at
                ],
            )
            .map_err(map_query_err)?;
            tasks_imported += 1;
        }

        for n in &bundle.sticky_notes {
            tx.execute(
                "INSERT OR REPLACE INTO sticky_notes (id, title, content, project_id, color, pinned, archived, is_open, x, y, width, height, always_on_top, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    n.id,
                    n.title,
                    n.content,
                    n.project_id,
                    n.color,
                    n.pinned,
                    n.archived,
                    n.is_open,
                    n.x,
                    n.y,
                    n.width,
                    n.height,
                    n.always_on_top,
                    n.created_at,
                    n.updated_at
                ],
            )
            .map_err(map_query_err)?;
            notes_imported += 1;
        }

        for doc in &bundle.recent_documents {
            tx.execute(
                "INSERT OR REPLACE INTO recent_documents (path, title, last_opened_at, open_count)
                 VALUES (?1, ?2, ?3, ?4)",
                params![doc.path, doc.title, doc.last_opened_at, doc.open_count],
            )
            .map_err(map_query_err)?;
        }

        Ok(())
    })?;

    let mut app_documents_restored = 0_usize;
    for doc in &bundle.app_documents {
        let dest = paths.documents_dir.join(&doc.file_name);
        atomic::write_atomic(&dest, doc.content.as_bytes())?;
        app_documents_restored += 1;
    }

    let _ = settings_store.replace_all(validated_settings)?;
    let _ = search::rebuild_search_index(db, paths)?;

    Ok(RestoreSummary {
        bundle_path: source.display().to_string(),
        safety_backup_path: safety_backup.display().to_string(),
        projects_imported,
        tasks_imported,
        notes_imported,
        app_documents_restored,
        external_linked_paths: bundle.external_linked_paths,
    })
}

pub fn run_cache_and_log_maintenance(
    db: &Database,
    paths: &AppDirectories,
) -> Result<MaintenanceSummary, AppError> {
    let mut cleared_cache_entries = 0_usize;
    if let Ok(entries) = fs::read_dir(&paths.cache_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let removed = if p.is_dir() {
                fs::remove_dir_all(&p).is_ok()
            } else {
                fs::remove_file(&p).is_ok()
            };
            if removed {
                cleared_cache_entries += 1;
            }
        }
    }

    let pruned_log_files = logging::prune_rotated_logs(&paths.logs_dir, 5);
    let search_status = search::rebuild_search_index(db, paths)?;

    Ok(MaintenanceSummary {
        cleared_cache_entries,
        pruned_log_files,
        indexed_search_items: search_status.total_items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents;
    use crate::inbox;
    use crate::notes::{self, CreateNoteInput};
    use crate::projects::{self, CreateProjectInput, CreateTaskInput, TaskPriority};
    use crate::storage::settings::AppearanceMode;

    fn setup_test_env(name: &str) -> (PathBuf, AppDirectories, Database, SettingsStore) {
        let root = std::env::temp_dir().join(format!("{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = AppDirectories::from_roots(
            root.join("config"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("tmp"),
        );
        paths.ensure_all().expect("paths");
        let db =
            Database::open(paths.database_path.clone(), paths.backups_dir.clone()).expect("db");
        projects::apply_migrations(&db).expect("projects");
        documents::apply_migrations(&db).expect("documents");
        notes::apply_migrations(&db).expect("notes");
        inbox::apply_migrations(&db).expect("inbox");
        search::apply_migrations(&db).expect("search");
        let settings =
            SettingsStore::load_or_initialize(paths.settings_path.clone()).expect("settings");
        (root, paths, db, settings)
    }

    #[test]
    fn exports_and_restores_bundle_with_safety_backup_and_external_path_reporting() {
        let (root, paths, db, settings) = setup_test_env("graphite_backup_roundtrip");
        let external_dir = root.join("external_repo");
        fs::create_dir_all(&external_dir).expect("ext dir");

        let proj = projects::create_project(
            &db,
            CreateProjectInput {
                name: "Backup Test".to_string(),
                description: Some("Verify restore integrity".to_string()),
                color: None,
                icon: None,
                status: None,
                primary_dir: Some(external_dir.display().to_string()),
            },
        )
        .expect("project");

        projects::create_task(
            &db,
            CreateTaskInput {
                project_id: proj.id.clone(),
                title: "Verify safety snapshot".to_string(),
                description: None,
                priority: Some(TaskPriority::High),
                due_date: None,
            },
        )
        .expect("task");

        notes::create_note(
            &db,
            CreateNoteInput {
                title: Some("Saved Note".to_string()),
                content: Some("Sticky backup text".to_string()),
                project_id: Some(proj.id.clone()),
                ..Default::default()
            },
        )
        .expect("note");

        let owned_doc = paths.documents_dir.join("scratch.md");
        fs::write(&owned_doc, "# Owned doc\nPreserved in bundle").expect("owned doc");

        let _ = settings
            .update(crate::storage::settings::SettingsPatch {
                appearance: Some(AppearanceMode::Dark),
                ..Default::default()
            })
            .expect("update settings");

        let bundle_file = root.join("exports").join("workspace-backup.json");
        let export_summary = export_workspace_bundle(
            &db,
            &settings,
            &paths,
            Some(bundle_file.to_str().expect("utf8")),
        )
        .expect("export");
        assert_eq!(export_summary.project_count, 1);
        assert_eq!(export_summary.task_count, 1);
        assert_eq!(export_summary.note_count, 1);
        assert_eq!(export_summary.app_document_count, 1);
        assert!(
            export_summary
                .external_linked_paths
                .iter()
                .any(|p| p.contains("external_repo"))
        );

        // Delete existing data and restore into fresh DB state
        projects::delete_project(&db, &proj.id).expect("delete project");
        fs::remove_file(&owned_doc).expect("delete owned doc");

        let restore_summary =
            restore_workspace_bundle(&db, &settings, &paths, bundle_file.to_str().expect("utf8"))
                .expect("restore");
        assert_eq!(restore_summary.projects_imported, 1);
        assert_eq!(restore_summary.tasks_imported, 1);
        assert_eq!(restore_summary.notes_imported, 1);
        assert_eq!(restore_summary.app_documents_restored, 1);
        assert!(Path::new(&restore_summary.safety_backup_path).is_file());
        assert!(owned_doc.is_file());
        assert_eq!(projects::list_projects(&db).expect("list").len(), 1);
        assert_eq!(
            settings.get().expect("settings").appearance,
            AppearanceMode::Dark
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stress_handles_hundreds_of_projects_thousands_of_items_and_fts5_search() {
        let (root, paths, db, _) = setup_test_env("graphite_stress_scale");

        db.with_tx(|tx| {
            let now = util::utc_now_rfc3339();
            for i in 0..200 {
                let proj_id = format!("prj-stress-{i}");
                tx.execute(
                    "INSERT INTO projects (id, name, description, status, created_at, updated_at)
                     VALUES (?1, ?2, ?3, 'active', ?4, ?4)",
                    params![
                        proj_id,
                        format!("Stress Project {i}"),
                        format!("Workspace dataset shard {i}"),
                        now
                    ],
                )
                .map_err(map_query_err)?;
                for j in 0..5 {
                    let task_id = format!("tsk-stress-{i}-{j}");
                    tx.execute(
                        "INSERT INTO project_tasks (id, project_id, title, description, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            task_id,
                            proj_id,
                            format!("Task {j} for shard {i}"),
                            "Performance verification milestone",
                            now
                        ],
                    )
                    .map_err(map_query_err)?;
                }
            }
            for k in 0..300 {
                tx.execute(
                    "INSERT INTO sticky_notes (id, title, content, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![
                        format!("note-stress-{k}"),
                        format!("Stress Note {k}"),
                        "Benchmark content needle_alpha",
                        now
                    ],
                )
                .map_err(map_query_err)?;
            }
            Ok(())
        })
        .expect("bulk insert");

        let status = search::rebuild_search_index(&db, &paths).expect("rebuild 1500+ rows");
        assert!(status.total_items >= 1500);

        let res = search::search_workspace(&db, "needle_alpha", None, 40).expect("search");
        assert_eq!(res.hits.len(), 40);

        let _ = fs::remove_dir_all(&root);
    }
}
