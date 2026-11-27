# CLI & Local Integration Guide

Graphite provides a standalone local CLI binary (`graphite-cli.exe` from `cli/`) and a Windows per-user named-pipe IPC interface (`\\.\pipe\graphite-v01-<username>`) so local scripts, editors, terminals, and AI coding agents can integrate cleanly without plugins or network servers.

## CLI Subcommands

```text
graphite-cli [--json] [--no-launch] <command>
```

| Command                                                                     | Purpose                                                                                         |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `graphite-cli open <path>`                                                  | Open a local Markdown/text file in the main workspace (`Documents` view).                       |
| `graphite-cli view <path>`                                                  | Open a local file in a standalone Graphite viewer window.                                       |
| `graphite-cli note create --text <text> [--title <title>] [--project <id>]` | Create a persistent sticky note and open its always-on-top window.                              |
| `graphite-cli project list`                                                 | List registered Graphite projects (`id`, `name`, `status`).                                     |
| `graphite-cli project open <id>`                                            | Focus Graphite and select a project in the `Projects` view.                                     |
| `graphite-cli send <path>`                                                  | Stage a Markdown report, text artifact, or manifest JSON into Graphite's Agent Inbox directory. |
| `graphite-cli status [--launch]`                                            | Report whether Graphite is running and reachable over local IPC.                                |
| `graphite-cli diagnostics`                                                  | Fetch runtime and persistence diagnostics from the running instance.                            |

## Flags & Exit Codes

- `--json`: Emits `{ "ok": true, "data": ... }` on stdout or `{ "ok": false, "code": "...", "message": "..." }` on stderr.
- `--no-launch`: Do not auto-launch `graphite.exe` if the named pipe is unavailable.
- Exit codes:
  - `0`: Success.
  - `1`: Runtime, validation, or local IPC error.
  - `2`: Invalid CLI arguments or missing required flags.

## Local Named-Pipe Protocol (Schema v1)

Requests and responses are single-line UTF-8 JSON frames (max 64 KiB per frame) over `\\.\pipe\graphite-v01-<sanitized_username>`:

```json
{
  "schema_version": 1,
  "request_id": "req-1",
  "command": { "action": "status" }
}
```

Supported `command.action` values: `status`, `diagnostics`, `open_document`, `view_document`, `note_create`, `project_list`, `project_open`, `send_to_inbox`.

## External App Integration Examples

### PowerShell

```powershell
# Send a build report to Graphite's Agent Inbox and open it for review
graphite-cli --json send .\build-report.md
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

- Run `graphite-cli send <path>` to hand off generated summaries or reports directly into the Graphite Agent Inbox.
- Run `graphite-cli view <path>` to open a standalone reference window next to your editor or terminal.
- Inside Graphite's **Projects** view, use **Open Terminal** (`cmd.exe` or Windows Terminal at `primaryDir`), **Open Editor** (uses `preferredEditorPath` in `settings.json` or falls back to system handler without shell interpolation), and **Open URL** (`http://` / `https://` resources only).
