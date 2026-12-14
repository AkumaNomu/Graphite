# Architectural Decisions

Older ADRs below record the former Svelte/Tauri host and are historical. The GPUI-only host decision at the end supersedes them; use `README.md`, `docs/architecture.md`, and `docs/development.md` for current paths and commands.

## Offline blueprint discovery

The CLI uses the in-repository `graphite-core` crate for vault inventory so agents see the same resource identities, paths, links, and source diagnostics as Atlas. The CLI build now compiles the shared core and its bundled SQLite dependency. The inventory command uses the scanner directly and does not initialize storage or start a watcher.

The optional repeatable `--resource` filter limits the returned resources while keeping the full vault available for resolving incoming references.

The proposal schema records intended changes separately from vault files. The CLI uses the same resource identities and path checks to resolve the proposal for review. This keeps proposal generation and user review independent from vault edits.

## Rendered Markdown editing

Typeset and Atlas Skills use rendered text editing in the native GPUI host. The former web renderer and its Svelte controllers were removed. Keep current editing behavior in `src-gpui/src/typeset/` and shared source validation/persistence in `graphite-core`.

## GPUI Atlas frame rendering

Atlas keys its projection by vault revision, board revision, lens, and selection. Layer changes invalidate the cache with board edits. Drag offsets affect only the transient scene. The dot grid uses GPUI image-atlas sprites so canvas density does not require one paint operation per dot.

## ADR-029: Markdown Workspace Navigation State

- **Context:** The Markdown workspace needs visible tab organization and heading navigation without a permanently open file explorer.
- **Decision:** Persist pinned tab state with the existing SQLite document session, implement pin-aware ordering in the document feature, and keep document width as a local UI preference. Reuse the shared Markdown outline parser for temporary sticky heading navigation.
- **Reasoning:** This extends established session, renderer, and feature state ownership without adding another persistence layer or changing document files.
- **Trade-off:** The outline preference and width setting are local to the app profile and are not synchronized with individual documents.

## ADR-028: Frontend App Screenshot Clipboard

- **Context:** The desktop app needs a quick screenshot tool for debugging without a vault-specific workflow.
- **Decision:** Bind `Ctrl+Shift+Y` for visible-app capture and `Ctrl+Shift+U` for full-page capture. Use `html2canvas`; full-page capture expands scroll containers in its cloned document, then writes PNG through the WebView clipboard API. Surface success and failure in the shell.
- **Reasoning:** This keeps capture in the frontend and avoids expanding native permissions or adding a Rust screenshot command.
- **Trade-off:** DOM rasterization can differ from a native display capture and is limited by browser canvas rendering and clipboard support.

Linux support is incremental: the native GPUI host uses OS launchers and a private Unix socket for local IPC. Fedora CI builds the app and CLI and checks desktop startup with CLI IPC under Xvfb; interactive desktop behavior remains unverified.

## ADR-001: Vite + Svelte 5 (without SvelteKit)

- **Context:** `create-tauri-app`'s `svelte-ts` template defaults to SvelteKit (`@sveltejs/kit` + `adapter-static`).
- **Decision:** Remove SvelteKit and use Vite + `@sveltejs/vite-plugin-svelte` + Svelte 5 runes directly.
- **Reasoning:** Graphite is a local-first desktop app, not an SSR/multi-page web app. Direct Vite + Svelte 5 reduces dependencies, build complexity, and startup overhead while keeping full control over desktop navigation and multi-window views later.
- **Trade-off:** No SvelteKit file-based router; internal desktop navigation is handled explicitly by `navigationCore.ts`.

## ADR-002: Remove `tauri-plugin-opener` in Phase 0

- **Context:** Tauri's default scaffold enables `tauri-plugin-opener` and `opener:default` capability.
- **Decision:** Remove `tauri-plugin-opener` from `Cargo.toml`, `package.json`, `lib.rs`, and `capabilities/default.json`.
- **Reasoning:** Least privilege and minimal dependency footprint.
- **Trade-off:** Must be explicitly added (with scoped permissions) when external link/file opening is introduced.

## ADR-003: Pure Rust Domain Modules + Thin Tauri Command Adapters

- **Context:** Tauri handlers can easily become tightly coupled to `AppHandle`, `State`, and WebView types.
- **Decision:** Keep domain logic (`diagnostics.rs`, `error.rs`, `window.rs`) independent of `tauri` types, and restrict `commands/*.rs` to thin adapters.
- **Reasoning:** Domain logic remains directly unit-testable with `cargo test`, reusable from future non-GUI entrypoints, and easier to maintain.
- **Trade-off:** Slight boilerplate mapping `AppHandle`/`State` metadata into domain structs.

## ADR-004: Structured `AppError` / `IpcError` Contract Over String Errors

- **Context:** Returning plain strings from Tauri commands hides whether an error is a validation issue or an internal runtime failure.
- **Decision:** Map backend `AppError` (`Application` vs `Infrastructure`) into serializable `IpcError { kind, code, message }` objects, normalized on the frontend in `src/lib/ipc/errors.ts`.
- **Reasoning:** Predictable, traceable, actionable error handling across IPC without leaking stack traces or sensitive content.
- **Trade-off:** Manual TypeScript/Rust DTO alignment in early phases; codegen can be evaluated later if the IPC surface grows large.

## ADR-005: Lightweight Stderr Logging Facade (`log` + `logging.rs`)

- **Context:** Requires consistent terminal error visibility without unnecessary dependencies or external telemetry.
- **Decision:** Use the `log` crate with a minimal `std`-only `StderrLogger` in `src-tauri/src/logging.rs`.
- **Reasoning:** Zero additional transitive crates beyond `log` (already in Tauri's dependency graph), clean terminal visibility in dev, and easy future upgrade to file logging if needed.
- **Trade-off:** No persistent log files on disk yet.

## ADR-006: Node 24 Built-in Test Runner (`node --test`) for Pure TS Unit Tests

- **Context:** Avoid heavyweight JS test frameworks while keeping automated unit tests for core TypeScript logic.
- **Decision:** Use Node's built-in `node --test` (with native TypeScript type stripping), separating browser `tsconfig.json` from Node test `tsconfig.test.json` and isolating pure logic in `*Core.ts` / `lib/` modules.
- **Reasoning:** Zero runtime or test-runner framework dependencies; fast sub-second execution.
- **Trade-off:** Node tests cover pure TS modules (`src/lib/`, `src/app/*Core.ts`, `windowService.ts`), not mounted `.svelte` DOM rendering.

## ADR-007: Static Typed Feature Registry Over Dynamic Plugin Loading

- **Context:** Phase 1 needs independent feature organization and registration without building premature plugin infrastructure.
- **Decision:** Register features via a static `const` array (`FEATURE_LIST` in `src/app/registry.ts`) validated by `buildFeatureRegistry()` (`src/app/registryCore.ts`).
- **Reasoning:** Zero runtime overhead, full TypeScript exhaustiveness (`FeatureId`), compile-time tree-shaking, and explicit imports.
- **Trade-off:** Adding a feature requires one explicit entry in `src/app/registry.ts`.

## ADR-008: Per-View `<svelte:boundary>` Isolation + Four-Category Error Classification

- **Context:** A rendering crash or logic failure in one feature should not take down the navigation rail or shell.
- **Decision:** Wrap the active view in Svelte 5's `<svelte:boundary>` keyed by `activeFeature.id`, and classify errors in `src/lib/errors/appError.ts` into `rendering`, `ipc`, `application`, and `native_runtime`.
- **Reasoning:** Users can retry the failed view or navigate elsewhere immediately, and developers get clear domain attribution without external telemetry.
- **Trade-off:** Async event-handler errors inside a view must still be caught in feature controllers (`classifyError`) because `<svelte:boundary>` captures template/render-phase errors.

## ADR-009: Rust-Backed Main Window Service Preserving `core:default` Capability

- **Context:** Window operations will eventually span main, document viewer, and sticky-note windows, and should stay behind an explicit boundary.
- **Decision:** Expose `get_window_info` and `set_window_title` via `src-tauri/src/commands/window.rs` (backed by pure validation in `src-tauri/src/window.rs`) and `src/app/windowService.ts`, keeping `capabilities/default.json` at `"core:default"`.
- **Reasoning:** Centralizes window identifier conventions (`"main"`), validates inputs in Rust, and avoids granting broad frontend Tauri window permissions.
- **Trade-off:** Each new window operation requires adding a typed Rust command and frontend wrapper.

## ADR-010: `rusqlite` (`bundled`) + Per-Feature Migrations Over ORMs

- **Context:** Phase 2 requires reliable local relational storage with foreign keys, transactions, and feature-owned schemas.
- **Decision:** Use `rusqlite` (`bundled`) directly with `Database::apply_migrations(feature, migrations)` tracked in `schema_migrations (feature, version)`.
- **Reasoning:** Minimal binary/runtime footprint, deterministic SQL, zero ORM magic, and clean ownership per feature slice.
- **Trade-off:** Features write explicit SQL queries and row mappers.

## ADR-011: Atomic JSON `settings.json` with Corruption Preservation

- **Context:** Nonrelational preferences (appearance, window geometry, last active view) must survive crashes and recover gracefully from corruption or schema upgrades without deleting user data.
- **Decision:** Store settings in `config_dir/settings.json` via `write_atomic()` (temp sibling + `sync_all` + rename) and rename invalid files to `settings.corrupted.<ts>.<seq>.json` before restoring defaults.
- **Reasoning:** Simple, human-inspectable configuration separated from SQLite application data.
- **Trade-off:** Requires strict schema validation and bounds clamping on load/update.

## Current Workspace Scope and Appearance

- **Decision:** Expose Atlas and Markdown as the only registered workspaces. Keep legacy feature modules and stored data intact for compatibility and shared document rendering; do not navigate to retired workspace IDs.
- **Decision:** Use a fixed dark appearance. Remove theme selection and its persisted setting; tolerate and discard the legacy `appearance` JSON field when old settings or backups are loaded.

## ADR-012: DOMPurify Slot-Based Hydration + Lazy Shiki/KaTeX/Mermaid

- **Context:** Phase 3 requires rich Markdown (math, syntax-highlighted code, Mermaid diagrams, local images) without bloating startup or allowing untrusted HTML/SVG script execution.
- **Decision:** Parse Markdown via `markdown-it`, emit typed slot placeholders for math/code/mermaid/images, sanitize HTML with `DOMPurify`, and mount Svelte 5 block components (`MathBlock`, `CodeBlock`, `MermaidBlock`, `ImageBlock`) that dynamically import `katex`, `shiki` (JS engine + per-language chunks), and `mermaid` (`securityLevel: "strict"`) only when present.
- **Reasoning:** Zero inline `on*` handlers, strict CSP compatibility, zero startup bundle penalty when viewing non-technical UI, and full isolation from projects/agent features.
- **Trade-off:** Interactive block hydration requires DOM mounting (`mount`/`unmount`), while pure parsing/security tests run fast in Node (`node --test`).

## ADR-013: Contained Rust Asset IPC + Lazy CodeMirror 6 + Shared-Bundle Standalone Viewers

- **Context:** Phase 4 needs local relative image loading, CodeMirror 6 source/split editing, and standalone viewer windows without exposing broad filesystem access or duplicating app infrastructure.
- **Decision:** Load local relative images via `read_document_asset` (canonical containment + extension allowlist + size limit), dynamically import `@codemirror/*` only in `MarkdownEditor.svelte`, and launch `viewer_<hash>` windows against `index.html?mode=viewer&windowId=...`.
- **Reasoning:** Avoids global Tauri `assetProtocol` exposure, keeps inactive tabs and startup lightweight, and reuses `DocumentViewer` and `AppState` across main and standalone windows.
- **Trade-off:** Large binary images inside Markdown convert to bounded `data:` URIs (capped at 15 MB).
- **Main window exposure:** Register the existing Documents feature as Markdown beside Atlas. Keep visited workspaces mounted to preserve pending edits and board state during navigation. Markdown uses native file dialogs and the existing document service for independent files.
- **Live editing:** Keep CodeMirror as the source of truth and render inactive Markdown blocks through the shared sanitized renderer. Complex blocks expose their Markdown syntax when selected so supported features keep their original text and round-trip through ordinary files.

## ADR-014: Code-Split Window Entrypoints for Lightweight Sticky Notes

- **Context:** Sticky notes run in independent WebView2 windows (`sticky_<id>`) and must not initialize the heavy Markdown/CodeMirror/Shiki/Mermaid/KaTeX pipeline.
- **Decision:** Use dynamic `import(...)` inside `src/main.ts` based on `?mode=sticky|viewer`, keeping `StickyNoteWindowView.svelte` restricted to lightweight textarea + checklist helpers (`notesCore.ts`).
- **Reasoning:** Minimizes sticky-note JS bundle load and memory footprint while sharing one Tauri backend and SQLite database.
- **Trade-off:** Sticky notes support plain text, links, and interactive `- [ ]` checklists rather than full KaTeX/Mermaid previews.

## ADR-015: Read-Only Typeset Workspace

- **Context:** Typeset no longer needs an embedded Markdown or text editor.
- **Decision:** Keep Typeset as a read-only Markdown, text, and PDF viewer. Remove the CodeMirror editor, edit-mode controls, and CodeMirror dependencies; document changes are made in an external editor.
- **Reasoning:** Preserve document reading, navigation, and rendering without maintaining a second editor surface.
- **Compatibility:** Existing open-tab and recovery-draft storage remains readable. Standalone viewer windows are also read-only.

## Phase 8 — Local Named Pipe IPC & Thin CLI Binary

- **Decision:** Expose local integration over a Windows per-user named pipe (`\\.\pipe\graphite-v01-<user>`) via Tokio instead of binding a loopback HTTP/WebSocket port, paired with a standalone `cli/` (`graphite-cli.exe`) binary.
- **Rationale:** Named pipes avoid local TCP port conflicts, avoid Windows Firewall prompts, stay scoped to the local user session, and allow external editors, scripts, and AI agents (Codex, Claude Code, scripts) to trigger single-instance Graphite workflows or submit files to the Agent Inbox without adding HTTP server dependencies.
- **Trade-off:** Windows-only transport in V0.1; abstracting the pipe helper allows a Unix domain socket backend when Linux support is added later.

## Phase 9 — SQLite FTS5 Search & Typed Command Palette

- **Decision:** Build global workspace search on SQLite FTS5 (`search_index`) with `unicode61 remove_diacritics 2` and explicit prefix-quoted queries rather than adding an external search crate (`tantivy`) or recursive directory crawlers.
- **Rationale:** Bundled `rusqlite` already compiles FTS5, keeping binary size and memory flat while indexing only Graphite-known entities and explicit/app-owned document paths cleanly.
- **Decision:** Represent Command Palette actions as a closed discriminated union (`PaletteCommandAction`) and render FTS5 snippet markers via split plain-text segments rather than HTML injection.
- **Trade-off:** External project directory trees are searchable by filename via the lazy directory filter in `ProjectsView` rather than full-text indexed into SQLite.

## Phase 10 — Portable JSON Backup Bundles & Automatic Pre-Restore Snapshots

- **Decision:** Export portable workspace backups as validated schema-versioned JSON bundles embedding only app-owned `documents_dir` text files and listing external linked paths as explicit metadata (`externalLinkedPaths`), always taking a SQLite `VACUUM INTO` snapshot before restore.
- **Rationale:** Matches Graphite's non-invasive principle (never copying user repositories into a monolithic zip archive) while guaranteeing atomic, reversible workspace recovery without adding zip/archive crate dependencies.
- **Trade-off:** Binary attachments inside Agent Inbox bundles (`inbox_store/`) remain local on disk and are not embedded in the JSON backup bundle.

## Phase 11 — Universal Template Engine Without Eval & JSON Preset Persistence

- **Decision:** Implement template generation via a constrained, typed AST evaluator (`{{var | modifier}}`, `{{#if}}`, `{{#each}}`) for text outputs and declarative `$var`/`$each`/`$if` trees for JSON/SVG outputs, combined with format-specific escaping functions rather than `eval`, JS template expressions, or one universal escape helper.
- **Rationale:** Untrusted imported or agent-delivered presets must never execute arbitrary scripts, and Markdown, Mermaid labels/IDs, LaTeX math/text, JSON, and SVG require mutually incompatible escaping rules.
- **Decision:** Store custom/imported template definitions as portable JSON files under `data_dir/templates/` reconciled into SQLite `template_metadata` (while built-in presets stay compiled read-only in TypeScript and protected by `builtin.*` reservation in Rust).
- **Trade-off:** Updating templates edits JSON files with optimistic `expectedRevision` checks instead of keeping full multi-version historical diffs on disk; existing instances pin `templateRevision` cleanly until Phase 12 Studio adds explicit authoring workflows.

## Phase 12 — Studio Draft Isolation & Safe SVG Data Preview

- **Decision:** Persist unpublished Studio drafts in a dedicated SQLite table (`template_studio_drafts`) separate from validated `<templates_dir>/<id>.json` files, and render SVG template previews inside `<img src="data:image/svg+xml;charset=utf-8,...">` after `sanitizeSvgMarkup`.
- **Rationale:** Preserving invalid or incomplete drafts in SQLite avoids breaking portable JSON file scans or mutating published revisions on disk, while image-tag SVG rendering guarantees zero script/event execution even under strict CSP.

## Phase 13 — Zero-Dependency Interactive SVG Diagram Canvas

- **Decision:** Build the visual node-edge diagram editor directly on a lightweight Svelte 5 SVG canvas (`DiagramCanvas.svelte`) with a custom topological layered layout (`src/lib/diagrams/layout.ts`) instead of adding `@xyflow/svelte` + `elkjs`.
- **Rationale:** Keeps zero extra npm dependencies, zero extra bundle bloat, full control over light/dark semantic CSS contrast, and instant deterministic exports to both Mermaid and sanitized SVG/PNG without violating CSP.
- **Trade-off:** Automatic layout implements layered DAG/BFS placement without full orthogonal edge-routing splines; manual positions are preserved unless the user explicitly invokes **Auto Layout**.

## Phase 14 — Restricted Math AST Evaluator & SVG Plotter

- **Decision:** Build a custom whitelisted mathematical expression parser (`exprParser.ts`) and lightweight SVG plotter (`svgRenderer.ts`) instead of adding `mathjs` or a full charting framework.
- **Rationale:** Zero new dependencies, zero `eval` surface, predictable discontinuity splitting, small bundle size, and crisp theme-aware SVG export under strict CSP.
- **Trade-off:** Interactive math plots are numeric approximations (finite differences, finite Riemann sums, fixed-step gradient descent) rather than symbolic computer algebra; assumptions and numerical notices are displayed directly alongside formulas.

## Phase 15 — Shared Snapshot/Event Trace Contract & Reusable Visualization Primitives

- **Decision:** Model all algorithm executions as deterministic schema v1 `AlgorithmExecutionTrace` documents (`origin`: `"verified_algorithm"` vs `"authored_demonstration"`) with self-contained state snapshots and bounded step caps, and place the player/visualizers in `src/components/algorithms/` + `src/lib/algorithms/`.
- **Rationale:** Reusing a single immutable snapshot/event pipeline lets Phase 16 custom authored traces and Phase 17 embedded `workspace-viz` blocks share the same renderers and playback controls while visually distinguishing verified algorithmic execution from authored demonstrations and isolating features cleanly.
- **Trade-off:** Self-contained snapshots per step consume slightly more memory than differential patch logs, mitigated by strict bounds (`<= 5,000` events, `<= 64` array items, `<= 24` graph nodes, `<= 400` DP cells).

## Phase 16 — Provenance Distinction Between Authored Demonstrations & Verified Traces

- **Decision:** Tag all storyboard-compiled and custom-authored traces explicitly with `origin: "authored_demonstration"` and badge that provenance directly in `TracePlayerControls.svelte`.
- **Rationale:** Custom walkthroughs are visual teaching artifacts rather than mathematically verified executions of a general algorithm; making provenance impossible to overlook prevents readers from mistaking hand-crafted slides for algorithmic proof.

## Phase 17 — Schema-Versioned `workspace-viz` Fenced Blocks & Static Portable Fallback

- **Decision:** Embed interactive plots, diagrams, algorithm traces, and custom storyboards in Markdown via ```workspace-viz JSON fences (`schemaVersion: 1`, inline `spec` or safe relative `sidecarPath`), mounted lazily via `IntersectionObserver`, and provide static Markdown fallback export (`exportPortableMarkdown`).
- **Rationale:** Standard Markdown syntax stays clean and valid in external tools, relative-only sidecar validation prevents filesystem traversal inside untrusted documents, and lazy intersection mounting avoids blocking large documents that contain multiple interactive visualizations.

## Atlas Workspace, Custom Windows Chrome & Unified Canvas (Phase 21–22 Milestone)

- **Decision:** Separate `AtlasDocument` persistence (`data_dir/atlas/*.json` + `atlas_metadata` migration v1) from legacy `diagrams/` (`diagrams.rs`) while exposing preset definitions through `buildTemplateDefinitionFromAtlasPreset()`.
- **Rationale:** Allows brand-new empty canvas onboarding without overwriting existing user diagram data, supports entities + independently selectable named ports + freeform blocks + multi-tab sessions (`workspace.session.json`) + compact agent Atlas JSON normalization (`parseAndNormalizeAtlasJson`), and leaves diagram/doc/project data intact on disk.
- **Decision:** Disable native OS window frame (`"decorations": false` in `tauri.conf.json`) and expose custom chrome operations (`window_start_dragging`, `window_minimize`, `window_toggle_maximize`, `window_close`) through Rust commands in `commands/window.rs` instead of granting frontend capability overrides.
- **Rationale:** Keeps `capabilities/default.json` locked to `["core:default", "dialog:default"]` while delivering an OLED-native 34px Windows titlebar and standard desktop drag/resize/maximize/close interactions.
- **Integration correction (2026-11-27):** Mount `WindowChrome.svelte` in the root `App.svelte` layout. The component and Rust commands existed, but the root shell did not render the component, leaving the undecorated main window without visible controls or a drag region. Only show save status when a retry handler is supplied.
- **Decision:** Render the shared Atlas/freeform canvas using an SVG dot-grid + cubic Bezier edge/wire layer aligned 1:1 with a CSS-transformed HTML entity/text stage (`AtlasCanvasViewport.svelte`) rather than embedding rich interactive controls purely inside SVG `<text>`.
- **Rationale:** Guarantees accessible keyboard-focusable named ports, inline editing in place, clean text wrapping across `compact`/`standard`/`expanded` entity detail levels, and crisp CSS incarnadine selection halos (`--glow-accent-sm`/`--glow-accent-md`) alongside subtle structural silhouettes.

## Agent Inbox Retirement & Canvas-First Pass

- **Decision:** Remove Agent Inbox UI, inbox-only Tauri commands, background watcher/startup ingestion, `SendToInbox` pipe action, and `graphite-cli send` while keeping `INBOX_MIGRATIONS` and read-only SQLite tables (`agent_outputs`, `agent_attachments`, `inbox_failures`) intact.
- **Rationale:** Satisfies full inbox retirement with zero replacement inbox while preserving existing user database schemas, migration sequence, and backup compatibility.
- **Decision:** Render a fullscreen OLED-first canvas (`src/features/canvas/` reusing `src/components/canvas/WorkspaceCanvas.svelte` and `src/lib/diagrams/` persistence) directly at startup without sidebar, tabs, dashboard, or global feature-switching shortcuts, while keeping existing features preserved on disk under `src/features/`.
- **Rationale:** Reuses existing battle-tested diagram persistence (`diagrams.rs`), undo/redo history, pan/zoom/drag mechanics, and strict CSP safety without adding new dependencies or breaking preserved capabilities.

## Atlas Portable File Format

- **Decision:** Store new Atlas documents as readable JSON files with the `.atlas` extension. The `graphite.atlas` format version 1 groups document fields under `metadata`, `content`, and `presentation` while retaining explicit entities, relationships, blocks, and groups.
- **Compatibility:** Continue reading existing flat schema-v1 `.json` documents. Saving a legacy document writes a new `.atlas` file atomically and keeps the legacy file intact; duplicate legacy copies are ignored when the `.atlas` file exists. Import accepts both shapes; export emits the new envelope.
- **Rationale:** A dedicated extension and grouped sections make Atlas files easier to recognize and inspect, while keeping them plain JSON for editors and agents. The format version can evolve independently from the document schema version.

## Developer workspace increment

- **Decision:** Keep the existing Atlas JSON schema and legacy preset definitions while exposing development item templates in the primary insertion flow. This preserves saved content and avoids a migration for a terminology and workflow change.
- **Decision:** Copy selected development context as readable `graphite.agent-context` JSON; do not execute commands or include image data. This is an export payload, not a replacement for the `.atlas` document format.

The canvas uses derived semantic detail and viewport culling, plus proximity alignment and 24-unit adjacency snapping. Existing Atlas positions remain the source of layout data. Group overview and connection aggregation are visual only; no file format migration was introduced.

## Atlas-First Blueprint Migration (Phase 1)

- **Decision:** Define `graphite.json` as a `graphite.blueprint` v1 manifest and discover resources from structured files and supported collection envelopes. Use `kind:id` identity and typed reference objects as the sole semantic graph source.
- **Rationale:** Projects remain portable and readable by external editors; moving or renaming a file does not change resource identity, and visual layouts cannot duplicate application semantics.
- **Decision:** Keep the first registry static and small, preserve unknown fields during edits, and expose unknown kinds read-only with diagnostics. Store nested composition in its owning resource and project token collection entries as `token:<local-id>` resources.
- **Rationale:** This keeps the format extensible without introducing a plugin system or one file per nested element.
- **Development reset:** Removed the enumerated Graphite-owned `%APPDATA%/com.graphite.app/atlas` map/session files and only the Atlas-owned `atlas_metadata` table and migration row. Project directories, exported files, diagrams, and unrelated SQLite records were not touched.
- **Compatibility (historical phase-1 note):** This contract supersedes the app-owned `.atlas` document store for blueprint content. Runtime switching and the filesystem engine were pending at this point; the later Filesystem Vault Runtime decision records their implementation and removal of the retired runtime.

## Filesystem Vault Runtime (Phase 2 foundation)

- **Decision:** Own the active vault and watcher in `AppState`; issue a process-local opaque handle and require that handle plus a typed resource identity for reads and snapshots. Accept a filesystem path only when the user opens or creates a vault through the directory picker.
- **Rationale:** Keeps routine resource operations scoped to a validated, canonicalized root and prevents the frontend from choosing arbitrary paths for each read.
- **Decision:** Use `notify` to collect external filesystem events and expose revisioned batches through the existing IPC boundary. Keep project files authoritative and rebuild the index from those files.
- **Trade-off (historical first pass):** The initial batch implementation rescanned JSON files rather than updating only affected files. Subsequent work added per-path reconciliation, fingerprint-checked writes, watcher suppression, and staged multi-file recovery.
- **Decision:** Remove Atlas app-data persistence, startup migration registration, command registration, and `atlas_dir` creation from the active runtime. The visible workspace now starts with an open/create vault screen.
- **Compatibility:** Existing app-owned maps were intentionally reset as directed. No project-file migration is needed because the prior maps lived in Graphite app data. The disconnected legacy Atlas editor, IPC, model, and Rust persistence implementation were removed once the filesystem-first runtime replaced them; the separate diagram canvas remains.

## Atlas graph projection increment

- **Decision:** Derive a deterministic first graph layout from resource kinds and typed references; never store graph edges as a second copy. Direct edges remain one-per-reference, and viewport zoom/pan/focus stay presentational.
- **Decision:** Read asset bytes only through the active vault handle, canonicalize the declared relative asset path, limit preview size, whitelist image MIME types, and sanitize SVG before display. Project JavaScript and endpoints are never executed.
- **Current gap:** Graph node positions and viewport are not persisted under `.graphite/` yet. Layout, composition, navigation, and resource mutation coverage remains partial.

The first semantic diagnostic pass derives duplicate routes, entry-unreachable pages, unused resources, unavailable asset paths, and token alias cycles from vault files. These findings are diagnostics only; they do not rewrite or repair project files.

- **Decision:** Reparse individual changed JSON resources from watcher batches and reconcile by `kind:id`; preserve stale last-valid resources for parse failures. Use full discovery as a recovery path for directory changes and pre-existing duplicate identity ambiguity.

## Asset replacement increment (2026-11-27)

- **Decision:** Open a native asset file picker in the Tauri adapter, then pass only the chosen file internally to the vault service. The frontend sends a vault handle, typed identity, and expected fingerprint, not an arbitrary filesystem path. Require a supported image/SVG extension and existing 15 MiB bound before comparing the target fingerprint and atomically replacing it.
- **Recovery:** If the target changed after inspection, preserve both current and intended bytes with a record under `.graphite/recovery/assets/` and return an explicit conflict. This avoids silently losing either version while keeping asset bytes in the user-selected vault.
- **Format:** Keep the destination format/extension stable; reject cross-format replacement until the resource metadata and path can be changed together safely.
- **Verification:** A Rust regression test covers successful replacement and external-edit conflict recovery.

## Session navigation and resource edit history

- **Decision:** Persist no more than 16 open resource identities and a bounded viewport per open tab in `.graphite/sessions/local.json`. Validate the stored identities and numeric bounds when reading and writing session state.
- **Decision:** Keep the most recent 50 file-patch edits in the active VaultService session and expose undo/redo through IPC. Each inverse/replay checks the current source fingerprint and uses the existing recoverable conflict path if an external edit is observed.
- **Trade-off:** Undo history is process-local; creating and deleting resources are not yet undoable. This avoids treating a presentation/session cache as a durable copy of project specification.
- **Update (2026-11-27):** Resource creation is now recorded in the same bounded history. Undo removes only an unchanged created file; redo uses exclusive creation. A mismatch or path collision produces a standard recovery conflict with the intended version retained. General deletion and durable history remain outside this slice.

## Multi-file vault edit journal

- **Decision:** Keep the batch operation in the vault domain service. It accepts validated resource identities and fingerprints, groups patches by source file, preflights all source bytes, and writes a recoverable journal with before/after files before any source replacement. Each file is replaced atomically and rechecked immediately before write.
- **Failure behavior:** Report a partial result with applied paths and the failure path; retain journal and conflict artifacts for inspection. On reopen, incomplete journals become diagnostics. Do not roll back earlier file replacements or claim a cross-file transaction.
- **Trade-off:** The IPC operation is available, but current Svelte controls still submit single-resource edits; there is no in-app staged-journal comparison/recovery flow yet. This keeps filesystem authority clear while making interruption and partial writes inspectable.

## Typed component contracts

- **Decision:** Keep component property declarations as data in each component resource. The editor changes only `type` and `required` fields while preserving other contract fields. Rust validates supported primitive/container, enum, and typed-reference contracts and checks defaults and instance values.
- **Trade-off:** Unknown contract types remain in the source but receive diagnostics and cannot be type-checked. The advanced JSON editor can edit enum values, defaults, slots, variants, and events; dedicated field controls remain limited to property types and requiredness.
- **Asset metadata:** Permit edits to path and attribution fields while preserving unknown JSON fields. If the path is edited, require it to be safe and resolve within the vault before the containing metadata file is changed.

## Release performance baseline

- **Decision:** Keep a manual ignored Rust release benchmark instead of adding a benchmark dependency. It generates 10/300/2,000-resource vaults and measures open/index, identity lookup, save, and watcher update.
- **Evidence:** Current one-pass host results are recorded in `docs/performance-baselines.md`. The observed full-set save and watcher cost at 2,000 resources motivates profiling the reindex/diagnostic path next.
- **Unmeasured:** Full Tauri startup, IPC, WebView rendering, pointer traffic, and application resident memory still require desktop instrumentation and visual runs.

- **Baseline update (2026-11-27):** After routing single-file resource patch/create/history writes through path-level reconciliation, the 2,000-resource save measured 20.50 ms versus 711.93 ms on the previous run. The watcher still measures 665.78 ms because semantic findings are recomputed graph-wide. Updated results and per-size test-process working sets are in `docs/performance-baselines.md`.

- **Baseline update (2026-11-27):** The release harness now records 10/300/2,000-resource open/index, lookup, save, and watcher timings in `docs/performance-baselines.md`. The captured 2,000-resource Rust process working set is 16.36 MiB; it does not represent desktop app memory. Full startup/IPC/rendering measurements and screenshots remain pending.

## Windows acceptance and rebuild check (2026-11-27)

- **Decision:** Keep `.graphite/` presentation, session, and recovery files outside the specification and ignore them in Git and Prettier. Recovery fixtures may intentionally contain invalid external text and must not be parsed as vault resources.
- **Evidence:** On Windows, the native folder picker opened the sample. External edits appeared as revisioned changes. The workflow added a navigation button, changed a shared component contract and token alias, replaced an SVG, created an explicit relationship, inspected diagnostics, compared a fingerprint conflict, and resolved it by reloading restored valid source.
- **Rebuild:** A final copy without `.graphite/` reopened at revision 1 with all 36 resources and the derived graph, including the relationship resource. Resource files remain authoritative; presentation and recovery state are rebuildable/local.
- **Verification:** `pnpm verify` passes with 95 Node tests, 53 Rust tests (one manual release benchmark ignored), 4 CLI tests, zero Svelte/TypeScript warnings, clean formatting, and strict Clippy. The invalid conflict input remains in ignored recovery state; the sample requirement file is valid JSON.
- **Limits:** Visual review covered the original 35-resource graph at 70%, 100%, and 110%, then the 36-resource relationship graph at 100%, plus Ctrl+K/Escape. Large-graph UI responsiveness, full keyboard accessibility, full-app memory/startup/IPC measurements, and multi-file failure recovery remain unverified or incomplete.

## Staged batch recovery

- **Decision:** Keep recovery journals in the selected vault and expose them as actionable diagnostics. Review displays each source's before, intended, and current version; finish and restore operations only write when the current fingerprint matches one of the recorded sides.
- **Conflict handling:** If current bytes match neither side, preserve them and the intended version in the established conflict area. Leave the staged operation pending so the user can compare and retry after resolving the conflict.
- **Limit:** Each file replacement is atomic, but a sequence across files is not. A failure during recovery remains journaled and can be reviewed again.

## Shared graph presentation state (2026-11-27)

- **Decision:** Keep shared node positions, named views, and visual groups in `.graphite/layouts/default.json`; keep selected tabs and per-tab viewport in `.graphite/sessions/local.json`. Existing version-1 layouts deserialize with empty view/group lists.
- **Validation:** Saved views are bounded to 32 and their lens/focus identities must be valid. Groups are bounded to 64, with 2–100 unique indexed resource members. Group selection and drag state remain frontend-only; removing `.graphite/` does not remove resources or typed connections.
- **Evidence:** Windows app saved and restored a named view and a visual group spanning two resources after closing/reopening the vault. The group is rendered as a presentation outline around member nodes.

## Blueprint graph keyboard access (2026-11-27)

- **Decision:** Keep graph nodes keyboard-focusable and make activation mirror pointer behavior: Enter/Space navigates to a resource, while Shift+Enter or active group-selection mode selects it for grouping. Provide a visible `:focus-visible` outline and describe the shortcuts in the node's accessible label. Workspace buttons, fields, selects, textareas, and role-based options/buttons also share a visible focus ring.
- **Limit:** Svelte/TypeScript and formatting checks pass, but the complete application has not had a keyboard-only accessibility audit; other controls and focus paths may still need work.

## Blueprint viewport and list culling (2026-11-27)

- **Decision:** Cull projected graph nodes against the fixed SVG viewBox after applying viewport transform, with one-card overscan; keep edges when either endpoint is visible and let the SVG clip their offscreen portions. Virtualize the resource rail with fixed-height rows and eight-row overscan, and support arrow-key navigation so virtualization retains keyboard access.
- **Evidence:** Unit tests cover viewport intersection, zoom/pan, safe fallback values, and crossing-edge retention. Windows release smoke opened a generated 2,000-resource vault; accessibility output exposed four graph nodes/seven graph edges and 21 resource rows rather than all resources. This confirms DOM culling at the observed viewport; it is not a frame-time benchmark.

## Atlas lens and relationship coverage (2026-11-27)

- **Decision:** Keep lenses as filters over the canonical resource/reference projection. Explicit relationships remain resources with one `from` and `to` pair; editing their endpoints and type writes through fingerprint-checked resource mutations. Derived edges may show the stored relationship type, while aggregate edges remain presentation-only.

## Atlas-first contextual workspace (2026-11-27)

- Keep the board focused on pages and composition, with only Pages navigation and an empty Components tab. Retain the `/pages` top-bar route, icon-only canvas tools with hover/focus shortcuts, contextual page actions, and opt-in minimap. Page connection handles write a typed navigation action through the existing conflict-checked resource mutation; non-page vault data remains intact.

- Tailwind is approved for Atlas styling. Integrate it through Vite with a `tw:` prefix, explicit source scanning, and no Preflight reset. Continue using Graphite's native accessibility and semantic color tokens.

- **Current simplification:** Keep the visible Atlas workspace on Pages and page composition. Retain Components as an empty placeholder tab for future work; keep other resource files in the vault without exposing their design-system or asset views.

- **Decision:** Keep the canonical vault index and preserve all resource kinds, while exposing the page map, page composition, and an empty Components tab in the current UI. Do not create synthetic resources for the placeholder.
- **Decision:** Keep diagnostics on demand and offer contextual page actions at selection. Preserve view movement in presentation state and commit page edits through typed mutations.
- **Decision:** Keep the custom window chrome at the application root while the main Tauri window is undecorated. This makes native window operations reachable across loading, error, and feature states.
- **Limit:** The first contextual workspace slice is not full canvas-native editing. Primitive-level inline editing, keyboard audit, and fresh Windows visual walkthrough remain incomplete or unverified.
- **Evidence:** Projection tests cover each named lens; Rust validates and persists saved-view lens IDs. A portability regression copies the sample vault, removes `.graphite/`, and confirms all 36 resource identities and references rebuild.

## Blueprint page structure preview (2026-11-27)

- **Decision:** Render known primitive kinds with a bounded, data-only structural preview. Unknown kinds remain visible through a structural fallback. Buttons are disabled, and declarative actions, project JavaScript, endpoints, and data sources are never executed.
- **Reason:** Communicate hierarchy and primitive roles without turning blueprint data into a runtime. Labels remain escaped text and asset previews continue through the existing sanitized asset path.
- **Limit:** The preview is not browser-accurate and does not evaluate component implementation or token/theme styles.

## Repeated backend performance baselines (2026-11-27)

- **Decision:** Record three release benchmark runs per synthetic vault size and report median plus range. Keep desktop startup/memory measurements labeled as one-run until repeated independently.
- **Evidence:** Three Rust release invocations measured 10, 300, and 2,000-resource open/index, lookup, save, watcher update, and test-process working set. The 2,000-resource save range was wide (21.60–77.68 ms), so avoid drawing optimization conclusions from one timing.

## Nested page composition mutations (2026-11-27)

- **Decision:** Apply nested add, reorder, indent, outdent, text edits, and removal to the canonical page tree by resource-local element ID. Keep these transformations in a pure helper and commit through the existing fingerprint-checked page mutation path.
- **Conflict/safety:** Removing an element subtree removes its source interactions in the same page-file patch. Unknown fields on neighboring elements are copied through unchanged; no project action is executed.
- **Evidence:** Unit tests cover nested insert/reorder/indent/outdent/remove, invalid operations, and unknown-field preservation.

## Page metadata editing (2026-11-27)

- **Decision:** Keep route, purpose, and access on the canonical page resource and edit them through the existing fingerprint-checked resource patch operation.
- **Reason:** These fields define the page contract and should be visible with its title and ordered composition. Duplicate/invalid routes continue to surface through indexed diagnostics.

## Invalid resource file handling (2026-11-27)

- **Decision:** Diagnose malformed kind-bearing standalone resources and collection members. On incremental parse failure, retain the last valid indexed resource and mark it stale; remove it only when its source is confirmed deleted.
- **Reason:** A transient or partially written external edit must remain visible without making the graph silently lose its last known shape.
- **Evidence:** Frontend contract tests cover malformed envelopes and collection members. Rust watcher tests verify an invalid envelope diagnostic, stale retained resource, invalid JSON handling, and deletion reconciliation.

## Blueprint workspace controller boundary (2026-11-27)

Page routes are validated at the vault mutation boundary. Empty routes remain valid, conflicting new routes are rejected, and an unchanged externally duplicated route remains editable so users can repair the source. Overlays use the existing page envelope with `presentation: "overlay"` and no nonempty route.

Shared board placement belongs in versioned root `board.json`; personal camera remains in the session layer. Board reads do not write files. A first placement edit imports legacy positions and groups, while later saves compare the observed fingerprint and use the existing conflict review path. Resource indexing excludes the board file. More frame controls and multi-file staged history remain outstanding.

Composition expansion is local session state, while nested elements remain in the page resource. Collapsed page rows project descendant navigation at the nearest visible container so expanding or collapsing does not change stored interactions.

- **Decision:** Keep vault state, lifecycle, IPC orchestration, and editing handlers in a per-view `blueprintWorkspace.svelte.ts` controller. Keep `BlueprintWorkspace.svelte` focused on the workspace presentation and bindings.
- **Reason:** The workspace's behavior grew beyond a maintainable view component; the feature's controller boundary matches existing Svelte 5 feature patterns without adding dependencies or changing IPC.
- **Evidence:** `pnpm verify` passes after the extraction, and the optimized `pnpm tauri build` rebuilt the executable and both Windows installers successfully.

## Windows watcher path reconciliation (2026-11-27)

- **Decision:** Normalize watcher-relative separators before excluding hidden/runtime paths. Ignore existing directory events when the batch also identifies changed files; retain deleted-directory paths as full-reconciliation triggers so directory renames and removals remain discoverable.
- **Reason:** Windows atomic replacements and recursive watch notifications can report parent directories and temporary files along with the actual source file. Treating these as file changes caused a full scan on ordinary updates.
- **Evidence:** Focused Rust tests verify Graphite atomic-write suppression, stable-identity reconciliation after a directory rename, and filtering of Windows `.graphite`/temporary paths. `pnpm verify` passes (100 Node, 66 Rust plus one ignored baseline, 4 CLI). Three release runs put 2,000-resource watcher update at 13.88 ms median (13.81–14.83 ms), versus a previous 661.87 ms full-scan sample. Full timings and limits are recorded in `docs/performance-baselines.md`.

## Page connection replacement (2026-11-27)

- **Decision:** Permit picker-based replacement only for a single direct navigation or overlay action; preserve ambiguous and complex behavior without mutation.
- **Reason:** A canvas wire must not silently discard authored interaction logic.
- **Evidence:** Pure connection tests cover nested elements, field preservation, and ambiguous actions; a Windows smoke saved a wire and reopened its replacement warning using Enter.

## Frame subtree movement (2026-11-27)

- **Decision:** Move descendant frames and explicit member positions from the drag-start board, then choose a parent outside the moved subtree on drop.
- **Reason:** Absolute coordinates require each descendant to move exactly once, while excluding the subtree prevents cycles.
- **Evidence:** A pure test covers nested movement, preserved position extensions, and reparenting.

## Frame fit and resize (2026-11-27)

- **Decision:** Fit a frame around direct child frames and cards with 24 px padding; leave member coordinates unchanged. Refuse to fit when a member is unavailable.
- **Reason:** Missing resources must not silently disappear from bounds.
- **Evidence:** A pure test covers mixed child bounds, padding, and unavailable members.

## Collapsed frame presentation (2026-11-27)

- **Decision:** Store collapse in the local session, hide descendants under the outermost collapsed frame, and project external navigation to its header.
- **Reason:** Collapse is personal presentation and must not alter shared placements or semantic actions.
- **Evidence:** Tests cover outermost ancestor selection and session round-trip; visual wire projection remains to be reviewed on Windows.

## Staged new-file recovery foundation (2026-11-27)

- **Decision:** Represent a previously absent file with the `absent` before fingerprint. Recovery distinguishes absence from empty content, creates exclusively, and removes only matching staged bytes.
- **Reason:** Partial multi-file creation must preserve external edits and support Finish or Restore.
- **Evidence:** A Rust test constructs absent-before journals and checks finish, restore, and conflicts. The staged writer and grouped history still require implementation.

## Staged create and patch preparation (2026-11-27)

- **Decision:** Extend the existing batch writer to journal a new resource with an absent-before marker ahead of dependent source patches. Keep this path internal until grouped history and board writes are ready.
- **Reason:** Recovery must know the intended full write set before any dependent reference is saved.
- **Evidence:** An injected failure after creation verifies Finish and Restore after reopening.

## Grouped staged history (2026-11-27)

- **Decision:** Treat a completed staged batch as one session history entry and replay it through a fresh recovery journal. Block new resource history edits while replay recovery is pending.
- **Reason:** Undo and redo must preserve the same file ordering, fingerprint checks, and recoverability as the original multi-file edit.
- **Evidence:** Rust tests cover create-and-patch undo/redo, external conflict, recovery, and undo after finishing a batch following reopen.

## Staged board participation (2026-11-27)

- **Decision:** Add the shared board as the last staged file, with the same before/after fingerprints and recovery ordering as resource files.
- **Reason:** Placement must not precede the resource it represents, and undo must restore presentation with the semantic edit.
- **Evidence:** Rust tests cover existing and absent boards, interruption, grouped undo/redo, and a concurrent board edit.

## Create and connect (2026-11-27)

- **Decision:** Route new destinations through the staged resource, source patch, and board operation, and retain the picker on conflicts or partial writes.
- **Reason:** A new wire and its destination must recover and undo together.
- **Evidence:** A Rust command test covers the three-file edit and undo; a Windows temporary-vault smoke created a page from a bound port and undid it. Drag-to-blank, overlay creation, restart, and keyboard-only flows still need review.

## First-page entry (2026-11-27)

- **Decision:** Journal resource creation and the first-page manifest entry together, preserving unknown manifest fields. Keep overlays from assigning the entry.
- **Reason:** The entry must not point to an uncreated page, and undo or recovery must restore both files consistently.
- **Evidence:** Rust tests cover overlay-first creation, unknown fields, grouped undo/redo, and interrupted manifest writes after reopening.

## Page row duplication (2026-11-27)

- **Decision:** Copy a subtree with fresh local row and interaction IDs, preserving typed resource references and remapping only locally owned interaction sources.
- **Reason:** Duplicates must not share local IDs or rewrite identifiers owned by referenced component definitions.
- **Evidence:** Pure tests cover nested rows, ID collisions, extensions, inline actions, and occurrence paths.

## Stale session references (2026-11-27)

- **Decision:** Filter missing resource tabs, selection, and their viewports in the returned session without rewriting the stored file.
- **Reason:** Undo or external deletion must not prevent board presentation from reopening.
- **Evidence:** A Rust test saves a session, undoes its selected resource, and verifies a valid read and unchanged session bytes.

- **Collection authoring:** Keep collection definitions inside their owning page and use the existing fingerprint-checked patch and conflict review. Preserve unknown fields, reject unsupported shapes instead of rewriting them, and validate template-local IDs and model references. The editor supports root additions and ordinary nested-row edits; nested collection drafts apply to their parent before the page save.

- **Collection outline preview:** Project the item template into its owning collection row without creating graph resources or executing actions; preview actions open the collection editor.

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

Component insertion pickers and component lists expose each named variant as a distinct selectable entry. Instances still reference the base component and record the chosen `variantId`, preserving inheritance and variant editing.

## Atlas board auto arrange

Navigation sets page columns from the manifest entry; overlays, dependencies, and frames influence grouping and placement. Candidates preserve frame membership and avoid card overlap. The bounded search ranks wire obstructions before crossings and fits the board to the available aspect ratio as a tie-breaker. Large boards use a sample of their wires, so individual crossings can remain or increase when a layout improves card visibility.

Board display preferences belong to the local vault session. Each user's page detail, minimap, and layer choices remain independent of shared board placements.

## Shared workspace settings and PDF reading

The top-bar gear in Atlas and Typeset opens one registered Settings destination; it does not add a permanent workspace tab. Typeset typography preferences are app-local and shared with the Settings page. PDF reading uses a bounded, signature-checked data URI so the embedded WebView reader does not need filesystem URL access or a new package.

## GPUI-only desktop host (2026-12-10)

- **Decision:** Remove the Svelte/Vite frontend and Tauri desktop host. `src-gpui/` is the only desktop app; `crates/graphite-core/` remains shared with the CLI.
- **Reason:** The native GPUI shell, Atlas, Typeset, Settings, and platform integration are now the product path. Maintaining a second UI and rollback installer kept obsolete code, build dependencies, and workflows active.
- **Compatibility:** Keep vault source files, `.graphite/` state, shared Rust storage, CLI formats, and existing user data. Remove only the retired UI/host and its build/package integration. The old web-only feature screens are no longer available in the desktop app.
- **Verification:** Updated CI and developer instructions to use Rust tooling only. Interactive Windows workflows still require direct desktop verification.

## Typeset MDX and chart presets

New Typeset documents use the `.mdx` extension while existing `.md` files remain supported. The renderer keeps Markdown compatibility and adds a dedicated `chart` fence (`preset`, `title`, and JSON `params`) that resolves only registered visualization presets. It does not evaluate arbitrary JavaScript or JSX from documents.

The shared Settings destination uses a fixed-width navigation rail and a centered, independently scrolling content column. Typeset editing remains within the existing document view and controller, using a native textarea instead of reintroducing an editor package.

## GPUI screen audit tooling

Use a process-targeted Windows script for client-area captures and input during visual review. The tool uses the active desktop and reports accessibility information when available.


## GPUI draft recovery and vault refresh

Recovery drafts reopen as unsaved copies because the existing draft record does not contain the original file fingerprint. This preserves the draft without overwriting a file that may have changed while the app was closed. Atlas serializes vault open requests at the UI boundary because the shared vault service owns one active vault.

Atlas accepts one board commit at a time and blocks closing the app until it finishes. This keeps the optimistic board and fingerprint consistent while the write runs off the UI thread. Connect refuses existing or ambiguous row actions instead of replacing them.


## Native GPUI Typeset Read-Only & Atlas Parity (2026-12-09)

- **Decision:** Keep the native GPUI Typeset workspace strictly read-only (using the title-bar file actions menu to open/reveal externally) while supporting full multi-tab, pin, inline file rename, external disk-change reload banner, PDF controls, and deterministic algorithm/plot/Mermaid visualizations.
- **Decision:** Implement Atlas dedicated scopes (`DesignSystem`, `Assets`, `Skills`, `Settings`), vault init preview, 3-way conflict review, and staged batch recovery directly in `src-gpui/src/atlas/` over `crates/graphite-core`'s `VaultService` without adding new Cargo crates.
