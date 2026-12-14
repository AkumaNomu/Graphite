# Graffiti

Graffiti (formerly Graphite) is a local-first desktop workspace for filesystem-first blueprint vaults and document editing. The desktop app is native Rust with GPUI. Trace (formerly Atlas) projects ordinary vault files onto a canvas; Ink (formerly Typeset) reads and edits Markdown, text, and PDF documents. The CLI uses the same core library for vault inspection and proposed-change previews.

## Architecture

- `src-gpui/` — native GPUI desktop host: app shell, Trace (`src/atlas/`), Ink (`src/typeset/`), Settings, platform integrations, and UI primitives.
- `crates/graphite-core/` — host-independent domain logic, persistence, vault indexing, document operations, and shared data contracts.
- `cli/` — `graphite-cli`, including vault inventory and preview-plan commands.
- `examples/` — sample vaults and documents.
- `docs/` — architecture, development, data contracts, and performance notes.

There is no Svelte, JavaScript, or Tauri application in the build. GPUI is the only desktop host.

## Prerequisites

- Rust toolchain in `src-gpui/rust-toolchain.toml`, with `rustfmt` and `clippy`
- Windows: Visual Studio 2022 Build Tools with the Desktop development with C++ workload and Windows SDK
- Fedora: native GTK3, X11/Wayland, OpenSSL, and PDFium runtime dependencies
- NSIS (`makensis`) to build the Windows installer

## Build and verify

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
cargo run --locked --manifest-path src-gpui/Cargo.toml
```

Run the app directly with `cargo run --locked --manifest-path src-gpui/Cargo.toml`. Pass file paths after the command to open documents at launch. `scripts/windows/package-gpui.ps1` stages PDFium and builds the GPUI app, CLI, and (when NSIS is installed) Windows installer.

## CLI

```sh
graphite-cli --json inspect-vault <root>
graphite-cli preview-plan <root> <plan.json>
```

The CLI uses the same vault scanner as Trace. See [CLI and Local Integrations](docs/cli-and-integrations.md) for the plan schema and agent workflow.

## Product scope

Trace opens user-selected blueprint vaults. Source files are authoritative; `.graphite/` contains rebuildable editor state. Ink opens individual Markdown, text, and PDF files. See [UI Direction and Trace Scope](docs/ui-and-atlas.md), [Architecture](docs/architecture.md), [Development](docs/development.md), and [Blueprint Vault v1](docs/blueprint-vault.md).

Ink opens in reading mode. Press **Ctrl+E** or click **Edit** to edit Markdown and MDX in place. Press **Ctrl+E** again or click **Done editing** to return to reading.
