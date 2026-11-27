---
title: "Local IPC Reference"
version: 2
tags: [ipc, rust, tauri]
deprecated: false
---

# Local IPC Reference

> [!NOTE]
> All commands validate inputs at the Rust boundary.

## Endpoints

| Command                   | Direction        | Payload         |
| ------------------------- | ---------------- | --------------- |
| `get_runtime_diagnostics` | Frontend -> Rust | None            |
| `update_settings`         | Frontend -> Rust | `SettingsPatch` |

---

See [architecture](../../docs/architecture.md) and [Endpoints](#endpoints).
