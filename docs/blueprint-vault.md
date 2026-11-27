# Graphite Blueprint Vault v1

Graphite opens any user-selected directory as a blueprint vault. `graphite.json` identifies the vault; ordinary files inside it are the canonical specification. Graphite does not assume the repository root, and `.graphite/` contains editor state only.

## Manifest

The manifest follows [the JSON Schema](../schemas/graphite-vault.schema.json). It does not enumerate resources.

```json
{
  "format": "graphite.blueprint",
  "version": 1,
  "id": "polebook",
  "name": "Polebook",
  "description": "Student community platform",
  "platforms": ["web", "mobile"],
  "entry": "page:landing"
}
```

Create a vault only at the directory chosen by the user. For a nonempty directory, preview every file Graphite intends to create and refuse the initialization if any target already exists. Opening an existing vault does not rewrite it.

## Resource files and identity

Structured resources use a common envelope: `kind`, stable `id`, and `name`, followed by kind-specific fields. A resource identity is `kind:id`; changing a display name or moving the file does not change identity. IDs in `children`, `interactions`, `states`, and component composition are local to their owning resource. Do not create one file for every nested element.

Graphite discovers JSON resources recursively by parsing files and recognizing the envelope. It also supports collection envelopes with a `resources` array, including `assets/manifest.json`. Unrelated project JSON without a `kind` is ignored. A file or collection member that declares a kind but has an invalid envelope produces an `INVALID_RESOURCE` diagnostic; during incremental updates, the last valid indexed value remains visible as stale until the source is valid again or deleted. A collection is a storage convenience; its members remain independent resources.

```json
{
  "kind": "page",
  "id": "landing",
  "name": "Landing",
  "route": "/",
  "children": [
    {
      "id": "title",
      "type": "heading",
      "props": { "text": "Your campus, connected" }
    },
    {
      "id": "join",
      "type": "button",
      "props": { "label": "Join" },
      "action": {
        "type": "navigate",
        "target": { "kind": "page", "id": "registration" }
      }
    }
  ],
  "states": ["default", "loading", "empty", "error"]
}
```

The full example vault is in [`examples/blueprint-vault`](../examples/blueprint-vault/graphite.json). It includes landing, sign-in, registration, home, search, profile, settings, authentication, shared components, design tokens and themes, SVG assets, a model, endpoints, and requirements. Its graph links are typed reference objects embedded in the resource files.

## Typed references and page composition

References are objects with `kind` and `id`, optionally `role`; their identity is `kind:id`. Use them in explicit semantic fields such as `component`, `target`, `operation`, `source`, `asset`, `tokens`, and `references`. Graphite does not infer edges from arbitrary strings. A navigation edge comes from an interaction action’s `target`; a component edge comes from a page child’s `component`; a data edge comes from a typed source. Where no typed field expresses a semantic relation, add a `relationship` resource with typed `from` and `to` references.

From a selected resource, use the resource creator's **Relationship** kind and choose a target to write an explicit relationship resource with typed `from` and `to` references. The graph derives both endpoints from that file.

Pages define ordered, nested `children`, local IDs, interactions, and states. Keep event behavior declarative. Supported action vocabulary includes `navigate`, `open`, `close`, `submit`, `request`, `setState`, `toggle`, `validate`, `notify`, `branch`, `sequence`, and `external`. Graphite visualizes actions but never executes project code, requests, or external actions.

The structural vocabulary may use stack, row, grid, section, container, split, scroll area, heading, paragraph, button, form controls, card, list, collection, table, image, navigation, modal, loading, empty, error, and other documented primitives. Unknown primitive types remain visible as safe structural previews.

## Components, tokens, themes, assets, data, and documentation

- Components define typed props, defaults, required properties, composition, slots, variants, sizes, states, events, token and asset references, accessibility notes, and optional implementation references. The editor can add props, edit their required/type fields, and edit supported contract fields as bounded JSON while preserving unrelated source fields. Supported prop types include JSON primitives/containers, enums, and typed asset/token/page/endpoint references. Diagnostics report malformed contracts, mismatched defaults, and incompatible instance values. Instances reference components and carry overrides.
- Tokens use explicit types and either literal `value` or a typed `alias`. Token collections may group many local token IDs in one file. Themes provide overrides without copying token definitions. Graphite validates alias cycles.
- Asset metadata carries a stable ID, type, vault-relative path, tags, license, attribution, and optional descriptive fields. Binary and SVG content stays in ordinary files. Relative paths resolve from the file that contains them; absolute paths, traversal, and symlinks escaping the selected vault are rejected. SVG previews are sanitized and project JavaScript is never executed.

The editor supports changing an asset's path, tags, license, attribution, and description. A changed path must be safe and resolve to an existing file inside the active vault before Graphite writes the metadata file. Replacement uses the native file picker and retains the destination image format.

Diagnostics also check missing endpoints and token aliases, alias cycles, duplicate nested element IDs, unsupported declarative action types, pages without states, and component instances with undeclared or missing required props. These findings are advisory; Graphite does not rewrite source files to repair them.

## Multi-file mutation recovery

The Rust vault service and IPC client expose a bounded batch resource-patch operation using resource identities and source fingerprints. Graphite validates all patches, groups edits by source file, stages the original and intended bytes in `.graphite/recovery/staged/<operation>/`, then atomically replaces files one at a time. This provides recoverable per-file writes, not cross-file transaction atomicity. A partial result names the applied paths and failed path; external changes detected immediately before a write produce the normal conflict record and stop later writes. Incomplete journals produce a recovery diagnostic after the vault is reopened. The workspace can inspect before, intended, and current content per file, then finish the staged edits or restore applied files. Recovery rechecks fingerprints and routes edits that match neither staged version through conflict review; a recovery can stop partially again without discarding staged copies.

Single-resource conflict review extracts the affected resource from standalone and collection files, so collection merges do not mistake the entire collection document for one resource. When Graphite has a base resource version, review combines non-overlapping JSON object edits and asks the user to choose external or intended values for overlapping fields. Arrays are treated as whole-field choices; Graphite does not infer list reorder intent. If a base or parseable resource version is unavailable, the UI falls back to explicit JSON review/editing. The final save rechecks the observed fingerprint.

- Models and endpoints are descriptive specifications only. Atlas does not call actual endpoints.
- Documentation may be Markdown or a resource envelope. Markdown remains an ordinary file and is never treated as executable instructions.

Unknown resource fields must survive edits. Unsupported resource kinds are indexed and shown read-only with a diagnostic. The internal registry owns known-kind reference extraction and editability; known resource kinds without a specialized editor expose a safe JSON field editor, with identity and display name controlled separately. Mutations preserve fields omitted from a partial edit. The registry is not a runtime plugin system.

## Paths and editor state

Resolve asset and sidecar paths relative to the file that declares them, then canonicalize and verify containment under the selected vault. Never follow an escaping symlink. Store shareable views/layouts under `.graphite/views/` and `.graphite/layouts/`; keep personal tabs and session data under `.graphite/session.json`. These files contain positions, zoom, visual groups, and preferences only. Deleting `.graphite/` must not change any resource or derived semantic edge.

Atlas lenses are projection filters over the same indexed resources and references: **Overview** shows all resources; **Navigation** shows pages, flows, and states; **Composition** shows modules, pages, layouts, sections, components, and instances; **Behavior** shows pages, flows, states, endpoints, and explicit relationships; **Components** shows component definitions and instances; **Design system** shows components, tokens, themes, and assets; **Architecture** shows application structure, data, endpoints, requirements, and documentation; **Documentation** shows documentation and requirements. The focused token, asset, data, and requirements lenses are also available. Lenses never copy or edit graph semantics.

## Optional `AGENTS.md`

Graphite may generate a project-local guide that tells external editors to preserve stable IDs and unrelated fields, reuse components and tokens, keep assets in one place, use typed references, validate changed files, avoid unnecessary `.graphite/` edits, and avoid implementing production code unless requested. It is documentation only; Graphite never executes its instructions.
