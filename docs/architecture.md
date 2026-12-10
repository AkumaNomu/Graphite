# Architecture

GPUI Typeset opens files and stored recovery drafts. Typeset and Atlas Skills share a rendered text editor in each host. On the web host, `src/lib/renderer/` maps editable text runs to Markdown and validates a reparse before returning updated source. The document and vault controllers own their respective drafts, saves, and conflict handling.

On the Windows GPUI host, Atlas caches the vault graph projection and the base board scene. Viewport changes reuse the same scene. Card drags reuse the projection and build temporary geometry from the drag offsets. The canvas paints its background grid from one reusable image tile.

The offline CLI uses the same vault scanner as Atlas. A focused inventory filters the scan results by stable resource identities and derives incoming references from the full inventory.

Linux desktop integration uses `xdg-open` for files, directories, and URLs, and `gnome-terminal` for the terminal action. The CLI and single-instance handoff use a private Unix socket in `XDG_RUNTIME_DIR` on Linux and a named pipe on Windows. Fedora CI verifies compilation, tests, debug RPM packaging, and desktop startup with CLI IPC under Xvfb. Interactive desktop behavior remains unverified.

Graphite uses a **modular monolith** with strict separation between the desktop host layer (Tauri / WebView2), core Rust domain modules, the application shell, and independent vertical features.

**Current workspace surface:** The title bar exposes Atlas (`canvas`) and Typeset (`documents`). Settings (`settings`) is registered as a non-tab destination opened from the shared title bar gear. Legacy feature modules and their stored data remain outside navigation for compatibility and shared rendering support. Appearance is fixed to dark; legacy `appearance` fields are ignored when reading settings and omitted on the next write.

## Architectural Layers & Allowed Dependencies

Dependencies flow strictly downward/inward; cross-feature internal imports and UI-to-Tauri imports are forbidden:

| Layer                       | Location                          | May Depend On                                                                                         | Must NOT Depend On                                                             |
| --------------------------- | --------------------------------- | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| **UI Views & Features**     | `src/features/<id>/`              | `src/components/`, `src/lib/errors/`, `src/lib/ipc/` (or feature services), `src/app/featureTypes.ts` | Other `src/features/*` internals, `@tauri-apps/api`, `src/app/shell.svelte.ts` |
| **Shared UI Primitives**    | `src/components/`                 | `src/styles/tokens.css`, `src/lib/errors/appError.ts` (types)                                         | `src/features/*`, `src/app/*`, `@tauri-apps/api`                               |
| **App Shell & Navigation**  | `src/app/`, `src/App.svelte`      | `src/features/*/index.ts`, `src/components/`, `src/lib/*`                                             | Internal files inside `src/features/<id>/`                                     |
| **Frontend Services & IPC** | `src/lib/ipc/`, `src/lib/errors/` | `@tauri-apps/api` (only inside `src/lib/ipc/client.ts`)                                               | `src/app/*`, `src/features/*`, `src/components/`                               |
| **Tauri Command Adapters**  | `src-tauri/src/commands/`         | `tauri`, `crate::state::AppState`, pure Rust domain modules                                           | Frontend code                                                                  |
| **Rust Domain Modules**     | `src-tauri/src/*.rs`, `storage/`  | `std`, `serde`, `log`, `rusqlite`, `crate::error`                                                     | `tauri` types (`AppHandle`, `State`, `WebviewWindow`)                          |

## How the Application Shell Works

- **`src/app/shell.svelte.ts`** owns application initialization, navigation and external open intents, render error reporting, and dev-only fault simulation.
- **`src/app/screenshot.ts`** captures the app root as a PNG with `html2canvas` and copies it through the browser clipboard API. `Ctrl+Shift+Y` captures the visible app; `Ctrl+Shift+U` expands scrollable content in the cloned document for a full-page capture. The shell reports failures in the UI.
- **`src/App.svelte`** renders Atlas and Typeset navigation in the title bar. The shared settings destination is not a workspace tab. Each feature mounts on first visit and stays mounted while hidden. The active flag gates workspace-level shortcuts and Typeset file drops.
- Each workspace has its own `<svelte:boundary>`. A render failure replaces its view with a retry action while the title bar still provides access to the other workspace.

## Feature-Oriented Architecture & Registry

Each feature lives in `src/features/<id>/` and exposes only its `FeatureDefinition` barrel (`index.ts`):

- `<Feature>View.svelte` — Primary view receiving `FeatureViewProps` (`{ onNavigate }`).
- `<feature>.svelte.ts` — Optional feature-scoped reactive controller (`$state` / `$derived`).
- Optional `types.ts`, `service.ts`, `components/`, and `*.test.ts` kept private to that feature directory.

**Registration (`src/app/registry.ts`):**

- `FEATURE_LIST` registers `canvasFeature`, `documentsFeature`, and the non-tab `settingsFeature`. Atlas is the default for a fresh profile.
- `buildFeatureRegistry()` in `src/app/registryCore.ts` validates unique non-empty IDs, derives `FeatureId`, sorts entries with `nav` metadata by `nav.order`, and indexes features by ID.

### Example: Adding a New Feature

1. Create `src/features/notes/NotesView.svelte`:
   ```svelte
   <script lang="ts">
     import type { FeatureViewProps } from "../../app/featureTypes.ts";
     let { onNavigate }: FeatureViewProps = $props();
   </script>

   <section>
     <h2>Notes</h2>
     <button type="button" onclick={() => onNavigate("home")}>Back Home</button>
   </section>
   ```
2. Export its public definition in `src/features/notes/index.ts`:
   ```ts
   import type { FeatureDefinition } from "../../app/featureTypes.ts";
   import NotesView from "./NotesView.svelte";

   export const notesFeature: FeatureDefinition<"notes"> = {
     id: "notes",
     name: "Notes",
     description: "Example workspace feature",
     nav: { label: "Notes", order: 30, shortcutHint: "Alt+3" },
     view: NotesView,
   };
   ```
3. Register `notesFeature` in `FEATURE_LIST` inside `src/app/registry.ts`:
   ```ts
   const FEATURE_LIST = [
     homeFeature,
     diagnosticsFeature,
     notesFeature,
   ] as const;
   ```
   No changes to `App.svelte`, `navigationCore.ts`, or other features are required.

## Navigation

- **`src/app/navigationCore.ts`** is a pure TypeScript state machine managing `activeId`, a bounded `history` stack, and `lastError`.
- Invalid destinations (`!isValidDestination(id)`) are rejected cleanly: `activeId` stays unchanged and `lastError` records an `ApplicationError("INVALID_NAVIGATION_TARGET", ...)`.
- **`src/app/navigation.svelte.ts`** binds reactive `$state` to `navigationCore` and asks `windowService` to synchronize the main window title (`Graphite — <Feature Name>`) after successful navigation.
- Views trigger programmatic navigation via the `onNavigate(targetId)` prop rather than importing other features.

## State Management & Ownership

Avoid putting all application data into a single global store:

- **Application shell state (`src/app/shell.svelte.ts`):** Initialization, fatal errors, global keyboard shortcuts, render-boundary recovery.
- **Settings state (`src/app/settings.svelte.ts`):** Layout preferences and debounced persistence of `lastActiveView`.
- **Navigation state (`src/app/navigation.svelte.ts`):** Active feature ID, history stack, navigation errors.
- **Feature-specific state (`src/features/<id>/*.svelte.ts`):** Created per feature (e.g., `createDiagnosticsController()`), isolated from other features.
- **Native backend state (`src-tauri/src/state.rs`):** `AppState` owns dedicated per-domain structs (`DiagnosticsState`, `StorageService`) managed by Tauri.

## Local Persistence & Storage Conventions

- **Directory separation (`src-tauri/src/storage/paths.rs`):** Platform-aware Tauri paths separate `config` (`settings.json`), `data` (`graphite.db`, `documents/`, `backups/`), `cache` (rebuildable derived data), `logs`, and `temp`. Never hardcode usernames or install paths.
- **SQLite (`src-tauri/src/storage/db.rs`):** Uses `rusqlite` (`bundled`) with `PRAGMA foreign_keys = ON`, `WAL`, and `busy_timeout = 5000`. Features own their own schemas, queries, and versioned `Migration` slices tracked in `schema_migrations (feature, version)`. When pending migrations apply to an existing database, a consistent `VACUUM INTO` backup is saved under `data_dir/backups/` first.
- **Documents vs. database:** Keep documents, attachments, and large artifacts as ordinary files; store structured metadata, settings references, and indexes in SQLite.
- **Configuration (`src-tauri/src/storage/settings.rs`):** `settings.json` is schema-versioned (`schemaVersion`), validated on load/update, written atomically (`write_atomic`), and automatically recovers corrupted JSON by moving the bad file to `settings.corrupted.<ts>.<seq>.json` (never silently deleting user data).
- **Window geometry:** Main window dimensions/position/maximized state restore on startup and persist debounced on resize/move and close.

## Document Rendering Engine (`src/lib/renderer/`)

- **Layered separation:** Acquisition (`DocumentSource`) -> parsing & security transform (`markdown.ts`, `frontmatter.ts`, `math.ts`, `security.ts`) -> lazy enhancement (`code.ts` Shiki, `math.ts` KaTeX, `diagrams.ts` Mermaid) -> presentation (`DocumentViewer.svelte` + block components).
- **Decoupled from features:** `src/lib/renderer/` has zero dependencies on projects, agent inbox, or Tauri IPC; callers inject `assetResolver`, `onLinkClick`, and `onOpenExternalAsset`.
- **On-demand loading:** `katex`, `shiki` (JavaScript regex engine + per-language chunks), and `mermaid` load via dynamic `import(...)` only when a document contains math, code, or diagrams.
- **Security:** `markdown.ts` + `security.ts` validate link/image URI schemes, disable remote images by default, sanitize SVG and HTML via `DOMPurify`, and prevent documents from invoking privileged Tauri APIs.
- **Specialized renderers:** `specialized.ts` routes JSON, plain text, and Markdown cleanly without a runtime plugin system.

## Document Workspace & Standalone Viewers (`src/features/documents/`, `src-tauri/src/documents.rs`)

The Typeset workspace is a read-only viewer for individually selected Markdown/text/PDF files and shares the main window with Atlas. It registers settings and file actions in the title bar, restores tab order/active selection/pinned state through document IPC and SQLite, and supports temporary heading navigation and local document-width preferences without adding a file explorer. PDFs are loaded through a bounded Rust IPC reader as signature-checked base64 data URIs. Chart fences select a registered visualization preset and override its parameters. Content editing is handled by an external editor.

Markdown is rendered through the shared sanitized `DocumentViewer`; text files display as plain text. Typeset does not provide an embedded content editor.

- **File integrity:** `documents.rs` preserves UTF-8 BOM and `LF`/`CRLF` line endings, uses `write_atomic()`, and checks content fingerprints (`EXTERNAL_CONFLICT`) before overwriting.
- **Asset containment:** `read_document_image_asset()` canonicalizes relative paths against the active document directory, blocking traversal (`PATH_TRAVERSAL_BLOCKED`) and restricting image MIME types/sizes without exposing arbitrary `asset:` filesystem access.
- **Session & recovery compatibility:** Open tabs, recent documents, pinned tab state, legacy recovery drafts (`document_recovery`), and standalone viewer window geometries persist in SQLite under the `"documents"` feature migration namespace. Existing recovery drafts remain available as read-only content. Document width remains a frontend-local preference; the outline is temporary and sticky while open.
- **Standalone viewer windows:** `open_standalone_viewer` spawns `viewer_<hash>` Tauri windows loading `index.html?mode=viewer&windowId=...`, sharing Rust `AppState` and supporting `set_window_always_on_top`. These windows use the same read-only document renderer.

## Project Organization (`src/features/projects/`, `src-tauri/src/projects.rs`)

- **Independent of renderer:** `projects` has zero dependency on `src/lib/renderer/` or `src/features/documents/`; opening a project file in Documents goes through `src/app/workspaceIntent.svelte.ts` + `onNavigate("documents")`.
- **Relational schema:** Projects, additional directories, resources, tasks, and meaningful activity events persist in SQLite (`"projects"` migration namespace) with `ON DELETE CASCADE`. Deleting a project removes only Graphite metadata and never deletes linked files or directories on disk.
- **Lazy file browser:** `browse_project_directory()` lists one directory level on demand, validates containment inside the project's registered directories, and skips ignored directories (`node_modules`, `target`, `.git`, `dist`, `build`, `.svelte-kit`, `__pycache__`).

## Sticky Notes, Quick Capture & System Tray (`src/features/notes/`, `src-tauri/src/notes.rs`)

- **Lightweight sticky windows:** `src/main.ts` dynamically imports `StickyNoteWindowView.svelte` when `?mode=sticky` is present, keeping `DocumentViewer`, Shiki, KaTeX, and Mermaid out of sticky-note windows.
- **Persistence & lifecycle:** Notes persist in SQLite (`sticky_notes` under `"notes"` migrations) with debounced autosave, checklists, colors, always-on-top, and explicit delete only (closing a sticky window sets `is_open = false` without deleting data).
- **Monitor recovery:** `sanitize_window_placement()` checks `available_monitors()` before restoring main, viewer, or sticky window coordinates so disconnected monitors snap safely onto the active display.
- **Tray & global shortcut:** System tray (`Open Workspace`, `New Quick Note`, `View Notes`, `Exit Graphite`) distinguishes hide-to-tray from exit. `tauri-plugin-global-shortcut` registers the configurable quick-capture shortcut (`Alt+Shift+N` default) and records conflicts non-fatally in `AppState`.

## Agent Inbox & Artifact Ingestion (`src/features/inbox/`, `src-tauri/src/inbox.rs`)

- **Filesystem integration:** `notify` watches `data_dir/inbox/` with debouncing alongside startup reconciliation (`reconcile_inbox`). Dot-prefixed and `.tmp`/`.part`/`.partial` staging entries are ignored until atomically renamed.
- **Quarantine & idempotency:** Malformed JSON, unsupported schema versions, missing primary documents, and `..`/absolute path traversals quarantine into `data_dir/inbox_quarantine/` and log to `inbox_failures`. Duplicate `external_id` or content hashes skip idempotently.
- **Artifact presentation:** Markdown/JSON/text reuse `DocumentViewer` (`untrusted: true`, `allowRemoteImages: false`), CSV/TSV render bounded 200-row tables, and binary/large attachments fall back to external reveal/launch. See [docs/agent-inbox.md](agent-inbox.md).

## Window Management Conventions

- **Identifier convention:** The primary workspace window uses `"main"` (`MAIN_WINDOW_ID`). Future multi-window types will use deterministic prefixed IDs (`viewer:<docId>`, `sticky:<noteId>`, `utility:<name>`) and share Rust `AppState`.
- **Backend boundary (`src-tauri/src/window.rs` + `commands/window.rs`):** Pure validation (`validate_main_window_id`, `validate_window_title`) lives in `window.rs`; `commands/window.rs` performs native Tauri window calls (`get_window_info`, `set_window_title`).
- **Frontend boundary (`src/lib/ipc/window.ts` + `src/app/windowService.ts`):** All window operations route through `windowService`, returning explicit `WindowResult<T>` values.
- **Adding future window operations:**
  1. Add pure identifier/input validation and tests in `src-tauri/src/window.rs`.
  2. Expose a thin command in `src-tauri/src/commands/window.rs` and register it in `src-tauri/src/lib.rs`.
  3. Add typed IPC wrappers in `src/lib/ipc/window.ts` and expose high-level methods on `windowService` in `src/app/windowService.ts`.
  4. Keep `capabilities/default.json` least-privilege (prefer explicit Rust commands over broad frontend window permissions).

## Error Isolation & Troubleshooting

`src/lib/errors/appError.ts` classifies failures into four explicit domains:

1. **`rendering`**: Thrown while mounting/rendering a Svelte view; caught per-view by `<svelte:boundary>` without crashing navigation or the shell.
2. **`ipc`**: Transport/bridge failures between WebView2 and Tauri (`IPC_TRANSPORT_ERROR`, `UNKNOWN_IPC_ERROR`).
3. **`application`**: Invalid navigation targets, Rust input validation errors (`AppError::Application`), or frontend logic errors (`ApplicationError`).
4. **`native_runtime`**: Rust `AppError::Infrastructure` failures (OS, window handle, or runtime errors).

## IPC & Security Conventions

- **Commands vs. Events:** Use typed commands (`invokeCommand`) for request/response; reserve events for backend-pushed updates.
- **Naming:** `snake_case` Rust command names, `camelCase` JSON payloads.
- **Least privilege:** `src-tauri/capabilities/default.json` grants only `"core:default"` to `"main"`. `tauri.conf.json` enforces an explicit CSP and `withGlobalTauri: false`.
- **Untrusted future inputs:** Future rendered Markdown and external agent outputs must be treated as untrusted input and sanitized/isolated before rendering.

## Local IPC & CLI Integration Layer (Phase 8)

- **Windows Named-Pipe Server (`src-tauri/src/local_ipc.rs`):** Per-user named pipe (`\\.\pipe\graphite-v01-<username>`) running on Tauri's async Tokio runtime, accepting schema-versioned single-line JSON requests (`<= 64 KiB`) for `status`, `diagnostics`, `open_document`, `view_document`, `note_create`, `project_list`, `project_open`, and `send_to_inbox`.
- **Single-Instance Forwarding (`src-tauri/src/lib.rs`):** Second invocations of `graphite.exe` with a file/directory argument attempt to forward over the named pipe to the active instance rather than mutating shared SQLite/session state concurrently.
- **Standalone CLI (`cli/src/main.rs`):** Compiles to `graphite-cli.exe` using `clap` v4 + `serde_json`, auto-launching `graphite.exe` when needed (unless `--no-launch` or non-launching `status`), resolving relative paths from caller CWD, and returning deterministic JSON (`--json`) and exit codes (`0` / `1` / `2`).
- **Safe External Launches (`src-tauri/src/integrations.rs`):** Opens project directories in Windows Terminal / `cmd.exe` or a validated `preferredEditorPath`, and validates `http://` / `https://` URLs before passing to OS handlers without shell interpolation.

## Search Index, Command Palette & Layout Customization (Phase 9)

- **SQLite FTS5 Search (`src-tauri/src/search.rs`, `src-tauri/src/commands/search.rs`):** Feature-owned `"search"` migration creating the `search_index` FTS5 virtual table (`unicode61 remove_diacritics 2`) indexing projects, tasks, sticky notes, project resources, agent inbox outputs, and bounded content (`<= 256 KiB`) of registered/recent and app-owned Markdown/text files without recursive arbitrary disk scanning.
- **Query Safety:** `build_safe_fts_query` strips FTS syntax characters (`"`, `*`, `^`) and wraps terms as literal `"token"*` prefix clauses so punctuation or boolean words never throw FTS5 syntax errors. Highlight snippets (`[[...]]`) are split in `parseHighlightedSegments` (`src/features/search/searchCore.ts`) and rendered as plain escaped Svelte `<mark>` nodes without `@html`.
- **Command Palette & Workspace Shortcuts (`src/app/CommandPalette.svelte`, `src/app/paletteCore.ts`, `src/app/shortcutsCore.ts`):** Keyboard-first modal (`Ctrl+K` / `Ctrl+P`) executing strictly typed actions and jumping directly to FTS5 hits. Configurable workspace shortcuts with conflict detection and persistent layout preferences (`density`, `readingWidth`, `editorFontSize`, collapsible sidebar & width) are stored in `settings.json`.

## Portable Backup, Recovery & Maintenance (Phase 10)

- **Backup & Restore (`src-tauri/src/backup.rs`, `src-tauri/src/commands/storage.rs`):** Exports a schema-versioned (`schemaVersion: 1`) atomic JSON bundle containing settings, SQLite metadata (projects, directories, resources, tasks, notes, recent documents), and text contents of app-owned files under `documents_dir` (`<= 5 MiB` per file), while reporting external linked paths in `externalLinkedPaths` rather than copying external folders. Restoring validates schema/filenames first, triggers an automatic `VACUUM INTO` safety snapshot (`pre-restore`), restores rows inside a single transaction, replaces `settings.json` atomically, and rebuilds FTS5.
- **Bounded File Logging (`src-tauri/src/logging.rs`):** Writes post-initialization `INFO`/`DEBUG` (debug builds) and `WARN`/`ERROR` logs to `logs_dir/graphite.log` and rotates at `1 MiB` (retaining up to 5 rotated files).
- **Maintenance:** `run_storage_maintenance` clears `cache_dir`, prunes rotated logs, and rebuilds the FTS5 index cleanly.

## Universal Template Engine & Preset Registry (Phase 11)

- **Shared Template Engine (`src/lib/templates/`):** Deterministic schema v1 contracts (`TemplateDefinition`, `TemplateInstance`), typed inputs (including `record`, `table`, `list`, `color`, and safe `asset_ref`), constrained AST/JSON/SVG evaluators with context-specific escaping (Markdown, Mermaid, LaTeX, JSON, sanitized XML/SVG), 17 read-only built-in presets, and a static `TemplateOutputKind` renderer registry keeping `DocumentViewer.svelte` independent.
- **Portable Preset Persistence (`src-tauri/src/templates.rs`, `src-tauri/src/commands/templates.rs`):** Atomic versioned JSON files under `AppDirectories.templates_dir` (`data_dir/templates/<id>.json`), reconciled into SQLite `template_metadata` via `"templates"` migration v1, enforcing `BUILTIN_READ_ONLY`, `DUPLICATE_TEMPLATE_ID`, `TEMPLATE_REVISION_CONFLICT`, `UNSUPPORTED_TEMPLATE_SCHEMA`, and corrupted-file preservation.

## Template Studio & Preset Authoring (Phase 12)

- **Templates Feature (`src/features/templates/`):** Visual preset browser (search, category/source filters, favorites, archiving), dynamic `TemplateInputForm.svelte` for all 10 typed input kinds, `TemplateOutputPreview.svelte` (lazy DocumentViewer/Mermaid/KaTeX + CSP-safe `data:image/svg+xml` preview + structured JSON), visual field builder (add, edit, reorder, remove), guided selection-to-variable extraction (`extractSelectionToVariable`), bounded 50-step undo/redo (`studioCore.ts`), and Focus Mode.
- **Drafts & Preferences Persistence (`src-tauri/src/templates.rs` migration v2):** Separates unpublished/invalid Studio drafts (`template_studio_drafts`) from published JSON templates, tracks per-template favorites/archive/recent use (`template_preferences`), checks draft references before deletion, and exports standalone generated outputs via atomic file writes.
- **Document Handoff:** **Open in Documents** passes generated output through `workspaceIntent.requestNewDraftDocument` into a fresh split-mode tab inside `DocumentsView.svelte` without importing another feature's internals.

## Visual Diagram Builder & Mermaid Authoring (Phase 13)

- **Canonical Graph Model & Codecs (`src/lib/diagrams/`):** Separates versioned `DiagramSpec` (`schemaVersion: 1`, 7 node shapes, directed/undirected/bidirectional/dashed/weighted edges, groups, guided Sequence/ER/Class data) from layout (`layout.ts`: explicit topological layered auto-layout, grid snapping, alignment, distribution), Mermaid codec (`mermaidCodec.ts`: Visual-to-Mermaid export with explicit unsupported-feature warnings + tested subset flowchart importer), and sanitized theme-aware SVG/template exporters (`exporters.ts`).
- **Interactive SVG Canvas (`src/features/diagrams/DiagramCanvas.svelte`, `DiagramsView.svelte`):** Zero-dependency SVG/HTML workspace supporting drag-to-move, port-based edge connection, double-click inline rename, marquee selection, multi-select, keyboard navigation/copy/paste/undo/redo, zoom/pan/fit, 13 presets, guided Sequence/ER/Class editors, PNG rasterization, and **Save as Template**.
- **Portable Persistence (`src-tauri/src/diagrams.rs`, `src-tauri/src/commands/diagrams.rs`):** Atomic versioned JSON files in `AppDirectories.diagrams_dir` (`data_dir/diagrams/<id>.json`) indexed into SQLite `diagram_metadata` (`"diagrams"` migration v1), bounded at `<= 1 MiB` and preserving corrupted files via `.corrupted.*` recovery.

## Mathematical, Scientific & Data Visualizations (Phase 14)

- **Restricted Expression Parser (`src/lib/visualizations/exprParser.ts`):** Pure recursive-descent tokenizer, AST compiler (<= 128 nodes, depth <= 24), and bounded evaluator supporting arithmetic, powers, trig/hyperbolic/log/sqrt/activation functions and `x, t, a, b, c` variables — zero `eval`, `Function`, or unrestricted identifiers.
- **Computation & Plotting (`src/lib/visualizations/compute.ts`, `svgRenderer.ts`, `presets.ts`):** 11 interactive presets across Functions, Calculus (derivative secant/tangent, Riemann sums), Linear Algebra (2x2 matrix determinant scaling, vector dot-product projection), Probability (Normal PDF/CDF vs Binomial PMF), Discrete Math (propositional logic truth tables), Physics (ideal projectile motion with explicit units & assumptions), Data Visualization (CSV line/bar/scatter), and AI/ML (confusion matrix heatmap, gradient descent). Domain holes and asymptotes (such as `1/x`) split polylines cleanly rather than drawing misleading vertical bridges.
- **Interactive Studio (`src/features/visualizations/VisualizationsView.svelte`):** Sliders/numeric controls, KaTeX formula display, metric chips, SVG/JSON/Markdown export, and **Save as Template** (`chart_json`).

## Algorithm Visualization Studio (Phase 15)

- **Shared Deterministic Trace Engine (`src/lib/algorithms/`):** Versioned `AlgorithmExecutionTrace` (`schemaVersion: 1`, `origin`: `"verified_algorithm"` vs `"authored_demonstration"`), bounded trace safety caps (`<= 5,000` steps, cancellation signal), deterministic seeded array generators, strict negative-weight rejection in Dijkstra, and 12 built-in trace engines across Sorting (`bubble_sort`, `insertion_sort`, `selection_sort`, `merge_sort`, `quicksort`), Search (`binary_search`), Graphs (`bfs`, `dfs`, `dijkstra`), and Dynamic Programming (`fibonacci_dp`, `knapsack_01`, `lcs`).
- **Reusable Playback & Visualization Primitives (`src/components/algorithms/`):** Shared `TraceVisualizer.svelte` (array bars/pointers, SVG graphs with distances/frontier/shortest path, DP table grids with dependency & reconstruction paths, call stack, auxiliary queues/sets, variables, and operation counters), `PseudocodePanel.svelte` (line synchronization, invariants, complexity, prerequisites), and `TracePlayerControls.svelte` (first/back/play/pause/step/last/milestone-jump/scrubber/speed).
- **Algorithms Studio (`src/features/algorithms/`):** Registered in `src/app/registry.ts` (`order: 16.7`); runs parameterized traces, saves `algorithm_config` presets via `saveUserTemplate`, and sends study summaries into `DocumentsView` via `workspaceIntent`.

## Custom Visualization & Interactive Block Builder (Phase 16)

- **Storyboard Compiler & Trace Validation (`src/lib/visualBuilder/`):** Compiles manual step-by-step array, graph, and DP table walkthroughs into schema v1 `AlgorithmExecutionTrace` documents tagged `origin: "authored_demonstration"`, validates imported/authored trace JSON within bounded sizes (`<= 512 KiB`, `validateTraceDocument`), and exports `algorithm_config` template definitions or Markdown `workspace-viz` blocks.
- **Block Builder Studio (`src/features/visualBuilder/`):** Registered in `src/app/registry.ts` (`order: 16.8`); supports storyboard frame authoring (add, duplicate, reorder, remove) with 50-step Undo/Redo (`builderCore.ts`), Declarative Trace JSON editing/validation, and live preview through shared `TraceVisualizer`, `PseudocodePanel`, and `TracePlayerControls`.

## Advanced Document Authoring & Embedded Blocks (Phase 17)

- **Portable `workspace-viz` Fenced Syntax (`src/lib/renderer/vizBlock.ts`, `WorkspaceVizBlock.svelte`):** Parses schema-v1 ```workspace-viz JSON fences (`diagram`, `mermaid`, `latex`, `plot`, `algorithm`, `trace`) inside `parseMarkdownDocument`, enforces strict document-relative `sidecarPath` validation (blocking `..` traversal, absolute paths, and URL schemes), mounts lazily via `IntersectionObserver` or explicit user click inside `DocumentViewer.svelte`, and isolates block-level failures without breaking surrounding Markdown.
- **Typeset example (`examples/example.mdx`):** Open it from the file picker or externally. It demonstrates Markdown structure, local image rendering, KaTeX, highlighted code, Mermaid, the preset-based `chart` fence, and algorithm playback.

## Agent-Generated Artifacts, Schemas & Studio Import (Phase 18)

- **Agent Inbox Retired; Data Preserved (`src-tauri/src/inbox.rs`):** Active Agent Inbox UI (`src/features/inbox/`), IPC commands, watcher/startup ingestion, `SendToInbox` pipe action, and `graphite-cli send` have been removed. `INBOX_MIGRATIONS` (`agent_outputs`, `agent_attachments`, `inbox_failures`) remains in SQLite so existing user data, migration history, and backup compatibility are preserved.

## Canvas-First OLED Startup Shell & Atlas Workspace

- **Custom Windows Chrome (`src/components/WindowChrome.svelte`, `src-tauri/src/commands/window.rs`):** Undecorated main window (`decorations: false`, `resizable: true`) with compact 34px custom title bar, drag region, double-click maximize/restore, keyboard-accessible minimize/maximize/close controls backed by scoped Rust window commands (`window_start_dragging`, `window_minimize`, `window_toggle_maximize`, `window_close`) while keeping `capabilities/default.json` at `core:default` and `dialog:default`. `App.svelte` mounts the chrome around the active feature so window controls remain available during startup, errors, and workspace navigation.
- **Fullscreen Startup Canvas & Navigation (`src/App.svelte`, `src/features/canvas/`, `src/components/canvas/`):** Registers `canvasFeature` as the sole active view at startup (`DEFAULT_FEATURE_ID = "canvas"`), hiding other feature views while preserving their modules and SQLite data cleanly on disk. Provides `TabRail.svelte` (Zen-inspired collapsible left edge-hover/pinned tab rail supporting pinned tabs and project grouping), `WorkspaceCommandPalette.svelte` (`Ctrl+K` context-aware commands and live entity/port/text search with focus restoration), `FloatingDock.svelte` (grouped icon clusters + zoom/viewport cluster), `EmptyCanvasState.svelte`, `ContextMenu.svelte`, and `AtlasInspector.svelte`.
- **Restrained OLED-First Styling (`src/styles/tokens.css`):** Uses `#000000` canvas, `#0D0D0D` primary surface, `#151515` elevated, `#262626`/`#383838` borders, `#F2F2F2`/`#A1A1A1`/`#737373` typography, and incarnadine `#B42335`/`#E04455` (`#211014` subtle accent surface + faint selection/port-target/wire glow `--glow-accent-sm`/`--glow-accent-md`), with zero purple and zero `Inter`.
- **Atlas Universal Map Engine & Persistence (`src/lib/atlas/`, `src-tauri/src/atlas.rs`, `src-tauri/src/commands/atlas.rs`):**
  - Schema-versioned `AtlasDocument` (`schemaVersion: 1`) unifying freeform `AtlasTextBlock` items, typed `AtlasEntity` nodes (across `compact`, `standard`, and `expanded` detail levels), independently selectable named `AtlasPort`s, entity/port-to-entity/port `AtlasRelationship`s, `AtlasGroup` containers, and per-tab viewport state.
  - Built-in presets (`general`, `app-map`, `website`, `software`, `film`, `mathematics`, `research`, `algorithm`, `ai-system`, `project`) integrated with the Template Engine via `buildTemplateDefinitionFromAtlasPreset` (`src/lib/atlas/templateBridge.ts`).
  - Atomic JSON persistence under `data_dir/atlas/*.json` + `workspace.session.json` indexed into SQLite `atlas_metadata` (`"atlas"` migration v1) with `.corrupted.*` file recovery, plus validated local import/export of full Atlas and compact agent-generated Atlas JSON files (`parseAndNormalizeAtlasJson`).

## Atlas Canvas Documents

- **Portable `.atlas` format (`src/lib/atlas/importExport.ts`, `src-tauri/src/atlas.rs`):** Human-readable JSON with `format: "graphite.atlas"`, `formatVersion: 1`, and separate `metadata`, `content`, and `presentation` sections. Content stores entities, relationships, freeform blocks, and groups; presentation stores active view and layout. Entity and relationship structures stay explicit JSON for agent authoring.
- **Compatibility and persistence:** The app reads legacy flat schema-v1 `.json` documents and `.atlas` files. New saves write `<id>.atlas` atomically; a legacy document is copied into the new format on its next save while its original `.json` remains preserved. The SQLite `atlas_metadata` table remains an index, not the source of document content. Export/import supports `.atlas` and legacy `.json`.
- **Relationship editing:** `history.ts` owns pure relationship deletion and endpoint reversal operations. The canvas edge menu and inspector target the selected relationship ID directly. Selecting canvas items returns keyboard focus to the canvas for Delete/Backspace handling; text inputs retain their normal editing keys. Directed edges point from `source` to `target`; reverse direction swaps those endpoint references.
- **Screen previews and quick connections:** Atlas entities can embed a PNG/JPEG/WebP data URL up to 1 MiB as an image preview, rendered at Expanded detail and persisted in the `.atlas` JSON. Left/right hover handles start drag-to-connect interactions. Optional endpoint sides are stored with the relationship so the edge remains attached to the chosen card sides. The inspector owns detail-level changes; there are no cycling `S/M/L` node controls.
- **Overlay panels and temporary palette hiding:** The pinned/hover tab rail and inspector are absolutely positioned over the canvas, preserving canvas bounds and the bottom dock. The command palette implementation stays in source with `open=false`; no Ctrl+K or visible UI trigger currently opens it.

## Developer workspace increment

The primary canvas creation menu offers development item types. Existing Atlas entity types, presets, and file content remain readable. Ctrl+K opens the workspace palette; selected nodes expose an inline interaction field, and Ctrl+D duplicates a selection. The node context menu can copy a `graphite.agent-context` JSON selection with source references, notes, interactions, properties, and connected relationships. Image payloads are excluded.

This is an incremental UI and workflow change. Project-level shared views, incremental source synchronization, task tracking, graph analysis, and large-project performance work remain unimplemented.

Canvas routing and semantic zoom are derived frontend presentation state. Routes are recomputed from card bounds and connection anchors when graph geometry changes; viewport changes cull rendering without saving presentation detail. Magnetic snapping modifies final positions only during dragging. The router is bounded and prioritizes avoiding cards and earlier wires, but it does not guarantee crossing-free paths in dense or constrained layouts.

## Atlas-First Blueprint Contract (Phase 1)

- `graphite.json` identifies a user-selected vault with `format: "graphite.blueprint"`, `version: 1`, stable vault ID, name, optional platforms, and an optional typed entry reference. It does not enumerate resources.
- `src/lib/atlas-vault/contract.ts` defines the common `kind` / stable `id` / `name` resource envelope, nested typed-reference discovery, reverse-reference indexing, collection files, token collection projections, duplicate and missing-reference diagnostics, safe relative-path syntax, unknown-kind read-only diagnostics, and unknown-field-preserving edits.
- `schemas/graphite-vault.schema.json` and `schemas/graphite-resource.schema.json` define portable JSON Schema contracts. The representative `examples/blueprint-vault/` includes seven pages, authentication flow, components, states, tokens, themes, SVG assets, model, endpoints, and requirements. All graph edges derive from typed references in the files.
- `docs/blueprint-vault.md` specifies file discovery, page composition, declarative actions, components, tokens, assets, data, documentation, path containment, and `.graphite/` state separation.
- **Historical phase-1 note:** At the contract milestone, the filesystem runtime, watcher, conflicts, IPC, projection/editing, and workspace migration were still pending. The later `Atlas-First Blueprint Workspace (current runtime)` section below supersedes that status.

## Blueprint Vault Runtime (Phase 2 foundation)

- Startup no longer initializes the app-owned Atlas map or session. `CanvasView.svelte` now mounts the vault workspace, which lets users choose an existing project directory or preview and initialize `graphite.json` without overwriting an existing target.
- `VaultService` is owned by `AppState`. It validates v1 manifests, canonicalizes the selected root, skips symlinks and `.graphite/`, discovers structured JSON envelopes and collection members, projects token collection entries, extracts typed reference objects, indexes reverse references through the snapshot, and reports malformed JSON, duplicate IDs, missing references, and unsupported kinds.
- The service owns a `notify` watcher and opaque active-vault handle. Commands open/close, preview/create, read a resource by validated identity, retrieve a snapshot, and poll coalesced revision batches. Invalid JSON preserves a prior resource as stale.
- Historical phase-2 limitation: at that early milestone, watcher batches reparsed the vault and writes/conflict recovery/asset IPC had not been implemented. Later status entries below supersede this snapshot.
- The obsolete Rust Atlas storage module, Atlas commands, legacy frontend editor/model, and Atlas IPC have been removed. The shared diagram canvas remains for the diagrams feature; the blueprint vault is the sole Atlas runtime.

## Atlas-First Blueprint Workspace (current runtime)

The app's canvas feature now opens a user-selected `graphite.blueprint` v1 vault. `VaultService` in `src-tauri/src/vault.rs` owns the canonical root, indexed resources, typed/reverse references, `notify` watcher, diagnostics, and recoverable conflicts. Project JSON files remain authoritative; `.graphite/recovery/conflicts/` contains recoverable conflict records. Asset reads are constrained to the vault and preview only approved raster formats or SVG sanitized by the frontend. A derived graph projection in `src/lib/atlas-vault/graphProjectionCore.ts` positions resources deterministically and creates one edge per indexed reference.

At the initial workspace milestone, the UI included vault open/create preview, resource search and inspection, a direct-reference graph, page child ordering, navigation buttons, conflict review, and safe asset preview. That milestone snapshot is historical; later implementation and verification are documented below, including graph culling, editing, staged recovery, and the 2,000-resource release smoke.

The workspace has since added persistent `.graphite` layout/session state, draggable graph nodes, generated-path resource creation, page component instances, typed component property editing, token value/typed-alias editing, and semantic diagnostics for duplicate routes, unreachable pages, unused resources, missing asset paths, and token alias cycles. The earlier phase-2 and phase-3 status bullets above are historical; these updates supersede their noted gaps.

The watcher now reparses changed JSON files only, removes resources for deleted/renamed files, keeps last-valid entries stale when changed JSON is invalid, and recomputes reference/semantic diagnostics. Directory events and pre-existing duplicate-ID ambiguity fall back to a full reconciliation. A focused watcher test confirms a newly created resource resolves an earlier missing-reference diagnostic.

### Current implementation status (2026-11-27)

The workspace's state, IPC orchestration, and editing handlers now live in `src/features/canvas/blueprintWorkspace.svelte.ts`, created per view instance. `BlueprintWorkspace.svelte` retains the UI markup/styles, derived display bindings, component imports, and input bindings through the controller interface. This keeps feature behavior out of the Svelte view and follows the existing feature controller pattern.

The editor now has graph lenses, JSON theme overrides, and asset usage inspection. Asset replacement is user-selected, extension/size bounded, vault-contained, and fingerprint checked; on an external-write race, both the existing and selected bytes plus a recovery record are retained in `.graphite/recovery/assets/`. The graph mounts nodes intersecting the viewport plus overscan, while preserving edges that touch visible nodes; the resource rail virtualizes its list and supports Up/Down selection. A final Windows release smoke on a generated 2,000-resource vault mounted four graph nodes and seven edges and exposed 23 resource rows. One-run release startup, open-vault wall time, and process memory are documented in `docs/performance-baselines.md`; isolated IPC/render timings and repeated desktop samples remain outstanding. Other current blueprint gaps include a complete keyboard-only accessibility audit. Graph resource nodes expose an explicit keyboard label, Enter/Space opens or selects for grouping (Shift+Enter selects), and a visible focus ring; this is a partial keyboard-access improvement, not a full accessibility audit.

The page editor now adds primitive insertion, nested composition JSON editing with a safe structural preview, editable page states, and editable declarative interaction arrays. Conflict review has explicit cancel, reload, and merge actions. Arbitrary JSON composition and action fields remain data; the app does not execute them. Component contracts have a validated JSON editor for props, composition, slots, variants, sizes, states, events, references, accessibility, and implementation metadata; dedicated controls remain limited to adding props and editing type/required fields.

The resource rail now includes closable vertical tabs for open resources. Asset replacement selection runs through the native dialog in the thin Tauri command; the frontend passes only the vault handle, resource identity, and expected fingerprint, not an arbitrary source path.

Replacement must retain the asset path's image format so metadata continues to resolve the correct MIME type. Other raster/SVG formats are rejected rather than writing bytes under a misleading extension.

The local session now persists up to 16 open resource tabs and an individual graph viewport for each tab; Rust validates identities, tab uniqueness/count, and finite viewport bounds on both reads and writes. Resource-file patches, creation, and deletion have a 50-entry in-process undo/redo stack. Patch inverses compare fingerprints and use atomic writes; creation and deletion replay checks expected bytes and uses exclusive file creation when restoring. Unexpected changes or path collisions create recovery records and do not overwrite external files. This edit history is scoped to the open session and is not persisted across restart.

In an open vault, `Ctrl+K` / `Cmd+K` now opens a keyboard-searchable palette for resources, graph lenses, focus toggling, and patch undo/redo. Resource navigation still uses the existing per-tab viewport and session persistence.

Single-file patch/create/history writes now reconcile the changed JSON path through `scan_changed_files`; initial open and recovery paths keep full scans. Release evidence shows a 2,000-resource resource save at 20.50 ms. Watcher reindex/semantic diagnostics remain ~666 ms at this size and still require profiling.

Asset metadata editing now covers vault-relative path, tags, license, attribution, and description. Path changes are rejected unless they resolve to a regular file inside the canonical vault; unknown resource fields remain untouched by the patch merge.

The resource creator can now add a `relationship` resource from the selected node to a chosen existing target. Its typed `from`/`to` references create the graph links; the frontend does not persist a second edge copy.

Staged multi-file journals can be reviewed in the workspace by file, comparing the before, intended, and current content. Users can finish the operation or restore files already applied. Resolution rechecks fingerprints before each atomic write and creates a regular conflict record if the current file matches neither staged version. A retry may stop partially again; cross-file transaction atomicity is not promised.

Semantic diagnostics now include missing endpoints and token aliases, nested element ID collisions, unsupported declarative action types, missing page states, and component instance prop contract mismatches in addition to duplicate routes, unreachable pages, unused resources, asset path issues, and token alias cycles.

Historical preliminary release sample: 10/300/2,000 synthetic resources; the early 2,000-resource save measurement was about 712 ms before path-level reconciliation. Current repeated results are in `docs/performance-baselines.md`.

## Atlas-First Blueprint Workspace (current)

- `graphite.json` is the v1 vault manifest. Resource files and supported collection files are authoritative; `kind:id` identities and typed references are indexed from their contents. The frontend projects that index into the existing canvas and never keeps a second semantic graph.
- `VaultService` in `src-tauri/src/vault.rs` is owned by `AppState`. Thin Tauri commands accept an opaque open-vault handle and validated identity. `notify` changes become revisioned batches; resource edits reconcile changed paths, while open/recovery scans rebuild from ordinary files. Temporarily invalid JSON keeps its last valid resource marked stale.
- Resource edits compare fingerprints and use atomic replacement. Conflicts retain external and intended content under `.graphite/recovery/conflicts/`; asset replacement conflicts retain both byte versions under `.graphite/recovery/assets/`. Asset paths are canonicalized inside the active root, image reads are bounded, and SVG previews are sanitized.
- `.graphite/layouts/` stores shared node positions, named graph views, and visual groups; `.graphite/sessions/` stores local tabs/viewports. Layout identities and group members are validated against indexed resources, and saved lenses are allowlisted. These files can be deleted and reconstructed without changing the blueprint. `.graphite/` is ignored by Git and formatting because session/recovery records are runtime state, not vault specification.
- The workspace has resource tabs, breadcrumbs/back navigation, `Ctrl+K` search/commands, graph lenses/focus, page composition and declarative interaction editing, typed component-contract editing with instance/default compatibility diagnostics, token/theme editing, asset metadata/replacement, and diagnostics. All actions remain declarative and offline.
- Graph projection labels typed references as direct edges, turns an explicit relationship resource's `from`/`to` into a separate dashed derived edge, and collapses repeated endpoint pairs into a counted aggregate. These aggregate lines are presentation-only and have no edit/delete action.
- Multi-file resource patch batches are preflighted and fingerprint checked per source, then each file is atomically replaced under a staged journal in `.graphite/recovery/staged/`. If a later write fails or a source changes during the batch, the result reports the applied subset, records before/after files, and exposes a recovery diagnostic after reopening. The UI supports per-file comparison and finish/restore resolution; cross-file atomicity is not claimed. Windows smoke for this panel, full UI profiling, and large-graph desktop interaction testing remain pending.
- **Page preview and diagnostics update (2026-11-27):** Page composition now has a nested safe structural preview for common text, button, link, asset, layout, collection, and component-instance primitives. Unsupported kinds receive a labeled structural fallback. Buttons are disabled and actions/data remain inert; this is not browser-accurate rendering. The requested semantic diagnostic categories are implemented and tested. Workspace controls now receive a visible keyboard focus ring; a complete keyboard-only audit, repeated desktop sampling, and isolated IPC/render/frame-time measurements remain outstanding.
- **Baseline update (2026-11-27):** Latest three-run Rust release benchmark medians at 2,000 resources: open/index 675.07 ms, save 19.86 ms, watcher update 13.88 ms, snapshot serialization 1.883 ms, and test-process working set 17.98 MiB. Windows watcher-relative paths normalize separators before hidden-path filtering; existing directories are ignored when file events identify the change, while deleted directory paths still trigger reconciliation. Regression coverage checks suppressed atomic-write events, directory renames by stable identity, and Windows hidden/temp paths. Full desktop measurements remain one-run observations.
- **Graph-core baseline (2026-11-27):** Latest five Node runs per size measure graph projection and viewport culling plus modeled snapshot bytes. At 2,000 resources the medians are 2.160 ms projection and 0.113 ms culling; this does not measure Tauri wire bytes, Svelte DOM work, SVG paint, or frame time.
- **Atlas lenses:** Overview, navigation, composition, behavior, components, design, architecture, documentation, tokens, assets, data, and requirements filter projections of the canonical resource/reference index. Saved views validate these lens IDs; legacy `all` remains accepted as the overview alias.
- **Nested composition editor (2026-11-27):** Page elements can be added under a selected parent, reordered among siblings, indented beneath the previous sibling, outdented after their parent, edited, and removed. Removing a subtree also removes interactions sourced by its local element IDs in the same fingerprint-checked page patch. The primitive picker now covers layout, content, action, form, navigation, overlay, and state shapes; previews remain data-only.
- **Page details:** Route, purpose, and access are now editable alongside the page title and composition. Route validation and duplicate-route findings remain part of the normal indexed diagnostics.
- **Interaction outline (2026-11-27):** Page interactions now have safe typed controls for local element source, event, action type, page destination, endpoint operation, notification message, and state name. Add/remove and edits use the existing fingerprint-checked resource patch. Complex action payloads and unsupported action types remain available in the advanced JSON editor; all action descriptions stay inert. Pure helpers and tests ensure unknown action fields and unrelated interaction data survive edits.
- **Conflict merge (2026-11-27):** Conflict review now extracts resource objects from standalone and collection source files and accepts a base resource snapshot with a typed edit. Non-overlapping JSON-object edits auto-merge; overlapping paths, including concurrently changed arrays, require an explicit external/intended choice. Older or malformed records without extractable resources retain the manual JSON fallback. Rust integration coverage verifies collection-member merge and preservation of sibling metadata.
- **Editor draft recovery (2026-11-27):** Resource-scoped editor drafts are keyed by vault path and identity, retained across selected-resource changes and vault close/reopen, and paired with their opening fingerprint/base value. A watcher update no longer rehydrates over the active draft. A visible stale-source alert warns that saving will use conflict recovery; successful saves and explicit conflict resolutions advance the stored base.
- **Lens and relationship completion (2026-11-27):** Atlas implements the requested overview, navigation, composition, behavior, components, design, architecture, and documentation lenses, plus token/assets/data/requirements filters. Explicit relationship resources support fingerprint-checked endpoint/type edits; a typed label appears on the derived graph edge. A copy-and-clean regression test reopens a copied sample vault after deleting `.graphite/` and confirms all 36 identities and reference indexes reconstruct.
- **Aggregate relationship clarity:** Aggregate edge tooltips identify whether typed references or explicit relationships were combined. Aggregate edges remain presentation-only; the source resources are edited individually.
- **Generic resource fields:** Known kinds without a dedicated editor expose a JSON field editor gated by the internal resource registry. `kind`, `id`, and `name` remain controlled identity fields; partial patches preserve all unedited and unknown source fields. Unknown kinds are visibly read-only.
- **Release serialization baseline:** The Rust benchmark now measures serialized `VaultSnapshot` command-result bytes and median `serde_json` serialization time. For 2,000 resources it measured 1,181,730 bytes and 1.823 ms; Tauri/WebView transport, frontend decode, and render remain outside that measurement.
- **Invalid resource envelopes:** A JSON file or collection member that declares `kind` but fails envelope validation produces `INVALID_RESOURCE`. Incremental scanning retains the last valid indexed resource as stale until the source becomes valid or is removed; unrelated JSON without a resource kind remains ignored. Current release benchmark values and ranges supersede earlier baseline notes in this document and are recorded in `performance-baselines.md`.

### Atlas-first workspace presentation (2026-11-27)

Page creation now exposes an optional route, and the canvas context menu can create route-free overlays. The vault service validates page routes for creates, single patches, and batch patches, while retaining external duplicates for diagnosis and repair. Page-flow projection distinguishes `open` overlay actions from navigation and projects sequence and branch actions. This is an incremental step: the unified board and atomic manifest entry creation are not yet implemented.

Shared board positions now use the versioned `board.json` model through the vault service. Legacy positions and visual groups seed the model without writing it on open; placement edits create or update the shared file with fingerprint checks. The board remains separate from resource indexing. Unknown fields and unresolved placements survive writes, and externally invalid board content does not replace the last loaded canvas positions. The page flow renders frames and supports framing selected pages and ungrouping; frame movement, resizing, nesting controls, and collapse remain outstanding.

The overview now projects page-flow cards and supplementary resource cards on the same canvas. Unpositioned resources receive stable in-session positions outside existing page and frame extents; explicit shared positions remain authoritative. The virtualized outline and command palette include all indexed resource kinds and focus matching cards. Component cards show basic structure counts; full inline composition, multi-select filters, and composite design and asset cards remain outstanding.

Page cards provide section creation and expandable nested rows. A searchable element picker writes to the page through fingerprint-checked mutations; collapsed rows retain descendant navigation wires. Expanded-row state is personal session data. Deleting a subtree with explicitly sourced interactions requires confirmation. Inline row menus and the complete behavior editor remain outstanding.

The current page-focused board keeps only Pages navigation and an empty Components tab. The top bar includes a `/pages` route back to the page map. Canvas tools are icon-only with name and shortcut tooltips; contextual page actions, multi-page alignment/distribution/grouping, and batched access editing appear at selection. Fit, entry centering, zoom reset, and an opt-in minimap are available. Vault data outside pages remains preserved. Eligible unconnected page elements expose a drag handle that creates a typed navigation action in the source page file after dropping on another page. Existing interactions are preserved.

The page-focused Atlas view keeps graph geometry, selection, and viewport state in its feature controller. The page inspector remains available while editing a page. The view imports a prefixed Tailwind utility stylesheet that scans only its own source. Global styling and semantic tokens continue to use native CSS.

The opening surface is now the application flow. The vault snapshot exposes the manifest's optional entry identity. `pageFlowCore.ts` projects pages and their authored element navigation, including conditional action branches, into directional wires on the shared canvas. Duplicate declarations from the same element to the same destination share a visual wire. The initial arrangement follows navigation from the entry page, and saved positions override the automatic layout. The map fits on opening and preserves in-session scope viewports during navigation.

- The vault chooser opens the full workspace. Atlas presents the application flow first. The top navigation and command palette provide access to contextual views.
- Collection navigation filters the canvas to the chosen context. Pages open into ordered composition previews, components into a component archive, design tokens/themes into a design board, and assets into safe asset cards. Breadcrumbs, back/forward, resource tabs, and `Ctrl+K` provide navigation; scope navigation keeps its own viewport while resource tabs retain their existing viewport state.
- Resource details and diagnostics are on-demand overlays. The inspector exposes incoming and outgoing references, with raw source JSON collapsed. Canvas drag/selection remains presentation state until an explicit edit action writes a typed mutation.
- Color swatches accept only bounded CSS color syntax. Theme previews resolve token references with cycle/depth guards. Asset cards load previews lazily through the vault asset IPC path; SVG continues through the existing sanitizer.
- The application root mounts `WindowChrome.svelte` because the main Tauri window has native decorations disabled. This provides minimize/maximize/close, double-click maximize, and a draggable header while the window remains resizable.
- **Current limits:** These contextual views are an initial UX correction, not a finished canvas-native authoring workflow. Inline editing of every page primitive, broad keyboard-only accessibility, small-window and large-graph visual review, and a fresh Windows workflow walkthrough remain unverified. No computer-use automation was used for this increment.

Page-card connection ports open a searchable page/overlay picker. Simple inline or explicit navigation can be replaced after confirmation; complex or ambiguous actions remain unchanged. Writes use the source fingerprint and existing conflict review.

Frame-header movement projects absolute coordinates for the frame subtree and member cards together, then derives a cycle-safe parent from the dropped center. Keyboard arrow movement uses the same projection.

Frame resizing and fit-to-contents update shared board presentation without changing member coordinates. Fit uses direct child bounds and declines to shrink around unavailable member resources.

Collapsed frame IDs are local session state. The board hides nested frames and cards under their outermost collapsed ancestor and projects navigation wires to the visible header; coincident projected wires display a count. Focusing a resource reopens its ancestor frames.

Dragging a selected card translates the selected cards from their drag-start positions. Drop recalculates each card’s frame membership from its center; cancelling restores the prior layout.

Staged recovery recognizes an absent-before marker for new resource files. Finish uses exclusive creation; Restore removes a created file only after matching the staged content. The staged operation builder does not yet emit these records.

The internal staged batch writer can now prepare one exclusive resource creation before source patches and journal its absent-before state. This path is not exposed through IPC until grouped history and presentation writes are supported.

Completed staged batches are one history entry. Undo and redo prepare a new recovery journal and apply its files in reverse or forward order. History is suspended while a replay needs recovery; resolving it in the intended direction moves the history entry.

The internal staged writer can include a validated shared board after resource creation and patches. Its fingerprint is checked before staging and before writing; history replay includes the board in the same journal.

A typed create-and-connect command stages a route-free page or overlay, a source patch, and shared placement as one recoverable edit. The controller flushes pending board changes first and reloads board presentation after history or recovery.

Resource creation uses the staged writer. The first non-overlay page and an empty manifest entry are written together; manifest extensions survive. Manifest watcher changes refresh the in-memory snapshot, retaining the last valid manifest on invalid external edits.

Page-card row menus call fingerprint-checked mutations. Duplication allocates fresh local row and rule IDs, remaps local sources and the outer occurrence of source paths, and preserves typed resource references and unknown fields.

Session reads discard references to resources no longer indexed before validating the restored view; they do not rewrite the session file. History and watcher updates also reconcile open tabs and selection before saving.

- **Collection row editing (work in progress):** The board collection editor patches its owning page with a fingerprint guard. It preserves unknown fields, refuses unsupported shapes, and retains its draft across conflict review. The editor exposes the source model and label, ordering, page-state filter, item-template name and root additions, and loading/empty states. Template IDs and model references receive backend diagnostics. Component-instance state binding remains outstanding.

Expanded collection rows project their named item-template outline into page cards. Template preview rows open the owning collection editor and do not create separate resources or execute actions.

Board command search indexes collection item-template outlines and expands their owning page rows before focusing the matching preview.

Page component-instance row actions can focus their referenced component definition on the board; missing or invalid references report an error. Variant selection, occurrence overrides, and back-to-source navigation remain outstanding.

Page component instances can select a declared string or named-record variant, or reset to Base, through a fingerprint-checked edit that preserves other occurrence fields. Missing selected variants remain visible. Variant inheritance, definition editing, occurrence overrides, and complete runtime review remain outstanding.

Page component instances can edit one declared prop override at a time as JSON, see the component default, and reset that prop while preserving other fields. Existing diagnostics report contract mismatches. Variant-derived inherited values, action overrides, and component state bindings remain outstanding.

Declared component slots can be edited or reset on a page occurrence as JSON, preserving other occurrence fields. The editor displays base defaults; variant inheritance and action bindings are not yet resolved.

New component variants use stable IDs and empty edit lists; renaming a legacy string preserves its ID. Deleting a variant checks indexed composition occurrences, asks for Base or another variant when used, and stages replacement patches with the definition. Variant edit authoring and inheritance remain outstanding; variants with edits cannot yet be duplicated safely.

Component Base outline editing reads and writes the established `children` or legacy `composition` field. Invalid existing outlines are not overwritten by structural edits. Variant-specific inheritance and inline board editing remain outstanding.

Component variant outlines resolve ordered label/prop updates, hide operations, and inserted text rows over the current Base. The component inspector can add or reset these edits and shows unresolved edit counts; unknown edits are retained. Instance preview, arbitrary inserted row types, occurrence override resolution, backend variant diagnostics, and Windows review remain outstanding.

Expanded page component instances show their selected variant outline, with Base fallback for missing variants and an unresolved-edit warning. Each occurrence has separate preview rows. Preview rows open the definition; nested component expansion, occurrence override resolution, and reusable action wires remain outstanding.

Reusable component actions and page interactions with two-part source paths now project separately for each page occurrence. Duplicate destinations are merged; collapsed instances or ancestor rows carry their visible wires. Nested component paths, occurrence action-binding replacement, missing-target warnings, and interactive instance ports remain outstanding.

Component instance previews and wires now traverse nested component occurrences and page source paths. Traversal stops on component cycles and marks the preview; a depth bound limits recursion. Definition-owned nested source paths, occurrence binding replacement, interactive ports, and Windows review remain outstanding.

Definition-owned nested source-path rules now project within each component occurrence, alongside page-owned rules, including when collapsed. Occurrence binding replacement, interactive instance ports, and Windows review remain outstanding.

Occurrence `actionBindings` accept ordered records with relative `sourcePath`, `event`, and `action`. Projection replaces inherited actions for the same path and trigger, with outer occurrence bindings taking precedence; explicit page rules remain independent. Binding authoring, instance ports, and Windows review remain outstanding.

Interactive rows in expanded component occurrences expose connection ports. Selecting or creating a destination writes a click binding on the page occurrence, retaining unrelated bindings and shared definitions; create-and-connect uses the staged writer. Existing complex or duplicate bindings remain protected. Windows interaction review remains outstanding.

Instance connection pickers can reset a direct click navigation binding to reveal the inherited action. Other bindings are retained; complex or duplicate matching bindings remain protected. Windows review remains outstanding.

Rust semantic diagnostics now report missing component variants, malformed interaction or binding source paths, and invalid structured variant edits. Component diagnostics also inspect legacy `composition` outlines. Diagnostics retain source data; full path resolution and variant-cycle validation remain outstanding.

Component references are checked at the Rust boundary for newly introduced cycles across single edits and staged batches, including variant-inserted rows. Externally authored cycles remain readable and produce `COMPONENT_CYCLE` diagnostics. Windows review and large-vault performance measurements remain outstanding.

Rust diagnostics resolve interaction and occurrence-binding source paths through nested component instances, including selected-variant inserted rows. Unresolved paths remain stored and receive `UNRESOLVED_SOURCE_PATH`. Windows review and broader path edge-case coverage remain outstanding.

Component extraction groundwork now includes a pure contiguous-sibling transformation with interaction source-path remapping and a staged create/patch/board IPC operation with grouped undo. Extraction UI, page-state binding migration, conflict walkthrough, and complete extraction verification remain outstanding. Board element creation also refuses malformed composition trees rather than replacing them.

Page section and group row menus now offer component extraction with a named confirmation, collision-aware placement, staged source/definition/board writes, and grouped undo. Rows with page-state dependencies are refused until binding migration exists. Template-root and multi-row extraction, full state migration, and Windows walkthrough remain outstanding.

Section/group extraction now declares recognized referenced page states on the new component and records occurrence `stateBindings` from component-local IDs to page state IDs. Unsupported or undeclared state references still block extraction. Binding-aware editing and projection, template-root and multi-row extraction, and Windows review remain outstanding.

Collection row menus can extract the named item-template root into a component while retaining the collection template envelope, remapping page interaction sources, and carrying recognized state bindings. Multi-row selection, template-contained instance wires, and a Windows walkthrough remain outstanding.

Collection template previews now include contained component occurrences and their inherited or page-owned navigation wires. Collapsed collections aggregate those wires; occurrence ports edit the template-contained instance without changing its envelope. Multi-row extraction and Windows interaction review remain outstanding.

Board rows support multi-selection with Control-click or Space. Contiguous siblings can be extracted together; selection resets when changing vaults. A Windows walkthrough remains outstanding.

Collection rows in component Base outlines can use the collection editor, including legacy `composition` storage and component-declared state filters. Windows walkthrough and instance-level state-binding editing remain outstanding.

Page component instances can bind or reset a declared component state to a declared page state. Component collections can edit filters against their owning component states. Windows interaction review remains outstanding.

Resource deletion uses a dedicated vault command. It rechecks the indexed fingerprint and vault containment immediately before removal, removes collection members while preserving their siblings and envelope fields, blocks deleting the manifest entry page, and preserves inbound references so they surface as missing-reference diagnostics. Deletion now joins the open-session undo/redo history; file identity and expected content are checked during replay, and unexpected external content is preserved in conflict recovery.

The canvas left component rail owns board-layer visibility controls and the project settings disclosure; presentation state remains local to the current workspace session.

Board display preferences (page detail, minimap, and connection layers) are saved per vault in the local session file and restored when the vault opens. Existing session files use the previous display defaults.

Atlas Auto Arrange computes candidate board positions from the page-flow projection, card dimensions, resource dependencies, and frame hierarchy. It shares navigation and dependency wire geometry with rendering and scores sampled paths before previewing the chosen layout. The preview is local to the controller. Applying it sends a fingerprint-checked board-only edit through the staged writer and existing undo/redo history.

Settings is a shared destination with a persistent 224px navigation column and one independently scrolling page column. Typeset's edit mode uses a plain source textarea backed by the existing document controller and save path; the reading mode and settings preview continue to use the shared DocumentViewer renderer.

Typeset font discovery scans platform font directories and parses TTF, OTF, and readable WOFF family metadata. User-selected TTF, OTF, WOFF, and WOFF2 files are copied into Graphite app data and loaded only from the font asset scope. Interface & Atlas controls and Typeset reading typography are grouped by the preference each affects.

The Windows GPUI audit script drives a selected running Graphite window using Windows input and captures its visible client area. It is a developer-side tool and does not add an application IPC endpoint.

Atlas GPUI cards derive page height from displayed composition rows and use compact component cards. Navigation wires anchor to visible source rows. Clearing selection hides the inspector, and Escape clears selection and transient overlays. Connect supports unbound, uniquely identified page rows. Direct composition editing remains to be implemented.


## GPUI document recovery and background work

The current GPUI Typeset workspace is read-only and restores existing recovery drafts as unsaved copies. Restored saved files use the shared document loader for fingerprints, line endings, and BOM metadata. Markdown preparation runs on a background executor with a generation check. PDF pages are rendered by the PDF worker and displayed in the active tab. Atlas polls vault changes on a background executor and rejects overlapping vault opens.

Atlas serializes board commits on a background executor and keeps its previous board on failure. The resource rail uses a virtual list. Direct wire routes unaffected by a drag reuse their cached geometry. The minimap shows the viewport and supports click-to-center. Connect writes a new action only to a unique, unbound page row, and grouping uses the staged board history.


## Native GPUI Parity Milestones 1–4 (2026-12-09)

- `src-gpui/` now implements feature parity across Shell/Theme, Settings, read-only Typeset (Markdown, LaTeX, Mermaid, 12 algorithm visualizations, PDF viewer, multi-tab/pin/rename/reload), and Atlas (15 lenses, dedicated `Board`/`DesignSystem`/`Assets`/`Skills`/`Settings` scopes, vault init preview, 3-way conflict review, staged batch recovery, frame collapse/cycle guard, align/distribute, and inspector reverse references).
- Verified with `cargo test --manifest-path src-gpui/Cargo.toml --locked --bin graphite` (30 passed, 0 failed), `cargo test --manifest-path src-gpui/Cargo.toml --locked --tests` (`cli_compat`, `data_compat`, `workflow_parity`: 3/3 passed), `cargo clippy --manifest-path src-gpui/Cargo.toml --all-targets` (0 errors), and `cargo fmt --manifest-path src-gpui/Cargo.toml --check`.

## Atlas Skills and Typeset

Atlas Skills uses the native Typeset Markdown cache and saved Typeset typography and width preferences. The vault resource remains the source of truth. A skill draft records the resource version it was opened from and uses the vault's fingerprint and conflict handling on save.

GPUI and Tauri use the bundled Cantarell family for the shell and as the Typeset default. Typeset continues to apply any saved document font preference.

GPUI Typeset task checkboxes reference the exact source marker, including inside nested lists and quotes. Toggling a saved document writes through the shared fingerprint-checked document service and updates the displayed marker in the existing layout.

GPUI Typeset and Atlas Skills share the in-place editor for text runs in headings, paragraphs, list items, and table cells, including mixed emphasis, strong text, and strikethrough. Caret and selection painting use the reader's styled text layout. A save verifies the surrounding runs and Markdown block structure before rewriting the selected source span. Typeset saves against the document fingerprint and retains the reader's scroll position through cache refresh. Skills applies edits to the current vault draft and saves through the resource conflict path.

## Offline vault inventory

`graphite-cli inspect-vault` calls the shared core manifest reader and resource scanner. It returns the manifest, resource locations and outgoing references, and source diagnostics. The scan runs without a desktop session, file watcher, or writes to the vault.

`graphite-cli preview-plan` compares a proposed resource change list against that inventory and emits a Markdown review for Typeset. A proposal states intended behavior and references. Vault mutations still use the normal resource editing paths.

## Atlas design resources

The GPUI Design system view reads themes, tokens, and token collections from the active vault. It previews user-defined token values, theme overrides, and legacy palette properties. Selecting a resource opens its inspector and uses the existing fingerprint-checked property editor.
