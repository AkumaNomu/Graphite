# Universal Template Engine & Preset Registry

Phase 11 establishes a shared, deterministic, schema-versioned template system (`schemaVersion: 1`) across Markdown documents, Mermaid diagrams, LaTeX equations/matrices, structured JSON specs, algorithm configurations, and sanitized declarative SVG.

## Architecture Split

- **Schema, Validation & Generation (`src/lib/templates/`):**
  - `types.ts`: Versioned contracts for `TemplateDefinition`, `TemplateInputField`, `TemplateOutputDefinition`, `TemplateInstance`, and `GeneratedOutputResult`.
  - `escaping.ts`: Context-specific escaping (`escapeMarkdownText`, `escapeMarkdownTableCell`, `escapeMarkdownInlineCode`, `escapeMermaidLabel`, `escapeMermaidIdentifier`, `escapeLatexText`, `sanitizeLatexMathFragment`, `serializeStructuredJson`, `sanitizeSvgMarkup`). Never uses one universal escape function.
  - `validation.ts`: Schema verification, typed input validation/normalization (required checks, lengths, finite ranges/integers, hex colors, list/record/table bounds, traversal-safe `asset_ref`), and post-generation output checks.
  - `engine.ts`: Constrained AST evaluator (`{{key}}`, `{{key | modifier}}`, `{{#if}}..{{else}}..{{/if}}`, `{{#each}}..{{/each}}`), structured JSON node evaluator (`$var`, `$each/$map`, `$if/$then/$else`), declarative SVG builder, deterministic digest, and revision-pinned `createTemplateInstance`. Zero `eval`, `Function`, or script execution.
  - `rendererRegistry.ts`: Static registry keyed by `TemplateOutputKind` (`markdown`, `mermaid`, `latex`, `diagram_json`, `chart_json`, `algorithm_config`, `svg`). Returns a structured fallback model for unknown output kinds.
  - `presets.ts`: 17 read-only built-in presets (`source: "builtin"`, `readOnly: true`) and `duplicatePresetForUser`.
- **Portable Persistence (`src-tauri/src/templates.rs`, `src-tauri/src/commands/templates.rs`):**
  - Custom/imported presets are saved atomically as portable JSON files under `data_dir/templates/<id>.json` and indexed in SQLite (`template_metadata`) via `"templates"` feature migration v1.
  - Enforces `schemaVersion == 1`, `<= 512 KiB` file cap, read-only built-in protection (`BUILTIN_READ_ONLY`), duplicate ID rejection (`DUPLICATE_TEMPLATE_ID`), optimistic revision checks (`TEMPLATE_REVISION_CONFLICT`), and `.corrupted.<ts>.<seq>.json` recovery without silently deleting invalid user files.

## Supported Input Types

`text`, `multiline`, `number`, `boolean`, `enum`, `color` (`#RGB` / `#RRGGBB`), `list` (`text` or `number`), `record` (single-level nested typed fields), `table` (typed columns), and `asset_ref` (relative path validated against `..`, URI schemes, drive letters, and allowed extensions).

## How to Add a Built-In Preset

1. Add a `TemplateDefinition` entry to `BUILTIN_PRESETS` in `src/lib/templates/presets.ts` using:
   - Unique lowercase ID prefixed with `builtin.<category>.<slug>`
   - `schemaVersion: 1`, `revision: 1`, `source: "builtin"`, `readOnly: true`
   - Typed `inputs`, declarative `output`, and realistic `preview.sampleInputs`
2. Run `pnpm test:unit` — `src/lib/templates/templates.test.ts` automatically validates every entry in `BUILTIN_PRESETS` for schema conformance, deterministic generation, and renderer resolution.

## How to Add a New Output Kind & Renderer

1. Add the new kind string to `TemplateOutputKind` (both in `src/lib/templates/types.ts` and Rust enum `TemplateOutputKind` in `src-tauri/src/templates.rs`).
2. Add explicit generation and post-generation output validation rules in `src/lib/templates/engine.ts` (`formatScopedValue` or structured evaluator) and `src/lib/templates/validation.ts` (`validateGeneratedOutput`), using context-appropriate escaping in `escaping.ts`.
3. Add a `TemplateRendererRegistration` entry to `DEFAULT_REGISTRATIONS` in `src/lib/templates/rendererRegistry.ts` and extend `TemplateRenderViewModel` cleanly without coupling to UI view internals.
4. Add at least one initial preset using that kind and test round-trip generation, invalid inputs, and renderer fallback in `src/lib/templates/templates.test.ts` and `src-tauri/src/templates.rs`.

## Using Template Studio (Phase 12)

1. Open **Templates** in the sidebar.
2. **Use Preset:** Pick any of the 20 built-in presets or personal templates, customize typed inputs (with live field-level validation), and **Copy Output**, **Export File…**, or click **Open in Documents** to continue editing in a Markdown tab.
3. **Create / Customize:** Click **+ New Blank** or **Duplicate & Edit** to open Studio Editor. Add/reorder fields in **Field Builder**, insert variables or highlight text + click **Extract Selection → Variable** in **Output Template**, use **Undo/Redo**, and **Save Preset** (increments revision) or **Save as Copy**.
4. **Draft recovery:** Unpublished edits auto-save cleanly to `template_studio_drafts` and restore if you reopen Templates later, even if JSON validation temporarily fails.
