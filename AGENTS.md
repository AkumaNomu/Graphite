# AGENTS.md — Coding Agent Instructions

These instructions apply persistently to work in the Graphite repository.

## Core rules

For canvas, shell, or Atlas work, read [UI Direction and Atlas Scope](docs/ui-and-atlas.md) before editing.

1. Read `README.md`, `docs/architecture.md`, `docs/decisions.md`, `memory.md`, and the relevant source before modifying code.
2. Keep changes scoped to the request. Preserve unrelated working-tree edits.
3. Implement only requested behavior; avoid speculative abstractions and dependencies.
4. Do not add a JavaScript UI stack or another desktop host. Graphite uses native Rust and GPUI.

## Architecture

- The only desktop host is `src-gpui/`. Shared, host-independent behavior belongs in `crates/graphite-core/`; CLI behavior belongs in `cli/`.
- Keep UI event handlers thin. Put reusable business logic in `graphite-core` where practical.
- Keep filesystem paths validated at domain boundaries. Preserve source files, unknown JSON fields, fingerprints, conflict detection, and atomic-write guarantees.
- Treat vault files and external agent plans as untrusted input. Never log or return sensitive document contents.
- Prefer existing Lucide-style GPUI icon helpers and shared controls. Keep layout and theme decisions in the shared GPUI UI/theme modules.

## Verification and docs

- After meaningful Rust changes, run the applicable locked `cargo fmt`, test, and Clippy commands for `src-gpui`, `crates/graphite-core`, and `cli`.
- Update `README.md`, `docs/architecture.md`, `docs/decisions.md`, `docs/development.md`, and `memory.md` when host boundaries, commands, dependencies, or verified baselines change.
- Report unverified desktop behavior and environment limitations explicitly.
