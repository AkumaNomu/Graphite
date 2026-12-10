# Graphite UI Direction and Atlas Scope

Graphite is a local-first native desktop workspace. GPUI is the only desktop host. Atlas opens a user-selected blueprint vault; ordinary files are authoritative and `.graphite/` stores rebuildable board/session state. Typeset opens individual Markdown, MDX, text, and PDF files outside the vault.

## Current workflow

- Atlas projects vault resources and relationships onto a canvas. Source changes use shared `graphite-core` validation, fingerprint checks, conflict handling, and atomic writes.
- Typeset reads and edits documents through the native GPUI workspace. Preserve Markdown structure, caret position, undo, scroll position, and source formatting when changing inline editing.
- Agents use `graphite-cli inspect-vault` to discover stable resource IDs and `preview-plan` to validate and review proposed changes. Treat the plan as untrusted input and reinspect before applying it if files have changed.
- See [Performance Audit](performance-audit.md) for native UI measurement targets.

## Visual direction

Use a calm Windows desktop style: black canvas, graphite surfaces, off-white text, muted gray secondary text, thin borders, and incarnadine for primary actions and focus. Use the bundled Cantarell typeface throughout. Use Lucide icons consistently. Keep controls quiet until hover, focus, or selection; respect reduced motion.

## Native shell and canvas

Keep Atlas and Typeset discoverable in the shared native shell. Use the existing GPUI command palette and action registry for contextual creation, navigation, search, and editing. Keep shortcuts from intercepting normal text entry. Add inspector controls only for properties that apply to the selected resource, and derive choices from vault data or schemas rather than a fixed app-specific list.

Atlas should remain flexible across different vaults. Keep item kinds, fields, references, themes, and token names data-driven. Preserve generic documents and unknown fields so unrelated projects remain readable. Avoid assuming the sample Polebook vault's names or design tokens are universal.

## Future canvas content

The canvas model should remain extensible for freeform text, headings, documents, notes, diagrams, mathematical plots, algorithm visualizations, images, tables, code, groups, file references, and custom components. Add a content type only when its model, persistence, and interaction are defined. Do not imply unimplemented content types are available.

## Delivery and acceptance

Verify native UI changes in the running GPUI app when they affect shell, Atlas, Typeset, or window behavior. Test with both sample vaults and a small unrelated vault whose resource names and theme/token schema differ. Record which interactions were exercised and any remaining visual, accessibility, or performance checks.
