# Graphite performance audit

Current scope: the native GPUI desktop app, shared Rust core, CLI, and their build workflows. Svelte/WebView measurements in the historical baseline files describe a retired host and are not current GPUI measurements.

## Recent changes

- Vault indexing now assigns each file's fingerprint as it inserts resources, including collection members and virtual tokens. One paired Windows release run at 2,000 resources measured 1,133 ms before and 411 ms after, with identical snapshot sizes. Repeat the paired run before treating the timings as a baseline.
- GPUI PDF raster workers convert pixels to a render-ready image once per cache entry. The view reuses that image across frames and queues an uncached page/zoom/rotation only once while rendering is pending. Five paired Windows runs against a synthetic 120-page PDF batched ten requests for the same three 840 px rasters. Median request-and-raster time was 92.8 ms for 30 rasters and 9.3 ms for three. Interactive frame time and image-heavy documents still need measurement.
- Windows PDFium smoke confirmed page navigation, rotated Fit Width, and search on one fixture. Zoomed pages scroll inside the view while the toolbar retains the window width.
- GPUI Typeset prepares Markdown on a worker with a generation check, reuses Mermaid raster output, and limits text-input undo snapshots by bytes. Atlas commits board changes on a worker, virtualizes the resource rail, reuses unaffected direct routes during drags, and avoids scene invalidation for selection-only changes.
- Ink literal edits in ordinary paragraphs, including emphasis and inline-link labels, now reparse only the affected paragraph and shift unaffected source maps and block ranges. Unsupported references, objects, and structural edits retain the full-document parser path. Input-to-paint latency at 100 KB and 1 MB remains unmeasured.
- Five-sample Windows optimized-test-profile synthetic parser run: 100,050 B, snapshot local p50 3,395 µs, in-place paragraph patch p50 150 µs, and full parse p50 8,926 µs; 1,000,086 B, snapshot local p50 40,663 µs, in-place paragraph patch p50 2,871 µs, and full parse p50 93,534 µs. The in-place path includes parsing the changed paragraph and shifting cached source ranges/maps, but excludes the full source mutation, GPUI layout/paint, and file writes. Input-to-paint p95 remains unmeasured.
- The rendered list shares the document cache through a UI-thread mutex. Edits mutate the cached document and maps in place, avoiding `Arc::make_mut` copying the full cache while a virtualized list retains its render handle.

## Remaining opportunities

| Priority | Path | Current concern | Measure or improve |
| --- | --- | --- | --- |
| High | [GPUI Typeset](../src-gpui/src/typeset/workspace.rs), [reader](../src-gpui/src/typeset/reader.rs) | Headings, structural edits, references, and object content still use the full-document parser. Expensive code, math, Mermaid, or PDF work can also affect first readable paint and tab switching. Existing worker and raster caches need coverage across long and image-heavy files. | Measure 100 KB and 1 MB input-to-paint p95 against the proposed 16.7 ms and 33 ms limits, plus time to first readable block, warm tab switch, and peak working set. Defer offscreen artifacts if traces show they dominate. |
| High | [Atlas canvas](../src-gpui/src/atlas/canvas_element.rs), [board geometry](../src-gpui/src/atlas/board.rs), [frames](../src-gpui/src/atlas/frames.rs) | Paint and drag previews still traverse board geometry; visible wire paths and frame bounds may be rebuilt for large boards. | Compare candidate/visible counts, path-build time, and p95 pan/zoom/drag frame time before adding spatial indexes. |
| Medium | [Atlas rail and inspector](../src-gpui/src/atlas/view.rs), [palette](../src-gpui/src/atlas/palette.rs) | Large filtered resource lists and open panels can rebuild during canvas updates. | Compare rail open/closed on a fixed gesture replay; virtualize rows and cache palette results by query and vault revision if measurements justify it. |
| Medium | [Shared text input](../src-gpui/src/ui/text_input.rs), [plain-text reader](../src-gpui/src/typeset/workspace.rs) | Long documents may pay full-text copy or layout costs during edit and render. | Measure input latency and memory on long Unicode files with undo and IME input. Keep immutable text shared and render visible lines if needed. |
| Low | [Startup](../src-gpui/src/main.rs), [Settings](../src-gpui/src/settings/view.rs) | Core initialization and font discovery precede some UI work. | Trace startup and first paint; defer font enumeration only if the trace identifies it as a meaningful delay. |
| Low | [Shared SQLite search](../crates/graphite-core/src/search.rs), [backup export](../crates/graphite-core/src/backup.rs) | Maintenance operations can hold index rows and serialized backups in memory together. | Measure lock duration and peak memory on large workspaces; stream atomic export only if budgets are exceeded. |
| Low | [CLI cold launch](../cli/src/main.rs), [GPUI local IPC](../src-gpui/src/platform/local_ipc.rs) | The client polls while waiting for app startup. | Measure cold launch and warm round trips; add readiness signaling only if startup traces show material delay. |
| Low | [Windows CI](../.github/workflows/windows-gpui.yml) | GPUI's pinned dependencies make cold Rust builds expensive. | Record dependency build, link, installer times, cache hit rate, and artifact size. |

## Measurement

Use the [GPUI parity procedure](gpui-parity.md) for five matching Windows release runs on the Polebook sample and a 2,000-resource vault. Record p50/p95 frame time for pan, zoom, and card drag, plus first document paint and working set. Keep window size, DPI, vault, and interaction sequence fixed.

The shared vault has a [release benchmark](../crates/graphite-core/src/vault.rs). Run it with `cargo test --release --manifest-path crates/graphite-core/Cargo.toml release_vault_baseline -- --ignored --nocapture` to measure indexing and save behavior independently of the UI.
