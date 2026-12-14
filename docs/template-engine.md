# Template Engine

The versioned template model, validation, and portable JSON persistence remain in `crates/graphite-core/src/templates.rs`. Existing template data and migrations are retained by the native host.

The former Svelte Template Studio and JavaScript renderer were removed with the retired app. The current GPUI shell does not provide a Templates workspace or template output preview. Do not add UI functionality by following old `src/lib/` or `src-tauri/` paths.

When changing the Rust template contract, inspect the types, validation and persistence APIs in `graphite-core/src/templates.rs`; add focused Rust tests there. Keep template files bounded, preserve corrupted files for recovery, validate IDs and revisions, and do not execute authored template scripts.
