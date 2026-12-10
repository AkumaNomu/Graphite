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
| `graphite-cli preview-plan <root> <plan.json>`                              | Check a blueprint proposal against the vault and render a Markdown review.     |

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
- Add a repeatable `--resource <kind:id>` to inspect only the resources under review. Focused output includes the selected resources' incoming and outgoing references.
- Before proposing a change, inspect the relevant source files and follow their existing typed references. Explain the desired behavior, the resource identities and files that would change, and how the user can verify the result. Identify decisions that affect the requested outcome before modifying the blueprint.
- Once the user asks to apply the blueprint change, preserve stable IDs and unrelated fields. Run the inventory command again and compare the touched resources, references, and diagnostics. Its exit status reports whether scanning succeeded. Read the diagnostics array to determine whether the vault contains issues.
- See the [vault contract](blueprint-vault.md), [manifest schema](../schemas/graphite-vault.schema.json), and [resource schema](../schemas/graphite-resource.schema.json) for authoring details.
- Run `graphite-cli view <path>` to open a standalone reference window next to your editor or terminal.
- Inside Graphite's **Projects** view, use **Open Terminal** (`cmd.exe` or Windows Terminal at `primaryDir`), **Open Editor** (uses `preferredEditorPath` in `settings.json` or falls back to system handler without shell interpolation), and **Open URL** (`http://` / `https://` resources only).

For a proposal that needs a walkthrough, use [the proposal schema](../schemas/blueprint-plan.schema.json). Give each resource change an action, identity, and summary. An addition needs its intended vault-relative JSON path. For an edit, provide the intended complete list of outgoing references if the links will change. Omit it when the proposal leaves links as they are. Include open questions and verification steps where they affect the outcome.

The [sample vault guide](../examples/blueprint-vault/AGENTS.md) and [example proposal](../examples/agents/blueprint-plan.json) demonstrate an addition and a link change with the existing relationships preserved.

```powershell
graphite-cli preview-plan .\vault .\proposal.json > .\proposal.md
graphite-cli view .\proposal.md
```

The preview resolves existing source locations, checks proposed references against the vault and proposal, and shows added and removed links. It flags proposed additions that share a path with other additions or an existing file so the user can review the intended collection changes. A removal requires updating any resources that would still point to the removed identity. Changing the entry page requires a manifest change before proposing removal of the previous entry. The preview reads the vault without applying the proposal. Use `--json` when a client needs the Markdown inside the standard CLI response envelope.
