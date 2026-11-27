# AGENTS.md — Coding Agent Instructions

These instructions apply persistently to all future work in the Graphite repository.

## Core Working Rules

For canvas, shell, or Atlas work, read [UI Direction and Atlas Scope](docs/ui-and-atlas.md) before editing.

1. **Understand before editing:** Read `README.md`, `docs/architecture.md`, `docs/decisions.md`, `memory.md`, and the relevant source files before modifying code.
2. **Small, focused changes:** Keep diffs scoped to the requested task. Do not refactor unrelated code or reformat untouched files unnecessarily.
3. **No unrequested features:** Implement only what is asked. Do not speculatively add plugins, databases, UI chrome, or abstractions without a demonstrated need.
4. **Justify dependencies:** Do not introduce new Rust crates or npm packages unless strictly necessary and explicitly justified. Never add SvelteKit, Tailwind, Electron, React, or external UI kits.

## Architectural & Code Conventions

- **Rust/Tauri boundary:** Keep business logic out of `src-tauri/src/commands/` and independent of `tauri` types wherever practical. Keep command handlers thin and validate all inputs at the Rust boundary.
- **State ownership:** Add backend domain state to `AppState` (`src-tauri/src/state.rs`). Keep frontend state scoped to shell (`src/app/shell.svelte.ts`), navigation (`src/app/navigation.svelte.ts`), or individual features (`src/features/<id>/`). Avoid global mutable state or a monolithic store.
- **Error handling:** Use `AppError` (`Application` vs `Infrastructure`) and `IpcError` across IPC. On the frontend, classify errors with `src/lib/errors/appError.ts` (`rendering`, `ipc`, `application`, `native_runtime`) and isolate view render crashes via `<svelte:boundary>`. Never silently swallow errors, avoid `.unwrap()`/`.expect()` in runtime command paths, and never log or return sensitive document contents.
- **Frontend IPC & window ops:** Never call `@tauri-apps/api` directly inside Svelte components, features, or app controllers. Route IPC through `src/lib/ipc/client.ts` and window operations through `src/app/windowService.ts`.
- **Feature boundaries:** Organize features under `src/features/<id>/`, expose only a small public `index.ts` (`FeatureDefinition`), register via `src/app/registry.ts`, and never import internals of another feature.
- **Frontend style & Svelte 5:** Use Svelte 5 runes (`$state`, `$derived`, `$effect`), native CSS, and semantic tokens in `src/styles/tokens.css`. Keep logic out of `.svelte` view files and reuse `src/components/` primitives.
- **Testing split:** Keep pure logic testable in `*Core.ts` / `src/lib/` modules (tested with `node --test`) separate from `.svelte.ts` / `.svelte` files.
- **Security:** Maintain least privilege in `src-tauri/capabilities/` and keep a strict non-null CSP in `src-tauri/tauri.conf.json`. Treat external agent outputs and Markdown as untrusted input.

## Verification & Documentation

- After every meaningful change, run `pnpm verify` (or the applicable subset) and confirm all checks pass.
- Update `docs/architecture.md`, `docs/decisions.md`, `docs/development.md`, and `memory.md` whenever architectural boundaries, commands, dependencies, or verified baselines change.
- Explicitly report any unverified behavior, environment limitations, or unresolved issues instead of guessing.
