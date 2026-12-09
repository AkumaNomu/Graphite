# Graphite GPUI Parity & Cutover Checklist

- **Base commit:** `ec68f7c9828a85493f2bb2ec59d60b524efff4d1`
- **Reference capture:** 379 tracked and untracked files captured to isolated `reference-src`, with SHA-256 hashes recorded and `vite build` verified.
- **Pre-existing reference failures observed:**
  - `prettier --check .` failed on 7 files (`examples/polebook/board.json`, `examples/polebook/pages/*.collection.json`, `examples/polebook/resources/component/nav-bar.json`, `examples/polebook/resources/page/profile.json`, `src/features/canvas/BlueprintWorkspace.svelte`).
  - `pnpm test:unit` had 175/176 passing, 1 failing (`validateSafeSidecarPath` in `src/features/documents/authoringHelpers.test.ts:56`).
- **Pinned GPUI revision:** `zed-industries/zed` `9ad6cc90cd3f943561d02b7221e1ccd1321a97a6` (`rustc 1.100.0`).
- **Pinned PDFium release:** `chromium/7881` (`pdfium-win-x64.tgz`, SHA-256 `73cc0de638ac2095e7445bf56a38200a5b7c7ca0e9f4ba144598f2457377ac08`).

## Acceptance Gates Status

1. **Visual and input parity (100%, 125%, 150% DPI; 1200×760 & 680×440):**
   - Automated: Chrome/shell layout constants (34 px chrome, 248 px Atlas rail, 288 px inspector, 224 px Settings rail), `TextInput` UTF-8/UTF-16 IME round-trip tests pass.
   - Manual interactive desktop verification: Pending interactive Windows GUI walkthrough at 100%/125%/150% DPI.
2. **Atlas workflow and data:**
   - Automated: Polebook projection & grid arrangement, composition mutations, 3-way conflict merge, safe SVG rasterization, vault open without source rewrite, and create/undo/redo parity tests pass.
3. **Typeset workflow and data:**
   - Automated: `examples/example.mdx` parsing, RaTeX math, Merman Mermaid, Syntect code highlighting, safe expression plotter, link policy, pin-aware tab ordering, and 128 MiB PDF cache cap tests pass.
   - Interactive PDF rendering requires `pdfium.dll` staged via `scripts/windows/fetch-pdfium.ps1`.
4. **Performance (Polebook + 2,000-resource baseline):**
   - Pending 5-run release frame-time & working-set comparison against Tauri reference on the same Windows host.
5. **Upgrade and rollback:**
   - Automated: `data_compat` integration test verifies Tauri bridge import → GPUI edit → Tauri rollback round-trip on `ui-preferences.json`, `settings.json`, and `graphite.db`.
   - Installer/NSIS upgrade & rollback on a disposable Windows profile: Pending interactive NSIS run.

## Keyboard Shortcuts (GPUI)

The native host mirrors `src/app/shortcutsCore.ts` where the capability exists. Atlas canvas bindings require the `Atlas` key context and are suppressed whenever a `TextInput` owns the keyboard. Typeset bindings are global but their handlers ignore them unless Typeset is the active workspace, so they keep working while the reader, editor, or palette search field is focused.

| Area | Shortcut | Action |
| --- | --- | --- |
| General | `Ctrl+1` / `Ctrl+2` | Switch to Atlas / Typeset |
| General | `Alt+7` | Go to Settings |
| General | `Ctrl+K` / `Ctrl+P` | Open command palette |
| General | `Ctrl+O` | Open vault (Atlas) / document (Typeset) |
| General | `Ctrl+N` | New Typeset document |
| General | `Ctrl+S` | Save Atlas resource edit / Typeset tab |
| General | `Ctrl+Shift+Y` / `Ctrl+Shift+U` | Visible / full-page screenshot |
| General | `Ctrl+Q` | Quit |
| General | `Escape` | Close palette, inspector, or active overlay |
| Palette | `Up` / `Down` / `Enter` | Move highlight / confirm |
| Atlas | `V` / `H` | Select tool / pan tool |
| Atlas | `Ctrl+Z` / `Ctrl+Shift+Z` (`Ctrl+Y`) | Undo / redo |
| Atlas | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| Atlas | `Shift+1` / `Shift+2` | Fit to screen / center selection |
| Atlas | `Home` | Center on entry |
| Atlas | Arrow keys | Pan board |
| Typeset | `Ctrl+E` | Toggle reading and editing |
| Typeset | `Ctrl+Shift+O` | Toggle document outline |
| Typeset | `Ctrl+W` | Close active tab |
| Typeset | `Ctrl+Shift+T` | Reopen last closed tab |
| Typeset | `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| Atlas | `M` / `C` / `A` / `G` / `N` | Minimap / Connect / Insert / Group / Note |
| Shell | `F11` / `Ctrl+Shift+N` | Focus mode / New sticky note |

**GPUI Parity Status (2026-12-09):**
- **Milestone 1 (Shell, Theme, Shortcuts, Aux Windows):** Complete. OLED Incarnadine theme, custom Windows chrome, Sticky Notes, Quick Capture, Command Palette, and shortcuts wired.
- **Milestone 2 (Settings Workspace):** Complete. Live key-capture shortcut recording, conflict detection, reset actions, Reading typography preview, and SQLite roundtrip verified.
- **Milestone 3 (Typeset Workspace — Read-Only):** Complete. LaTeX delimiters, `workspace-viz` presets (`plot`, `mermaid`, `latex`, `diagram`, `algorithm`, `trace`), 12 algorithm visualizations, sidecar path containment, relative image/SVG loading, PDF viewer (zoom, rotate, search, outline), multi-tab + pin + rename + external reload banner verified.
- **Milestone 4 (Atlas Workspace):** Complete. 15 lenses, dedicated scopes (`Board`, `DesignSystem`, `Assets`, `Skills`, `Settings`), vault init preview, 3-way conflict review, staged batch recovery, frame collapse/cycle guard, align/distribute, composition tree & component extraction, inspector reverse references, and viewport culling verified.
