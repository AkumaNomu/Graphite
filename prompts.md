# Project Prompts & Phase Specifications

Record of key user specifications and architectural prompts guiding Graphite's development.

---

## Phase 0 — Project Initialization

### Goal

Establish a lightweight, maintainable, local-first desktop workspace foundation for Windows using Rust, Tauri 2, Svelte 5, TypeScript, Vite, `pnpm`, and native CSS.

### Planned Future Scope (Informs Architecture Only)

- Project organization and management.
- Markdown document viewing and editing.
- Receiving and displaying outputs and artifacts from external AI agents.
- Standalone document viewer windows.
- Minimal, persistent, optionally always-on-top sticky notes.
- Integrations with external tools, local applications, and services.

### Non-Negotiable Constraints

- No SvelteKit, Electron, React, Tailwind, external UI frameworks, or unnecessary dependencies.
- Thin Tauri IPC handlers; Rust logic decoupled from Tauri where practical.
- Structured, serializable errors (`Application` vs `Infrastructure`) and consistent terminal/DevTools logging without sensitive data or telemetry.
- Centralized typed frontend IPC client; no raw `invoke` calls in UI components.
- Least-privilege Tauri 2 capabilities and strict CSP.
- Minimal neutral shell using semantic CSS tokens, system fonts, and native Windows window decorations.
- Release-build baseline measurement (honestly documenting unmeasurable metrics rather than inventing values).
- Maintain `AGENTS.md`, `memory.md`, and `prompts.md` across sessions.

---

## Phase 1 — Application Shell and Feature Architecture

### Goal

Build upon Phase 0 to establish a minimal, scalable application shell, static typed feature registry, internal navigation, centralized main-window interface, shared UI primitives, and per-view error isolation—demonstrated via independent **Home** and **Diagnostics** features.

### Constraints

- No additional dependencies without justification.
- No database, Markdown renderer, project management, sticky notes, agent integration, HTTP server, generic plugin framework, DI framework, or final visual design.
- Keep native window operations on the Rust side of the Tauri boundary; do not create additional WebView windows yet.
- Maintain clear distinctions between `rendering`, `ipc`, `application`, and `native_runtime` errors, plus dev-only diagnostic helpers without external telemetry.

---

## V0.1 Roadmap Execution (Phases 2–10)

User instructed to execute `workspace-v0.1-roadmap.txt` Phases 2 through 10 sequentially (one phase at a time, verifying each phase completely before continuing, without waiting for per-phase prompts) until V0.1 release acceptance criteria are met, without publishing, deploying, signing, or distributing externally.

---

## V0.1 Completion Summary

All roadmap Phases 0 through 10 (`workspace-v0.1-roadmap.txt`) were implemented and verified sequentially in accordance with `AGENTS.md`: modular monolith feature separation, SQLite WAL + atomic JSON persistence, sanitized extensible Markdown rendering, tabbed CodeMirror 6 editing + standalone viewers, non-invasive Projects, sticky notes + tray, Agent Inbox watcher, `graphite-cli` + Windows named-pipe IPC, FTS5 search + Command Palette + layout/shortcut customization, and portable backup/restore + rotating logs + release packaging.
