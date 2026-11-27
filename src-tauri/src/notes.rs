use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::storage::db::{Database, Migration, map_query_err};
use crate::storage::util;

pub const NOTES_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_sticky_notes",
    sql: "
        CREATE TABLE IF NOT EXISTS sticky_notes (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL DEFAULT '',
            project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
            color TEXT NOT NULL DEFAULT 'default',
            pinned INTEGER NOT NULL DEFAULT 0,
            archived INTEGER NOT NULL DEFAULT 0,
            is_open INTEGER NOT NULL DEFAULT 0,
            x INTEGER,
            y INTEGER,
            width INTEGER NOT NULL DEFAULT 320,
            height INTEGER NOT NULL DEFAULT 280,
            always_on_top INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
    ",
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteColor {
    #[default]
    Default,
    Amber,
    Sage,
    Sky,
    Rose,
    Slate,
}

impl NoteColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Amber => "amber",
            Self::Sage => "sage",
            Self::Sky => "sky",
            Self::Rose => "rose",
            Self::Slate => "slate",
        }
    }

    pub fn from_str_checked(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "amber" => Self::Amber,
            "sage" => Self::Sage,
            "sky" => Self::Sky,
            "rose" => Self::Rose,
            "slate" => Self::Slate,
            _ => Self::Default,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickyNoteRecord {
    pub id: String,
    pub title: String,
    pub content: String,
    pub project_id: Option<String>,
    pub color: NoteColor,
    pub pinned: bool,
    pub archived: bool,
    pub is_open: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub always_on_top: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteInput {
    pub title: Option<String>,
    pub content: Option<String>,
    pub project_id: Option<String>,
    pub color: Option<NoteColor>,
    pub always_on_top: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteInput {
    pub id: String,
    pub title: Option<String>,
    pub content: Option<String>,
    pub project_id: Option<Option<String>>,
    pub color: Option<NoteColor>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
    pub always_on_top: Option<bool>,
}

pub fn apply_migrations(db: &Database) -> Result<u32, AppError> {
    db.apply_migrations("notes", &NOTES_MIGRATIONS)
}

pub fn window_id_for_note(note_id: &str) -> String {
    format!("sticky_{note_id}")
}

pub fn note_id_from_window_id(window_id: &str) -> Option<&str> {
    window_id.strip_prefix("sticky_")
}

fn map_note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StickyNoteRecord> {
    let color_str: String = row.get(4)?;
    let pinned: i32 = row.get(5)?;
    let archived: i32 = row.get(6)?;
    let is_open: i32 = row.get(7)?;
    let width: i64 = row.get(10)?;
    let height: i64 = row.get(11)?;
    let always_on_top: i32 = row.get(12)?;

    Ok(StickyNoteRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        project_id: row.get(3)?,
        color: NoteColor::from_str_checked(&color_str),
        pinned: pinned != 0,
        archived: archived != 0,
        is_open: is_open != 0,
        x: row.get(8)?,
        y: row.get(9)?,
        width: u32::try_from(width.max(240)).unwrap_or(320),
        height: u32::try_from(height.max(200)).unwrap_or(280),
        always_on_top: always_on_top != 0,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub fn list_notes(db: &Database) -> Result<Vec<StickyNoteRecord>, AppError> {
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, title, content, project_id, color, pinned, archived, is_open,
                        x, y, width, height, always_on_top, created_at, updated_at
                 FROM sticky_notes
                 ORDER BY pinned DESC, updated_at DESC",
            )
            .map_err(map_query_err)?;
        let rows = stmt.query_map([], map_note_row).map_err(map_query_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_query_err)
    })
}

pub fn get_note(db: &Database, id: &str) -> Result<StickyNoteRecord, AppError> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, title, content, project_id, color, pinned, archived, is_open,
                    x, y, width, height, always_on_top, created_at, updated_at
             FROM sticky_notes WHERE id = ?1",
            [id],
            map_note_row,
        )
        .map_err(|_| AppError::Application {
            code: "NOTE_NOT_FOUND",
            message: format!("sticky note '{id}' does not exist"),
        })
    })
}

pub fn create_note(db: &Database, input: CreateNoteInput) -> Result<StickyNoteRecord, AppError> {
    let id = util::generate_id("note");
    let title = input.title.unwrap_or_default().trim().to_string();
    let content = input.content.unwrap_or_default();
    let color = input.color.unwrap_or(NoteColor::Default);
    let always_on_top = input.always_on_top.unwrap_or(true);
    let project_id = input
        .project_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let now = util::utc_now_rfc3339();

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO sticky_notes
                (id, title, content, project_id, color, pinned, archived, is_open, x, y, width, height, always_on_top, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, 0, NULL, NULL, 320, 280, ?6, ?7, ?8)",
            params![
                id,
                title,
                content,
                project_id,
                color.as_str(),
                i32::from(always_on_top),
                now,
                now
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    get_note(db, &id)
}

pub fn update_note(db: &Database, input: UpdateNoteInput) -> Result<StickyNoteRecord, AppError> {
    let mut note = get_note(db, &input.id)?;
    if let Some(title) = input.title {
        note.title = title.trim().to_string();
    }
    if let Some(content) = input.content {
        note.content = content;
    }
    if let Some(project_opt) = input.project_id {
        note.project_id = project_opt
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    if let Some(color) = input.color {
        note.color = color;
    }
    if let Some(pinned) = input.pinned {
        note.pinned = pinned;
    }
    if let Some(archived) = input.archived {
        note.archived = archived;
    }
    if let Some(aot) = input.always_on_top {
        note.always_on_top = aot;
    }

    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE sticky_notes SET
                title = ?1,
                content = ?2,
                project_id = ?3,
                color = ?4,
                pinned = ?5,
                archived = ?6,
                always_on_top = ?7,
                updated_at = ?8
             WHERE id = ?9",
            params![
                note.title,
                note.content,
                note.project_id,
                note.color.as_str(),
                i32::from(note.pinned),
                i32::from(note.archived),
                i32::from(note.always_on_top),
                now,
                note.id
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })?;

    get_note(db, &note.id)
}

pub fn duplicate_note(db: &Database, id: &str) -> Result<StickyNoteRecord, AppError> {
    let source = get_note(db, id)?;
    let title = if source.title.is_empty() {
        "Copy".to_string()
    } else {
        format!("{} (copy)", source.title)
    };
    create_note(
        db,
        CreateNoteInput {
            title: Some(title),
            content: Some(source.content),
            project_id: source.project_id,
            color: Some(source.color),
            always_on_top: Some(source.always_on_top),
        },
    )
}

pub fn set_note_open_state(db: &Database, id: &str, is_open: bool) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE sticky_notes SET is_open = ?1 WHERE id = ?2",
            params![i32::from(is_open), id],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn update_note_geometry(
    db: &Database,
    id: &str,
    x: Option<i32>,
    y: Option<i32>,
    width: u32,
    height: u32,
) -> Result<(), AppError> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE sticky_notes SET x = ?1, y = ?2, width = ?3, height = ?4 WHERE id = ?5",
            params![
                x,
                y,
                i64::from(width.max(240)),
                i64::from(height.max(200)),
                id
            ],
        )
        .map_err(map_query_err)?;
        Ok(())
    })
}

pub fn delete_note(db: &Database, id: &str) -> Result<(), AppError> {
    let affected = db.with_conn(|conn| {
        conn.execute("DELETE FROM sticky_notes WHERE id = ?1", [id])
            .map_err(map_query_err)
    })?;
    if affected == 0 {
        return Err(AppError::Application {
            code: "NOTE_NOT_FOUND",
            message: format!("sticky note '{id}' does not exist"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::projects;

    fn temp_notes_db(name: &str) -> (PathBuf, Database) {
        let root =
            std::env::temp_dir().join(format!("graphite_notes_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let db = Database::open(root.join("graphite.db"), root.join("backups")).unwrap();
        projects::apply_migrations(&db).unwrap();
        apply_migrations(&db).unwrap();
        (root, db)
    }

    #[test]
    fn crud_duplicate_archive_and_close_preserve_note() {
        let (root, db) = temp_notes_db("crud");
        let created = create_note(
            &db,
            CreateNoteInput {
                title: Some("Quick Idea".to_string()),
                content: Some("- [ ] Check PR".to_string()),
                color: Some(NoteColor::Amber),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!created.is_open);
        assert!(created.always_on_top);

        set_note_open_state(&db, &created.id, true).unwrap();
        update_note_geometry(&db, &created.id, Some(100), Some(120), 360, 300).unwrap();
        // Closing window clears is_open without deleting note
        set_note_open_state(&db, &created.id, false).unwrap();

        let reloaded = get_note(&db, &created.id).unwrap();
        assert!(!reloaded.is_open);
        assert_eq!(reloaded.x, Some(100));
        assert_eq!(reloaded.width, 360);

        let dup = duplicate_note(&db, &created.id).unwrap();
        assert_ne!(dup.id, created.id);
        assert_eq!(dup.content, "- [ ] Check PR");

        let archived = update_note(
            &db,
            UpdateNoteInput {
                id: created.id.clone(),
                title: None,
                content: None,
                project_id: None,
                color: None,
                pinned: Some(true),
                archived: Some(true),
                always_on_top: None,
            },
        )
        .unwrap();
        assert!(archived.archived);
        assert!(archived.pinned);

        delete_note(&db, &created.id).unwrap();
        assert!(get_note(&db, &created.id).is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
