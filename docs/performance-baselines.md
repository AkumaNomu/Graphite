# Blueprint Vault Performance Baseline

Date: 2026-11-27  
Build: Rust release profile (`opt-level = 3`, LTO enabled)  
Host: Windows 11 Pro 10.0.26200, AMD Ryzen 7 5700X (8 cores / 16 logical CPUs), 16 GiB visible RAM.

Run the opt-in backend benchmark with:

```powershell
cargo test --release --manifest-path src-tauri/Cargo.toml vault::tests::release_vault_baseline -- --ignored --nocapture
```

The fixture contains a linked chain of page resources, each with one route, one default state, and an empty composition. `open_index` includes vault discovery and the initial snapshot. `snapshot_json_bytes` and `snapshot_serialize` measure the actual Rust `VaultSnapshot` command-result DTO using `serde_json` (20 serialization samples per run). They do not include Tauri/WebView transport framing, frontend decode, or a round trip. `lookup_1000` measures 1,000 Rust resource lookups. `save` patches one page and measures single-file reindex/reconciliation plus graph-wide diagnostics. `incremental_update` creates one page externally and measures the watcher batch through reindexing and diagnostics. Three consecutive release runs were collected per size on this host. Cells show median (minimum–maximum); this small sample is a baseline, not a statistical performance guarantee.

| Resources |    Open/index median (range) |          Snapshot JSON size (range) |     Serialize median (range) | 1,000 lookup median (range) |       Save median (range) |    Watcher median (range) | Rust working set median (range) |
| --------: | ---------------------------: | ----------------------------------: | ---------------------------: | --------------------------: | ------------------------: | ------------------------: | ------------------------------: |
|        10 |       6.54 ms (5.86–6.80 ms) |             5,975 B (5,975–5,975 B) | 0.0066 ms (0.0066–0.0066 ms) |   0.851 ms (0.839–0.894 ms) |    3.44 ms (2.97–8.43 ms) |    1.15 ms (1.09–1.17 ms) |        5.29 MiB (5.27–5.30 MiB) |
|       300 |    72.75 ms (70.59–79.14 ms) |       176,428 B (176,428–176,428 B) |    0.181 ms (0.177–0.187 ms) |   0.848 ms (0.843–0.853 ms) |   7.96 ms (4.92–28.97 ms) |    2.76 ms (2.65–2.76 ms) |        7.59 MiB (7.41–7.71 MiB) |
|     2,000 | 675.07 ms (673.04–678.14 ms) | 1,181,730 B (1,181,730–1,181,730 B) |    1.883 ms (1.660–1.915 ms) |   0.863 ms (0.829–0.867 ms) | 19.86 ms (19.51–21.05 ms) | 13.88 ms (13.81–14.83 ms) |     17.98 MiB (17.88–17.99 MiB) |

Single-file mutations and ordinary watcher updates use path-level reconciliation rather than a full rescan. On Windows, watcher-relative paths now normalize separators before hidden-path filtering, and existing-directory events are discarded when file events carry the actual change. Deleted directory paths remain a full-reconciliation trigger. The latest 2,000-resource watcher median is 13.88 ms (13.81–14.83 ms), down from the prior 661.87 ms sample, which included a full rescan caused by Windows directory and temporary-file events. The latest save median is 19.86 ms. Initial open/index remains about 675 ms and recomputes graph-wide diagnostics; profile this path before adding more elaborate caches or spatial indexes. Command-result serialization takes a 1.883 ms median for the 2,000-resource snapshot, but bridge framing, transport latency, and frontend decoding remain unmeasured.

## Windows release desktop smoke (2026-11-27)

Build: `pnpm tauri build` (optimized Tauri release executable). One-run timings were collected through the Windows UI and process snapshots on the same host. Cold launch was measured from `sky.launch_app` request until the interactive vault chooser was captured. Vault open was measured from choosing the folder until the loading status disappeared from the accessibility document; it includes Rust discovery/indexing, IPC, layout/session restore, graph projection, and Svelte render. These are end-to-end wall-clock observations, not isolated render or IPC timings.

| Scenario                                      | Wall time | Graphite working set / private | WebView2 process group working set / private |
| --------------------------------------------- | --------: | -----------------------------: | -------------------------------------------: |
| Cold release launch to interactive chooser    |    ~6.4 s |               32.28 / 6.51 MiB |                          349.28 / 168.61 MiB |
| Open generated 2,000-page vault to settled UI |    ~7.3 s |              85.09 / 28.19 MiB |                          386.18 / 202.11 MiB |

The generated vault used one JSON page file per resource and a typed navigation chain. While open, the UI displayed 2,000 resources, mounted four graph-node buttons and seven graph edges for the current viewport, and exposed 23 resource-list rows (including overscan). Process memory is a single sample and includes six WebView2 processes; it is not a controlled average. The open measurement is an end-to-end upper bound and cannot isolate canvas render duration. In the debug build, ArrowDown moved selection and keyboard focus to the next resource row.

## Frontend graph-core baseline

Run the repeatable pure-logic benchmark with `node scripts/benchmark-blueprint-graph.mjs` (Node v24.21.0 on the same host). It synthesizes page snapshots with one typed navigation reference per page, warms each size once, and records five runs. `project_ms` measures `projectBlueprintGraph`; `cull_ms` measures viewport culling of the projected graph. `snapshot_json_bytes` is a modeled UTF-8 JSON snapshot size and not captured Tauri IPC bytes.

| Resources | Modeled snapshot JSON | Project median (range) |    Cull median (range) | Full graph nodes / edges | Mounted nodes / edges |
| --------: | --------------------: | ---------------------: | ---------------------: | -----------------------: | --------------------: |
|        10 |               5,181 B | 0.022 ms (0.017–0.080) | 0.005 ms (0.004–0.010) |                   10 / 9 |                10 / 9 |
|       300 |             156,494 B | 0.398 ms (0.321–0.556) | 0.026 ms (0.017–0.098) |                300 / 299 |               10 / 12 |
|     2,000 |           1,049,597 B | 2.160 ms (1.843–2.641) | 0.113 ms (0.101–0.139) |            2,000 / 1,999 |               10 / 13 |

This latest run updates the prior five-run pure graph-core sample (2,000-resource medians: 2.160 ms projection and 0.113 ms culling). It isolates the existing graph projection and culling functions in Node; it does not measure the Svelte component, SVG paint, actual IPC transport/latency, or WebView frame time. The rendered 2,000-resource release viewport previously mounted four graph nodes/seven edges under its different window dimensions and transform. These counts are workload-specific, not a discrepancy in the graph source.

## Not measured yet

- Repeated desktop startup and process-memory samples, including the 10- and 300-resource desktop cases. Backend measurements above have three release runs per size.
- Actual Tauri/WebView IPC transport bytes and round-trip latency, SVG render/paint duration, and pointer-move traffic. The exact Rust command-result DTO size/serialization, graph projection/culling core, and modeled frontend snapshot are measured above.
- Frame-time distribution and large-graph pan/zoom responsiveness. The 2,000-resource release smoke confirms the vault opens and viewport culling limits mounted graph nodes; it is not a frame-rate profile.
- A complete manual keyboard-accessibility walkthrough. Keyboard operation was checked for graph-node accessibility-tree exposure and resource-list arrow navigation; the 36-resource sample screenshots at 70%, 100%, and 110% remain qualitative visual checks.

The backend benchmark emits the Rust test process working set; it is separate from the desktop process group measurements above. The picker-driven edit/replace/conflict/reopen workflow and clean-copy graph rebuild were exercised in the live app. Captures are in [`docs/screenshots/`](screenshots/) at 70%, 100%, and 110% zoom. Full desktop profiling, repeated desktop samples, and a full keyboard-accessibility walkthrough remain outstanding.
