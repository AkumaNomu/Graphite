use crate::error::AppError;
use crate::storage::db::{Database, Migration};

/// Preserved schema migrations for legacy Agent Inbox tables so existing user SQLite databases
/// and migration history remain intact without active background ingestion or inbox commands.
pub const INBOX_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_agent_inbox_tables",
    sql: "
        CREATE TABLE IF NOT EXISTS agent_outputs (
            id TEXT PRIMARY KEY,
            external_id TEXT,
            source TEXT NOT NULL,
            title TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
            project_ref TEXT,
            output_type TEXT NOT NULL DEFAULT 'report',
            source_status TEXT NOT NULL DEFAULT 'completed',
            priority TEXT NOT NULL DEFAULT 'normal',
            tags_json TEXT NOT NULL DEFAULT '[]',
            document_path TEXT,
            bundle_dir TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            metadata_json TEXT NOT NULL DEFAULT '{}',
            is_read INTEGER NOT NULL DEFAULT 0,
            pinned INTEGER NOT NULL DEFAULT 0,
            archived INTEGER NOT NULL DEFAULT 0,
            action_required INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            ingested_at TEXT NOT NULL
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_agent_outputs_external_id
            ON agent_outputs(external_id)
            WHERE external_id IS NOT NULL;

        CREATE TABLE IF NOT EXISTS agent_attachments (
            id TEXT PRIMARY KEY,
            output_id TEXT NOT NULL REFERENCES agent_outputs(id) ON DELETE CASCADE,
            relative_path TEXT NOT NULL,
            resolved_path TEXT,
            mime_kind TEXT NOT NULL,
            size_bytes INTEGER NOT NULL DEFAULT 0,
            missing INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS inbox_failures (
            id TEXT PRIMARY KEY,
            source_name TEXT NOT NULL,
            reason TEXT NOT NULL,
            quarantine_path TEXT,
            created_at TEXT NOT NULL
        );
    ",
}];

pub fn apply_migrations(db: &Database) -> Result<u32, AppError> {
    db.apply_migrations("inbox", &INBOX_MIGRATIONS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects;
    use crate::storage::paths::AppDirectories;
    use std::fs;

    #[test]
    fn preserves_legacy_inbox_tables_and_migration_history() {
        let root =
            std::env::temp_dir().join(format!("graphite_inbox_schema_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = AppDirectories::from_roots(
            root.join("cfg"),
            root.join("data"),
            root.join("cache"),
            root.join("logs"),
            root.join("tmp"),
        );
        paths.ensure_all().unwrap();
        let db = Database::open(paths.database_path.clone(), paths.backups_dir.clone()).unwrap();
        projects::apply_migrations(&db).unwrap();
        let ver = apply_migrations(&db).unwrap();
        assert_eq!(ver, 1);

        let count: i64 = db
            .with_conn(|conn| {
                conn.query_row("SELECT COUNT(*) FROM agent_outputs", [], |r| r.get(0))
                    .map_err(|e| crate::error::AppError::internal(e.to_string()))
            })
            .unwrap();
        assert_eq!(count, 0);

        let _ = fs::remove_dir_all(&root);
    }
}
