use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{Connection, Transaction};
use serde::Serialize;

use crate::error::AppError;
use crate::storage::util;

const MAX_MIGRATION_BACKUPS: usize = 10;
static BACKUP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Declarative SQL migration owned by `core` or an individual feature module.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

const CORE_MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "create_core_metadata",
    sql: "
        CREATE TABLE IF NOT EXISTS app_metadata (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
    ",
}];

/// Summary of database health and migration state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseStatus {
    pub path: String,
    pub sqlite_version: String,
    pub core_schema_version: u32,
    pub applied_migrations_count: u32,
    pub foreign_keys_enabled: bool,
    pub journal_mode: String,
    pub last_backup_path: Option<String>,
}

/// Thread-safe SQLite database owner with versioned per-feature migrations and pre-migration backups.
pub struct Database {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    backups_dir: PathBuf,
    last_backup_path: Mutex<Option<String>>,
}

impl Database {
    /// Opens (or initializes) SQLite at `db_path`, configures durability/FK pragmas,
    /// and applies core schema migrations.
    pub fn open(db_path: PathBuf, backups_dir: PathBuf) -> Result<Self, AppError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|err| AppError::Infrastructure {
                code: "STORAGE_DIR_ERROR",
                message: format!(
                    "failed to create database directory '{}': {err}",
                    parent.display()
                ),
            })?;
        }

        fs::create_dir_all(&backups_dir).map_err(|err| AppError::Infrastructure {
            code: "STORAGE_DIR_ERROR",
            message: format!(
                "failed to create backups directory '{}': {err}",
                backups_dir.display()
            ),
        })?;

        let conn = Connection::open(&db_path).map_err(|err| AppError::Infrastructure {
            code: "DB_OPEN_FAILED",
            message: format!("failed to open database '{}': {err}", db_path.display()),
        })?;

        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS schema_migrations (
                feature TEXT NOT NULL,
                version INTEGER NOT NULL,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL,
                PRIMARY KEY (feature, version)
            );
            ",
        )
        .map_err(|err| AppError::Infrastructure {
            code: "DB_INIT_FAILED",
            message: format!("failed to configure SQLite pragmas and migration table: {err}"),
        })?;

        let db = Self {
            conn: Mutex::new(conn),
            db_path,
            backups_dir,
            last_backup_path: Mutex::new(None),
        };

        db.apply_migrations("core", &CORE_MIGRATIONS)?;
        Ok(db)
    }

    /// Applies pending versioned migrations for `feature` inside a single transaction,
    /// creating a consistent SQLite backup first when modifying an existing database.
    pub fn apply_migrations(
        &self,
        feature: &str,
        migrations: &[Migration],
    ) -> Result<u32, AppError> {
        let feature = feature.trim();
        if feature.is_empty() {
            return Err(AppError::validation(
                "migration feature name cannot be empty",
            ));
        }

        let mut sorted = migrations.to_vec();
        sorted.sort_by_key(|m| m.version);
        for pair in sorted.windows(2) {
            if pair[0].version == pair[1].version {
                return Err(AppError::Infrastructure {
                    code: "DB_MIGRATION_FAILED",
                    message: format!(
                        "duplicate migration version {} for feature '{feature}'",
                        pair[0].version
                    ),
                });
            }
        }

        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("database lock poisoned"))?;

        let current_version: u32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations WHERE feature = ?1",
                [feature],
                |row| row.get(0),
            )
            .map_err(|err| AppError::Infrastructure {
                code: "DB_MIGRATION_FAILED",
                message: format!("failed to query migration state for '{feature}': {err}"),
            })?;

        let pending: Vec<Migration> = sorted
            .into_iter()
            .filter(|m| m.version > current_version)
            .collect();

        if pending.is_empty() {
            return Ok(current_version);
        }

        let existing_migrations_total: u32 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .map_err(|err| AppError::Infrastructure {
                code: "DB_MIGRATION_FAILED",
                message: format!("failed to inspect existing migrations: {err}"),
            })?;

        if existing_migrations_total > 0 {
            let backup_path = create_sqlite_backup(&conn, &self.backups_dir, feature)?;
            prune_old_backups(&self.backups_dir, MAX_MIGRATION_BACKUPS);
            if let Ok(mut guard) = self.last_backup_path.lock() {
                *guard = Some(backup_path.display().to_string());
            }
        }

        let tx = conn.transaction().map_err(|err| AppError::Infrastructure {
            code: "DB_MIGRATION_FAILED",
            message: format!("failed to start migration transaction for '{feature}': {err}"),
        })?;

        let mut latest = current_version;
        for migration in pending {
            tx.execute_batch(migration.sql)
                .map_err(|err| AppError::Infrastructure {
                    code: "DB_MIGRATION_FAILED",
                    message: format!(
                        "migration '{feature}' v{} ({}) failed: {err}",
                        migration.version, migration.name
                    ),
                })?;

            tx.execute(
                "INSERT INTO schema_migrations (feature, version, name, applied_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    feature,
                    migration.version,
                    migration.name,
                    util::utc_now_rfc3339()
                ],
            )
            .map_err(|err| AppError::Infrastructure {
                code: "DB_MIGRATION_FAILED",
                message: format!(
                    "failed to record migration '{feature}' v{}: {err}",
                    migration.version
                ),
            })?;

            latest = migration.version;
        }

        tx.commit().map_err(|err| AppError::Infrastructure {
            code: "DB_MIGRATION_FAILED",
            message: format!("failed to commit migrations for '{feature}': {err}"),
        })?;

        Ok(latest)
    }

    /// Executes a read or single-statement operation with safe mutex locking.
    pub fn with_conn<F, T>(&self, f: F) -> Result<T, AppError>
    where
        F: FnOnce(&Connection) -> Result<T, AppError>,
    {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("database lock poisoned"))?;
        f(&conn)
    }

    /// Executes a multi-statement write inside an atomic SQLite transaction.
    pub fn with_tx<F, T>(&self, f: F) -> Result<T, AppError>
    where
        F: FnOnce(&Transaction<'_>) -> Result<T, AppError>,
    {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("database lock poisoned"))?;
        let tx = conn.transaction().map_err(|err| AppError::Infrastructure {
            code: "DB_TX_FAILED",
            message: format!("failed to begin transaction: {err}"),
        })?;

        let result = f(&tx)?;
        tx.commit().map_err(|err| AppError::Infrastructure {
            code: "DB_TX_FAILED",
            message: format!("failed to commit transaction: {err}"),
        })?;
        Ok(result)
    }

    pub fn create_safety_backup(&self, label: &str) -> Result<PathBuf, AppError> {
        let backup_path = self.with_conn(|conn| {
            let path = create_sqlite_backup(conn, &self.backups_dir, label)?;
            prune_old_backups(&self.backups_dir, MAX_MIGRATION_BACKUPS);
            Ok(path)
        })?;
        if let Ok(mut guard) = self.last_backup_path.lock() {
            *guard = Some(backup_path.display().to_string());
        }
        Ok(backup_path)
    }

    pub fn status(&self) -> Result<DatabaseStatus, AppError> {
        let last_backup_path = self
            .last_backup_path
            .lock()
            .map_err(|_| AppError::internal("backup state lock poisoned"))?
            .clone();

        self.with_conn(|conn| {
            let sqlite_version: String = conn
                .query_row("SELECT sqlite_version()", [], |row| row.get(0))
                .map_err(map_query_err)?;
            let core_schema_version: u32 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations WHERE feature = 'core'",
                    [],
                    |row| row.get(0),
                )
                .map_err(map_query_err)?;
            let applied_migrations_count: u32 = conn
                .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0))
                .map_err(map_query_err)?;
            let fk: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
                .map_err(map_query_err)?;
            let journal_mode: String = conn
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .map_err(map_query_err)?;

            Ok(DatabaseStatus {
                path: self.db_path.display().to_string(),
                sqlite_version,
                core_schema_version,
                applied_migrations_count,
                foreign_keys_enabled: fk == 1,
                journal_mode,
                last_backup_path,
            })
        })
    }
}

pub fn map_query_err(err: rusqlite::Error) -> AppError {
    AppError::Infrastructure {
        code: "DB_QUERY_FAILED",
        message: format!("database query failed: {err}"),
    }
}

fn create_sqlite_backup(
    conn: &Connection,
    backups_dir: &Path,
    feature: &str,
) -> Result<PathBuf, AppError> {
    let ts = util::utc_timestamp_compact();
    let seq = BACKUP_SEQ.fetch_add(1, Ordering::Relaxed);
    let filename = format!("graphite-pre-{feature}-{ts}-{seq:04}.db");
    let backup_path = backups_dir.join(filename);
    let escaped = backup_path.display().to_string().replace('\'', "''");

    conn.execute(&format!("VACUUM INTO '{escaped}'"), [])
        .map_err(|err| AppError::Infrastructure {
            code: "DB_BACKUP_FAILED",
            message: format!("failed to back up database before '{feature}' migration: {err}"),
        })?;

    Ok(backup_path)
}

fn prune_old_backups(backups_dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(backups_dir) else {
        return;
    };

    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with("graphite-pre-") && name.ends_with(".db"))
        })
        .collect();

    if files.len() <= keep {
        return;
    }

    files.sort();
    let remove_count = files.len() - keep;
    for path in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db_paths(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("graphite_db_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let db_path = root.join("graphite.db");
        let backups_dir = root.join("backups");
        (root, db_path, backups_dir)
    }

    #[test]
    fn initializes_reopens_and_enforces_foreign_keys() {
        let (root, db_path, backups_dir) = temp_db_paths("init_fk");
        let db = Database::open(db_path.clone(), backups_dir.clone()).unwrap();
        let status = db.status().unwrap();
        assert_eq!(status.core_schema_version, 1);
        assert!(status.foreign_keys_enabled);
        assert_eq!(status.journal_mode.to_lowercase(), "wal");

        // Reopen existing DB idempotently.
        drop(db);
        let db2 = Database::open(db_path, backups_dir).unwrap();
        assert_eq!(db2.status().unwrap().core_schema_version, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backs_up_before_feature_migration_and_rolls_back_failed_tx() {
        let (root, db_path, backups_dir) = temp_db_paths("migrations");
        let db = Database::open(db_path, backups_dir.clone()).unwrap();

        let feature_migrations = [Migration {
            version: 1,
            name: "create_items",
            sql: "CREATE TABLE items (id TEXT PRIMARY KEY, parent_id TEXT REFERENCES items(id));",
        }];

        let v = db
            .apply_migrations("sample", &feature_migrations)
            .expect("feature migration should succeed");
        assert_eq!(v, 1);

        // Pre-migration backup should exist because core v1 was already present.
        let status = db.status().unwrap();
        assert!(status.last_backup_path.is_some());
        assert!(Path::new(status.last_backup_path.as_ref().unwrap()).exists());

        // Foreign key constraint should reject invalid parent_id.
        let fk_err = db
            .with_tx(|tx| {
                tx.execute(
                    "INSERT INTO items (id, parent_id) VALUES ('child', 'missing_parent')",
                    [],
                )
                .map_err(map_query_err)?;
                Ok(())
            })
            .expect_err("foreign key violation must fail");
        assert_eq!(fk_err.code(), "DB_QUERY_FAILED");

        // Failed migration rolls back cleanly without recording version 2.
        let bad_migration = [Migration {
            version: 2,
            name: "bad_sql",
            sql: "CREATE TABLE ok_table (id TEXT); SELECT * FROM nonexistent_table;",
        }];
        let mig_err = db
            .apply_migrations("sample", &bad_migration)
            .expect_err("invalid migration must fail");
        assert_eq!(mig_err.code(), "DB_MIGRATION_FAILED");
        assert_eq!(
            db.apply_migrations("sample", &feature_migrations).unwrap(),
            1
        );

        let _ = fs::remove_dir_all(&root);
    }
}
