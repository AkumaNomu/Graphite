# Graphite

A lightweight, local-first personal desktop workspace application built with Rust, Tauri 2, and Svelte 5. Windows is the verified platform; Fedora support is in progress and requires native verification.

> **Current status:** Atlas is the default workspace and opens user-selected filesystem-first blueprint vaults. The engine derives its graph from ordinary project files and stores rebuildable editor state under `.graphite/`; see [Blueprint Vault v1](docs/blueprint-vault.md) for the contract and remaining gaps.

The app exposes two workspaces: **Atlas** and **Typeset**. The interface uses a fixed dark appearance.

Choose **Typeset** in the title bar to read individual Markdown, text, and PDF files without a vault. Markdown documents render with Graphite chart presets. Use the shared title-bar settings page to adjust Typeset typography. Use the title-bar **…** menu to open files or launch a document in an external editor. [example.mdx](examples/example.mdx) demonstrates tables, KaTeX, code highlighting, Mermaid, and preset-based charts.

## Technology Stack

- **Desktop runtime:** Tauri 2 (Windows WebView2)
- **Backend:** Rust (edition 2024) + bundled SQLite (`rusqlite`) + Tokio named pipes
- **Frontend:** Svelte 5 (runes) + TypeScript + Vite
- **Styling:** Native CSS with semantic design tokens (`src/styles/tokens.css`) and opt-in Tailwind utilities for Atlas controls.
- **CLI:** Standalone Rust binary (`cli/graphite-cli.exe` with `clap`)
- **Package manager:** `pnpm`

## Windows Prerequisites

- Windows 10 or Windows 11 (x64)
- Microsoft Edge WebView2 Runtime
- Visual Studio 2022 Build Tools with **Desktop development with C++** (`MSVC v143` + Windows SDK)
- Rust toolchain (`rustc`, `cargo`, `rustfmt`, `clippy`)
- Node.js (22.18+ / 24+ recommended for built-in TypeScript unit test execution)
- `pnpm`

## Fedora prerequisites

Install Rust, Node.js (22.18+ or 24+), and pnpm, then install the native Tauri dependencies:

```sh
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config openssl-devel gtk3-devel webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel patchelf xdg-utils
pnpm install
pnpm verify
pnpm tauri dev
```

Fedora CI passes automated checks, builds a debug RPM, and starts the desktop app under Xvfb to exercise CLI status and diagnostics. Interactive desktop behavior remains unverified. Linux file and URL opening uses `xdg-open`; the terminal action requires `gnome-terminal`. The CLI bridge and single-instance handoff use a Unix socket in `XDG_RUNTIME_DIR`; this variable must be set. Offline `graphite-cli validate` remains available.

## Installation & Verification

```powershell
pnpm install
pnpm verify
```

## Development & Release Commands

- `pnpm tauri dev` — Launch the desktop application in development mode with Vite HMR.
- `pnpm build` — Build production Vite frontend assets under `dist/`.
- `pnpm tauri build` — Build `src-tauri/target/release/graphite.exe` and Windows installers (MSI/NSIS).
- `cargo build --release --manifest-path cli/Cargo.toml` — Build `cli/target/release/graphite-cli.exe`.
- `graphite-cli --json inspect-vault <root>` — Inventory resources, source locations, references, and diagnostics for agent-assisted blueprint work. See [CLI and Local Integrations](docs/cli-and-integrations.md).
- `graphite-cli preview-plan <root> <plan.json>` — Validate a proposed blueprint change and render a Markdown review for Typeset. See [the proposal schema and workflow](docs/cli-and-integrations.md#external-coding-agents-codex-claude-code-opencode-scripts).
- `cargo test --manifest-path src-gpui/Cargo.toml --locked` — Run GPUI unit and integration tests on Windows.
- `scripts/windows/package-gpui.ps1` — Stage PDFium (`chromium/7881`), build locked GPUI & CLI release binaries, and build NSIS installers (GPUI candidate + Tauri bridge rollback).
- `pnpm verify` — Run `svelte-check`, `tsc`, Prettier format check, Node TS unit tests (`src/**/*.test.ts`), `rustfmt --check`, `clippy --all-targets -- -D warnings`, and Rust unit/stress tests across both `src-tauri` and `cli`.

## Documentation

- [UI Direction and Atlas Scope](docs/ui-and-atlas.md) — Active brief for the shared canvas, Windows chrome, and Atlas feature set.
- [Architecture](docs/architecture.md) — Modular monolith layers, shell, feature registry, persistence, IPC, search, and backup design.
- [Decisions (ADRs)](docs/decisions.md) — Key architectural trade-offs across Phases 0–10.
- [Development Guide](docs/development.md) — Workflow, shortcuts, troubleshooting, and profiling steps.
- [Agent Inbox Spec](docs/agent-inbox.md) — Filesystem drop directory, `manifest.json` v1 schema, quarantine, and duplicate handling.
- [CLI & Local Integrations](docs/cli-and-integrations.md) — `graphite-cli` commands, exit codes, named-pipe JSON protocol, and external editor/agent examples.
- [Backup & Recovery](docs/backup-and-recovery.md) — Portable export bundles, safety snapshots, settings recovery, and log/cache maintenance.
- [Template Engine Guide](docs/template-engine.md) — Versioned template schema v1, context escaping, renderer registry, and how to add presets/output kinds.
- [Blueprint Vault v1](docs/blueprint-vault.md) — Filesystem-first manifest, resource envelope, typed references, sample vault, and editor-state boundary.
- [Performance Baseline](docs/performance-baseline.md) — Measured V0.1 release footprint vs Phase 0/1 baselines.
- [Changelog](CHANGELOG.md) — V0.1.0 release notes.

## Project Structure

```text
/
├── cli/                    # Standalone `graphite-cli` binary (Windows named-pipe client)
├── docs/                   # Architecture, ADRs, development, CLI, Agent Inbox, backup & baseline docs
├── src/
│   ├── app/                # Shell, navigation, registry, settings, palette, shortcuts, window service
│   ├── components/         # Shared UI primitives (Button, NavItem, LoadingState, ErrorState)
│   ├── features/           # Active workspaces: Atlas canvas and read-only Typeset documents; legacy modules remain unregistered
│   ├── lib/
│   │   ├── errors/         # Four-domain error classification (rendering, ipc, application, native_runtime)
│   │   ├── ipc/            # Centralized typed Tauri IPC client & command wrappers
│   │   └── renderer/       # Sanitized Markdown/KaTeX/Shiki/Mermaid/specialized document renderer
│   ├── styles/             # Semantic CSS tokens (light/dark/compact/motion) and global styles
│   ├── App.svelte          # Main desktop workspace shell + Command Palette
│   └── main.ts             # Code-split multi-window entrypoint (main, viewer_*, sticky_*)
├── src-tauri/
│   ├── capabilities/       # Least-privilege Tauri 2 capability definitions
│   ├── icons/              # Application icons for Windows bundling
│   └── src/
│       ├── commands/       # Thin Tauri #[tauri::command] adapters
│       ├── storage/        # Paths, atomic JSON settings, SQLite + per-feature migrations
│       ├── backup.rs       # Portable backup/export, restore, and cache/log maintenance
│       ├── diagnostics.rs  # Pure Rust runtime diagnostics
│       ├── documents.rs    # File I/O, CRLF/BOM, recent docs, recovery drafts, standalone viewers
│       ├── error.rs        # Structured AppError and serializable IpcError DTO
│       ├── inbox.rs        # Agent Inbox watcher, manifest v1 validator, quarantine & previews
│       ├── integrations.rs # Terminal, editor, and HTTP/HTTPS launcher validation
│       ├── local_ipc.rs    # Tokio Windows named-pipe server
│       ├── logging.rs      # Rotating file logger (`logs/graphite.log`) + stderr
│       ├── notes.rs        # Sticky note CRUD and window geometry
│       ├── projects.rs     # Projects, dirs, resources, tasks, activity, lazy file browser
│       ├── search.rs       # SQLite FTS5 indexing and safe prefix search
│       ├── state.rs        # Root AppState ownership
│       ├── window.rs       # Window ID/title validation and monitor placement clamping
│       ├── lib.rs          # Tauri builder, tray, global shortcut, single-instance handoff
│       └── main.rs         # Windows binary entrypoint
├── AGENTS.md               # Persistent instructions for coding agents
├── CHANGELOG.md            # V0.1.0 release notes
├── memory.md               # Persistent project context and verified baselines
├── prompts.md              # Record of key project prompts and phase specs
└── package.json
```
