# Backup, Restore & Recovery Guide

Graphite separates configuration, SQLite metadata, app-owned files, caches, and logs into OS-appropriate directories resolved at runtime under Windows (`%APPDATA%\com.graphite.app` and `%LOCALAPPDATA%\com.graphite.app`).

## Data Ownership Model

- **Stored in SQLite (`graphite.db`):** Projects, resource metadata, task checklists, activity logs, sticky note metadata/bodies, document workspace tabs, recovery drafts, recent document list, FTS5 search index, and Agent Inbox metadata.
- **Stored on disk by Graphite (`documents/`, `inbox_store/`, `backups/`, `logs/`):** App-owned Markdown drafts created in `documents/`, copied Agent Inbox bundles, rotating logs (`graphite.log` + up to 5 rotated files), and automatic SQLite snapshots.
- **Referenced in place (NEVER moved or copied into a central vault):** User-linked project directories (`primary_dir`, `additional_dirs`), project resources (`file`, `markdown`, `directory`), and externally opened Markdown files.

## Exporting a Portable Workspace Backup

1. Open **Settings** -> **Storage & Index**.
2. Click **Export Backup…** and choose a `.json` destination.
3. Graphite writes an atomic schema-versioned bundle (`schemaVersion: 1`) containing:
   - `settings.json` preferences (`layout`, `shortcuts`, integrations). Legacy `appearance` fields are ignored on restore.
   - Projects, directories, resources, tasks, sticky notes, and recent document entries.
   - Full text contents of app-owned Markdown/text documents in `documents/` (`<= 5 MiB` per file).
   - `externalLinkedPaths`: an explicit manifest of external file/directory paths referenced by your projects that were **not** copied into the bundle.

## Restoring Safely

1. Open **Settings** -> **Storage & Index** -> **Restore Backup…**.
2. Before modifying any rows, Graphite:
   - Validates bundle schema version (`1`), filenames, and `settings` structure.
   - Creates an automatic SQLite `VACUUM INTO` safety snapshot in `backups/graphite-pre-pre-restore-*.db` (retaining the latest 10 snapshots).
3. Rows and app-owned files are restored atomically inside a single SQLite transaction, `settings.json` is atomically replaced, and the FTS5 search index is rebuilt.

## Automatic Recovery Features

- **Pre-migration backups:** Before applying any new feature SQLite schema migration on an existing database, Graphite runs `VACUUM INTO` to create a timestamped snapshot under `backups/`.
- **Corrupted `settings.json` recovery:** If `settings.json` becomes malformed JSON or fails validation, Graphite preserves it as `settings.corrupted.<timestamp>.<seq>.json` (never silently deleting it), restores safe defaults, and surfaces a warning banner in Diagnostics.
- **Document crash recovery & conflict protection:** Unsaved editor buffers periodically persist to SQLite `document_recovery`. Saving detects external disk changes (`expectedFingerprint`) before overwriting.
- **Cache cleanup & log rotation:** Use **Clear Cache & Prune Logs** in Settings -> **Storage & Index** to purge `cache/`, prune old rotated log files, and rebuild the FTS5 index.
