# Agent Integration & Artifact Authoring Guide (V0.2)

External AI tools (Codex CLI, Claude Code, Gemini CLI, Python scripts, PowerShell workflows) can submit structured Graphite artifacts directly through the **Agent Inbox** (`graphite-cli send` or by writing atomically into `inbox_dir`).

## Supported V0.2 Artifact Types

| `type` / Drop Format  | Extension / Bundle                | Studio Destination | Notes                                                                                      |
| --------------------- | --------------------------------- | ------------------ | ------------------------------------------------------------------------------------------ |
| `template_definition` | `.json` or `manifest.json` bundle | **Templates**      | Validated against `schemas/template-definition.schema.json`. `builtin.*` IDs are rejected. |
| `diagram_spec`        | `.json` or `manifest.json` bundle | **Diagrams**       | Canonical node/edge spec (`<= 250` nodes, `<= 500` edges).                                 |
| `mermaid`             | `.mmd` or `manifest.json` bundle  | **Diagrams**       | Validated Mermaid diagram source (`<= 512 KiB`).                                           |
| `visualization_spec`  | `.json` or `manifest.json` bundle | **Math & Plots**   | References a built-in plot `presetId` + `params`.                                          |
| `algorithm_config`    | `.json` or `manifest.json` bundle | **Algorithms**     | Parameter configuration for built-in deterministic traces.                                 |
| `trace`               | `.json` or `manifest.json` bundle | **Block Builder**  | Step-by-step trace adhering to `schemas/trace.schema.json`.                                |

## CLI Validation & Submission

Validate an artifact locally before submitting:

```powershell
graphite-cli validate .\my-artifact.json --json
```

Submit atomically into the running Graphite workspace (or auto-launch):

```powershell
graphite-cli send .\my-artifact.json --json
graphite-cli send .\my-bundle\manifest.json --json
```

## Trust & Safety Guarantees

- Agent artifacts are quarantined with explicit failure reasons if they fail UTF-8 decoding, exceed size bounds (`2 MiB` JSON, `512 KiB` Mermaid), contain unsafe `..` traversal paths, use unsupported `schemaVersion`, or attempt to collide with read-only `builtin.*` identifiers.
- Provenance (`source`) is self-reported by the submitter; Graphite displays it as a badge and never auto-publishes or overwrites user presets. Importing creates a non-colliding `imported.*` preset upon explicit user confirmation.
