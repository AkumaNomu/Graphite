# CLI & Local Integration Guide

Graphite provides a standalone local CLI binary (`graphite-cli.exe` from `cli/`) and a Windows per-user named pipe (`\\.\pipe\graphite-v01-<username>`) or Linux Unix socket (`$XDG_RUNTIME_DIR/graphite-v01.sock`) so local scripts, editors, terminals, and AI coding agents can integrate cleanly without plugins or network servers.

## CLI Subcommands

```text
graphite-cli [--json] [--no-launch] <command>
```

| Command                                                                     | Purpose                                                                        |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `graphite-cli open <path>`                                                  | Open a local Markdown/text file in the main workspace (`Documents` view).      |
| `graphite-cli view <path>`                                                  | Open a local file in a standalone Graphite viewer window.                      |
| `graphite-cli note create --text <text> [--title <title>] [--project <id>]` | Create a persistent sticky note and open its always-on-top window.             |
| `graphite-cli project list`                                                 | List registered Graphite projects (`id`, `name`, `status`).                    |
| `graphite-cli project open <id>`                                            | Focus Graphite and select a project in the `Projects` view.                    |
| `graphite-cli status [--launch]`                                            | Report whether Graphite is running and reachable over local IPC.               |
| `graphite-cli diagnostics`                                                  | Fetch runtime and persistence diagnostics from the running instance.           |
| `graphite-cli inspect-vault <root>`                                         | List blueprint resources, file locations, references, and diagnostics offline. |

## Flags & Exit Codes

- `--json`: Emits `{ "ok": true, "data": ... }` on stdout or `{ "ok": false, "code": "...", "message": "..." }` on stderr.
- `--no-launch`: Do not auto-launch `graphite.exe` if the named pipe is unavailable.
- Exit codes:
  - `0`: Success.
  - `1`: Runtime, validation, or local IPC error.
  - `2`: Invalid CLI arguments or missing required flags.

## Local IPC Protocol (Schema v1)

Requests and responses are single-line UTF-8 JSON frames (max 64 KiB per frame) over the per-user Windows named pipe or Linux socket:

```json
{
  "schema_version": 1,
  "request_id": "req-1",
  "command": { "action": "status" }
}
```

Supported `command.action` values: `status`, `diagnostics`, `open_document`, `view_document`, `note_create`, `project_list`, `project_open`.

## External App Integration Examples

### PowerShell

```powershell
# Open a document in Graphite
graphite-cli open .\docs\architecture.md
graphite-cli note create --title "Follow-up" --text "Check migration backup" --project proj-123
```

### Python

```python
import json
import subprocess

res = subprocess.run(
    ["graphite-cli", "--json", "project", "list"],
    capture_output=True,
    text=True,
    check=True,
)
projects = json.loads(res.stdout)["data"]
```

### External Coding Agents (Codex, Claude Code, OpenCode, scripts)

- Run `graphite-cli --json inspect-vault <root>` to get the manifest, each stable resource identity and vault-relative location, outgoing references, and diagnostics. Collection members and virtual tokens use a `#` suffix to identify their location within the source file.
- Before proposing a change, inspect the relevant source files and follow their existing typed references. Explain the desired behavior, the resource identities and files that would change, and how the user can verify the result. Identify decisions that affect the requested outcome before modifying the blueprint.
- Once the user asks to apply the blueprint change, preserve stable IDs and unrelated fields. Run the inventory command again and compare the touched resources, references, and diagnostics. Its exit status reports whether scanning succeeded. Read the diagnostics array to determine whether the vault contains issues.
- See the [vault contract](blueprint-vault.md), [manifest schema](../schemas/graphite-vault.schema.json), and [resource schema](../schemas/graphite-resource.schema.json) for authoring details.
- Run `graphite-cli view <path>` to open a standalone reference window next to your editor or terminal.
- Inside Graphite's **Projects** view, use **Open Terminal** (`cmd.exe` or Windows Terminal at `primaryDir`), **Open Editor** (uses `preferredEditorPath` in `settings.json` or falls back to system handler without shell interpolation), and **Open URL** (`http://` / `https://` resources only).

For a proposal that needs a walkthrough, write a Markdown document and open it with `graphite-cli view <path>`. Use a short flow diagram when it clarifies the behavior. Include existing resource identities and paths, proposed additions and edits, unresolved decisions, and checks. Each change should be traceable to a resource or a proposed new identity the user can review in Typeset before the blueprint is edited.
