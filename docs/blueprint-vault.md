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

The structural vocabulary may use stack, row, grid, section, container, split, scroll area, heading levels `h1` through `h6`, text, paragraph, button, form controls, card, list, collection, table, image and SVG asset references, navigation, modal, loading, empty, error, and other documented primitives. Image and SVG elements point to typed asset resources; SVG content continues through the sanitized asset preview path. Unknown primitive types remain visible as safe structural previews.

## Components, tokens, themes, assets, data, and documentation

- Components define typed props, defaults, required properties, composition, slots, variants, sizes, states, events, token and asset references, accessibility notes, and optional implementation references. The editor can add props, edit their required/type fields, and edit supported contract fields as bounded JSON while preserving unrelated source fields. Supported prop types include JSON primitives/containers, enums, and typed asset/token/page/endpoint references. Diagnostics report malformed contracts, mismatched defaults, and incompatible instance values. Instances reference components and carry overrides.
- Tokens use explicit types and either literal `value` or a typed `alias`. Token collections may group many local token IDs in one file. Themes provide overrides without copying token definitions. Graphite validates alias cycles.
- Asset metadata carries a stable ID, type, vault-relative path, tags, license, attribution, and optional descriptive fields. Binary and SVG content stays in ordinary files. Relative paths resolve from the file that contains them; absolute paths, traversal, and symlinks escaping the selected vault are rejected. SVG previews are sanitized and project JavaScript is never executed.

The editor supports changing an asset's path, tags, license, attribution, and description. A changed path must be safe and resolve to an existing file inside the active vault before Graphite writes the metadata file. Replacement uses the native file picker and retains the destination image format.

Diagnostics also check missing endpoints and token aliases, alias cycles, duplicate nested element IDs, unsupported declarative action types, pages without states, and component instances with undeclared or missing required props. These findings are advisory; Graphite does not rewrite source files to repair them.

## Multi-file mutation recovery

Page creation and page field edits trim names and routes. Routes are optional; a nonempty route starts with `/` and contains no whitespace or control characters. New duplicate routes are rejected, while externally authored duplicates remain indexed and can be edited to resolve the diagnostic. An overlay is a `page` with `presentation: "overlay"` and cannot be assigned a nonempty route. The first non-overlay page fills an empty manifest entry in the same staged edit; overlays leave it untouched.

Page cards can add named sections and nested elements, including component references, through fingerprint-checked page patches. Expanded rows are stored in the local session; a collapsed container projects descendant navigation from the container row. Removing an element with explicitly sourced local interactions confirms the affected count before removing them.

The Rust vault service and IPC client expose a bounded batch resource-patch operation using resource identities and source fingerprints. Graphite validates all patches, groups edits by source file, stages the original and intended bytes in `.graphite/recovery/staged/<operation>/`, then atomically replaces files one at a time. This provides recoverable per-file writes, not cross-file transaction atomicity. A partial result names the applied paths and failed path; external changes detected immediately before a write produce the normal conflict record and stop later writes. Incomplete journals produce a recovery diagnostic after the vault is reopened. The workspace can inspect before, intended, and current content per file, then finish the staged edits or restore applied files. Recovery rechecks fingerprints and routes edits that match neither staged version through conflict review; a recovery can stop partially again without discarding staged copies.

Single-resource conflict review extracts the affected resource from standalone and collection files, so collection merges do not mistake the entire collection document for one resource. When Graphite has a base resource version, review combines non-overlapping JSON object edits and asks the user to choose external or intended values for overlapping fields. Arrays are treated as whole-field choices; Graphite does not infer list reorder intent. If a base or parseable resource version is unavailable, the UI falls back to explicit JSON review/editing. The final save rechecks the observed fingerprint.

- Models and endpoints are descriptive specifications only. Atlas does not call actual endpoints.
- Documentation may be Markdown or a resource envelope. Markdown remains an ordinary file and is never treated as executable instructions.

Unknown resource fields must survive edits. Unsupported resource kinds are indexed and shown read-only with a diagnostic. The internal registry owns known-kind reference extraction and editability; known resource kinds without a specialized editor expose a safe JSON field editor, with identity and display name controlled separately. Mutations preserve fields omitted from a partial edit. The registry is not a runtime plugin system.

## Paths and editor state

Resolve asset and sidecar paths relative to the file that declares them, then canonicalize and verify containment under the selected vault. Never follow an escaping symlink. Shared placements are being moved to optional root `board.json` version 1; it contains positions and frames, not resource definitions. Existing `.graphite/layouts/default.json` is read as a legacy source when the board is absent. The first placement edit writes `board.json`; reading and camera movement do not. The service retains unknown fields and placements for missing resources, rejects invalid frame parents and cycles, and compares the board fingerprint before saving. Divergence enters conflict review. Personal camera and tabs remain in `.graphite/sessions/local.json`, and legacy saved views still use the legacy layout. Page selection can be framed and ungrouped; other frame controls and grouped board/resource history remain outstanding. Deleting presentation files must not change any resource or derived semantic edge.

Creating a page, overlay, or component from the blank-canvas context menu stores its card at the clicked board coordinate and leaves the current scope, selection, and camera in place. Creation from other entry points retains its existing focus behavior.

Atlas lenses are projection filters over the same indexed resources and references: **Overview** shows all resources; **Navigation** shows pages, flows, and states; **Composition** shows modules, pages, layouts, sections, components, and instances; **Behavior** shows pages, flows, states, endpoints, and explicit relationships; **Components** shows component definitions and instances; **Design system** shows components, tokens, themes, and assets; **Architecture** shows application structure, data, endpoints, requirements, and documentation; **Documentation** shows documentation and requirements. The focused token, asset, data, and requirements lenses are also available. Lenses never copy or edit graph semantics.

## Optional `AGENTS.md`

Graphite may generate a project-local guide that tells external editors to preserve stable IDs and unrelated fields, reuse components and tokens, keep assets in one place, use typed references, validate changed files, avoid unnecessary `.graphite/` edits, and avoid implementing production code unless requested. It is documentation only; Graphite never executes its instructions.

Page-card ports connect to existing pages or overlays. Replacing a simple existing destination requires saving the picker; complex or multiple actions are not rewritten. Creating a destination while connecting is not yet implemented.

Dragging a frame header moves its nested frames and member cards together; dropping chooses an eligible containing frame by center. Arrow keys move the focused header one board unit, or ten with Shift.

Frame controls provide focus and fit-to-contents; the lower-right handle resizes by pointer or arrow keys. Fit leaves an empty frame or a frame with unavailable members unchanged and reports why.

Frame collapse is personal session state, not shared board content. Collapsed descendants remain stored and their external navigation wires are projected to the visible frame header.

Recovery can read an absent-before staged resource, finish it with exclusive creation, or restore it by removing matching staged content. Unexpected external content enters conflict review. Creation of these staged records and grouped history remain unfinished.

The internal staged writer can prepare a resource creation alongside source patches. It writes the new resource first and can recover an interrupted patch after reopening; this is not yet exposed for user operations.

Staged batches share one undo/redo entry. A replay uses a fresh journal; partial replay exposes recovery and blocks further resource history edits until resolved. Finishing a previously interrupted original batch adds its completed edit to the current session history.

A staged write set can include board.json last, including absent-before boards. Finish, Restore, and grouped history use its journalled bytes and preserve a divergent external board. This path is not yet exposed by create-and-connect.

Action destination pickers can create a route-free page or overlay and connect it in one staged edit. New target creation precedes the source patch and board placement; grouped undo and redo replay all three. Complex existing interactions are not rewritten.

The first non-overlay page fills an empty manifest entry through a staged, undoable write. Overlay creation leaves entry untouched. Unknown manifest fields survive the entry update, and manifest recovery participates in the same journal.

Page-card row actions support duplicate, reorder, indent, outdent, and delete. Duplicate preserves subtree data while remapping copied local rule sources. Deletion counts local and occurrence-path interactions before removing them.

Stale local session references to missing resources are ignored on read without modifying the saved session file. Numeric viewport and structural validation still applies.

Board collection rows can edit a model source and label, order, page-state filter, named item template, root template elements, and loading/empty states. Existing extension fields are preserved; unsupported collection shapes require Advanced JSON. Ordinary nested template rows can be renamed, reordered, indented, outdented, and removed. Nested collections can be edited as drafts within their parent; component-instance state binding is not yet editable here.

Expanding a collection on a page card shows its named item-template outline; its preview rows open the collection editor.

Page component instances can select a declared string or named-record variant, or reset to Base, through a fingerprint-checked edit that preserves other occurrence fields. Missing selected variants remain visible. Variant inheritance, definition editing, occurrence overrides, and complete runtime review remain outstanding.

Page component instances can edit one declared prop override at a time as JSON, see the component default, and reset that prop while preserving other fields. Existing diagnostics report contract mismatches. Variant-derived inherited values, action overrides, and component state bindings remain outstanding.

Declared component slots can be edited or reset on a page occurrence as JSON, preserving other occurrence fields. The editor displays base defaults; variant inheritance and action bindings are not yet resolved.

New component variants use stable IDs and empty edit lists; renaming a legacy string preserves its ID. Deleting a variant checks indexed composition occurrences, asks for Base or another variant when used, and stages replacement patches with the definition. Variant edit authoring and inheritance remain outstanding; variants with edits cannot yet be duplicated safely.

Component Base outline editing reads and writes the established `children` or legacy `composition` field. Invalid existing outlines are not overwritten by structural edits. Variant-specific inheritance and inline board editing remain outstanding.

Component variant outlines resolve ordered label/prop updates, hide operations, inserted text rows, and per-row action overrides over the current Base. Action edits can set a page route or explicitly remove an inherited action. The component inspector can add or reset these edits and shows unresolved edit counts; unknown edits are retained. Instance preview, arbitrary inserted row types, occurrence override resolution, backend variant diagnostics, and Windows review remain outstanding.

Expanded page component instances show their selected variant outline, with Base fallback for missing variants and an unresolved-edit warning. Each occurrence has separate preview rows. Preview rows open the definition; nested component expansion, occurrence override resolution, and reusable action wires remain outstanding.

Reusable component actions and page interactions with two-part source paths now project separately for each page occurrence. Duplicate destinations are merged; collapsed instances or ancestor rows carry their visible wires. Nested component paths, occurrence action-binding replacement, missing-target warnings, and interactive instance ports remain outstanding.

Component instance previews and wires now traverse nested component occurrences and page source paths. Traversal stops on component cycles and marks the preview; a depth bound limits recursion. Definition-owned nested source paths, occurrence binding replacement, interactive ports, and Windows review remain outstanding.

Definition-owned nested source-path rules now project within each component occurrence, alongside page-owned rules, including when collapsed. Occurrence binding replacement, interactive instance ports, and Windows review remain outstanding.

Occurrence `actionBindings` accept ordered records with relative `sourcePath`, `event`, and `action`. Projection replaces inherited actions for the same path and trigger, with outer occurrence bindings taking precedence; explicit page rules remain independent. Binding authoring, instance ports, and Windows review remain outstanding.

Interactive rows in expanded component occurrences expose connection ports. Selecting or creating a destination writes a click binding on the page occurrence, retaining unrelated bindings and shared definitions; create-and-connect uses the staged writer. Existing complex or duplicate bindings remain protected. Windows interaction review remains outstanding.

Instance connection pickers can reset a direct click navigation binding to reveal the inherited action. Other bindings are retained; complex or duplicate matching bindings remain protected. Windows review remains outstanding.

Flow step page references use a shared searchable picker. Missing targets stay visible until cleared or replaced.

Rust semantic diagnostics now report missing component variants, malformed interaction or binding source paths, and invalid structured variant edits. Component diagnostics also inspect legacy `composition` outlines. Diagnostics retain source data; full path resolution and variant-cycle validation remain outstanding.

Component references are checked at the Rust boundary for newly introduced cycles across single edits and staged batches, including variant-inserted rows. Externally authored cycles remain readable and produce `COMPONENT_CYCLE` diagnostics. Windows review and large-vault performance measurements remain outstanding.

Rust diagnostics resolve interaction and occurrence-binding source paths through nested component instances, including selected-variant inserted rows. Unresolved paths remain stored and receive `UNRESOLVED_SOURCE_PATH`. Windows review and broader path edge-case coverage remain outstanding.

Component extraction groundwork now includes a pure contiguous-sibling transformation with interaction source-path remapping and a staged create/patch/board IPC operation with grouped undo. Extraction UI, page-state binding migration, conflict walkthrough, and complete extraction verification remain outstanding. Board element creation also refuses malformed composition trees rather than replacing them.

Page section and group row menus now offer component extraction with a named confirmation, collision-aware placement, staged source/definition/board writes, and grouped undo. Rows with page-state dependencies are refused until binding migration exists. Template-root and multi-row extraction, full state migration, and Windows walkthrough remain outstanding.

Section/group extraction now declares recognized referenced page states on the new component and records occurrence `stateBindings` from component-local IDs to page state IDs. Unsupported or undeclared state references still block extraction. Binding-aware editing and projection, template-root and multi-row extraction, and Windows review remain outstanding.

Collection row menus can extract the named item-template root into a component while retaining the collection template envelope, remapping page interaction sources, and carrying recognized state bindings. Multi-row selection, template-contained instance wires, and a Windows walkthrough remain outstanding.

Collection template previews now include contained component occurrences and their inherited or page-owned navigation wires. Collapsed collections aggregate those wires; occurrence ports edit the template-contained instance without changing its envelope. Multi-row extraction and Windows interaction review remain outstanding.

Board rows and collection-template preview rows support multi-selection with Control-click or Space. Contiguous siblings can be extracted into a reusable component with scoped page interactions and state bindings preserved; selection resets when changing vaults. A Windows walkthrough remains outstanding.

Collection rows in component Base outlines can use the collection editor, including legacy `composition` storage and component-declared state filters. Windows walkthrough and instance-level state-binding editing remain outstanding.

Page component instances can bind or reset a declared component state to a declared page state. Component collections can edit filters against their owning component states. Windows interaction review remains outstanding.

The inspector and resource context menu can delete an editable resource after a confirmation that reports inbound references. Deletion rechecks the source fingerprint and vault containment, removes collection members from their envelope while preserving sibling resources and unknown collection fields, and refuses the current manifest entry page. References are retained and become ordinary missing-reference diagnostics. Stale and read-only kinds cannot be deleted through this action. Deletion participates in the open-session undo/redo history; replay checks expected source content and preserves unexpected external versions for conflict review. History is cleared when the vault closes.

The left component rail contains board visibility toggles for navigation, conditions, components, and assets, along with project settings for the entry page and active vault.
