# GPUI Desktop Host

GPUI is the only desktop host. The former Svelte/Vite and Tauri app has been removed, so parity with a second UI is no longer an active acceptance target.

## Code map

- `src-gpui/src/app/` — shell, actions, window lifecycle, auxiliary windows.
- `src-gpui/src/atlas/` — canvas, vault projection, inspectors, and board operations.
- `src-gpui/src/typeset/` — document rendering, editing, and PDF viewer.
- `src-gpui/src/settings/` — persisted preferences and shortcut controls.
- `src-gpui/src/platform/` — native OS integration and local IPC.
- `crates/graphite-core/` — shared storage, data validation, vault and document operations.

The GPUI revision is pinned to `zed-industries/zed` revision `9ad6cc90cd3f943561d02b7221e1ccd1321a97a6`. Windows PDF support stages the `chromium/7881` PDFium runtime with `scripts/windows/fetch-pdfium.ps1`.

## Automated checks

Windows CI runs GPUI format, tests, strict Clippy and release build, plus shared-core and CLI tests. Core compatibility tests are the authority for existing vault, settings, and document formats. Fedora CI builds and starts GPUI under Xvfb to check CLI IPC, but does not replace interactive review.

## Manual review still needed

- Walk Atlas open/edit/save/reopen and Typeset open/edit/save/conflict flows in the running Windows app.
- Check 100%, 125%, and 150% DPI at 1200×760 and 680×440.
- Exercise window controls, file dialogs, file associations, drag-and-drop, keyboard-only access, and PDF viewing.
- Compare release frame time and working set on the Polebook sample and a 2,000-resource vault using the fixed procedure in [Performance Audit](performance-audit.md).
