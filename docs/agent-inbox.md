# Agent Inbox Integration Guide

Graphite provides a local filesystem inbox so any external AI agent, CLI tool, or script can deliver reports, Markdown documents, logs, images, and structured artifacts without needing an SDK or network server.

## Inbox Directory

Resolved from the platform application data directory (`%APPDATA%\com.graphite.app\inbox\` on Windows; inspect exact path in **Diagnostics** or **Settings**):

- Drop submissions into `inbox/`
- Ingested items are moved to `inbox_store/<output_id>/`
- Malformed or unsafe submissions are quarantined into `inbox_quarantine/` and logged in **Agent Inbox -> Quarantined submissions**

## Submission Formats

### 1. Bundle Directory with `manifest.json` (Recommended)

Create a folder inside `inbox/` containing `manifest.json`, your primary `document`, and optional relative `attachments`:

```json
{
  "schema_version": 1,
  "id": "project-audit-001",
  "source": "codex",
  "project": "my-project",
  "title": "Mobile UI audit",
  "summary": "Found 2 layout issues and captured screenshots.",
  "type": "report",
  "status": "completed",
  "priority": "normal",
  "tags": ["ui", "audit"],
  "created_at": "2026-11-26T17:00:00Z",
  "document": "report.md",
  "attachments": ["screenshots/navigation.png", "results.json"],
  "action_required": true
}
```

### 2. Standalone Markdown File

Drop `<name>.md` directly into `inbox/`. Graphite derives the title from the first `# Heading` or filename and deduplicates identical content hashes.

## Atomic Delivery Convention

To prevent Graphite from reading half-written submissions:

1. Write files into a dot-prefixed or `.tmp`-suffixed staging name (for example, `.audit-001.tmp/` or `report.md.tmp`). Graphite ignores names starting with `.` or ending in `.tmp`, `.part`, or `.partial`.
2. Atomically rename the folder or file to its final name inside `inbox/`.

## Security & Constraints

- All submissions are treated as untrusted input.
- `document` and `attachments` must be relative paths contained within the submission folder (`..` traversal, drive prefixes, and absolute paths are quarantined).
- Remote images in Markdown remain disabled by default; Markdown/HTML/SVG cannot execute scripts or invoke native commands.
- Unknown `project` references never auto-create projects; assign them manually in **Agent Inbox**.
- Duplicate `id` values are skipped idempotently.

## Examples

### PowerShell

```powershell
$inbox = Join-Path $env:APPDATA "com.graphite.app\inbox"
$stage = Join-Path $inbox ".audit-$(Get-Date -Format 'yyyyMMddHHmmss').tmp"
$final = Join-Path $inbox "audit-$(Get-Date -Format 'yyyyMMddHHmmss')"

New-Item -ItemType Directory -Path $stage -Force | Out-Null
"# Audit Report`n`nAll checks passed." | Set-Content (Join-Path $stage "report.md") -Encoding utf8
@{
  schema_version = 1
  id = "ps-audit-001"
  source = "powershell"
  title = "Nightly Check"
  type = "report"
  status = "completed"
  priority = "normal"
  document = "report.md"
  action_required = $false
} | ConvertTo-Json | Set-Content (Join-Path $stage "manifest.json") -Encoding utf8

Rename-Item -Path $stage -NewName (Split-Path $final -Leaf)
```

### Python

```python
import json, os, time
from pathlib import Path

inbox = Path(os.environ["APPDATA"]) / "com.graphite.app" / "inbox"
name = f"py-report-{int(time.time())}"
stage = inbox / f".{name}.tmp"
stage.mkdir(parents=True, exist_ok=True)

(stage / "report.md").write_text("# Analysis\n\n- Metrics collected\n", encoding="utf-8")
(stage / "manifest.json").write_text(json.dumps({
    "schema_version": 1,
    "id": name,
    "source": "python-script",
    "title": "Automated Analysis",
    "type": "report",
    "status": "completed",
    "priority": "normal",
    "document": "report.md",
    "action_required": True,
}, indent=2), encoding="utf-8")

stage.rename(inbox / name)
```
