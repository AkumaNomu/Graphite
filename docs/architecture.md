# Architecture

Graffiti (formerly Graphite) is a native Rust desktop app. GPUI is the only app host; the CLI and desktop app share `graphite-core`. The repository has no Svelte, JavaScript, Tauri, or WebView app layer.

## Dependency direction

```text
src-gpui/ ─┐
           ├──> crates/graphite-core/
cli/ ──────┘
```

- `src-gpui/src/` owns the native shell and presentation: `app/`, `atlas/`, `typeset/`, `settings/`, `platform/`, and `ui/`.
- `crates/graphite-core/src/` owns host-independent domain types, validation, storage, vault indexing/editing, document operations, and shared contracts.
- `cli/src/` adapts command-line inputs and output to `graphite-core`; it does not reimplement vault parsing.
- `examples/` contains ordinary source files used as sample vaults and documents. Runtime view/session state belongs in each vault's `.graphite/` directory.

UI code may depend on core domain operations. Core must not depend on GPUI, CLI, or operating-system window types. Platform-specific windowing, tray, hotkey, IPC, file launch, and directory resolution stay under `src-gpui/src/platform/`.

## Main workflows

### Trace (formerly Atlas)

Trace opens a user-selected blueprint vault and projects its resources onto a canvas. Vault files are authoritative; `.graphite/` stores rebuildable layout and session state. The GPUI host caches the graph projection and base board scene, reuses them across viewport changes, and applies transient geometry during drags. Source edits flow through fingerprint-checked core operations that preserve unknown fields, reject stale writes, and support recovery/undo where implemented.

### Ink (formerly Typeset)

Ink opens Markdown/MDX, text, and PDF documents independently of Trace. Document acquisition, encoding preservation, safe parsing, fingerprints, writes, and conflict checks live in `graphite-core`; `src-gpui/src/typeset/` handles native rendering and interaction. Opening a document from the CLI or the OS routes through the GPUI host.

### Agent and CLI integration

`graphite-cli inspect-vault` returns a bounded inventory with stable resource identities, source paths, references, and diagnostics. `preview-plan` validates a proposed plan and renders a reviewable Markdown document. The same vault should be inspected again before applying a plan if source files changed. External plans and Markdown are untrusted data.

## Persistence and compatibility

- Vault files remain the source of truth. Never silently replace malformed or unknown fields.
- Editor layout and session state are rebuildable and stored under `.graphite/`.
- Application settings and recovery state live under platform-resolved Graphite data/config directories.
- Keep shared schemas and compatibility logic in `graphite-core`; both GPUI and CLI should use those contracts.
- Existing vaults, CLI plan formats, and document encodings remain supported independently of the UI host.

## Adding functionality

1. Put deterministic validation and domain transformations in `crates/graphite-core/`, with focused Rust tests.
2. Add a UI in the relevant `src-gpui/src/<area>/` module and reuse `src-gpui/src/ui/` controls, theme, and icon helpers.
3. Add CLI access only when a workflow benefits from non-interactive use; route it through the core API.
4. Update the relevant data-contract or user-workflow docs. Keep `README.md` and this document as the short entry point for code agents.

## Verification

Run the locked GPUI format, tests, and Clippy; test `graphite-core` and `cli` when their behavior or shared contracts change. Windows builds are authoritative for the primary desktop target. Fedora CI checks native Linux compilation and CLI IPC startup; interactive Linux behavior still requires a desktop walkthrough.
