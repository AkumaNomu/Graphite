use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::Serialize;

use crate::error::AppError;
use crate::storage::db::{Database, Migration, map_query_err};
use crate::storage::paths::AppDirectories;
use crate::storage::util;

pub const MAX_INDEXED_DOC_BYTES: u64 = 256 * 1024;
pub const MAX_INDEXED_APP_DOCS: usize = 500;
pub const MAX_SEARCH_LIMIT: usize = 80;

pub const SEARCH_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_fts5_search_index",
    sql: "
        CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
            item_id UNINDEXED,
            kind UNINDEXED,
            title,
            subtitle,
            body,
            project_id UNINDEXED,
            target UNINDEXED,
            tokenize = 'unicode61 remove_diacritics 2'
        );

        CREATE TABLE IF NOT EXISTS search_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
    ",
}];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub item_id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub excerpt: String,
    pub project_id: Option<String>,
    pub target: Option<String>,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub query: String,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexStatus {
    pub fts5_enabled: bool,
    pub total_items: u32,
    pub counts_by_kind: BTreeMap<String, u32>,
    pub last_rebuilt_at: Option<String>,
}

struct PendingSearchDoc {
    item_id: String,
    kind: &'static str,
    title: String,
    subtitle: String,
    body: String,
    project_id: Option<String>,
    target: Option<String>,
}

pub fn apply_migrations(db: &Database) -> Result<(), AppError> {
    let _ = db.apply_migrations("search", &SEARCH_MIGRATIONS)?;
    Ok(())
}

/// Converts arbitrary user input into a safe FTS5 prefix-AND query string.
/// Each token is double-quoted so punctuation and FTS keywords (`AND`/`OR`/`NOT`)
/// cannot trigger FTS5 syntax errors.
pub fn build_safe_fts_query(raw: &str) -> Option<String> {
    let mut clauses = Vec::new();
    for part in raw.split_whitespace() {
        let cleaned: String = part
            .chars()
            .filter(|c| !matches!(c, '"' | '*' | '^' | '\0'))
            .collect();
        if !cleaned.chars().any(|c| c.is_alphanumeric()) {
            continue;
        }
        clauses.push(format!("\"{cleaned}\"*"));
    }
    if clauses.is_empty() {
        None
    } else {
        Some(clauses.join(" "))
    }
}

fn read_bounded_text_for_index(path: &Path) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "md" | "mdx" | "markdown" | "txt") {
        return None;
    }

    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_INDEXED_DOC_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn collect_app_owned_doc_paths(documents_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(documents_dir) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for entry in entries.flatten() {
        if results.len() >= MAX_INDEXED_APP_DOCS {
            break;
        }
        let path = entry.path();
        if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "md" | "mdx" | "markdown" | "txt") {
                results.push(path);
            }
        }
    }
    results
}

pub fn rebuild_search_index(
    db: &Database,
    paths: &AppDirectories,
) -> Result<SearchIndexStatus, AppError> {
    let mut docs_to_index: Vec<PendingSearchDoc> = Vec::new();
    let mut seen_doc_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut raw_doc_entries: Vec<(String, String, Option<String>)> = Vec::new();

    db.with_conn(|conn| {
        // Projects
        {
            let mut stmt = conn
                .prepare("SELECT id, name, description, status, COALESCE(primary_dir, '') FROM projects")
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (id, name, description, status, primary_dir) = item.map_err(map_query_err)?;
                docs_to_index.push(PendingSearchDoc {
                    item_id: id.clone(),
                    kind: "project",
                    title: name,
                    subtitle: format!("Project ({status})"),
                    body: format!("{description}\n{primary_dir}"),
                    project_id: Some(id.clone()),
                    target: Some(id),
                });
            }
        }

        // Tasks
        {
            let mut stmt = conn
                .prepare(
                    "SELECT t.id, t.project_id, t.title, t.description, t.priority, t.completed, p.name
                     FROM project_tasks t
                     JOIN projects p ON p.id = t.project_id",
                )
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (id, proj_id, title, desc, priority, completed, proj_name) =
                    item.map_err(map_query_err)?;
                let state_word = if completed != 0 { "completed" } else { "open" };
                docs_to_index.push(PendingSearchDoc {
                    item_id: id,
                    kind: "task",
                    title,
                    subtitle: format!("Task · {proj_name} ({state_word}, {priority})"),
                    body: desc,
                    project_id: Some(proj_id.clone()),
                    target: Some(proj_id),
                });
            }
        }

        // Project resources
        {
            let mut stmt = conn
                .prepare(
                    "SELECT r.id, r.project_id, r.kind, r.title, r.target, p.name
                     FROM project_resources r
                     JOIN projects p ON p.id = r.project_id",
                )
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (id, proj_id, res_kind, title, target, proj_name) =
                    item.map_err(map_query_err)?;
                if matches!(res_kind.as_str(), "file" | "markdown") {
                    raw_doc_entries.push((target.clone(), title.clone(), Some(proj_id.clone())));
                }
                docs_to_index.push(PendingSearchDoc {
                    item_id: id,
                    kind: "resource",
                    title,
                    subtitle: format!("Resource ({res_kind}) · {proj_name}"),
                    body: target.clone(),
                    project_id: Some(proj_id),
                    target: Some(target),
                });
            }
        }

        // Sticky notes
        {
            let mut stmt = conn
                .prepare("SELECT id, title, content, project_id, archived FROM sticky_notes")
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (id, title, content, proj_id, archived) = item.map_err(map_query_err)?;
                let display_title = if title.trim().is_empty() {
                    "Untitled note".to_string()
                } else {
                    title
                };
                docs_to_index.push(PendingSearchDoc {
                    item_id: id.clone(),
                    kind: "note",
                    title: display_title,
                    subtitle: if archived != 0 {
                        "Sticky Note (archived)".to_string()
                    } else {
                        "Sticky Note".to_string()
                    },
                    body: content,
                    project_id: proj_id,
                    target: Some(id),
                });
            }
        }

        // Recent documents
        {
            let mut stmt = conn
                .prepare("SELECT path, title FROM recent_documents ORDER BY last_opened_at DESC LIMIT 250")
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (path, title) = item.map_err(map_query_err)?;
                raw_doc_entries.push((path, title, None));
            }
        }

        // Agent outputs
        {
            let mut stmt = conn
                .prepare(
                    "SELECT id, source, title, summary, project_id, output_type, priority, COALESCE(document_path, '')
                     FROM agent_outputs",
                )
                .map_err(map_query_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                    ))
                })
                .map_err(map_query_err)?;
            for item in rows {
                let (id, source, title, summary, proj_id, out_type, priority, doc_path) =
                    item.map_err(map_query_err)?;
                let mut body = summary;
                if !doc_path.is_empty()
                    && let Some(content) = read_bounded_text_for_index(Path::new(&doc_path))
                {
                    body.push('\n');
                    body.push_str(&content);
                }
                docs_to_index.push(PendingSearchDoc {
                    item_id: id.clone(),
                    kind: "inbox",
                    title,
                    subtitle: format!("Inbox · {source} ({out_type}, {priority})"),
                    body,
                    project_id: proj_id,
                    target: Some(id),
                });
            }
        }

        Ok(())
    })?;

    // Collect app-owned documents in documents_dir too
    for path in collect_app_owned_doc_paths(&paths.documents_dir) {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Document")
            .to_string();
        raw_doc_entries.push((path.to_string_lossy().to_string(), title, None));
    }

    for (raw_path, title, proj_id) in raw_doc_entries {
        let norm = raw_path.to_ascii_lowercase();
        if !seen_doc_paths.insert(norm) {
            continue;
        }
        let body = read_bounded_text_for_index(Path::new(&raw_path)).unwrap_or_default();
        docs_to_index.push(PendingSearchDoc {
            item_id: raw_path.clone(),
            kind: "document",
            title,
            subtitle: raw_path.clone(),
            body,
            project_id: proj_id,
            target: Some(raw_path),
        });
    }

    let now = util::utc_now_rfc3339();
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction().map_err(map_query_err)?;
        tx.execute("DELETE FROM search_index", [])
            .map_err(map_query_err)?;

        {
            let mut insert_stmt = tx
                .prepare(
                    "INSERT INTO search_index (item_id, kind, title, subtitle, body, project_id, target)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(map_query_err)?;
            for doc in &docs_to_index {
                insert_stmt
                    .execute(params![
                        doc.item_id,
                        doc.kind,
                        doc.title,
                        doc.subtitle,
                        doc.body,
                        doc.project_id,
                        doc.target
                    ])
                    .map_err(map_query_err)?;
            }
        }

        tx.execute(
            "INSERT INTO search_meta (key, value) VALUES ('last_rebuilt_at', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![now],
        )
        .map_err(map_query_err)?;

        tx.commit().map_err(map_query_err)?;
        Ok(())
    })?;

    get_search_index_status(db)
}

pub fn get_search_index_status(db: &Database) -> Result<SearchIndexStatus, AppError> {
    db.with_conn(|conn| {
        let mut counts_by_kind = BTreeMap::new();
        let mut total_items = 0_u32;

        let mut stmt = conn
            .prepare("SELECT kind, COUNT(*) FROM search_index GROUP BY kind")
            .map_err(map_query_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
            })
            .map_err(map_query_err)?;
        for row in rows {
            let (kind, count) = row.map_err(map_query_err)?;
            total_items += count;
            counts_by_kind.insert(kind, count);
        }

        let last_rebuilt_at: Option<String> = conn
            .query_row(
                "SELECT value FROM search_meta WHERE key = 'last_rebuilt_at'",
                [],
                |row| row.get(0),
            )
            .ok();

        Ok(SearchIndexStatus {
            fts5_enabled: true,
            total_items,
            counts_by_kind,
            last_rebuilt_at,
        })
    })
}

pub fn search_workspace(
    db: &Database,
    raw_query: &str,
    kind_filter: Option<&str>,
    limit: usize,
) -> Result<SearchResponse, AppError> {
    let trimmed = raw_query.trim().to_string();
    let Some(fts_query) = build_safe_fts_query(&trimmed) else {
        return Ok(SearchResponse {
            query: trimmed,
            hits: Vec::new(),
        });
    };

    let clamped_limit = limit.clamp(1, MAX_SEARCH_LIMIT) as i64;
    let normalized_kind = kind_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");

    let hits = db.with_conn(|conn| {
        let sql = if normalized_kind.is_some() {
            "SELECT item_id, kind, title, subtitle,
                    snippet(search_index, 4, '[[', ']]', '...', 18) AS excerpt,
                    project_id, target,
                    bm25(search_index, 0.0, 0.0, 3.0, 1.5, 1.0, 0.0, 0.0) AS score
             FROM search_index
             WHERE search_index MATCH ?1 AND kind = ?2
             ORDER BY score ASC
             LIMIT ?3"
        } else {
            "SELECT item_id, kind, title, subtitle,
                    snippet(search_index, 4, '[[', ']]', '...', 18) AS excerpt,
                    project_id, target,
                    bm25(search_index, 0.0, 0.0, 3.0, 1.5, 1.0, 0.0, 0.0) AS score
             FROM search_index
             WHERE search_index MATCH ?1
             ORDER BY score ASC
             LIMIT ?2"
        };

        let mut stmt = conn.prepare(sql).map_err(map_query_err)?;
        let map_row = |row: &rusqlite::Row<'_>| {
            Ok(SearchHit {
                item_id: row.get(0)?,
                kind: row.get(1)?,
                title: row.get(2)?,
                subtitle: row.get(3)?,
                excerpt: row.get(4)?,
                project_id: row.get(5)?,
                target: row.get(6)?,
                score: row.get(7)?,
            })
        };

        let mut collected = Vec::new();
        if let Some(kind) = normalized_kind {
            let rows = stmt
                .query_map(params![fts_query, kind, clamped_limit], map_row)
                .map_err(map_query_err)?;
            for item in rows {
                collected.push(item.map_err(map_query_err)?);
            }
        } else {
            let rows = stmt
                .query_map(params![fts_query, clamped_limit], map_row)
                .map_err(map_query_err)?;
            for item in rows {
                collected.push(item.map_err(map_query_err)?);
            }
        }
        Ok(collected)
    })?;

    Ok(SearchResponse {
        query: trimmed,
        hits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents;
    use crate::inbox;
    use crate::notes::{self, CreateNoteInput};
    use crate::projects::{self, CreateProjectInput};

    #[test]
    fn builds_safe_fts_queries_from_arbitrary_punctuation() {
        assert_eq!(build_safe_fts_query("   "), None);
        assert_eq!(build_safe_fts_query("\"\"***"), None);
        assert_eq!(
            build_safe_fts_query("rust NOT \"sqlite:fts5\""),
            Some("\"rust\"* \"NOT\"* \"sqlite:fts5\"*".to_string())
        );
    }

    #[test]
    fn indexes_and_searches_across_projects_notes_documents_and_inbox() {
        let root =
            std::env::temp_dir().join(format!("graphite_search_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = AppDirectories::from_roots(
            root.join("config"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("tmp"),
        );
        paths.ensure_all().expect("paths created");

        let db = Database::open(paths.database_path.clone(), paths.backups_dir.clone())
            .expect("db opens");
        projects::apply_migrations(&db).expect("projects");
        documents::apply_migrations(&db).expect("documents");
        notes::apply_migrations(&db).expect("notes");
        inbox::apply_migrations(&db).expect("inbox");
        apply_migrations(&db).expect("search");

        let proj = projects::create_project(
            &db,
            CreateProjectInput {
                name: "Quantum Kernel".to_string(),
                description: Some("Research notes on scheduling heuristics".to_string()),
                color: None,
                icon: None,
                status: None,
                primary_dir: None,
            },
        )
        .expect("project");

        projects::create_task(
            &db,
            projects::CreateTaskInput {
                project_id: proj.id.clone(),
                title: "Benchmark FTS5 ranking".to_string(),
                description: Some("Compare BM25 weights".to_string()),
                priority: Some(projects::TaskPriority::High),
                due_date: None,
            },
        )
        .expect("task");

        notes::create_note(
            &db,
            CreateNoteInput {
                title: Some("Heuristics Check".to_string()),
                content: Some("Remember to profile sqlite tokenizer throughput".to_string()),
                project_id: Some(proj.id.clone()),
                ..Default::default()
            },
        )
        .expect("note");

        let doc_file = paths.documents_dir.join("design-spec.md");
        fs::write(
            &doc_file,
            "# Design Spec\nGraphite uses SQLite FTS5 indexing.",
        )
        .expect("write doc");

        let status = rebuild_search_index(&db, &paths).expect("rebuild index");
        assert!(status.fts5_enabled);
        assert!(status.total_items >= 4);
        assert!(status.last_rebuilt_at.is_some());

        let resp = search_workspace(&db, "FTS5", None, 20).expect("search works");
        assert!(resp.hits.iter().any(|h| h.kind == "task"));
        assert!(resp.hits.iter().any(|h| h.kind == "document"));

        let filtered =
            search_workspace(&db, "tokenizer", Some("note"), 20).expect("filtered search");
        assert_eq!(filtered.hits.len(), 1);
        assert_eq!(filtered.hits[0].kind, "note");

        // Punctuation stress query should never error
        let punct = search_workspace(&db, "C++ AND \"foo:bar\" (", None, 10)
            .expect("punctuation handled safely");
        assert!(punct.hits.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
