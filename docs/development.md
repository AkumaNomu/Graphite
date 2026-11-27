# Development Guide

## Daily Workflow

1. Start the app with live reload:
   ```powershell
   pnpm tauri dev
   ```
2. Before finishing any change, run the full verification suite:
   ```powershell
   pnpm verify
   ```

## Navigation & Keyboard Shortcuts

- `Alt+1` .. `Alt+9`: Switch directly to registered navigation views by order (`Alt+1` Home, `Alt+2` Diagnostics).
- `Alt+Left`: Navigate back in the bounded shell history stack.
- `Ctrl+Shift+D` (development builds only): Toggle the **Development diagnostics** bar in the shell.

## Debugging Errors

### Frontend & Dev Diagnostics Bar

- Press `F12` or `Ctrl+Shift+I` inside the Graphite window during `pnpm tauri dev` to open WebView2 DevTools.
- IPC failures are logged via `console.error` as `[IPC:<command>] <kind>/<code>: <message>`.
- Render boundary catches are logged via `console.error` as `[Render:<source>] <code>: <message>`.
- In dev builds (`import.meta.env.DEV`), open **Dev Tools** (`Ctrl+Shift+D` or sidebar footer) to inspect `activeId` / `history`, test **invalid navigation** error handling, or **simulate a view render error** to verify `<svelte:boundary>` isolation. This panel is stripped from production builds.

### Troubleshooting Feature-Specific Errors

- **`Rendering Error` (`VIEW_RENDER_ERROR`):** Thrown during Svelte template/component rendering inside the active view boundary. Use the expandable **Diagnostic trace (dev)** in `ErrorState` or WebView2 DevTools Console.
- **`IPC Error` (`IPC_TRANSPORT_ERROR`):** WebView2 could not invoke the Rust command (e.g., running `pnpm dev` in a standard browser instead of `pnpm tauri dev`, or command name mismatch).
- **`Application Error` (`INVALID_INPUT`, `INVALID_NAVIGATION_TARGET`, `UNSUPPORTED_WINDOW_ID`):** Validation failure in frontend navigation/logic or Rust boundary validation.
- **`Native Runtime Error` (`INTERNAL_ERROR`):** Rust `AppError::Infrastructure` returned from OS/Tauri runtime operations.

### Rust Backend & Terminal Logs

- Backend logs are emitted to `stderr` by `src-tauri/src/logging.rs` in the format `[LEVEL] target: message`.
- Debug builds log `graphite*` targets at `DEBUG` level and external crates at `WARN`+. Release builds log `graphite*` targets at `INFO`+.
- Never log sensitive values, credentials, or user document contents.

## Automated Tests

- **Frontend unit tests (`pnpm test:unit`):** Runs `node --test "src/**/*.test.ts"` covering `src/lib/ipc/`, `src/lib/errors/`, `src/app/navigationCore.ts`, `src/app/registryCore.ts`, and `src/app/windowService.ts`.
- **Rust unit tests (`pnpm rust:test`):** Tests `diagnostics.rs`, `error.rs`, `window.rs`, and `storage/` (`paths`, `atomic`, `settings`, `db`, `StorageService`) using isolated temp directories without launching WebView2.
- **Troubleshooting persistence & recovery:**
  - Open **Diagnostics** (`Alt+2`) or **Settings** (`Alt+3`) to inspect resolved `dataDir`, `configDir`, SQLite version/WAL/foreign-key status, and `settingsStatus`.
  - If `settings.json` becomes corrupted, Graphite moves the invalid file to `settings.corrupted.<ts>.<seq>.json` in `configDir` and surfaces a warning banner in Diagnostics.
  - Pre-migration SQLite snapshots are saved under `dataDir/backups/graphite-pre-<feature>-*.db` (retaining the latest 10).
- **End-to-end check:** Run `pnpm tauri dev`, verify **Home** loads and updates the native window title to `Graphite — Home`, click **Open Diagnostics** (or press `Alt+2`), and verify runtime and main window metadata appear.

## Common Windows & WebView2 Issues

- **Missing MSVC linker (`link.exe not found`):** Ensure Visual Studio 2022 Build Tools with the C++ desktop workload (`VC.Tools.x86.x64`) and Windows SDK are installed.
- **Port `1420` already in use:** Vite uses `strictPort: true` on `127.0.0.1:1420`. Stop any stale `vite` process before running `pnpm tauri dev`.
- **Blank white screen / blocked script:** Check `app.security.csp` in `src-tauri/tauri.conf.json` and the WebView2 DevTools Console for CSP violation messages.
- **WebView2 runtime missing on clean machines:** Install the Microsoft Edge WebView2 Evergreen Runtime.

## Measuring Release Performance Baseline

Always measure resource usage using a **release build** (`pnpm tauri build`), never `tauri dev`:

1. Build release artifacts:
   ```powershell
   pnpm tauri build
   ```
2. Inspect binary and bundle sizes in `dist/assets/`, `src-tauri/target/release/graphite.exe`, and `src-tauri/target/release/bundle/`.
3. Launch `src-tauri/target/release/graphite.exe`, wait ~5 seconds for idle, and measure `graphite` and child `msedgewebview2` processes (filtered by parent PID via `Win32_Process`).

## V0.1 Search, Shortcuts, Backups & Rotating File Logs

- **Workspace shortcuts:** `Ctrl+K` / `Ctrl+P` (Command Palette), `Ctrl+Shift+F` (Global Search), `Ctrl+B` / `F11` (toggle sidebar), `Ctrl+Shift+N` (new quick sticky note), `Alt+Shift+N` (global Windows quick-capture shortcut), `Alt+1`..`Alt+9` (registered navigation views), and `Alt+Left` (back). Configurable bindings and conflict warnings live in **Settings -> Shortcuts**.
- **Logs on disk:** `src-tauri/src/logging.rs` writes timestamped `INFO`/`DEBUG` entries to `%LOCALAPPDATA%\com.graphite.app\logs\graphite.log` (or resolved `logs_dir`) and rotates files at 1 MiB (retaining up to 5 rotated archives).
- **Backup & Restore:** See [Backup & Recovery](backup-and-recovery.md) for JSON export, automatic `VACUUM INTO` pre-restore snapshots, and cache cleanup.
- **CLI checks:** Run `cargo test --manifest-path cli/Cargo.toml` and `cargo build --release --manifest-path cli/Cargo.toml` (automatically included in `pnpm verify`).

## Canvas & Atlas Workspace Shortcuts

- `Ctrl+K`: Open context-aware Command Palette (commands, presets, tabs, entity/port/text search) with focus restoration on `Esc`.
- `Ctrl+B`: Pin/collapse the Zen-inspired vertical Tab Rail (also revealed via left-edge hover).
- `V` / `H` / `T` / `C`: Switch between **Select**, **Pan** (also `Space+Drag` / middle-drag), **Freeform Text**, and **Connect** tools.
- `G`: Wrap selected entities in a Group container.
- `I`: Toggle right Atlas Properties Inspector.
- `Ctrl+Z` / `Ctrl+Y`: Undo / Redo (up to 50 snapshots per tab).
- `Ctrl+S`: Save active map and workspace session immediately.

## Phase 11 Template Engine & Preset Troubleshooting

- **Template tests (`pnpm test:unit`, `pnpm rust:test`):** Verify all 17 built-in presets (`src/lib/templates/templates.test.ts`), context escaping, invalid schema/inputs, and atomic JSON/conflict/corruption recovery (`src-tauri/src/templates.rs`).
- **Template directory recovery:** Custom presets live in `%APPDATA%\com.graphite.app\templates\`. Invalid or unsupported-schema JSON files are moved to `<name>.corrupted.<timestamp>.<seq>.json` with surfaced `TemplateRecoveryWarning` entries rather than crashing or losing user data.
- **Extension guide:** See [Template Engine Guide](template-engine.md) for instructions on adding presets and new `TemplateOutputKind` renderers.

## Development workspace shortcuts

Ctrl+K opens the workspace command palette. Double-click empty canvas to create and name a screen. Select a node to add an interaction inline, and drag from an interaction to connect it. Ctrl+D duplicates the selection. The node context menu provides **Copy context for agent**. Graphite remains runnable with `pnpm tauri dev` for live frontend updates.

Node context menus can focus the canvas on directly connected items. The details panel lists incoming and outgoing connections and can navigate to the related item. These controls do not modify the document.

Closing a tab keeps its Atlas document on disk. Closed maps remain searchable in Ctrl+K and do not reopen automatically when a saved session has other open tabs. Pending edits are flushed before changing the active tab.

### Blueprint vault Windows workflow (2026-11-27)

Run the desktop app with `pnpm tauri dev`. Choose **Open existing vault** to use the native directory picker. The sample vault is `examples/blueprint-vault`; runtime layout/session/recovery files under `.graphite/` are excluded from Git and Prettier. Do not treat those files as blueprint resources.

The Windows acceptance pass opened the sample (35 resources initially), exercised Ctrl+K and Escape, added a “Browse classes” button navigating to `page:search`, added a `helperText` string property to the shared Button component, changed `color.action.primary` to alias `color.brand.500`, and replaced the campus SVG with the sample logo SVG. It then observed an external requirement edit, displayed invalid/stale-source diagnostics, compared the external and intended conflict versions, restored valid source, and resolved the conflict with **Reload current source**. It added `relationship:landing-opens-search`, then closed and reopened the original sample at 36 resources. The graph shows the relationship's derived endpoint edge separately from direct references.

A final clean copy was created in `%TEMP%` while omitting `.graphite/`; opening it rebuilt all 36 resources and the relationship edge at revision 1. The original 35-resource graph was visually reviewed at 70%, 100%, and 110%; the final 36-resource relationship graph was reviewed at 100%. Screenshots were reviewed in the Windows session but were not saved as repository artifacts. The full keyboard-accessibility walkthrough and large-graph UI rendering check remain outstanding; synthetic backend timings at 10, 300, and 2,000 resources are recorded in `performance-baselines.md`.

Shared graph layout also supports named lens/focus views and visual groups. Save a view from the graph toolbar. For a group, turn on **Select nodes**, select at least two graph cards, name the group, and choose **Group**. Groups are saved with the shared layout; drag selection and current multi-selection remain transient. Windows acceptance saved and restored one view and one two-node group through a vault close/reopen.

After a sample UI acceptance pass, run `pnpm verify`. It checks schemas and graph derivation against ordinary vault files; sample fixture traversal skips `.graphite/` because runtime conflict contents may intentionally be invalid JSON.

The canvas zoom range is 10–300%. Nearby cards snap on alignment and leave a 24-unit adjacency gap. Drag away from a snap point to move freely. At very low zoom, groups with multiple items can be summarized; select a group to expand it.

## Atlas-First Blueprint Workspace

- On startup, choose **Open existing vault** or enter a project name and choose a directory to preview initialization. Creation writes only the missing `graphite.json`; an existing manifest target blocks creation. The overview lists indexed resources, source paths, typed references, stale markers, and diagnostics.
- Rust commands are registered as `preview_blueprint_vault_initialization`, `initialize_blueprint_vault`, `open_blueprint_vault`, `get_blueprint_vault_snapshot`, `close_blueprint_vault`, `poll_blueprint_vault_changes`, and `read_blueprint_resource`. The `notify` watcher is polled by the frontend every 650 ms and reports revisioned batches.
- The selected directory is canonicalized in Rust. Resource reads use an opaque vault handle and `kind:id`; hidden files, `.graphite/`, and symlinks are skipped during discovery. Graphite does not execute project actions or call endpoints.
- Watcher batches currently trigger a full JSON re-index. Resource editing, conflict resolution, write staging, automatic workspace restoration, graph-canvas rendering, and Windows end-to-end checks remain future work.

## Blueprint workspace increment (current)

The `BlueprintWorkspace` now renders the indexed graph, direct reference lines, resource selection, semantic labels, pan/zoom controls, and one-hop focus. Page resources support inline child label edits, ordered children, and typed navigation buttons. Asset resources can request bounded image content through `read_blueprint_asset`; SVG preview is sanitized before creating a data URL. Conflicts show external, intended, and current source versions and offer reload or edited merge.

Current targeted checks: `pnpm check` passes with no warnings; `pnpm test:unit` passes (91 tests); `cargo fmt` and `cargo test ... vault::tests` pass (7 vault tests). Full `pnpm verify` and Windows UI workflow are still pending. The graph, SVG preview, conflicts, and large-vault behavior have not been visually exercised in the running Windows app.

The current editor also persists node positions and viewport state in separate `.graphite` folders, creates resources using exclusive generated paths, edits page component instances, component string props, and token values/typed aliases. Initial semantic findings include duplicate routes, unreachable pages, unused resources, unavailable asset paths, and token alias cycles. Token aliases are represented as typed `{ "kind": "token", "id": "..." }` references in the sample.

Watcher processing now reparses changed JSON paths and recomputes graph-level findings. It preserves unchanged resource objects, drops deleted/renamed resources, and retains stale last-valid versions for invalid files. Directory changes and duplicate-ID ambiguity still use full discovery as a safe reconciliation fallback.

Latest `pnpm verify` passed after incremental watcher work: Svelte/TypeScript (zero warnings), Prettier, 91 Node tests, Rust formatting, Clippy for app and CLI, 50 Rust tests, and 4 CLI tests. No release profile timing or memory baseline has been captured. The Windows directory picker did not advance under automation, so the interactive vault workflow and screenshots remain unverified.

#### Latest editor increment (2026-11-27)

The workspace adds graph lenses, theme override JSON editing, reverse asset usage, and a **Replace asset** action. Replacement is picked by the user, checked against a supported extension and 15 MiB bound, then written atomically only if the vault copy still matches its read fingerprint. Conflicts preserve current and replacement bytes under `.graphite/recovery/assets/`. The theme editor reports invalid JSON in the normal workspace error surface.

`pnpm verify` passed before the final asset regression test was added; the new targeted Rust asset replacement recovery test passes. Full verification is being rerun with that test included. The Windows picker workflow and screenshots remain unverified; no release performance profile has been captured.

The page editor now offers root primitive insertion, direct nested composition JSON editing, a recursive text-only structure preview, comma-separated states, and JSON interaction editing. These preserve the source format and keep action execution disabled. Conflict review can be cancelled without resolving or writing. Full `pnpm verify` passes: 92 Node tests, zero Svelte/TypeScript warnings, Rust and CLI formatting/Clippy, 51 Rust tests, and 4 CLI tests.

Open resources are also available as closable vertical tabs. Asset replacement opens the native file picker inside the Tauri command; no arbitrary file path crosses the frontend IPC boundary. The final complete verification after these changes is pending.

Replacement also enforces a matching destination format so a PNG cannot be stored at an SVG path. The asset regression test covers this rejection in addition to write and conflict recovery.

Resource patches now have Undo/Redo actions with a 50-edit in-process history. Every inverse/replay checks the file fingerprint and routes conflicts through recovery rather than overwriting external changes. The personal `.graphite/sessions/local.json` also records open tabs and a separate viewport per tab, with a maximum of 16 tabs and validated numeric bounds. This history does not survive a restart, and resource creation/deletion is not yet undoable.

Resource creation now participates in the same 50-entry in-process history. Undo removes a created file only after verifying its bytes still match Graphite's creation; redo uses exclusive creation. If the file is missing, changed, or re-created externally, Graphite preserves the observed and intended versions in the standard recovery flow. General resource deletion remains unavailable, and history is still process-local.

Asset metadata editing now exposes path, tags, license, attribution, and description. Changed paths are validated against safe relative syntax and canonical in-vault file containment before writing.

Use the resource creator's **Relationship** option while a resource is selected to create a typed relationship resource to another indexed resource. Both links are stored as source data and indexed by the vault service.

The diagnostic pass also reports missing endpoint/token targets, duplicate nested composition IDs, unsupported action types, pages without states, and component instance props that are undeclared or missing required values. These are advisories and are recomputed when watched resources change.

Run the opt-in release benchmark described in [`performance-baselines.md`](performance-baselines.md) before evaluating optimizations. The current baseline records vault open/index, 1,000 resource lookups, a save, and one watcher update at 10/300/2,000 resources; it does not measure WebView rendering, IPC volume, or full-app memory.

Final verification for this increment passes: `pnpm verify` reports zero Svelte/TypeScript warnings, clean Prettier and Rust formatting, 92 Node tests, strict app/CLI Clippy, 51 Rust tests, and 4 CLI tests. Runtime checks still needing a Windows session are the picker-driven open/edit/replace/conflict/reopen flow, screenshot review at requested zoom levels, keyboard accessibility walkthrough, and release-profile performance measurements.

The opt-in release baseline is now captured for 10, 300, and 2,000 resources. The 2,000-resource Rust test process measured a 16.36 MiB working set; this is not the full Tauri app. Full-app startup, IPC, WebView rendering, pointer traffic, visual zoom review, and the Windows end-to-end workflow remain unverified. See [`performance-baselines.md`](performance-baselines.md).

In an open vault, `Ctrl+K` / `Cmd+K` opens a keyboard-searchable palette for resources, graph lenses, focused-subgraph toggling, and resource edit undo/redo. `Enter` runs the first result and `Escape` closes the dialog. With no vault open, the shortcut focuses the resource search field.

Windows acceptance probe: `pnpm tauri dev` reached the already-running Graphite instance. The visible **Open existing vault** action changed the view to “Opening blueprint vault…”; no folder-picker window appeared in `list_windows`, so opening the sample vault and follow-on edit/conflict/reopen workflow remain unverified. Final `pnpm verify` passes with 92 Node tests, 53 Rust tests plus 1 intentionally ignored release benchmark, 4 CLI tests, zero Svelte/TypeScript warnings, clean formatting, and strict Clippy.

Single-file resource patches, create operations, undo, and redo now pass through path-level reindex/reconciliation instead of walking every JSON file. The updated release run records a 20.50 ms save at 2,000 resources (down from 711.93 ms in the prior run). The watcher still takes 665.78 ms because it rebuilds graph-wide semantic diagnostics. Palette filtering is isolated in `commandPaletteCore.ts` and has focused unit tests. The latest `pnpm verify` passes: 96 Node tests, 54 Rust tests (1 intentionally ignored), 4 CLI tests, zero Svelte/TypeScript warnings, clean formatting, and strict Clippy. Creation undo/redo and collision preservation are covered by Rust tests.

Windows visual review captured the 36-resource sample graph at 70%, 100%, and 110% zoom. The images are saved in `docs/screenshots/`; they demonstrate the current small-graph projection only. Large-vault interaction, a full keyboard-only walkthrough, and exported performance captures remain unverified.

The workspace now includes staged multi-file recovery review. It compares the journal's before/after copies with current source files and supports finishing intended changes or restoring applied files. Fingerprint mismatches create normal conflict records and preserve the external file. Verification passes with 96 Node tests, 62 Rust tests (one ignored release benchmark), and four CLI tests; Svelte/TypeScript, Prettier, Rust formatting, and strict Clippy are clean. Rust tests exercise finish, restore, and external-edit conflict paths; Windows UI acceptance for these controls is recorded below.

Component resources have an advanced contract JSON editor for props, nested composition, slots, variants, sizes, states, events, token/asset references, accessibility, and implementation metadata. It rejects unknown contract keys and invalid field container shapes; normal vault patching still preserves unrelated JSON fields. Dedicated controls remain available for adding properties and editing type/requiredness.

Windows smoke opened the sample vault through the native picker and displayed the advanced component contract editor on `component:button`. A separate temporary copy with an incomplete staged journal displayed before/intended/current file contents; choosing “Finish intended edits” advanced the revision and cleared the recovery diagnostic. The temporary copy was removed after closing the vault. The source sample remained untouched during these UI checks.

The vault IPC now exposes bounded multi-resource patch batches. Rust groups requested identities by their containing resource file, preserves unknown JSON fields, checks fingerprints before staging and immediately before each write, and atomically replaces one file at a time. A durable journal stores each file's before/after bytes and status under `.graphite/recovery/staged/`. Partial writes return an operation record and diagnostic; an interrupted `prepared`/`applying` record is surfaced as a recovery diagnostic after reopening. Rust tests cover complete batches, injected partial failure, external change during the batch, recovery files, and reopen diagnostics. The workspace has not yet added a UI to compare or apply staged recovery choices.

Component contract controls now add and edit supported property types and requiredness while retaining other contract fields. Rust diagnostics validate contract types and defaults and compare instance values against primitive, enum, and typed-reference contracts. Full `pnpm verify` passes with 96 Node tests, 59 Rust tests (1 ignored), and 4 CLI tests; Svelte/TypeScript, Prettier, Rust formatting, and strict Clippy are clean.

Windows HMR smoke reopened the representative vault and displayed the new property type selectors and required checkboxes on the shared Button contract. This was a visual/control check; the live sample was not modified during this smoke.

Current verification after staged-recovery and graph keyboard-access changes: `pnpm verify` passes with zero Svelte/TypeScript errors or warnings, clean Prettier and Rust formatting, 96 Node tests, strict app/CLI Clippy, 62 Rust tests (one manual release baseline ignored), and 4 CLI tests. The Windows staged-recovery UI smoke reviewed before/intended/current versions, finished the operation, and confirmed its diagnostic cleared. Graph nodes now support Enter/Space activation and Shift+Enter group selection with a visible focus ring. A complete keyboard-only accessibility walkthrough and full desktop startup/IPC/render/memory measurements remain outstanding.

### Large-vault rendering and release smoke (2026-11-27)

The page editor shows a nested structural preview for common text, button, link, asset, layout, collection, and component-instance primitives. Unsupported kinds show a safe fallback. The preview keeps buttons disabled and never runs actions or data sources; it is an outline, not browser rendering.

The composition editor recursively exposes nested elements. Add an item at the page root or under an element, use the arrow controls to reorder siblings, the indent/outdent controls to change parent, edit labels and button destinations inline, or remove a subtree. Removal includes source interactions for its nested IDs in the same page mutation. The primitive picker includes layout, text, actions, form controls, content, navigation, overlays, and page-state examples; previews and action data remain inert.

The interaction outline exposes element source, event, action type, page destination, request endpoint, notification message, and state name. It supports adding and removing interactions; the advanced JSON editor remains available for branch, sequence, and other complex payloads. This UI only edits declarative data and never executes it. `interactionCore.test.ts` covers immutable edits and preservation of unknown fields.

Conflict review extracts the conflicted resource from standalone and collection files. If the original base resource is available, the merge editor combines independent object-field changes and asks for an external or intended choice at overlapping paths; arrays are atomic choices. The write remains guarded by the current source fingerprint. If resource extraction or the base version is unavailable, the explicit JSON editor remains the recovery path.

Editor drafts are held per vault path and resource identity, along with their starting resource value and fingerprint. A watcher update leaves drafts intact and raises a stale-source alert; the next save uses the original fingerprint and enters conflict review. Switching resources and closing/reopening a vault retains drafts. Successful saves and resolved conflicts advance the draft base.

Each page editor also exposes route, purpose, and access alongside its resource title. Saving these fields uses the same fingerprint-checked resource mutation as other edits.

Interactive workspace controls share a visible focus ring. The Windows keyboard spot-check confirmed `Ctrl+K`, text search, Enter navigation, and visible focus on the chooser action. This is not a full keyboard-only accessibility audit.

The opt-in Rust release baseline has three runs per size; [`performance-baselines.md`](performance-baselines.md) reports median and range for 10, 300, and 2,000 resources. Full Tauri launch/open/memory figures remain one-run UI measurements.

The pure graph-core profiling harness is `node scripts/benchmark-blueprint-graph.mjs`. It imports the production projection and viewport-culling functions, uses five warm runs per size, and reports modeled JSON snapshot size. It does not measure actual IPC or WebView rendering.

Graph rendering now culls nodes to the transformed SVG viewBox plus overscan and keeps lines that enter the viewport from offscreen nodes. The resource rail renders only the current scroll window plus eight rows of overscan; Up/Down moves selection and focus and scrolls the next resource into range. Unit tests cover culling at pan/zoom transforms, card intersection, fallback values, and crossing edges.

Windows release smoke: `pnpm tauri build` completed and `target/release/graphite.exe` launched. A generated vault with 2,000 JSON page files opened in about 7.3 seconds through the chooser workflow. The accessibility tree showed 4 mounted graph nodes and 7 graph edges at the current view, plus 23 resource rows; keyboard Up/Down navigation was verified in the debug app. The 110% zoom control was exercised in release and the graph remained responsive. One-run release launch to chooser took about 6.4 seconds. Empty app memory was 32.28 MiB Graphite working set plus 349.28 MiB across six WebView2 processes; after opening the 2,000-resource vault it was 85.09 MiB plus 386.18 MiB. Details and measurement limits are in `performance-baselines.md`.

Final verification after culling and virtual-range extraction: `pnpm verify` passes with 100 Node tests, 62 Rust tests (one release baseline intentionally ignored), 4 CLI tests, zero Svelte/TypeScript warnings, Prettier, Rust formatting, and strict Clippy. The updated optimized Tauri release executable and both Windows installers rebuilt successfully. Remaining performance work is repeated desktop sampling and isolated IPC/render/frame-time measurements. A full keyboard-only accessibility walkthrough remains.

### Blueprint runtime consolidation (2026-11-27)

Removed the disconnected standalone `.atlas` editor, document model, Atlas IPC, and Rust persistence module after the filesystem-first vault workspace replaced them. The shared `WorkspaceCanvas.svelte` remains for the diagrams feature. Atlas exposes the full named lens set (overview, navigation, composition, behavior, components, design, architecture, documentation) plus focused token, asset, data, and requirements filters; saved-view validation accepts these lens IDs. Explicit relationship resources have fingerprint-checked endpoint/type editing, with their typed label projected on the derived edge. Aggregate tooltips distinguish typed-reference aggregates from explicit-relationship aggregates. Known resource kinds without a dedicated editor now expose a registry-gated JSON field editor; unsupported kinds are visibly read-only. A portability test copies the 36-resource sample vault, removes `.graphite/`, and verifies that identities and references rebuild unchanged. Invalid kind-bearing resource envelopes and malformed collection members now emit `INVALID_RESOURCE`; incremental indexing retains the last valid resource as stale. Latest `pnpm verify`: 100 Node tests, 64 Rust tests with one intentionally ignored release baseline, and 4 CLI tests; Svelte/TypeScript, Prettier, Rust formatting, and strict Clippy are clean. The optimized release build and installers succeed (MSI 6.58 MiB, NSIS 5.47 MiB). A fresh three-run serialized snapshot sample measures 5,975 B / 0.0065 ms (10 resources), 176,428 B / 0.173 ms (300), and 1,181,730 B / 1.927 ms (2,000); see `performance-baselines.md` for ranges and other metrics. Actual bridge transport, frontend decode, render/frame-time, repeated desktop startup/memory, and a complete keyboard-only audit remain unmeasured. Per the user's instruction, no computer-use automation was run for this update; the latest editor changes have no fresh Windows UI walkthrough.

Verification and benchmark record correction (2026-11-27): the latest `pnpm verify` run reports 100 Node tests, 64 Rust tests passed plus one intentionally ignored release benchmark, and 4 CLI tests. Invalid kind-bearing resource envelopes and malformed collection members now emit `INVALID_RESOURCE`; the incremental index retains the last valid value as stale. A fresh three-run release baseline measured serialized snapshots at 5,975 B / 0.0065 ms (10), 176,428 B / 0.173 ms (300), and 1,181,730 B / 1.927 ms (2,000); the 2,000-resource save median was 21.25 ms and watcher median 661.87 ms. See `performance-baselines.md` for ranges and other metrics. A fresh five-run graph-core sample measured 2,000-resource projection at 2.160 ms and culling at 0.113 ms. The current release installers are 6.58 MiB MSI and 5.47 MiB NSIS. The user requested no computer-use automation, so latest editor changes have no fresh Windows UI walkthrough.

Watcher baseline correction (2026-11-27): Windows notify paths included directory events and an atomic-write temporary path with backslash separators, which caused unnecessary full reconciliation. Path filtering now normalizes separators, ignores existing-directory noise when file events identify the edit, and keeps deleted directories as reconciliation triggers. The suite tests confirmed atomic-write suppression, directory rename reconciliation by stable resource identity, and hidden Windows paths. `pnpm verify` passes with 100 Node tests, 66 Rust tests plus one intentionally ignored release benchmark, and 4 CLI tests; formatting and strict Clippy are clean. Three release runs now measure 2,000-resource watcher updates at 13.88 ms median (13.81–14.83 ms), save at 19.86 ms (19.51–21.05 ms), initial open/index at 675.07 ms (673.04–678.14 ms), and snapshot serialization at 1.883 ms. Current ranges are in `performance-baselines.md`. Latest source still needs an optimized Tauri rebuild; no Windows UI automation was run.

The workspace controller extraction moved per-view state, watcher/session lifecycle, IPC orchestration, and editing handlers into `src/features/canvas/blueprintWorkspace.svelte.ts`; the Svelte file now presents markup and styles with derived bindings. Post-refactor `pnpm verify` passes (100 Node, 64 Rust plus 1 ignored baseline, and 4 CLI tests), and `pnpm tauri build` produced the optimized executable and MSI/NSIS installers. No desktop interaction was performed for this structural refactor.

### Main window chrome restoration (2026-11-27)

The main window is configured without native decorations, so `App.svelte` must render `WindowChrome.svelte`. The chrome now wraps loading, errors, and the active feature. Its drag area calls the existing Rust window command, double-click toggles maximize/restore, and minimize/maximize/close buttons remain available at all times. Tauri keeps `resizable: true`; no new dependency or capability was added. Save status is hidden when no retry handler is supplied.

# Atlas workspace

The page-focused board keeps Pages and an empty Components tab. Use the `/pages` route in the top bar to return from a page. Canvas tools show only icons; hover or focus a tool for its name and shortcut. The minimap starts hidden. Multi-page selection supports alignment, distribution, grouping, and batched access edits. Drag the handle on an unconnected button or link to another page to add navigation. Existing element actions and interactions are protected from replacement.

Asset import and design-system editing remain in the vault service but are not currently exposed in the page-focused workspace. Existing vault resources are preserved.

Atlas board controls can use `tw:` utilities from `src/styles/atlas-utilities.css`. The stylesheet scans `BlueprintWorkspace.svelte` and omits Tailwind Preflight. Reuse the existing Graphite components and semantic tokens when styling adjacent surfaces.

Open the Polebook example at `examples/blueprint-vault/` to inspect the application flow. It shows the current vault contents, including connections from Landing's buttons and both authentication forms' success branches. Double-click a page to enter composition, then use the `/pages` route to return to the map. Use Fit all, Fit selection, Center on entry, and the minimap toggle to navigate the canvas.

Open a vault from Atlas using the project folder picker or initialize `graphite.json` in a chosen directory. Use breadcrumbs and Back/Forward to return to Flow, resource tabs to revisit opened resources, and `Ctrl+K` to search or invoke commands. Open the inspector from a selected resource and the validation panel from the workspace header.

The vault files remain authoritative. `.graphite/` contains rebuildable shared layouts and local session state. Removing that directory must not remove blueprint resources or their semantic relationships. Page composition and resource-specific editors save through the vault service, which checks source fingerprints and exposes external-edit conflicts for resolution.

This workspace presentation update has Svelte/TypeScript and unit-test coverage. Windows visual review, keyboard-only accessibility, and full canvas-native editing of all primitive types have not been verified in this increment.
