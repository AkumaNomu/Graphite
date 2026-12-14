# V0.1 Performance & Footprint Baseline

Historical record only: this baseline measured the retired Tauri/Svelte host. It is not a GPUI performance baseline.

Measured on Windows x64 (`rustc 1.100.0`, Tauri `2.12.7`, WebView2 `157.0.4341.46`) using optimized release artifacts built via `pnpm tauri build` and `cargo build --release --manifest-path cli/Cargo.toml`.

## Release Artifact Sizes

| Artifact                  | Phase 1 Baseline | V0.1 Release                 | Notes                                                                                      |
| ------------------------- | ---------------- | ---------------------------- | ------------------------------------------------------------------------------------------ |
| `graphite.exe`            | `4.12 MiB`       | `10.14 MiB` (`10,634,240 B`) | Includes bundled SQLite, Tokio IPC, file watcher, tray, global shortcuts, embedded `dist/` |
| `graphite-cli.exe`        | —                | `0.91 MiB` (`952,320 B`)     | Standalone Windows CLI (`clap` + `serde_json`)                                             |
| NSIS installer            | `1.34 MiB`       | `5.23 MiB` (`5,488,603 B`)   | Compressed Windows installer                                                               |
| MSI installer             | `1.98 MiB`       | `6.27 MiB` (`6,569,984 B`)   | Compressed Windows MSI                                                                     |
| Frontend `index` entry JS | —                | `59.65 kB` (`23.06 kB` gzip) | Heavy Markdown/KaTeX/Shiki/Mermaid/CodeMirror chunks stay lazy-loaded                      |
| Total `dist/` assets      | —                | `8.89 MiB` uncompressed      | Mostly KaTeX fonts + Shiki language grammars + Mermaid diagram chunks                      |

## Live Release Runtime Measurements (Idle ~4s Post-Launch)

- **Main process (`graphite.exe`):** `41.52 MiB` working set (`9.26 MiB` private), `0.203s` cumulative CPU, `513` handles (vs Phase 0 baseline: `41.46 MiB` working set, `8.36 MiB` private).
- **Direct WebView2 child process queried (`ParentProcessId = graphite.exe`):** `1` direct child process (`121.00 MiB` working set, `34.48 MiB` private, `0.703s` cumulative CPU). _(Note: WebView2 spawns nested renderer/GPU helper sub-processes under its browser child process; only direct children were summed in this check.)_
- **Startup timing (launch with DB migration + initial `VACUUM INTO` snapshot):**
  - Main window handle non-zero: `1,363 ms`
  - Local named-pipe IPC ready (`graphite-cli --no-launch --json status` -> `running: true`): `1,773 ms`
  - Named-pipe round-trip IPC (`status` and `diagnostics`) verified live against `graphite.exe` (`sqliteVersion: 3.54.1`, `appliedMigrationsCount: 6`, `foreignKeysEnabled: true`, `journalMode: wal`).

## In-Memory Scale Stress Verification (`backup::tests`)

- Bulk transaction inserting **200 projects**, **1,000 tasks**, and **300 sticky notes** + full SQLite FTS5 index rebuild (`> 1,500` indexed items) + ranked FTS5 search completed in Rust unit tests (`3.24s` across the entire 36-test suite).
