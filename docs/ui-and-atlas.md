# Graphite UI Direction and Atlas Scope

The current product direction is filesystem-first. Atlas opens a user-selected blueprint vault. Ordinary vault files are authoritative and `.graphite/` holds rebuildable view and session state. The vault contract and current behavior are documented in [`blueprint-vault.md`](blueprint-vault.md) and [`architecture.md`](architecture.md). The title bar switches between Atlas and Typeset. Typeset opens individual MDX, Markdown, text, and PDF files independently of Atlas. Keep unrelated feature destinations hidden, keep Agent Inbox retired, and preserve existing user data and backup compatibility.

## Current workflow audit

- Typeset and Atlas Skills share in-place editing in GPUI and the web host for text runs in headings, paragraphs, list items, tables, and inline Markdown link labels. Inline code stays intact when editing nearby prose. Verify caret placement, undo, scroll position, Markdown preservation, and conflict behavior when extending either editor.
- Atlas Design system derives its themes and tokens from the active vault. Exercise it with both sample vaults and a small unrelated vault whose theme names, override keys, and token types differ.
- On the web host, use Ctrl+K to open Components, Design system, or Skills. Components opens resource details in place. The Design system shows vault-named collections and token groups and provides creation actions for tokens and themes.
- Agents can locate resources with `graphite-cli inspect-vault` and review proposed resource and relationship changes with `graphite-cli preview-plan` in Typeset. Verify a proposal against the same vault again if its source files change before editing.
- [The performance audit](performance-audit.md) records the measured vault indexing change and the desktop measurements still needed.

The visual and interaction guidance below describes the retired standalone `.atlas` map editor. It is historical reference only; its empty-canvas startup, floating dock, freeform entities, and `.atlas` persistence are not current Atlas requirements. The app now projects blueprint resources into the canvas and edits the source files through the vault service.

## Visual direction

Build a calm, spacious Windows desktop workspace. Use pure black for the canvas, neutral graphite surfaces, off-white primary text, muted gray secondary text, thin borders, and geometric icons. Use incarnadine for primary actions, focus, and active selection. Starting colors are `#000000`, `#0D0D0D`, `#151515`, `#F2F2F2`, `#A1A1A1`, and `#B42335` with a brighter `#E04455` where contrast requires it. Use the bundled Cantarell typeface throughout the application. Avoid Inter and purple.

Use crisp outlines and restrained tinted surfaces for selection and focus. Keep idle surfaces visually quiet, without glow or gradients. Use brief transitions and respect reduced motion.

## Window and canvas

- Replace the stock title bar with compact Graphite chrome. Provide a draggable region and accessible minimize, maximize/restore, and close controls. Preserve Windows resizing, double-click to maximize, snapping, and high-DPI behavior.
- Fill the client area with one shared canvas. Start with a subtle **Add content** action and a Ctrl+K hint. Open with an empty canvas by default. Make a sample Atlas map available on request.
- Support freeform text and headings beside structured Atlas entities. Let text sit directly on the canvas. Use borders, containers, and connections where they convey structure.
- Keep the item model extensible for documents, notes, diagrams, mathematical plots, algorithm visualizations, images, tables, code, groups, file references, and custom components. These are future content types.
- Use precise dragging, predictable cursors, restrained pan and zoom, visible selection, and reliable undo and redo. Provide fit selection and fit all.

## Navigation and tools

- **Vertical tabs.** Show open content with readable titles and content icons. Support pinning and group by workspace where workspace data exists. Allow edge hover or a keyboard shortcut to reveal the rail and allow users to keep it visible. A hidden rail takes no canvas space.
- **Command palette.** Ctrl+K opens contextual creation, navigation, search, and editing actions. Reuse the existing command registry. Show implemented actions relevant to the active content, with keyboard navigation, shortcut hints, Escape cancellation, and focus restoration. Create Canvas, Create Atlas, Add Entity, and Insert Text are useful starting actions.
- **Floating dock.** Replace the row of small labeled buttons with grouped icon controls and tooltips. Start with Select, Pan, Insert, Text, Connect, and Group as the corresponding actions become available. Put zoom and fit controls in a separate cluster. Keep controls visible while hovered, focused, or in use.
- **Contextual editing.** Reveal an inspector on demand for advanced properties. Use inline rename and context menus for common edits. Keep canvas shortcuts from intercepting typing and normal text editing.
- Sidebars, including the tab rail and inspector, overlay the canvas so opening them does not resize the canvas or move the floating dock. Ctrl+K opens the workspace command palette.

## Atlas feature set

Atlas is a structured editor on the shared canvas. The primary workspace focuses on applications and websites. Existing generic Atlas documents remain readable.

| Primitive    | Role                                                                                           |
| ------------ | ---------------------------------------------------------------------------------------------- |
| Entity       | Typed item with a stable ID, label, custom properties, optional preview, and source references |
| Port         | Named interaction point inside an entity, such as an endpoint, button, cue, or output          |
| Relationship | Typed connection between entities or ports, with an optional label                             |
| Group        | Named collection of entities                                                                   |
| View         | Presentation of the same map data                                                              |

- Use a versioned model and validate IDs, entity and port references, and relationship endpoints. Support entity-to-entity, port-to-entity, and port-to-port connections. Make named ports independently connectable.
- Start with freeform layout. Add three levels of entity detail as the UI matures. Compact shows an icon and title. Standard adds type and essential metadata. Expanded exposes ports, properties, description, and optional embedded content. Use type-specific cues where they help recognition. Images are optional.
- Expanded entities can include a bounded PNG, JPEG, or WebP screen preview. Hovering a card reveals left and right drag handles; dropping a handle on another card creates a directed relationship that remembers both endpoint sides.
- Support adding, renaming, and dragging entities, editing ports, multi-selection, grouping, creating and deleting connections, context menus, undo and redo, pan, zoom, and fit controls. Draw a live connection preview and make valid targets and connection labels clear.
- Save and reopen maps with stable positions, ports, and relationships. Validate versioned `.atlas` JSON files opened or imported explicitly, including files produced by external tools. Continue reading legacy flat `.json` maps and preserve them when introducing format changes.
- Reuse the template engine for domain presets and custom schemas. Add nested maps, semantic zoom, automatic layout, graph/tree/table/timeline views, flow playback, relationship analysis, snapshots and diffs, and safe incremental imports in later Atlas increments. Views share one saved map. Expose each command when its behavior is implemented.

## Delivery and acceptance

1. Audit the current Windows build. Establish the visual tokens and reuse the existing canvas and persistence code where it fits.
2. Deliver the first editable Atlas map on the shared canvas. Include freeform text, typed entities, named ports, connections, compact tools, and save/reopen.
3. Add custom window chrome, the floating dock, contextual Ctrl+K actions, and the tab rail in reviewable increments. Extract shared Svelte components when multiple parts of the interface need them. Document their variants, states, keyboard behavior, and usage.
4. Extend Atlas with presets, additional views, and the rest of the staged feature set after the core flow works.

Verify the first milestone in the running Windows app. Start empty, add text and two entities, connect a named port, move both entities, undo and redo, save, restart, and confirm the positions and relationship survive. Check keyboard access, resizing, and the custom chrome at smaller and maximized window sizes. Capture empty and populated screenshots. Report the workflows exercised, checks run, and any remaining gaps.

Node dragging is free-form. Selecting a node opens its notes sidebar, where notes support Markdown. New node choices focus on app maps; existing preset data remains readable.
The canvas derives semantic detail from projected card dimensions with hysteresis. Overview labels use a screen-space collision pass; offscreen content is culled. At very low zoom, eligible groups collapse visually and their cross-group connections aggregate without changing stored graph data. Dragging can snap to nearby alignment lines or a 24-unit gap. Connection routes use bounded obstacle and crossing penalties; dense layouts can still have crossings.
