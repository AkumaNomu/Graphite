use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::storage::db::{Database, Migration, map_query_err};
use crate::storage::util;

pub const DEFAULT_IGNORED_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    "dist",
    "build",
    ".svelte-kit",
    "__pycache__",
];

pub const PROJECTS_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_projects_resources_tasks_activity",
    sql: "
        CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            color TEXT,
            icon TEXT,
            status TEXT NOT NULL DEFAULT 'active',
            pinned INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            primary_dir TEXT,
            ignored_dirs TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS project_directories (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            path TEXT NOT NULL,
            label TEXT NOT NULL DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS project_resources (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            kind TEXT NOT NULL,
            title TEXT NOT NULL,
            target TEXT NOT NULL,
            pinned INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS project_tasks (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            completed INTEGER NOT NULL DEFAULT 0,
            priority TEXT NOT NULL DEFAULT 'normal',
            due_date TEXT,
            created_at TEXT NOT NULL,
            completed_at TEXT
        );

        CREATE TABLE IF NOT EXISTS project_activity (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            event_type TEXT NOT NULL,
            summary TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
    ",
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    #[default]
    Active,
    Planned,
    Paused,
    Completed,
    Archived,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Planned => "planned",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Archived => "archived",
        }
    }

    pub fn from_str_checked(raw: &str) -> Result<Self, AppError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Ok(Self::Active),
            "planned" => Ok(Self::Planned),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "archived" => Ok(Self::Archived),
            other => Err(AppError::validation(format!(
                "invalid project status '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    #[default]
    File,
    Directory,
    Markdown,
    Url,
    Github,
}

impl ResourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Markdown => "markdown",
            Self::Url => "url",
            Self::Github => "github",
        }
    }

    pub fn from_str_checked(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "directory" => Self::Directory,
            "markdown" => Self::Markdown,
            "url" => Self::Url,
            "github" => Self::Github,
            _ => Self::File,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    #[default]
    Normal,
    High,
}

impl TaskPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        }
    }

    pub fn from_str_checked(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Self::Low,
            "high" => Self::High,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDirectoryEntry {
    pub id: String,
    pub project_id: String,
    pub path: String,
    pub label: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub status: ProjectStatus,
    pub pinned: bool,
    pub sort_order: i64,
    pub primary_dir: Option<String>,
    pub primary_dir_exists: bool,
    pub ignored_dirs: Vec<String>,
    pub additional_dirs: Vec<ProjectDirectoryEntry>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectInput {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub status: Option<ProjectStatus>,
    pub primary_dir: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProjectInput {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub status: Option<ProjectStatus>,
    pub pinned: Option<bool>,
    pub primary_dir: Option<String>,
    pub ignored_dirs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectResourceRecord {
    pub id: String,
    pub project_id: String,
    pub kind: ResourceKind,
    pub title: String,
    pub target: String,
    pub pinned: bool,
    pub sort_order: i64,
    pub exists: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResourceInput {
    pub project_id: String,
    pub kind: ResourceKind,
    pub title: String,
    pub target: String,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTaskRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub completed: bool,
    pub priority: TaskPriority,
    pub due_date: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub project_id: String,
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskInput {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub completed: Option<bool>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectActivityRecord {
    pub id: String,
    pub project_id: String,
    pub event_type: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTreeEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub extension: Option<String>,
    pub size_bytes: u64,
}

pub fn apply_migrations(db: &Database) -> Result<u32, AppError> {
    db.apply_migrations("projects", &PROJECTS_MIGRATIONS)
}

fn validate_non_empty(field: &str, value: &str, max_len: usize) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(format!("{field} cannot be empty")));
    }
    if trimmed.chars().count() > max_len {
        return Err(AppError::validation(format!(
            "{field} cannot exceed {max_len} characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn normalize_optional_path(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn parse_ignored_dirs(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_IGNORED_DIRS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
    }
    trimmed
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn format_ignored_dirs(list: &[String]) -> String {
    list.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

fn check_resource_exists(kind: ResourceKind, target: &str) -> bool {
    match kind {
        ResourceKind::Url | ResourceKind::Github => {
            target.starts_with("http://") || target.starts_with("https://")
        }
        ResourceKind::Directory => Path::new(target).is_dir(),
        ResourceKind::File | ResourceKind::Markdown => Path::new(target).is_file(),
    }
}

pub fn record_activity(
    db: &Database,
    project_id: &str,
    event_type: &str,
    summary: &str,
) -> Result<(), AppError> {
    let id = util::generate_id("act");
    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO project_activity (id, project_id, event_type, summary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, project_id, event_type, summary, now],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

fn fetch_additional_dirs(
    db: &Database,
    project_id: &str,
) -> Result<Vec<ProjectDirectoryEntry>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, path, label FROM project_directories
                 WHERE project_id = ?1 ORDER BY sort_order ASC, label ASC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([project_id], |row| {
                let path: String = row.get(2)?;
                Ok(ProjectDirectoryEntry {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    exists: Path::new(&path).is_dir(),
                    path,
                    label: row.get(3)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

struct RawProjectRow {
    id: String,
    name: String,
    description: String,
    color: Option<String>,
    icon: Option<String>,
    status: String,
    pinned: i32,
    sort_order: i64,
    primary_dir: Option<String>,
    ignored_dirs: String,
    created_at: String,
    updated_at: String,
}

pub fn list_projects(db: &Database) -> Result<Vec<ProjectRecord>, AppError> {
    let raw_rows: Vec<RawProjectRow> = db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, color, icon, status, pinned, sort_order,
                        primary_dir, ignored_dirs, created_at, updated_at
                 FROM projects
                 ORDER BY pinned DESC, sort_order ASC, updated_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RawProjectRow {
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
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })?;

    let mut out = Vec::with_capacity(raw_rows.len());
    for row in raw_rows {
        let additional_dirs = fetch_additional_dirs(db, &row.id)?;
        let primary_dir_exists = row
            .primary_dir
            .as_deref()
            .is_some_and(|p| Path::new(p).is_dir());
        out.push(ProjectRecord {
            id: row.id,
            name: row.name,
            description: row.description,
            color: row.color,
            icon: row.icon,
            status: ProjectStatus::from_str_checked(&row.status).unwrap_or_default(),
            pinned: row.pinned != 0,
            sort_order: row.sort_order,
            primary_dir: row.primary_dir,
            primary_dir_exists,
            ignored_dirs: parse_ignored_dirs(&row.ignored_dirs),
            additional_dirs,
            created_at: row.created_at,
            updated_at: row.updated_at,
        });
    }
    Ok(out)
}

pub fn get_project(db: &Database, id: &str) -> Result<ProjectRecord, AppError> {
    list_projects(db)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| AppError::Application {
            code: "PROJECT_NOT_FOUND",
            message: format!("project '{id}' does not exist"),
        })
}

pub fn create_project(db: &Database, input: CreateProjectInput) -> Result<ProjectRecord, AppError> {
    let name = validate_non_empty("project name", &input.name, 120)?;
    let description = input.description.unwrap_or_default().trim().to_string();
    let status = input.status.unwrap_or(ProjectStatus::Active);
    let primary_dir = normalize_optional_path(input.primary_dir);
    let id = util::generate_id("prj");
    let now = util::utc_now_rfc3339();
    let ignored = format_ignored_dirs(
        &DEFAULT_IGNORED_DIRS
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>(),
    );

    db.with_tx(|tx| {
        let next_order: i64 = tx
            .query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM projects", [], |r| {
                r.get(0)
            })
            .map_err(map_query_err)?;

        tx.execute(
            "INSERT INTO projects
                (id, name, description, color, icon, status, pinned, sort_order, primary_dir, ignored_dirs, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                name,
                description,
                input.color,
                input.icon,
                status.as_str(),
                next_order,
                primary_dir,
                ignored,
                now,
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    let _ = record_activity(
        db,
        &id,
        "project_created",
        &format!("Created project '{name}'"),
    );
    get_project(db, &id)
}

pub fn update_project(db: &Database, input: UpdateProjectInput) -> Result<ProjectRecord, AppError> {
    let mut existing = get_project(db, &input.id)?;
    let prev_status = existing.status;

    if let Some(name) = input.name {
        existing.name = validate_non_empty("project name", &name, 120)?;
    }
    if let Some(desc) = input.description {
        existing.description = desc.trim().to_string();
    }
    if input.color.is_some() {
        existing.color = input.color.filter(|c| !c.trim().is_empty());
    }
    if input.icon.is_some() {
        existing.icon = input.icon.filter(|i| !i.trim().is_empty());
    }
    if let Some(status) = input.status {
        existing.status = status;
    }
    if let Some(pinned) = input.pinned {
        existing.pinned = pinned;
    }
    if input.primary_dir.is_some() {
        existing.primary_dir = normalize_optional_path(input.primary_dir);
    }
    if let Some(ignored) = input.ignored_dirs {
        existing.ignored_dirs = ignored;
    }

    let now = util::utc_now_rfc3339();
    let ignored_str = format_ignored_dirs(&existing.ignored_dirs);

    db.with_conn(|conn| {
        conn.execute(
            "UPDATE projects SET
                name = ?1,
                description = ?2,
                color = ?3,
                icon = ?4,
                status = ?5,
                pinned = ?6,
                primary_dir = ?7,
                ignored_dirs = ?8,
                updated_at = ?9
             WHERE id = ?10",
            params![
                existing.name,
                existing.description,
                existing.color,
                existing.icon,
                existing.status.as_str(),
                i32::from(existing.pinned),
                existing.primary_dir,
                ignored_str,
                now,
                existing.id
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    if prev_status != existing.status {
        let event = if existing.status == ProjectStatus::Archived {
            "project_archived"
        } else if prev_status == ProjectStatus::Archived {
            "project_restored"
        } else {
            "project_updated"
        };
        let _ = record_activity(
            db,
            &existing.id,
            event,
            &format!("Status changed to {}", existing.status.as_str()),
        );
    } else {
        let _ = record_activity(
            db,
            &existing.id,
            "project_updated",
            "Updated project details",
        );
    }

    get_project(db, &existing.id)
}

pub fn reorder_projects(db: &Database, ordered_ids: &[String]) -> Result<(), AppError> {
    db.with_tx(|tx| {
        for (idx, id) in ordered_ids.iter().enumerate() {
            let order = i64::try_from(idx).unwrap_or(0);
            tx.execute(
                "UPDATE projects SET sort_order = ?1 WHERE id = ?2",
                params![order, id],
            )
            .map_err(map_query_err)?;
        }
        Ok(())
    })
}

/// Deletes project metadata/tasks/resources from SQLite without deleting any files on disk.
pub fn delete_project(db: &Database, project_id: &str) -> Result<(), AppError> {
    let deleted = db.with_conn(|conn| {
        conn.execute("DELETE FROM projects WHERE id = ?1", [project_id])
            .map_err(map_query_err)
    })?;
    if deleted == 0 {
        return Err(AppError::Application {
            code: "PROJECT_NOT_FOUND",
            message: format!("project '{project_id}' does not exist"),
        });
    }
    Ok(())
}

pub fn add_project_directory(
    db: &Database,
    project_id: &str,
    raw_path: &str,
    label: Option<String>,
) -> Result<ProjectDirectoryEntry, AppError> {
    let _ = get_project(db, project_id)?;
    let path_str = validate_non_empty("directory path", raw_path, 512)?;
    let id = util::generate_id("pdir");
    let resolved_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            Path::new(&path_str)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&path_str)
                .to_string()
        });

    db.with_conn(|conn| {
        let next_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM project_directories WHERE project_id = ?1",
                [project_id],
                |r| r.get(0),
            )
            .map_err(map_query_err)?;
        conn.execute(
            "INSERT INTO project_directories (id, project_id, path, label, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, project_id, path_str, resolved_label, next_order],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    let _ = record_activity(
        db,
        project_id,
        "directory_added",
        &format!("Linked directory '{resolved_label}'"),
    );

    Ok(ProjectDirectoryEntry {
        id,
        project_id: project_id.to_string(),
        exists: Path::new(&path_str).is_dir(),
        path: path_str,
        label: resolved_label,
    })
}

pub fn remove_project_directory(db: &Database, directory_id: &str) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute(
            "DELETE FROM project_directories WHERE id = ?1",
            [directory_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_resources(
    db: &Database,
    project_id: &str,
) -> Result<Vec<ProjectResourceRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, kind, title, target, pinned, sort_order, created_at
                 FROM project_resources
                 WHERE project_id = ?1
                 ORDER BY pinned DESC, sort_order ASC, created_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([project_id], |row| {
                let kind_str: String = row.get(2)?;
                let kind = ResourceKind::from_str_checked(&kind_str);
                let target: String = row.get(4)?;
                let pinned: i32 = row.get(5)?;
                Ok(ProjectResourceRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    kind,
                    title: row.get(3)?,
                    exists: check_resource_exists(kind, &target),
                    target,
                    pinned: pinned != 0,
                    sort_order: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn add_resource(
    db: &Database,
    input: CreateResourceInput,
) -> Result<ProjectResourceRecord, AppError> {
    let _ = get_project(db, &input.project_id)?;
    let title = validate_non_empty("resource title", &input.title, 160)?;
    let target = validate_non_empty("resource target", &input.target, 1024)?;

    if matches!(input.kind, ResourceKind::Url | ResourceKind::Github)
        && !(target.starts_with("http://") || target.starts_with("https://"))
    {
        return Err(AppError::validation(
            "URL resources must begin with http:// or https://",
        ));
    }

    let id = util::generate_id("res");
    let now = util::utc_now_rfc3339();
    let pinned = input.pinned.unwrap_or(false);

    db.with_conn(|conn| {
        let next_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM project_resources WHERE project_id = ?1",
                [&input.project_id],
                |r| r.get(0),
            )
            .map_err(map_query_err)?;
        conn.execute(
            "INSERT INTO project_resources (id, project_id, kind, title, target, pinned, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                input.project_id,
                input.kind.as_str(),
                title,
                target,
                i32::from(pinned),
                next_order,
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    let _ = record_activity(
        db,
        &input.project_id,
        "resource_added",
        &format!("Added resource '{title}'"),
    );

    Ok(ProjectResourceRecord {
        id,
        project_id: input.project_id,
        kind: input.kind,
        title,
        exists: check_resource_exists(input.kind, &target),
        target,
        pinned,
        sort_order: 0,
        created_at: now,
    })
}

pub fn toggle_resource_pinned(
    db: &Database,
    resource_id: &str,
    pinned: bool,
) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE project_resources SET pinned = ?1 WHERE id = ?2",
            params![i32::from(pinned), resource_id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn remove_resource(db: &Database, resource_id: &str) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM project_resources WHERE id = ?1", [resource_id])
            .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_tasks(db: &Database, project_id: &str) -> Result<Vec<ProjectTaskRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, title, description, completed, priority, due_date, created_at, completed_at
                 FROM project_tasks
                 WHERE project_id = ?1
                 ORDER BY completed ASC, CASE priority WHEN 'high' THEN 0 WHEN 'normal' THEN 1 ELSE 2 END, created_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([project_id], |row| {
                let completed: i32 = row.get(4)?;
                let prio: String = row.get(5)?;
                Ok(ProjectTaskRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    title: row.get(2)?,
                    description: row.get(3)?,
                    completed: completed != 0,
                    priority: TaskPriority::from_str_checked(&prio),
                    due_date: row.get(6)?,
                    created_at: row.get(7)?,
                    completed_at: row.get(8)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn create_task(db: &Database, input: CreateTaskInput) -> Result<ProjectTaskRecord, AppError> {
    let _ = get_project(db, &input.project_id)?;
    let title = validate_non_empty("task title", &input.title, 200)?;
    let description = input.description.unwrap_or_default().trim().to_string();
    let priority = input.priority.unwrap_or(TaskPriority::Normal);
    let due_date = input
        .due_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let id = util::generate_id("tsk");
    let now = util::utc_now_rfc3339();

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO project_tasks
                (id, project_id, title, description, completed, priority, due_date, created_at, completed_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, NULL)",
            params![
                id,
                input.project_id,
                title,
                description,
                priority.as_str(),
                due_date,
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    let _ = record_activity(
        db,
        &input.project_id,
        "task_created",
        &format!("Added task '{title}'"),
    );

    Ok(ProjectTaskRecord {
        id,
        project_id: input.project_id,
        title,
        description,
        completed: false,
        priority,
        due_date,
        created_at: now,
        completed_at: None,
    })
}

pub fn update_task(db: &Database, input: UpdateTaskInput) -> Result<ProjectTaskRecord, AppError> {
    let mut existing = db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, project_id, title, description, completed, priority, due_date, created_at, completed_at
             FROM project_tasks WHERE id = ?1",
            [&input.id],
            |row| {
                let completed: i32 = row.get(4)?;
                let prio: String = row.get(5)?;
                Ok(ProjectTaskRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    title: row.get(2)?,
                    description: row.get(3)?,
                    completed: completed != 0,
                    priority: TaskPriority::from_str_checked(&prio),
                    due_date: row.get(6)?,
                    created_at: row.get(7)?,
                    completed_at: row.get(8)?,
                })
            },
        )
        .map_err(|_| AppError::Application {
            code: "TASK_NOT_FOUND",
            message: format!("task '{}' does not exist", input.id),
        })
    })?;

    let was_completed = existing.completed;

    if let Some(title) = input.title {
        existing.title = validate_non_empty("task title", &title, 200)?;
    }
    if let Some(desc) = input.description {
        existing.description = desc.trim().to_string();
    }
    if let Some(priority) = input.priority {
        existing.priority = priority;
    }
    if input.due_date.is_some() {
        existing.due_date = input
            .due_date
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    if let Some(completed) = input.completed {
        existing.completed = completed;
        existing.completed_at = if completed {
            existing
                .completed_at
                .or_else(|| Some(util::utc_now_rfc3339()))
        } else {
            None
        };
    }

    db.with_conn(|conn| {
        conn.execute(
            "UPDATE project_tasks SET
                title = ?1,
                description = ?2,
                completed = ?3,
                priority = ?4,
                due_date = ?5,
                completed_at = ?6
             WHERE id = ?7",
            params![
                existing.title,
                existing.description,
                i32::from(existing.completed),
                existing.priority.as_str(),
                existing.due_date,
                existing.completed_at,
                existing.id
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    if !was_completed && existing.completed {
        let _ = record_activity(
            db,
            &existing.project_id,
            "task_completed",
            &format!("Completed task '{}'", existing.title),
        );
    }

    Ok(existing)
}

pub fn delete_task(db: &Database, task_id: &str) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM project_tasks WHERE id = ?1", [task_id])
            .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn list_activity(
    db: &Database,
    project_id: &str,
    limit: usize,
) -> Result<Vec<ProjectActivityRecord>, AppError> {
    let clamped = i64::try_from(limit.clamp(1, 100)).unwrap_or(30);
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, event_type, summary, created_at
                 FROM project_activity
                 WHERE project_id = ?1
                 ORDER BY created_at DESC
                 LIMIT ?2",
            )
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map(params![project_id, clamped], |row| {
                Ok(ProjectActivityRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    event_type: row.get(2)?,
                    summary: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })
            .map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

/// Lazily lists direct children of `target_dir` if it falls within one of the project's
/// registered directories, skipping configured ignored directory names.
pub fn browse_project_directory(
    db: &Database,
    project_id: &str,
    target_dir_raw: &str,
    filter: Option<&str>,
) -> Result<Vec<FileTreeEntry>, AppError> {
    let project = get_project(db, project_id)?;
    let target_canonical =
        fs::canonicalize(target_dir_raw.trim()).map_err(|err| AppError::Application {
            code: "DIRECTORY_NOT_FOUND",
            message: format!("cannot open directory '{}': {err}", target_dir_raw.trim()),
        })?;

    if !target_canonical.is_dir() {
        return Err(AppError::validation("browse target must be a directory"));
    }

    let mut allowed_roots: Vec<PathBuf> = Vec::new();
    if let Some(primary) = project.primary_dir.as_deref()
        && let Ok(canon) = fs::canonicalize(primary)
    {
        allowed_roots.push(canon);
    }
    for extra in &project.additional_dirs {
        if let Ok(canon) = fs::canonicalize(&extra.path) {
            allowed_roots.push(canon);
        }
    }

    if !allowed_roots
        .iter()
        .any(|root| target_canonical.starts_with(root))
    {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "requested directory is outside registered project directories".to_string(),
        });
    }

    let ignored: Vec<String> = project
        .ignored_dirs
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let filter_lower = filter
        .map(|f| f.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let read_dir = fs::read_dir(&target_canonical).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_IO_ERROR",
        message: format!(
            "failed to read directory '{}': {err}",
            target_canonical.display()
        ),
    })?;

    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let is_dir = path.is_dir();

        if is_dir && ignored.iter().any(|ig| ig == &name.to_ascii_lowercase()) {
            continue;
        }

        if let Some(ref f) = filter_lower
            && !is_dir
            && !name.to_ascii_lowercase().contains(f)
        {
            continue;
        }

        let size_bytes = if is_dir {
            0
        } else {
            item.metadata().map(|m| m.len()).unwrap_or(0)
        };
        let extension = if is_dir {
            None
        } else {
            path.extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
        };

        entries.push(FileTreeEntry {
            name,
            path: path.display().to_string(),
            is_dir,
            extension,
            size_bytes,
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_proj_env(name: &str) -> (PathBuf, Database) {
        let root = std::env::temp_dir().join(format!(
            "graphite_projects_test_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let db = Database::open(root.join("graphite.db"), root.join("backups")).unwrap();
        apply_migrations(&db).unwrap();
        (root, db)
    }

    #[test]
    fn lifecycle_archive_restore_and_safe_delete_preserves_disk_files() {
        let (root, db) = temp_proj_env("lifecycle");
        let repo_dir = root.join("my_repo");
        fs::create_dir_all(&repo_dir).unwrap();
        let source_file = repo_dir.join("README.md");
        fs::write(&source_file, "# Keep me").unwrap();

        let created = create_project(
            &db,
            CreateProjectInput {
                name: "Graphite Docs".to_string(),
                description: Some("Workspace project".to_string()),
                color: Some("#2563eb".to_string()),
                icon: Some("folder".to_string()),
                status: None,
                primary_dir: Some(repo_dir.display().to_string()),
            },
        )
        .unwrap();
        assert_eq!(created.status, ProjectStatus::Active);
        assert!(created.primary_dir_exists);

        let archived = update_project(
            &db,
            UpdateProjectInput {
                id: created.id.clone(),
                name: None,
                description: None,
                color: None,
                icon: None,
                status: Some(ProjectStatus::Archived),
                pinned: Some(true),
                primary_dir: None,
                ignored_dirs: None,
            },
        )
        .unwrap();
        assert_eq!(archived.status, ProjectStatus::Archived);
        assert!(archived.pinned);

        let acts = list_activity(&db, &created.id, 10).unwrap();
        assert!(acts.iter().any(|a| a.event_type == "project_archived"));

        delete_project(&db, &created.id).unwrap();
        assert!(list_projects(&db).unwrap().is_empty());
        // Linked source files on disk must NEVER be deleted.
        assert!(source_file.is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn manages_resources_tasks_and_lazy_directory_browser_with_ignores() {
        let (root, db) = temp_proj_env("browser_tasks");
        let proj_dir = root.join("proj");
        let outside_dir = root.join("outside");
        fs::create_dir_all(proj_dir.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(proj_dir.join("src")).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();
        let doc = proj_dir.join("notes.md");
        fs::write(&doc, "# Notes").unwrap();

        let project = create_project(
            &db,
            CreateProjectInput {
                name: "App".to_string(),
                description: None,
                color: None,
                icon: None,
                status: None,
                primary_dir: Some(proj_dir.display().to_string()),
            },
        )
        .unwrap();

        // Resource persistence + missing path handling
        let res_ok = add_resource(
            &db,
            CreateResourceInput {
                project_id: project.id.clone(),
                kind: ResourceKind::Markdown,
                title: "Notes".to_string(),
                target: doc.display().to_string(),
                pinned: Some(true),
            },
        )
        .unwrap();
        assert!(res_ok.exists);

        let res_missing = add_resource(
            &db,
            CreateResourceInput {
                project_id: project.id.clone(),
                kind: ResourceKind::File,
                title: "Missing".to_string(),
                target: proj_dir.join("gone.txt").display().to_string(),
                pinned: None,
            },
        )
        .unwrap();
        assert!(!res_missing.exists);

        // Task lifecycle
        let task = create_task(
            &db,
            CreateTaskInput {
                project_id: project.id.clone(),
                title: "Write tests".to_string(),
                description: None,
                priority: Some(TaskPriority::High),
                due_date: Some("2026-12-01".to_string()),
            },
        )
        .unwrap();
        let done = update_task(
            &db,
            UpdateTaskInput {
                id: task.id,
                title: None,
                description: None,
                completed: Some(true),
                priority: None,
                due_date: None,
            },
        )
        .unwrap();
        assert!(done.completed);
        assert!(done.completed_at.is_some());

        // Directory browser skips node_modules and blocks outside directories
        let entries =
            browse_project_directory(&db, &project.id, proj_dir.to_str().unwrap(), None).unwrap();
        assert!(entries.iter().any(|e| e.name == "src" && e.is_dir));
        assert!(entries.iter().any(|e| e.name == "notes.md" && !e.is_dir));
        assert!(!entries.iter().any(|e| e.name == "node_modules"));

        let blocked =
            browse_project_directory(&db, &project.id, outside_dir.to_str().unwrap(), None)
                .expect_err("outside directory must be rejected");
        assert_eq!(blocked.code(), "PATH_TRAVERSAL_BLOCKED");

        let _ = fs::remove_dir_all(&root);
    }
}
