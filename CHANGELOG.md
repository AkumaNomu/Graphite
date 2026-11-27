# Changelog

## V0.1.0

### Core Shell & Persistence

- Modular monolith desktop workspace for Windows (Tauri 2 + Rust + Svelte 5 + TypeScript + native CSS).
- Static typed feature registry, bounded history navigation, centralized IPC error handling (`AppError` / `IpcError`), and per-view `<svelte:boundary>` error isolation.
- Platform-aware Windows directories (`AppDirectories`), atomic file writes (`write_atomic`), corrupted `settings.json` preservation, bundled SQLite (`rusqlite`) with WAL/foreign-keys, per-feature migrations, and automatic pre-migration `VACUUM INTO` backups.

### Features & Productivity

- **Projects:** Non-invasive project metadata, status/pinning/reordering, multiple linked directories, resource links (`file`, `markdown`, `directory`, `url`, `github`), task lists, activity log, lazy directory browser with ignore rules, **Open Terminal**, **Open Editor**, and **Open URL**.
- **Documents & Rendering:** Multi-tab reading/edit/split CodeMirror 6 editor with CRLF/BOM preservation, external modification conflict detection, unsaved-buffer recovery drafts, standalone document viewer windows (`viewer_*`) with always-on-top pinning, and extensible sanitized Markdown rendering (`markdown-it`, `DOMPurify`, lazy KaTeX, Shiki, Mermaid, callouts, CSV/JSON/log previews).
- **Sticky Notes & Tray:** Persistent, optionally always-on-top compact frameless sticky note windows (`sticky_*`) with checklists and colors, global quick-capture shortcut (`Alt+Shift+N`), and Windows system tray integration (`close_to_tray`).
- **Agent Inbox:** Filesystem watcher (`notify`) + startup reconciliation, `manifest.json` v1 bundles and standalone `.md` drop ingestion, quarantine + duplicate detection, bounded CSV/TSV preview, and desktop notifications.
- **CLI & Local IPC:** Standalone `graphite-cli.exe` + per-user Windows named-pipe IPC (`\\.\pipe\graphite-v01-<user>`) with `--json`, auto-launch, and single-instance document forwarding.
- **Search, Command Palette & Customization:** SQLite FTS5 workspace search (`SearchView`), `Ctrl+K` / `Ctrl+P` Command Palette, collapsible/resizable sidebar, configurable workspace shortcuts with conflict detection, layout density/width/font settings, and categorized Settings.
- **Reliability & Release Prep:** Portable workspace backup/export and safe restore (with pre-restore `VACUUM INTO` snapshot), bounded rotating file logging in `logs/`, cache maintenance, scale/stress tests, and V0.1 Windows release packaging (`graphite.exe`, `graphite-cli.exe`, MSI/NSIS installers).
