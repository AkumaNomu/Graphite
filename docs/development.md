# Development Guide

Graphite runs as a native GPUI application. There is no browser frontend, JavaScript build, or Tauri host.

## Run and verify

```powershell
cargo run --locked --manifest-path src-gpui/Cargo.toml
```

The app accepts file paths at launch. For core changes, use the focused crate tests. The standard Windows CI checks are:

```powershell
cargo fmt --manifest-path crates/graphite-core/Cargo.toml -- --check
cargo fmt --manifest-path cli/Cargo.toml -- --check
cargo fmt --manifest-path src-gpui/Cargo.toml -- --check
cargo test --manifest-path crates/graphite-core/Cargo.toml
cargo test --locked --manifest-path cli/Cargo.toml
cargo test --locked --manifest-path src-gpui/Cargo.toml
cargo clippy --manifest-path crates/graphite-core/Cargo.toml --all-targets
cargo clippy --locked --manifest-path cli/Cargo.toml --all-targets
cargo clippy --locked --manifest-path src-gpui/Cargo.toml --all-targets
```

For the native app workflow, open a sample vault, exercise Atlas navigation/edit/save/reopen, then open and edit a Markdown document in Typeset. Core tests do not exercise native dialogs, drag-and-drop, window controls, or visual rendering; report those separately when they have not been checked.

## Repository map

- `src-gpui/src/app/` — application shell, workspace routing, actions, and auxiliary windows.
- `src-gpui/src/atlas/` — vault-backed canvas, resource projection, inspector, board interactions.
- `src-gpui/src/typeset/` — document reader/editor and rich block rendering.
- `src-gpui/src/settings/` — app and workspace preferences.
- `src-gpui/src/platform/` — OS paths, windows, IPC, tray, hotkeys, and external launches.
- `src-gpui/src/ui/` — shared theme, controls, icon and text-input primitives.
- `crates/graphite-core/` — shared domain operations and persistence.
- `cli/` — vault inspection, diagnostics, and change-plan review.

## Windows packaging

Run `scripts/windows/package-gpui.ps1`. It stages PDFium when missing, builds the locked GPUI and CLI release binaries, and builds the NSIS installer when `makensis` is available. The installer uses `packaging/windows/graphite.nsi` and places artifacts under `dist-windows/`.

For release profiling, use `cargo run --release --locked --manifest-path src-gpui/Cargo.toml`. Keep the window size, DPI, vault, and interaction sequence fixed when comparing builds. See [Performance Audit](performance-audit.md) for remaining measurement targets.

## Fedora development

Install the native Linux dependencies listed in [README](../README.md), then use the same Rust checks. Fedora CI builds GPUI and CLI and starts the app under Xvfb to exercise CLI IPC. This does not verify interactive desktop behavior.

## Atlas and agent workflows

The CLI shares the same vault scanner as Atlas:

```sh
graphite-cli --json inspect-vault examples/blueprint-vault
graphite-cli preview-plan examples/blueprint-vault <plan.json>
```

For focused discovery, pass `--resource component:bottom-navigation` to `inspect-vault`. Confirm that incoming references include `page:landing`. Review plans in Typeset, and inspect the vault again before applying a plan if its source files changed. See [CLI and Local Integrations](cli-and-integrations.md).

Atlas stores user-authored source in ordinary files. `.graphite/` contains rebuildable layout/session state and is excluded from example-vault inventory. Do not commit user runtime state as source content.

## Performance

Run the opt-in release benchmarks described in [Performance Baselines](performance-baselines.md) before comparing vault indexing changes. Current desktop frame-time and working-set targets are tracked in [Performance Audit](performance-audit.md). Synthetic core timings do not represent full-app interaction latency.
