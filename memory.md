# Project Memory

Graphite CLI exposes `inspect-vault <root>` for offline blueprint discovery. It uses the same resource scanner as Atlas and reports source locations, typed references, and diagnostics.

Repeat `--resource <kind:id>` to limit inventory output and include incoming references for each selected resource. On the 37-resource sample vault, a two-resource query returned 1.1 KB of JSON instead of the full 13.9 KB.

`preview-plan <root> <plan.json>` produces a Typeset review of proposed blueprint changes. The proposal schema lives in `schemas/blueprint-plan.schema.json`.

Typeset and Atlas Skills share rendered Markdown editing in GPUI and the web host. An isolated Chromium fixture confirmed unchanged layout when toggling Edit, a saved formatted link label through the Skills callback, and Escape cancellation in Typeset. The fixture used an in-memory vault callback. Real Tauri save and Fedora WebKitGTK editing still need interactive verification.

Atlas GPUI reuses its base scene across viewport changes and its projection across card drags. The grid paints reusable image tiles. Four focused Atlas tests passed in an isolated optimized build. See [Performance Audit](docs/performance-audit.md) for the five-run shared-core baseline and open performance findings.

Fedora CI passes `pnpm verify`, `pnpm build`, debug RPM packaging, and desktop startup with CLI IPC under Xvfb. Interactive desktop behavior remains unverified. Linux desktop launches use `xdg-open` and `gnome-terminal`; the CLI and single-instance handoff use a private Unix socket under `XDG_RUNTIME_DIR`. WSL could not start because its virtual disk was missing.

## GPUI Windows Edition & Shared Core (2026-12-05)

- **Host split:** `crates/graphite-core` owns domain logic, SQLite/settings/`ui-preferences.json` persistence, `local_protocol` v1, and `vault` services with zero GPUI or Tauri dependencies. `src-tauri` remains the Fedora desktop host and Windows rollback bridge; `src-gpui` is the native Windows x64 GPUI host (pinned to Zed `9ad6cc90cd3f943561d02b7221e1ccd1321a97a6`, `rustc 1.100.0`).
- **Rollback bridge:** `ui-preferences.json` in `config_dir` shares `uiScale`, `documentWidth`, and `typesetTypography` between GPUI and the Windows Tauri bridge build (`src/app/uiPreferences.svelte.ts` + `get_ui_preferences`/`update_ui_preferences`).
- **Verified checks:** `crates/graphite-core` (96 passed, 1 ignored), `src-tauri` (2 passed), `cli` (4 passed), `src-gpui` unit tests (17 passed, 2 pre-existing failures in `typeset::tests::latex_svg_uses_light_foreground_for_dark_theme` and `atlas::tests::projects_polebook_sample_and_arranges_deterministically`), and `pnpm check` (0 errors). GPUI integration tests were not re-run this session because a running `graphite.exe` locks the target binary. Interactive Windows GUI parity (DPI scaling, live PDFium rendering with `fetch-pdfium.ps1`, NSIS upgrade/rollback, and 5-run release frame-time comparison) remains pending interactive desktop verification.
- **Keyboard shortcuts:** The GPUI host binds the `src/app/shortcutsCore.ts` parity set in `src-gpui/src/app/actions.rs`. Atlas canvas bindings use the `Atlas && !TextInput` context so single-letter/arrow shortcuts stay inert while a text field is focused; Typeset `Ctrl` bindings are global but guarded by the active workspace. See [GPUI parity](docs/gpui-parity.md#keyboard-shortcuts-gpui) for the table and remaining gaps (minimap, Space pan, connect/insert/group/note tools, global search).

Persistent working memory of Graphite's current state, environment, conventions, and verified baselines across sessions.

## Current Phase

- **Typeset viewer:** Typeset is read-only for Markdown, text, and PDF. Visible tabs support pinned ordering, reordering, file actions, and SQLite session restoration. The temporary outline follows reader position; width controls are local preferences; wide tables, diagrams, and visualizations expand individually. Reader typography uses a 16 px, 1.65 line-height scale.

- **App screenshot debug shortcuts:** `Ctrl+Shift+Y` captures the visible Graphite app; `Ctrl+Shift+U` expands vertically scrollable content in the cloned page before capture. Both copy PNG to the clipboard and report errors in a shell status message; DOM rendering may differ from a native display screenshot.

- **Typeset editor removal (2026-12-05):** Removed the embedded Markdown editor from the main and standalone viewer windows, along with CodeMirror and its live-preview editing extension. Typeset remains read-only; file changes use an external editor. Existing document recovery records remain persisted for compatibility.
- **Historical Markdown verification:** A production Chromium smoke with stubbed Tauri IPC covered the former file menu, in-place edits, file shortcuts, workspace switching, and rendering tables, KaTeX, Mermaid, and charts. Native dialogs and standalone window interaction were not verified by that smoke.
- **Filesystem-first Blueprint Workspace:** The canvas route opens a user-selected vault and derives Atlas from ordinary files governed by `graphite.json` v1. `src-tauri/src/vault.rs` owns indexing, references, watcher/conflict/recovery logic, writes, diagnostics, and rebuildable `.graphite/` presentation/session state; `src-tauri/src/commands/vault.rs` stays a thin IPC adapter. `src/features/canvas/BlueprintWorkspace.svelte` owns the Atlas UI and calls the typed client in `src/lib/ipc/vault.ts`. The retired standalone `.atlas` runtime is removed; `WorkspaceCanvas.svelte` remains for diagrams.
- **Blueprint surface:** Schemas and contract docs live under `schemas/` and `docs/blueprint-vault.md`; the representative 37-resource sample is `examples/blueprint-vault/`. The current workspace supports all named lenses, resource navigation/search, page composition/interactions, component contracts/instances, tokens/themes, assets, relationships, diagnostics, typed mutations, undo/redo, conflict review, and staged multi-file recovery. Unsupported kinds are retained read-only; unknown fields survive supported edits.
- **Current verification limits:** `pnpm verify` passes with 107 Node, 66 Rust (+1 intentionally ignored release benchmark), and 4 CLI tests. The representative sample has 37 resources; Rust opens a temporary copy without `.graphite/` so local editor state cannot affect the fixture test. The latest release build succeeds. Release indexing/save/watcher/snapshot serialization and graph-core projection/culling benchmarks exist; actual bridge IPC latency/bytes, WebView rendering/frame-time, repeated desktop process samples, full keyboard-only audit, and a fresh Windows walkthrough of the latest edits remain unverified. The user asked to stop computer-use automation.
- **Controller boundary:** Workspace lifecycle, state, IPC, and editing behavior now live in `src/features/canvas/blueprintWorkspace.svelte.ts`; `BlueprintWorkspace.svelte` keeps presentation and bindings. Post-extraction `pnpm verify` passed and `pnpm tauri build` rebuilt the optimized executable and Windows installers (MSI 6.58 MiB, NSIS 5.47 MiB).

## Environment Facts (Verified)

- **OS:** Windows x64
- **WebView2 Runtime:** `157.0.4341.46`
- **Build Tools:** Visual Studio 2022 Build Tools (`VC.Tools.x86.x64`)
- **Rust:** `rustc 1.100.0`, `cargo 1.100.0`, `rustfmt 1.11.0-stable`, `clippy 0.1.100`
- **Node / pnpm:** `node v24.21.0`, `pnpm 11.9.0`

## Active Conventions

- **Frontend:** Svelte 5 runes + Vite + TypeScript (no SvelteKit). Browser code checked by `tsconfig.json`; Node unit tests checked by `tsconfig.test.json` and run via `node --test "src/**/*.test.ts"`.
- **Feature Registry & Shell:** Features live under `src/features/<id>/`, export a `FeatureDefinition` from `index.ts`, and register in `src/app/registry.ts`; the canvas feature is the default blueprint workspace. Views isolate crashes via `<svelte:boundary>`.
- **Window Operations:** Route through `src/app/windowService.ts` -> `src/lib/ipc/window.ts` -> `src-tauri/src/commands/window.rs` (`main`, `viewer_*`, `sticky_*`), clamped to monitor work areas.
- **IPC & Errors:** All Tauri `invoke` calls go through `src/lib/ipc/client.ts`. Frontend errors normalize into `rendering`, `ipc`, `application`, or `native_runtime` via `src/lib/errors/appError.ts`.
- **Rust:** Domain modules stay decoupled from `tauri`. Commands live in `src-tauri/src/commands/`. Root state lives in `AppState` (`src-tauri/src/state.rs`). Bundled SQLite uses WAL, foreign keys, per-feature migrations, and pre-migration/pre-restore `VACUUM INTO` backups.

## Verified Baselines

Measured on Windows x64 release builds (`pnpm tauri build` + `cli` release build):

- **V0.1 release executables:** `graphite.exe` `10.14 MiB` (`10,634,240` bytes); `graphite-cli.exe` `0.91 MiB` (`952,320` bytes)
- **V0.1 Windows installers:** NSIS `5.23 MiB` (`5,488,603` bytes), MSI `6.27 MiB` (`6,569,984` bytes)
- **Historical V0.1 frontend bundle (`dist/`):** `index` entry JS `59.65 kB` (`23.06 kB` gzip); total `8.89 MiB` across then-lazy KaTeX/Shiki/Mermaid/CodeMirror chunks. The Typeset editor has since been removed; current bundle size has not yet been measured.
- **V0.1 idle memory (~4s post-launch):** `graphite.exe` `41.52 MiB` working set (`9.26 MiB` private, `0.203s` CPU, `513` handles); direct child `msedgewebview2.exe` `121.00 MiB` working set (`34.48 MiB` private, `0.703s` CPU)
- **V0.1 cold start + live IPC check:** window handle ready `1,363 ms`, named-pipe `\\.\pipe\graphite-v01-<user>` ready `1,773 ms`; `graphite-cli --no-launch --json status` & `diagnostics` verified live (`sqliteVersion: 3.54.1`, `6` migrations, WAL + FKs enabled).

## Known Limitations

- Linux support is in progress; macOS has not been implemented or tested.
- Frontend unit tests cover pure TypeScript modules (`src/lib/`, `src/app/*Core.ts`, `windowService.ts`, `*Core.ts`, `renderer.test.ts`), not mounted `.svelte` DOM interaction.
- `tauri.conf.json` uses identifier `com.graphite.app` (Tauri CLI warns `.app` conflicts with macOS bundle extensions; harmless on Windows, can be updated before macOS support).
- Interactive GUI interactions (tray context clicks, SmartScreen prompts, global hotkey presses, Explorer file-association double-clicks, visual contrast, and Mermaid visual rendering) require an interactive Windows desktop session rather than headless terminal execution.
- Startup banner `Starting Graphite desktop runtime` logs to stderr before `logs_dir` is attached in `.setup()`; subsequent runtime `INFO`/`WARN`/`ERROR` entries write to `logs_dir/graphite.log` with `1 MiB` rotation.

## Developer workspace increment

The primary insertion menu searches development item types, Ctrl+K opens the workspace palette, selected nodes accept inline interactions, and Ctrl+D duplicates selected canvas items. Node and connection context menus offer a readable agent context copy. Legacy Atlas runtime code and presets remain pending replacement. The app-owned Atlas map and session files were reset once as authorized; this increment did not implement project synchronization.

Canvas rendering derives detail from projected size, culls offscreen items, and visually aggregates eligible groups at low zoom. Magnetic drag alignment uses an 8-screen-pixel threshold and a 24-unit adjacency gap. Connection routing is heuristic and bounded. A local Node synthetic run measured 22 ms for 99 routes/100 cards and 158 ms for 999 routes/1,000 cards; these are not Windows UI frame-time or release benchmarks.

## Atlas-First Blueprint Migration (active)

- Phase 1 contract implemented in `src/lib/atlas-vault/contract.ts`: `graphite.json` uses `graphite.blueprint` v1; resource identity is `kind:id`; recursive typed object references and collections derive resource, adjacency, and reverse-reference indexes; token collection members project as `token:<id>`; unknown kinds remain indexed and read-only; edits preserve unknown nested fields; relative path syntax rejects absolute/traversal forms.
- Portable schemas live in `schemas/graphite-vault.schema.json` and `schemas/graphite-resource.schema.json`; usage documentation in `docs/blueprint-vault.md`; sample vault in `examples/blueprint-vault/` includes requested core pages, auth flow, components, states, tokens/themes, SVG assets, model/endpoints, and requirements.
- Development reset completed in app-owned `%APPDATA%/com.graphite.app`: removed exactly three `.atlas` documents and `workspace.session.json`; deleted only `atlas_metadata` and the Atlas schema migration row from `graphite.db`. Other app-owned folders and tables were untouched.
- Current status: the old Atlas runtime is retired and the vault picker, filesystem watcher, safe typed mutation/conflict recovery, graph projection, editors, diagnostics, and release benchmarks are implemented. The current limits are recorded in `## Current Phase`; earlier verification numbers in this section are historical snapshots.
- Verification at that earlier phase: `pnpm test:unit` passed (89 tests), and `pnpm verify` passed at that time. These counts are historical, not the current baseline.

## Atlas-First Blueprint Runtime (Phase 2 foundation)

- Runtime startup now mounts `src/features/canvas/BlueprintWorkspace.svelte`; it does not create a blank app-owned `.atlas` document. `src-tauri/src/vault.rs` is the `AppState`-owned service; `src-tauri/src/commands/vault.rs` is its thin IPC adapter; `src/lib/ipc/vault.ts` owns frontend invocation and the project directory picker.
- Open/create UI previews the exact `graphite.json` creation target and refuses overwrite. Open vaults are canonicalized, indexed recursively, observed through `notify`, and exposed by opaque handle. Snapshot includes resources, references, revision, and diagnostics. Invalid JSON retains the previous resource marked stale.
- Atlas app-data persistence, migration startup, old IPC commands, and `atlas_dir` path creation are disconnected from the active runtime. Old map data reset remains as recorded above.
- Verified focused proof: `pnpm check` passes; `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` passes; `cargo test --manifest-path src-tauri/Cargo.toml vault::tests` passes (3). Full `pnpm verify` not yet rerun after runtime transition.
- Remaining: incremental watcher updates, atomic typed mutations, conflict recovery, asset containment/sanitization, rebuildable `.graphite/` layouts/session, semantic graph canvas, editing, diagnostics depth, migration, and measured release/UI acceptance.

## Atlas-First Workspace progress update

The active canvas route now mounts `BlueprintWorkspace.svelte`. It renders deterministic resource-kind lanes and one edge per indexed typed reference, with pan, zoom, semantic labels, and one-hop focus. Page child ordering, button labels/destinations, resource names, conflict reload/merge, and safe vault-contained image preview are wired to the Rust service. SVG is sanitized before preview. Rust adds bounded image reads and opaque-handle IPC.

Verification since the runtime foundation: Svelte/TypeScript check passes with zero warnings; all 91 Node tests pass; all 7 focused Rust vault tests pass. A full `pnpm verify` remains outstanding. Windows UI flow, release measurements, and screenshot review are not verified. Remaining scope is broad: incremental parsing, `.graphite` layouts and personal session state, complete page/component/token/asset mutations, navigation and lenses, advisory diagnostics, and full external-editor/restart/multi-file acceptance.

Current status update: shared node positions and local viewport/session state persist separately under `.graphite/layouts/` and `.graphite/sessions/`. Resource creation is exclusive and path-contained. The editor supports page component insertion, adding basic component properties, editing literal/alias token values, and in-place virtual-token updates that preserve surrounding collection JSON fields. Rust now diagnoses duplicate routes, unreachable pages from the manifest entry, unused resources, unavailable/escaping asset paths, and typed or legacy string alias cycles. A second source fingerprint check immediately before atomic writes narrows external-editor race exposure.

A current full `pnpm verify` is being rerun after these changes. The Windows picker workflow, screenshot review, release measurements, incremental parsing, multi-file staged recovery, and full blueprint acceptance sequence remain unverified or incomplete.

Latest verified state: full `pnpm verify` passes with zero Svelte/TypeScript warnings, 91 frontend unit tests, strict Rust and CLI Clippy, 50 Rust tests, and 4 CLI tests. Resource watcher tests now exercise path-level incremental discovery and later resolution of a missing reference, as well as invalid-file staleness and deletion. The desktop visual probe showed the open/create vault screen, but automated activation did not produce a directory picker; the full Windows workflow, screenshot review, and release performance baselines have not been verified.

Latest implementation increment (2026-11-27): graph lens filtering, theme override editing, asset reverse-use display, and user-selected asset replacement are wired in the blueprint workspace. Asset replacement compares the current asset fingerprint and atomically writes only on a match. If changed externally, it stores current/replacement bytes and metadata under `.graphite/recovery/assets/`. Theme JSON parse failures are surfaced in the workspace. The regression test for both replacement and conflict recovery passes. The latest full `pnpm verify` passed at 50 Rust tests before that test was added; rerun full verification after the increment. Remaining gaps include richer page/component editing, multi-file recovery, nested navigation/tabs, screenshots, release-scale baselines, and full Windows workflow verification.

The page editor now supports root primitive insertion, editing arbitrarily nested composition JSON, a recursive safe text-only structure preview, editable page states, and declarative interaction JSON. These additions provide access to nested/local-ID/action data without executing project actions. Conflict inspection now has an explicit cancel path alongside compare, reload, and merge. Svelte and TypeScript checks pass; run `pnpm verify` after these edits.

Verification after the above work: `pnpm verify` passes with Svelte/TypeScript at zero warnings, Prettier clean, 92 Node unit tests, Rust formatting/strict Clippy, 51 Rust tests (including asset replacement conflict recovery), and 4 CLI tests.

Latest frontend update adds closable vertical resource tabs. Asset replacement was tightened so the native Rust/Tauri dialog chooses the file, while IPC exposes only handle, resource identity, and fingerprint. The Svelte check briefly reported a role warning on the nav tablist; the element was changed to an interactive tablist container. Run final full verification before treating this increment as verified.

Replacement rejects a selected image format that does not match the vault asset path to prevent stale/incorrect MIME metadata. Its regression test now checks format mismatch alongside success and conflict preservation.

Final `pnpm verify` after native picker and vertical tabs passes: 92 Node tests, zero Svelte/TypeScript warnings, Prettier, Rust formatting and strict Clippy, 51 Rust tests, and 4 CLI tests. Remaining full-blueprint work is not complete: reversible mutation UX, full component and asset metadata editors, multi-file staged recovery, per-tab viewport persistence and deeper navigation, remaining diagnostics/advisories, measured release baselines, and Windows workflow/screenshots are gaps or unverified.

Current continuation adds a 50-entry process-local undo/redo stack for resource-file patches, fingerprint-checked conflict-safe inverse/replay commands and buttons, plus persisted resource tabs and per-tab viewports validated from `.graphite/sessions/local.json`. Asset metadata fields (path, tags, license, attribution, description) now have an editor; path edits require an existing canonical in-vault file. Focused Rust session/history tests pass and Svelte checks pass. Full verification must be rerun after these additions.

Relationship creation is now available from the resource rail: choose `relationship` and a target while a source resource is selected; Graphite writes a normal relationship resource with typed `from` and `to` references.

The Rust diagnostic pass additionally checks missing endpoint/token aliases, duplicate nested element IDs, unsupported action types, missing page states, and component-instance contract mismatches. Focused regression tests cover those findings. Run `pnpm verify` after these latest diagnostic changes.

An opt-in release benchmark records current backend baselines at 10/300/2,000 resources in `docs/performance-baselines.md`. On the Windows host, 2,000-resource open/index was ~696 ms, one save ~712 ms, one watcher update ~697 ms, and 1,000 lookups ~0.86 ms. Full-app startup/memory, IPC, WebView rendering, and screenshots remain unmeasured. Final full verification is still needed after this benchmark and expanded diagnostics.

The latest release rerun measured a 16.36 MiB working set for the Rust test process at 2,000 resources. This is not the full desktop application memory. Baseline values and measurement limits are documented in docs/performance-baselines.md.

`Ctrl+K` / `Cmd+K` now opens a resource/command palette in an open vault. Final `pnpm verify` passes: 92 Node, 53 Rust plus 1 ignored benchmark, 4 CLI tests, and zero Svelte/TypeScript warnings. Windows acceptance remains blocked at the open-vault picker: clicking **Open existing vault** leaves “Opening blueprint vault…” and no folder-picker window is listed. Full workflow and screenshots are unverified.

Palette result filtering and lens command validation now live in pure `commandPaletteCore.ts` with three unit tests. Resource patches, resource creation, and patch undo/redo now use single-path reindex reconciliation. Updated release results: at 2,000 resources, save 20.50 ms, watcher update 665.78 ms, open/index 688.55 ms, 1,000 lookups 0.85 ms, and test-process working set 16.38 MiB. Watcher diagnostic recomputation remains whole-graph. Full `pnpm verify` passes: 95 Node tests, 53 Rust tests (1 intentionally ignored), 4 CLI tests, zero Svelte warnings, formatting, and strict Clippy.

Resource creation now joins the 50-entry in-process undo/redo history. Undo verifies the created file fingerprint before removing it; redo uses exclusive creation. If an external editor changes or recreates the path, the operation leaves that file untouched and stores both versions in the recovery area. Added regression coverage for create/undo/redo and collision recovery. Latest `pnpm verify`: 96 Node tests, 54 Rust tests (1 ignored), 4 CLI tests, Svelte/TypeScript clean, Prettier/Rust formatting clean, and strict Clippy clean. Remaining full-blueprint work and unverified acceptance items are listed in the current implementation sections of `docs/architecture.md` and `docs/performance-baselines.md`.

The 36-resource sample was reopened in the Windows app and captured at 70%, 100%, and 110% zoom in `docs/screenshots/atlas-overview-{70,100,110}.png`. These are visual small-graph checks; large graph responsiveness and a full keyboard-only walkthrough remain unverified.

Added `apply_blueprint_resource_patches` to the Rust vault service, thin Tauri command, and typed IPC client. Batches use validated `kind:id` identities and expected fingerprints, group member edits by source file, preserve unrelated JSON fields, and stage before/after file bytes plus an operation record before writing. Partial journals are inspectable in the workspace; finish and restore actions compare current fingerprints, retain conflict versions when external content differs, and keep incomplete operations recoverable. Tests cover before/intended/current review, finish, restore, and external-version conflict preservation. Cross-file atomicity remains explicitly unsupported.

Component contract editing adds typed properties, edits property type/requiredness, and provides a JSON editor for props, composition, slots, variants, sizes, states, events, token/asset refs, accessibility, and implementation metadata. Diagnostics validate primitive/container, enum, and typed-reference property values and defaults, and flag unsupported/malformed contracts.

Windows HMR smoke reopened the 36-resource example and displayed the component property type/required controls on `component:button`; this was visual-only and did not change sample files.

Windows acceptance supersedes earlier notes that the folder picker/workflow was blocked. `pnpm tauri dev` opened the 35-resource sample through the native picker. The test added a page navigation button, edited a shared component contract and token alias, replaced an SVG, observed external changes, compared and reloaded a conflict, and reopened the original. A clean copy without `.graphite/` reconstructed at revision 1 with the same resources and graph. Ctrl+K/Escape and zooms 70/100/110% were checked. Screenshots were reviewed live but not saved. Full keyboard accessibility, large-graph desktop responsiveness, full-app startup/memory/IPC remain gaps; staged recovery is covered by Rust tests but its new review panel has not been smoke-tested in the desktop UI.

Final `pnpm verify` after sample edits passes: Svelte/TypeScript zero warnings, Prettier, 95 Node tests, Rust formatting/strict Clippy, 53 Rust tests (one ignored release baseline), and 4 CLI tests. `.graphite/` is ignored by Git and Prettier; sample contract traversal skips runtime state/recovery data. Performance results are in `docs/performance-baselines.md`.

Graph projection now draws explicit relationship resources as distinct dashed derived endpoint edges. Repeated typed references with the same endpoints become counted aggregate edges; these are presentation-only and not editable/deletable. Full verification after this addition passes with 96 Node tests. Final Windows rebuild without `.graphite/` reopened the 36-resource sample, including `relationship:landing-opens-search`, at revision 1.

Shared `.graphite/layouts/default.json` now stores named lens/focus views and visual groups alongside node positions. Rust validates view lenses/focus identities and group member IDs/counts; version-1 layouts missing the new lists still deserialize. Local selection/drag stays in Svelte and personal tab viewports remain in `.graphite/sessions/`. Windows smoke saved/restored a named view and a two-node group after reopening.

Staged edit recovery now has thin inspection and resolution commands plus a workspace review panel. Review includes per-file before/intended/current contents; finish and restore compare fingerprints and preserve divergent external content through normal conflict records. Final `pnpm verify` passes: 96 Node tests, 61 Rust tests (one ignored release benchmark), 4 CLI tests, zero Svelte/TypeScript warnings, Prettier, Rust formatting, and strict Clippy. The staged recovery panel itself has not yet been exercised in Windows; the running app was at the vault chooser after rebuild.

Component contract metadata fields are editable through a JSON surface that validates allowed field names and basic value shapes before calling the fingerprint-checked vault mutation. Unknown component fields remain untouched. Final `pnpm verify` after this change passes with 96 Node, 62 Rust (one ignored), and four CLI tests; Windows smoke displayed the advanced contract editor.

The sample vault now supplies the required `title` and `active` props for the component instances it includes. A Rust open test indexes the checked-in sample's 36 resources and asserts that only expected advisory findings remain. Windows recovery-panel smoke reviewed a staged file's before/intended/current versions, finished the operation, and confirmed the pending recovery diagnostic cleared; the isolated temporary vault was removed.

Latest verification (2026-11-27): `pnpm verify` passes with zero Svelte/TypeScript errors or warnings, clean Prettier and Rust formatting, 100 Node tests, strict app/CLI Clippy, 62 Rust tests (one intentionally ignored release baseline), and 4 CLI tests. The optimized Tauri release app and installers rebuilt successfully and the final release executable reopened the generated 2,000-resource vault. Graph nodes have labeled keyboard activation and a visible focus ring; a debug Windows smoke verified resource-list Up/Down selection and focus. The graph culls to viewport+overscan, and the rail virtualizes rows; unit tests cover culling transforms and list ranges. Release accessibility output showed four graph nodes, seven edges, and 23 virtual list rows. One-run release start was ~6.4 s; 2,000-resource open settled in ~7.3 s. Empty process memory was 32.28 MiB Graphite working + 349.28 MiB WebView2 group; after open it was 85.09 + 386.18 MiB. Details and limits are in `docs/performance-baselines.md`. The page editor now provides a bounded nested data-only preview for common primitives, with disabled buttons and a fallback for unknown types. Current gaps are repeated desktop sampling, isolated IPC/render/frame-time measurements, and a full keyboard-only accessibility walkthrough. Earlier entries are milestone history; these current gaps supersede older pending-work notes.

Windows development smoke after the page preview implementation opened the checked-in 36-resource vault and visually reviewed the nested main-header component instance, heading, and disabled navigation buttons. The app remained read-only during this preview check and was returned to the vault chooser. Final `pnpm verify` after this change again passes with 100 Node tests, 62 Rust tests (one intentionally ignored), and 4 CLI tests; Svelte/TypeScript and formatting are clean. The generated 2,000-page performance fixture remains under the system Temp folder because the workspace policy rejected its guarded recursive cleanup; it is outside the project and was not modified.

Three additional release benchmark runs completed for the 10/300/2,000-resource backend fixture. The 2,000-resource medians were 677.25 ms open/index, 0.885 ms for 1,000 lookups, 27.72 ms save, and 661.99 ms watcher update, with a 16.65 MiB test-process working set. The save range (21.60–77.68 ms) shows variation; see `docs/performance-baselines.md`. Full desktop measurements remain single-sample.

Nested composition editing now uses `src/lib/atlas-vault/compositionCore.ts` for stable-ID add, reorder, indent, outdent, and remove operations. `compositionCore.test.ts` covers immutability, nesting, and unknown-field preservation. The recursive page editor exposes these operations directly, removes interactions sourced by deleted subtree IDs, and expands the primitive picker. Page title, route, purpose, and access are editable through fingerprint-checked patches. Final `pnpm verify` passes with 105 Node, 62 Rust (one ignored), and 4 CLI tests; Svelte/TypeScript, Prettier, Rust format, and strict Clippy are clean. The final optimized Tauri build includes these changes; MSI is 6.57 MiB and NSIS is 5.46 MiB.

Page behavior now includes a typed interaction outline for source element, event, action kind, navigation destination, request endpoint, notification message, and state name, with add/remove controls. Complex action payloads remain in the advanced JSON surface and are never executed. `interactionCore.ts` centralizes immutable edits that preserve unknown action and interaction fields. Latest `pnpm verify` passes with 107 Node tests, 62 Rust tests (one ignored), and 4 CLI tests; Svelte/TypeScript, formatting, Rust checks, and strict Clippy are clean. `pnpm tauri build` also succeeds; MSI is 6.57 MiB and NSIS is 5.46 MiB. The generated Vite chunk-size warnings persist for the existing ELK and C++ grammar bundles.

The registered default feature and shell window title now say “Atlas,” matching the filesystem-first workspace instead of the previous canvas placeholder. `docs/ui-and-atlas.md` now identifies Atlas as the current default and vault authority boundary.

Conflict resolution now carries a base resource snapshot for typed single-resource edits and extracts external/intended resource values from standalone and collection files. The review UI performs conservative three-way object merging, asks the user to choose a side for overlapping fields, and treats arrays atomically; unsupported/older cases keep manual JSON editing. Rust coverage exercises collection-member conflict resolution and sibling-field preservation; pure TypeScript tests cover independent edits, overlaps, explicit choices, and arrays. Final `pnpm verify` passes with 110 Node, 63 Rust (one ignored), and 4 CLI tests. The release app and Windows installers rebuilt successfully (MSI 6.57 MiB, NSIS 5.46 MiB). The conflict review has not had a Windows UI smoke since the user asked to stop computer-use automation.

Active resource editor drafts are now keyed by vault root and identity, with the original fingerprint and base resource retained across external refresh, resource switching, and close/reopen. The UI warns when the selected source changed and submits the retained baseline so conflict review can merge it. `resourceDraftCore.test.ts` confirms keys are stable across revisions and isolated between vault roots. Latest `pnpm verify` passes with 112 Node, 63 Rust (one ignored), and 4 CLI tests; Svelte/TypeScript, formatting, and strict Clippy are clean. The release app and both Windows installers rebuilt successfully at 6.57 MiB MSI / 5.46 MiB NSIS. Full Windows UI smoke remains unverified because computer-use automation was stopped at the user's request.

Page composition details now include route, purpose, and access editors, committed as one fingerprint-checked resource patch with existing route diagnostics.

After adding the workspace-wide focus ring and safe nested page preview, `pnpm tauri build` rebuilt the optimized app and both installers successfully (MSI 6.57 MiB, NSIS 5.45 MiB). The existing Vite large-chunk warnings for ELK and C++ grammar remain.

Added and ran `scripts/benchmark-blueprint-graph.mjs` to measure the production graph projection and culling functions at 10/300/2,000 resources. Latest five-run 2,000-resource medians: projection 2.160 ms, culling 0.113 ms, modeled JSON snapshot 1,049,597 bytes; details and limitations are in `docs/performance-baselines.md`.

Current workspace consolidation (2026-11-27): removed the obsolete, unregistered `.atlas` editor/model/IPC/Rust persistence source; retained `WorkspaceCanvas.svelte` for diagrams. Completed the requested named Atlas lenses and added projection plus saved-view coverage. Explicit relationship resources now support fingerprint-checked endpoint/type edits; derived graph edges display the type, and aggregate tooltips distinguish references from relationships. Known generic resource kinds have a registry-gated JSON field editor with identity protection; unknown kinds are visibly read-only. Invalid kind-bearing files and malformed collection members now diagnose `INVALID_RESOURCE`, retaining the previous valid value as stale during incremental scans. A copy-and-clean test verifies the 36-resource sample rebuilds identical identities/references after copying the directory and deleting `.graphite/`. Workspace logic now follows the feature controller boundary. Latest `pnpm verify`: 100 Node tests, 64 Rust passed + 1 ignored release baseline, 4 CLI tests, zero Svelte/TypeScript warnings, clean formatting and strict Clippy. Fresh release measurements are in `docs/performance-baselines.md`. Actual IPC transport, frontend render/frame-time, repeated desktop startup/memory, and full keyboard audit remain unmeasured. User requested no computer-use automation, so the latest editor changes have not had a fresh Windows UI walkthrough.

Watcher path correction (2026-11-27): Windows watcher paths now normalize backslashes before hidden/runtime filtering. Existing directory notifications are discarded when the changed file is present; deleted directories still trigger reconciliation. Tests cover Graphite's own atomic-write event suppression, directory rename reconciliation by resource identity, and hidden/temp Windows paths. `pnpm verify` passes with 100 Node tests, 66 Rust tests plus one ignored release baseline, and 4 CLI tests. Three release runs put the 2,000-resource watcher update median at 13.88 ms (13.81–14.83), down from 661.87 ms when directory/temp notifications forced a full scan. Save median 19.86 ms; open/index 675.07 ms; snapshot serialization 1.883 ms. Rebuild the optimized Tauri app after this Rust change. No fresh UI walkthrough was run; follow current gaps in `docs/performance-baselines.md`.

Main window chrome correction (2026-11-27): the window uses `decorations: false`, but the root `App.svelte` had not mounted the existing `WindowChrome.svelte`, so no controls or draggable title bar appeared. The root now mounts it around initialization, error, and feature content; window resize remains enabled in Tauri config. Save status only appears when an action handler is present. Svelte/Rust verification and a release rebuild are required before considering the fix checked in the app.

# Atlas contextual workspace update (2026-11-27)

The current board is page-focused: only Pages and an empty Components tab are shown, and `/pages` in the top bar returns to the page map. Canvas tools are icon-only with name/shortcut hover and focus tooltips; selection actions, page alignment/distribution/grouping, bulk access edits, fit/zoom controls, entry centering, and an opt-in minimap are available. Non-page vault data remains intact. Unconnected page action handles create fingerprint-checked navigation links by dragging to a page. The window title controls remain mounted.

Latest visual reference adds a docked project and saved-view rail, segmented board navigation, a focused inspector, and warmer Graphite surfaces. The user approved Tailwind for Atlas. Vite compiles opt-in `tw:` utilities without a global reset.

The latest visual direction uses the user's three sample images. The application now opens to a page flow instead of collection cards. The flow reads the manifest entry and derives source rows and directional connections from indexed page elements and interactions. Polebook fixture tests check all seven pages, five links, conditional form navigation, and preservation of manual positions. The new focused page editor and component gallery designs are separate follow-up surfaces. Windows visual comparison still requires a fresh screenshot of the running build.

The active workspace now starts an open vault at derived collection cards and moves into focused scopes instead of presenting the old all-resource dashboard. Page composition displays ordered elements and page states; component and design collections have focused previews; asset cards lazy-load vault-contained previews; the selected-resource inspector and diagnostics stay closed until invoked. Selected resources expose incoming references, and theme previews resolve token aliases with cycle/depth protection and validated CSS swatches. Atlas navigation tracks breadcrumbs and back/forward separately from resource-tab viewports. The root mounts the existing window chrome so the undecorated main window has controls and a drag surface.

Verification for this increment: `pnpm check` reports zero Svelte/TypeScript errors or warnings; `pnpm test:unit` passes 104 tests. Full `pnpm verify` and an isolated-target optimized Tauri rebuild are still pending. No computer-use automation or new Windows visual walkthrough was performed, per user instruction. Full canvas-native editing of all page primitives and the keyboard-only audit remain outstanding.

Unified-board work in progress (2026-11-27): page creation has a name and optional route form, overlay creation uses a route-free page envelope, and Rust validates new or changed routes across create, single patch, and batch patch. Existing external duplicate routes remain repairable. The first-page manifest entry and grouped create-and-connect remain outstanding. Page-flow projection handles sequence and branch navigation and overlay opens; navigation wires are solid and overlay wires dashed. The page-flow card width is 288 logical pixels. Full unified board, Polebook walkthrough, and Windows review remain outstanding.

Verification for this increment: `pnpm verify` passes with 109 Node tests, 68 Rust tests plus one ignored, and 4 CLI tests. The running Windows baseline captured the vault chooser only; the new page and overlay forms and connections have not yet had a Windows walkthrough.

Shared board work in progress: `board.json` version 1 now stores explicit positions and frame records, excludes itself from resource indexing, validates frame parents/cycles, preserves unknown fields and unresolved placements, and enters conflict review on fingerprint divergence. Legacy layout positions and groups seed an absent board without writing; the first placement edit writes the shared file. External invalid board reads retain loaded canvas positions and surface an error. Saved camera state restores on later visits; a first visit fits the entry page and its immediate destinations, or all pages without an entry. The page flow displays frames and can frame selected pages or ungroup them. Frame movement, resize, collapse, and nesting controls; transactional board/resource operations; complete legacy group bounds; and Windows/scale verification remain outstanding.

Board increment verification: `pnpm verify` passes with 111 Node tests, 72 Rust tests plus one ignored, and 4 CLI tests. One earlier verification exposed repeated Windows watcher notifications after a self-write; self-write fingerprints now remain until file content changes, and the watcher test checks a subsequent external edit is still detected. The new board and frame controls have not had a Windows UI walkthrough.

Unified overview work in progress: page-flow cards and all other indexed resources now appear together, with 288 px cards (336 px for design/asset collections), stable in-session automatic placement, viewport culling, and explicit shared positions. The outline and command search include all kinds; palette arrows and Escape focus restoration are available. Component creation is exposed from the canvas menu, and selected pages or resources can share a frame. Type filters, full inline card editors, and Windows walkthrough remain outstanding.

The latest `pnpm verify` passed with 114 Node tests, 72 Rust tests plus one ignored, and 4 CLI tests. A subsequent placement-density adjustment passed the Node suite. `Ctrl+wheel` zooms around the pointer and dock zoom keeps the viewport center fixed. Unified-board controls still need a Windows smoke test and scale measurements.

Page-card composition work: sections and nested elements can be created from visible card controls, with searchable primitive types and component references. Rows expand and collapse using local session state; descendant wires remain visible from a collapsed ancestor. Removing sourced interactions now requires a count confirmation. A Windows development smoke opened a temporary empty vault, created Latest at `/`, added Header, and added a nested Search action. Full keyboard, connection, conflict, restart, scale, and Polebook walkthroughs remain outstanding; the temporary smoke vault is in the system Temp directory.

Verification: `pnpm verify` passed with 116 Node tests, 72 Rust tests plus one ignored, and 4 CLI tests. A subsequent focused Rust test confirmed expanded rows survive a session reload.

The board command palette now indexes page and component composition rows by name and type. Page-row results expand ancestors and center the selected row; component-row focus remains limited to the component card and inspector until component outlines are rendered inline.

After nested search, `pnpm verify` passed; the added ancestor-path assertion also passed its focused Node test. A Windows smoke verified that Header and its nested Search action were written to the temporary vault, but did not cover the complete acceptance walkthrough.

Page connection increment: existing page and overlay destinations are searchable from a page-row port. Single direct navigation actions can be replaced explicitly; ambiguous or complex actions are preserved and refused. Fingerprint conflicts use existing review. A Windows test vault saved Latest/Header/Search → Search, and Enter reopened the picker with its replacement warning. Blank-space destination creation, staged create-and-connect, grouped history, and the complete keyboard and Polebook walkthrough remain outstanding. `pnpm verify` passed (72 Rust tests plus one ignored, 4 CLI tests; Svelte and formatting clean).

Arrange selection now places selected page and supplementary cards in a deterministic grid using the largest width and height plus 24 px gaps, preserving existing frame membership. Frame selection and subtree movement are not implemented, so arrangement of selected frames remains outstanding.

Frame headers now support pointer and arrow-key subtree movement, including nested frames, member cards, and cycle-safe parent selection. The focused pure test covers nested movement and extension preservation; resize, collapse, multi-selection of frames, and a Windows walkthrough remain outstanding.

Frame focus, fit-to-contents, and lower-right resize controls are implemented. Fit retains member positions and refuses unavailable members; resize also supports arrow keys. Collapse, frame selection arrangement, and Windows review remain outstanding.

Frame collapse is local session state. Nested cards and frames hide beneath the outermost collapsed ancestor; external navigation projects to the header and coincident projected links show counts. Resource focus reopens ancestors. Ancestor selection and session round-trip are tested; Windows review and complete wire behavior remain outstanding.

Selected card dragging now moves all selected cards from their original positions and recalculates frame membership on drop; pointer cancellation restores prior positions. Pure translation has a test. Frame multi-selection and a Windows walkthrough remain outstanding.

Windows smoke (temporary vault): grouped Latest and Search, collapsed and moved the frame, expanded it, then dragged both selected cards. The visible cards moved together and board.json recorded their coordinates and frame memberships. Resize, projected external wires, keyboard-only operation, restart, and the complete Polebook walkthrough remain unverified.

Staged recovery foundation recognizes absent-before resource records, exclusively creates on Finish, and removes only matching staged bytes on Restore. Rust coverage exercises finish, restore, and external conflicts. The writer does not yet produce absent-before records; first-page entry, create-and-connect, board participation, and grouped history remain outstanding.

The internal staged writer now prepares one exclusive create before dependent patches and emits an absent-before journal record. An injected patch failure followed by reopen tests both Finish and Restore. This path is not exposed to users; grouped history, board writes, first-page entry, and create-and-connect remain outstanding.

Staged batch history is grouped: undo and redo create fresh recovery journals, block history changes while a replay is unresolved, and retain a completed recovered batch as one session history entry. Rust tests cover create plus patch, external conflict, recovery, and undo after reopening and finishing. UI create-and-connect, board participation, and first-page entry remain outstanding.

Staged write sets can now include board.json last, with absent-before support and fingerprint conflict checks. Tests cover existing/new board undo/redo, interrupted board writes, and external board races. The internal path is not yet exposed for create-and-connect; first-page manifest transactions remain outstanding.

Create-and-connect now routes a new page or overlay, its source patch, and board placement through the staged journal and grouped history. Picker drafts remain on conflict or partial recovery; history and recovery refresh the shared board. A Rust command test verifies the edit and undo; a Windows temporary-vault smoke created a page from a bound port and undid it. Blank-drop position, overlay creation, restart, and keyboard-only flows remain unverified. First-page manifest entry remains outstanding.

Resource creation now uses staged history. The first non-overlay page sets an empty manifest entry in the same recoverable operation, preserving unknown manifest fields; overlay creation leaves it alone. Rust tests cover undo/redo and interrupted manifest Finish/Restore after reopen. Empty-vault Windows confirmation remains outstanding.

Page-card row actions now expose duplicate, move, indent, outdent, and delete. Duplicate remaps copied local IDs and interaction sources, preserving referenced component IDs and unknown fields; deletion accounts for sourcePath. Pure tests cover duplication and invalid trees. Row drag/drop, complete keyboard tree navigation, and Windows UI review remain outstanding.

Page rows now expose tree semantics, arrow navigation, Enter actions, and Ctrl+D. Windows inspection exposed a stale-session error after undo removed a selected page; session reads now filter missing resource references without rewriting the file, and history/watch updates reconcile live tabs. Full Windows keyboard-only review remains outstanding.

Collection row authoring now supports source model/label, ordering, page-state filter, item-template naming and root additions, and adding loading/empty states while preserving supported extension data. Conflict review retains the editor draft; backend diagnostics validate source and template IDs. Component-instance state bindings, other expanded previews, and complete Windows verification remain outstanding.

Expanded collection cards now show the named item-template outline and allow opening its editor. Other expanded card previews and the full Windows walkthrough remain outstanding.

Board command search indexes collection item-template outlines and expands their owning page rows before focusing the matching preview.

Nested collections can be edited inside a parent collection draft. Applying a nested draft changes only the parent draft until the owning page is saved.

Page component-instance row actions can focus their referenced component definition on the board; missing or invalid references report an error. Variant selection, occurrence overrides, and back-to-source navigation remain outstanding.

Page component instances can select a declared string or named-record variant, or reset to Base, through a fingerprint-checked edit that preserves other occurrence fields. Missing selected variants remain visible. Variant inheritance, definition editing, occurrence overrides, and complete runtime review remain outstanding.

Page component instances can edit one declared prop override at a time as JSON, see the component default, and reset that prop while preserving other fields. Existing diagnostics report contract mismatches. Variant-derived inherited values, action overrides, and component state bindings remain outstanding.

Declared component slots can be edited or reset on a page occurrence as JSON, preserving other occurrence fields. The editor displays base defaults; variant inheritance and action bindings are not yet resolved.

New component variants use stable IDs and empty edit lists; renaming a legacy string preserves its ID. Deleting a variant checks indexed composition occurrences, asks for Base or another variant when used, and stages replacement patches with the definition. Variant edit authoring and inheritance remain outstanding; variants with edits cannot yet be duplicated safely.

Component Base outline editing reads and writes the established `children` or legacy `composition` field. Invalid existing outlines are not overwritten by structural edits. Variant-specific inheritance and inline board editing remain outstanding.

Component variant outlines resolve ordered label/prop updates, hide operations, inserted text rows, and per-row action overrides over the current Base. Action edits can set a page route or explicitly remove an inherited action. The component inspector can add or reset these edits and shows unresolved edit counts; unknown edits are retained. Instance preview, arbitrary inserted row types, occurrence override resolution, backend variant diagnostics, and Windows review remain outstanding.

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

The resource inspector and right-click menu can permanently delete an editable vault resource after confirming inbound reference impact. Backend deletion rechecks its fingerprint and containment, removes collection members while preserving siblings/extensions, and blocks deleting the manifest entry page; dangling references remain diagnosable. Stale/read-only resources are not deletable through this path, and deletion is not undoable yet.

The active left component rail now hosts board layer visibility toggles (navigation, conditions, components, assets) and a Settings disclosure for entry-page and vault selection.

Composition element creation now includes h1–h6, text, image, and SVG types. Image and SVG elements require a typed reference to an indexed asset; the selector distinguishes SVG assets and supported image formats. Both page and component outlines can add elements at their root, and collection templates can add image/SVG references.

Creating a page, overlay, or component from the blank-canvas context menu saves its card centered at the clicked board coordinate without changing the active scope, selection, or camera. Other creation entry points retain their existing focus behavior.

Component lists and insertion pickers show each named variant as a distinct choice. Adding one writes its base component reference and `variantId` onto the instance, including nested components, board elements, and collection item templates.

The overview canvas menu offers Auto Arrange with a fitted preview. Navigation drives placement, frames retain membership, and a bounded score favors clear cards before wire crossings. Apply writes a single undoable board edit. The sample layout and Rust history tests cover placement and persistence; a Windows interaction walkthrough remains outstanding.

Atlas Settings exposes page detail, minimap, and connection visibility. The choices persist in the per-vault local session and stay synchronized with board controls.
Current shell scope (2026-12-04): Atlas (`canvas`) and Markdown (`documents`) are the only registered workspaces. The interface is fixed dark; legacy settings and backups may contain `appearance`, which the current settings model ignores and drops on write. Legacy feature modules and data remain intact for compatibility and shared rendering.

# Typeset PDF reader and shared settings

Typeset opens PDF files in a read-only embedded browser viewer. The Rust command validates the PDF extension and signature, caps files at 30 MB, and returns a base64 PDF data URI. A strict `frame-src data:` CSP entry allows this reader without widening general resource access. Atlas and Typeset top-bar gears navigate to the shared, non-tab Settings destination. Typeset typography preferences are shared between the document view and Settings page via `src/app/typesetPreferences.svelte.ts`.

Settings is a persistent 224px navigation rail and one centered scroll column. Typeset reading and editing are distinct modes in the same view; editing uses the existing document controller and save command without a third-party editor dependency.

Settings now labels shared scale and Atlas display controls separately from Typeset reading typography. Font catalog scans system font directories and stores imported font files in Graphite app data, served through a scoped asset protocol. Collapsible shortcut groups list fixed bindings alongside configurable actions; transient status messages use Toast.

GPUI audit tooling is available at `scripts/windows/gpui-audit.ps1`. Windows client capture and coordinate navigation were exercised against a running Graphite instance. The current accessibility inspection returned no descendants.

Atlas GPUI board review adjusted card density, source-row wire anchors, and empty-inspector behavior. Further review recommendations remain pending, including direct composition authoring, connection creation, routing, and toolbar changes.


## GPUI audit fixes

The current GPUI Typeset workspace is read-only after concurrent changes. It restores existing recovery drafts, reloads fingerprint and encoding metadata, prepares Markdown on a worker, and displays PDF pages. Atlas polls vault changes, prevents overlapping opens, and reports board drag failures. The text input limits undo history by bytes. Interactive Windows verification and release performance measurements remain outstanding.

Atlas now writes board changes on a background worker, virtualizes resource rows, and reuses unaffected direct wire geometry during drags. Connect adds an action to a unique unbound page row, Group stages a board transaction, and the minimap displays and recenters the viewport. Parallel edits to Typeset were present during this work, so the final shared checkout needs integrated desktop verification.


## Native GPUI Feature Parity Completed (2026-12-09)

- Completed Milestones 1–4 in `src-gpui/` (Shell/OLED Incarnadine Theme/Aux Windows, Settings full parity, Typeset read-only full parity, Atlas full parity).
- Verification baseline after final edits: `--bin graphite` 30/30 passed, `--tests` (`cli_compat`, `data_compat`, `workflow_parity`) 3/3 passed, `cargo clippy --all-targets` 0 errors, `cargo fmt --check` clean. Desktop interactive smoke testing on the running Windows GUI remains unverified by automated tests.

## GPUI-only host (2026-12-10)

- User requested complete removal of the Svelte app and making GPUI the only desktop host.
- `src/`, `src-tauri/`, Vite/Svelte configuration, npm package manifests, and frontend-only graph benchmark are removed. Windows/Fedora workflows and packaging now build GPUI and the CLI directly.
- `src-gpui/` remains the native host; `crates/graphite-core/` remains shared with `cli/`. Vault files, `.graphite/` state, shared storage, and CLI formats are preserved.
- The old Svelte-only screens (including Template Studio) are not present in the current GPUI app. Template domain/storage APIs remain in graphite-core.
- This rollout still needs current Rust verification and an interactive Windows smoke pass. Preserve unrelated uncommitted Atlas, Typeset, and sample-vault edits present before the host migration.
