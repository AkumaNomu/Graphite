# Ink in-place Markdown and MDX editing

Implementation record and remaining release gates for the native Ink workspace.

## Current status

Implemented: mapped Markdown source spans; per-tab editor state and GPUI input handling; grapheme-aware selection, fragment-affine blinking caret, and IME composition; checked source splices, undo/redo, common paragraph and structural edits; autosave, recovery, conflict checks, canonical-path write locks across Ink views, and deferred close, rename, reload, and workspace switches; local paragraph reparsing; edge-band drag autoscroll with a timer while held.

Ink shows save progress and conflicts in the window chrome. Retryable save failures expose a retry action that schedules the current dirty revision through the serialized autosave queue.

Canonical-path locks serialize physical writes across workspace instances. Independently opened views still own separate buffers; a stale fingerprint stops the later write as a conflict instead of rebasing it.

Regression coverage includes composition ranges inside combining graphemes, mapped segments outside leaf bounds, insertion at a leaf boundary shifting the following leaf, and oversized selections staying within the bounded IME surrounding window.

Typing undo groups now derive their style key from the insertion boundary and affinity. Regression coverage verifies upstream/downstream grouping at a strong-format boundary.

Coordinate boundaries now use `VisibleByte` in editor anchors and `VisibleByte`/`PlatformUtf16` wrappers when converting GPUI text-input ranges. Inline segment, inline syntax, leaf, and core `Splice` source ranges use shared `SourceByte` from `graphite-core`. Block source ranges remain raw `usize` at parser boundaries.

Inline math, images, and footnotes keep their rendered object between editable text fragments. Math uses one atomic navigation stop; unavailable math never falls back to TeX text.

Windows smoke check (2026-12-13) verified caret clicks, emoji typing in a bold list, link-label editing, heading typing, undo, LF autosave, and mixed-line-ending protection. Full pointer drag/selection behavior remains unverified. The GPUI tree code exposes a focus-tracked Markdown text input, visible text, and selection; native screen-reader focus/selection remains unverified. Native IME, focus-layout parity, and close-during-save flows remain unverified. Input-to-paint p95 targets remain unmeasured. Mixed-ending files stay unchanged on disk; recovery remains available and close/reload/rename require a Save As copy. Math, diagrams, charts, images, and footnotes remain atomic; executable MDX is not evaluated. Treat the detailed verification gates below as open until exercised.

Dismiss hides an external-change notice only; conflict protection remains active until reload or Save As resolves it.

### Parser microbenchmark

Locked `benchmark_local_paragraph_reparse_against_full_parse` run, 2026-12-13. Times are p50 of five iterations; snapshot-local includes the copied parser snapshot, in-place patch excludes cache cloning. This measures parser and map work only, not input-to-paint or save latency.

| Source bytes | Snapshot-local p50 | In-place patch p50 | Full parse p50 |
| ---: | ---: | ---: | ---: |
| 100,050 | 3,352 µs | 130 µs | 8,455 µs |
| 1,000,086 | 40,167 µs | 2,782 µs | 92,224 µs |

## Interaction contract

Opening a writable Markdown document immediately allows editing. A single click places the caret at the visible glyph. Drag selects across formatting and blocks. Typing changes the rendered text directly. No edit button, source view, block replacement input, focus border, extra padding, or change in wrapping on focus. Selection, caret and composition underline are the only additions to the page. Keep existing document chrome, scroll position, typography, colors, image sizing and spacing.

Example acceptance case. Click between the second and third letters of a bold word in a list, insert an emoji, arrow through the remaining letters into a link, edit its label, then click a heading and continue typing. The list marker, bold style, link destination and heading remain intact. No confirmation or save between clicks. Undo twice from the heading traverses edits in document order.

| Gesture | Result |
| --- | --- |
| Click, Shift-click, double-click, triple-click | Place caret, extend selection, select word, select paragraph |
| Click link label | Edit label. Ctrl-click follows through the existing link policy. Expose Open link on the context menu and keyboard. |
| Click checkbox | Toggle through the same undo and save pipeline as typing. Dragging text never toggles a task. |
| Enter, Shift+Enter | Split structurally, insert a hard break where supported |
| Escape | Dismiss one transient Ink overlay first; otherwise cancel active composition, then collapse a selection. Never discard committed typing. |
| Ctrl+S, Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Flush latest revision, undo, redo. Respect configured shortcuts. |
| Ctrl+B, Ctrl+I, Ctrl+K | Apply or remove formatting, edit link metadata in a small anchored control. No markup shown. |
| Paste | Insert literal visible text. Multiline paste follows block split rules. Copy exports visible text, never hidden syntax. |

Use the same behavior for .mdx and every existing DocumentKind::Markdown extension. Preserve plain text, JSON, PDF, standalone viewer and Trace Skills behavior. Ink MDX means the existing Markdown dialect with specialized blocks. Never evaluate JSX, imports, expressions or embedded scripts.

## Existing implementation and changes

Paths below are relative to src-gpui/src unless specified.

| Current owner | Keep | Change |
| --- | --- | --- |
| typeset/workspace.rs | Tab routing, virtual list, outline, disk checks | Remove Ink's prose_mode, toggle_prose_mode, ActiveProseEdit, edit button and save-before-next-click gates. Stop gating checkboxes on mode and clean state. |
| typeset/reader.rs | render_block, style traversal, link policy, media caches | Give render_prose a document interaction handle. Use the same styled runs and layout for focused and unfocused Ink. Bypass the global ReaderTextSelection for editable documents. |
| typeset/prose.rs | EditableProse layout and hit-testing techniques, rewrite fixtures | Current mouse handling clamps to a single run. ProseTarget::find reparses a fragment and matches run ordinals. rewrite rejects blank or multiline text. Keep ProseDraft and legacy callbacks available to atlas/workspace.rs and atlas/view.rs. |
| typeset/markdown.rs, document_model.rs | Parser options, block model, existing offsets and normalization | Capture inline spans during the authoritative parse. Block ranges alone cannot map visible characters to source. |
| ui/text_input.rs | Grapheme navigation and UTF conversion helpers | Use a document input handler with actual wrapped layout geometry. Keep generic TextInput behavior unchanged. |
| typeset/tabs.rs, session.rs, files.rs | Source, saved snapshot, encoding, recovery and fingerprint APIs | One revision history and save queue per document. flush_pending_saves currently only persists tabs. |
| app/actions.rs, app/shell.rs | Shortcut routing and close guards | Replace Ink calls to save_prose with explicit save or lifecycle handling. Scope CommitProseEdit to legacy consumers. |

## 1. Build a lossless map between displayed text and source

Keep the normalized UTF-8 source authoritative. Render a projection derived from that source. Never serialize the whole document model back to Markdown. It omits details such as delimiter spelling and link titles.

Proposed Rust contracts, simplified. Use distinct newtypes to prevent mixing coordinate systems.

```rust
struct Anchor {
    leaf: LeafId,
    visible_byte: VisibleByte,
    affinity: Affinity,
}
struct Selection { anchor: Anchor, head: Anchor }
struct Segment {
    visible: Range<VisibleByte>,
    source: Range<SourceByte>,
    kind: SegmentKind,
    marks: Vec<MarkId>,
}
enum SegmentKind { Literal, Decoded, SoftBreak, HardBreak, Object }
struct Splice { range: Range<SourceByte>, expected: String, insert: String }
struct Transaction {
    base_revision: u64,
    edits: Vec<Splice>,
    before: Selection,
    after: Selection,
}
```

- A leaf is a text layout unit such as a heading, paragraph, list paragraph or table cell. Record parent path, enclosing list and quote prefixes, top-level list item index for remeasurement, visible text, segments and valid insertion boundaries. Allocate IDs per tab. Preserve IDs through edits using transaction lineage. On split keep the left ID, on join keep the survivor. Never identify a leaf by its text, slug or absolute offset.
- Extend parse_markdown_to_document with a mapped variant. Consume pulldown-cmark offset events once. Compose body_start_offset and the existing normalize_latex_delimiters offset translation before recording any span. Carry origin metadata through merged text events, callout extraction, footnotes and table parsing. Store maps alongside the Document in TypesetDocumentCache. Keep the old entry point for read-only callers.
- Track start/end events for strong, emphasis, strike and links. Record opening and closing syntax separately from payload. Hide delimiters, list prefixes, heading markers, link destinations and titles from caret stops. Store exact source slices for unchanged syntax. A transformed entity or escape can occupy multiple source bytes per visible character. Split at decoded boundaries, with explicit start/end mappings. Treat indivisible decoded sequences as units or re-encode just that sequence on an interior edit.
- Generate displayed offsets from the same traversal that builds styled runs. Include actual displayed soft breaks and object positions. Assert the mapped string equals layout input. For mixed math and prose, register separate text fragment geometries under one leaf, with atomic object stops between fragments. Prevent an unsupported child from disabling adjacent words.
- At a formatting boundary retain upstream or downstream affinity from the click or direction of travel. For example, in `A **bold** Z`, visible bytes 2..6 map to source bytes 4..8. Visible offset 6 maps to 8 inside bold or 10 outside. Inserting at 8 extends bold. Inserting at 10 preserves regular weight. Replacing the middle letters changes only bytes 5..7.
- Maintain three separate units. GPUI layout uses visible UTF-8 byte offsets, source patches use normalized UTF-8 byte offsets, and platform input uses UTF-16 code units. Snap navigation to extended grapheme boundaries across runs. Validate every range before slicing. Never use glyph count as a byte count.

## 2. Make one GPUI input surface per tab

Add typeset/editor.rs for an InkEditor entity and typeset/editor_element.rs for painting and pointer dispatch. Keep focus, selection, preferred horizontal position, composition, pending marks and caret blink on the entity. Retain entities by tab ID outside the virtualized rows. Keep one mutable source owner. Move Markdown working content into the session or borrow the tab buffer through a single reducer, never maintain two independently editable strings.

1. Mount a persistent focusable host around the existing list. Register ElementInputHandler once for the focused host. Each visible leaf reports its current layout, clipped bounds, scroll transform, revision and frame during prepaint or paint. Expire stale entries on layout changes and row recycling. Do not store a Window reference.
2. Delegate sizing and drawing to the existing StyledText layout. Use index_for_position for hits and position_for_index for caret geometry. Derive selection rectangles per wrapped line, including partial first and last lines. Paint selection behind text, composition underline and themed caret above it. Use line height from that layout. Empty leaves need a real line box and a zero-width insertion stop without adding a character to the file.
3. Track drag at window level until mouse-up. Clip at viewport edges and autoscroll while dragging. Resolve offscreen selection by ordered leaf IDs. Scroll an offscreen keyboard target into view, then finish geometry-dependent movement after layout. Preserve preferred x for Up and Down. Home and End use visual lines. Left and Right traverse graphemes and leaf boundaries.
4. Implement EntityInputHandler using a bounded surrounding-text window with an explicit document origin. Include logical line separators and object placeholders in the platform projection only. Map selected_text_range, text_for_range, marked_text_range, replace_text_in_range, replace_and_mark_text_in_range, unmark_text, bounds_for_range and character_index_for_point against the same snapshot. Return actual clamped ranges. Use wrapped geometry for candidate windows. Do not move the surrounding window during composition.
5. Preview IME updates as transient styled text. Commit once through the reducer, producing one undo entry. Cancel restores the previous selection. Prevent autosave, shortcuts or tab changes from recording partial composition. Route keys to palette, rename field or other focused controls first. Avoid handling printable keydown twice.

## 3. Translate editing intent into safe source patches

Place deterministic range validation, splice application and inverse generation in crates/graphite-core/src/document_edits.rs. Keep GPUI types out of core. Build Markdown-specific operations alongside the existing parser in typeset/ initially. If moving parser logic into core, move the shared parser and tests together. Avoid a second Markdown dialect or new runtime dependency.

1. Resolve an intent against the current revision and selection. Reject stale IDs, mismatched expected slices, invalid boundaries or overlapping splices. Sort and apply from highest byte offset downward. Calculate inverse ranges in post-edit coordinates. Commit all edits or none.
2. For ordinary insertion inside a literal segment, patch just that span. For reserved punctuation, try literal insertion first, then minimal context-specific escapes. Guard line-start headings, list markers, reference links, table pipes, backslashes, entities and math delimiters. Preserve code payload literally. Do not encode an entire run because one character needs escaping.
3. For a selection spanning styles, trim intersecting text segments, remove fully emptied wrappers and insert replacement once using the start affinity. Preserve partially selected links and marks. Delete a whole link wrapper only when its entire label is removed. Keep reference definitions intact. Validate flanking whitespace and nested delimiters. Split or merge marks only within the affected envelope.
4. For structural commands, expand to the smallest enclosing syntax that can change, including adjacent blocks when blank lines matter. Validate candidate parsing against expected visible content, marks, block kinds and protected metadata. Recheck document-wide references and heading slugs where needed. If validation fails, keep the original source and selection, with a short actionable notice. Never fall back to displaying source.
5. Update selection using a position transform for each splice and explicit split or join mappings. Preserve reverse selections on undo. Group adjacent typing of the same style within a proposed 750 ms idle interval. Break groups on navigation, paste, composition, formatting and structural edits. Cap history by bytes. Saving never clears undo history.

| Content | Editing rules |
| --- | --- |
| Empty file or final empty paragraph | Render a virtual insertion line. Materialize Markdown on first input. Keep transient empty rows across reparse while focused. Never persist placeholder characters. |
| Paragraph and heading | Enter splits a paragraph or creates a normal paragraph after a heading. Preserve ATX or Setext syntax on the retained heading. Backspace at a compatible boundary joins blocks. Handle empty headings explicitly. |
| Emphasis, strike, links and inline code | Split and reopen marks at structural splits. Extend code delimiters when needed. Anchor link editing to the selected label. Preserve destination and title on text edits. |
| Lists, tasks, quotes and callouts | Continue existing indentation and marker convention. New tasks start unchecked. Enter on an empty item outdents one level or exits. Preserve quote depth and callout header. Tab and Shift+Tab adjust list nesting. |
| Tables | Tab and Shift+Tab move cells. Enter moves down. Escape literal pipes. Preserve alignment row and surrounding padding. Support rectangular paste only with validated dimensions. Reject ambiguous multi-cell replacements atomically. |
| Fenced code | Edit the visible highlighted body in place. Enter inserts a literal newline. Preserve language, filename and highlights. Lengthen both fences when pasted content could close the fence. |
| Math, diagrams, charts, images and footnotes | Initially treat rendered objects as atomic. Allow navigation and explicit whole-object selection. Add direct editing separately using equation nodes, diagram labels, chart fields, image metadata and footnote bodies. Preserve unknown fields. Never expose TeX, diagram definitions or JSON as a fallback. |
| Frontmatter and inert HTML | Preserve untouched. Only expose fields with an existing safe visual representation and a validated inverse mapping. |

For unsupported cross-container operations, keep the selection and explain which boundary prevents the operation. Never silently drop an object, flatten a table or strip a link. Arbitrary executable MDX and general-purpose visual equation or diagram authoring require separate specifications.

## 4. Keep typing responsive and layout stable

- First implement a full-parse reference path for correctness tests. On the interactive path, apply simple edits to the active leaf projection immediately. Recompute that leaf's runs and offsets, invalidate only its top-level list row with remeasure_items, and preserve a scroll anchor consisting of leaf ID and viewport y. Never invoke refresh_active_tab_artifacts or hash the entire source for caret movement.
- Reparse structural envelopes with parent context. Fall back to a worker parse for ambiguous constructs, global references, changed fence boundaries or invalid maps. Keep the active projection visible while pending. Queue dependent intents in order when their target cannot yet be resolved. Validate before persisting. On failure restore the last validated snapshot and retain pending text for retry.
- Tag results with document identity, open generation and revision. Discard stale results. Reconcile IDs and selection before publishing a new cache. Keep unchanged image, raster, math, PDF and visualization work out of the typing path. Refresh the outline and duplicate heading slugs from the accepted revision.
- Start with existing strings and measured splice costs. Benchmark large documents before considering a rope. Proposed release targets on a documented Windows reference machine are p95 input-to-paint under 16.7 ms for ordinary typing in a 100 KB fixture and under 33 ms at 1 MB. Measure separately from save latency. Record timings and sizes only.

## 5. Save, recover and handle conflicts

Proposed default is autosave after 750 ms idle with immediate Ctrl+S. Switching tabs keeps the draft alive and requests a flush without blocking focus. Caret movement never writes. Reuse files::save_text_file and graphite_core::documents::save_text_document with expected fingerprint, original line ending, BOM and overwrite_conflict=false.

1. Track working revision, last validated revision, saved snapshot, disk fingerprint, in-flight snapshot and newest queued revision. Dirty means working content differs from saved content. Undo to the saved content clears dirty unless a different write is still in flight.
2. Serialize writes per canonical path across Ink views. Snapshot validated content on dispatch. If revision 12 saves while 13 is typed, acknowledge 12, advance the fingerprint, retain 13 and save it against the new fingerprint. Never overwrite the working buffer with a completion. Ignore results from a different open generation. Include checkbox edits in the same queue.
3. Persist dirty drafts through save_recovery_draft on a short debounce and flush on lifecycle transitions. Order draft writes and deletion so a late completion cannot erase newer work. Delete only once the newest draft is safely saved or explicitly discarded. session.rs restores drafts detached from disk. Keep that protection and provide Save As for detached drafts.
4. Stop autosave on EXTERNAL_CONFLICT, FILE_NOT_FOUND or I/O failure. Preserve selection, undo and recovery. Offer Save a copy, Retry where valid, or Reload with explicit discard confirmation. Suppress false external-change notices during owned writes, then recheck disk. Never silently rebase on a changed fingerprint.
5. Audit close tab, close others, close right, rename, reload, workspace switch, window close, tray and quit in workspace.rs and app/shell.rs. Replace synchronous boolean guards with a pending action resumed after successful flush. On failure keep the document open. Persisting tab metadata alone cannot acknowledge a save.
6. Core currently normalizes line endings to LF and reapplies one detected convention. Promise exact preservation outside splices in normalized source and disk round trips for uniform LF or CRLF with or without BOM. For mixed endings, retain per-line endings in core before enabling automatic writes to those files. Test preservation of the final newline independently.

## 6. Implementation sequence and release gates

| Order | Deliverable | Gate |
| --- | --- | --- |
| 1 | Capture reader baselines and add parser maps plus core splice tests | Every editable visible boundary maps safely. Untouched source survives round trips. |
| 2 | Wire the persistent host, selection and IME for headings and paragraphs | Click, drag and type across bold and links. Focus alone produces identical glyph positions and row heights. |
| 3 | Add history, autosave, recovery, conflicts and lifecycle guards | Delayed writes, rapid tab switching, external changes and failed closes lose no edits. |
| 4 | Add structural commands, lists, tasks, tables, code and formatting | Enter, deletion, multiline paste and undo round-trip through the real parser. |
| 5 | Enable by default for Markdown and remove Ink-only mode plumbing | No source fallback or mode toggle anywhere in Ink. Trace Skills and other document kinds retain existing behavior. |
| 6 | Expand specialized visual editing one object type at a time | Each supported field has a reversible source mapping and visual tests. Document remaining atomic objects explicitly. |

Keep intermediate integration behind test-only construction until save safety is complete. Avoid a user-visible transitional mode.

### Verification

- Extend typeset/tests.rs and prose.rs fixtures with repeated words, nested marks, escaped punctuation, entities, reference links defined elsewhere, adjacent math, frontmatter, callouts, duplicate headings, empty cells, emoji families, combining accents, Arabic and mixed-direction lines. Use examples/example.mdx plus synthetic documents. Never log private text.
- Run deterministic edit sequences against the full-parse reference. After each transaction compare visible content, protected spans and structure. Undo all to exact starting source, then redo all to exact final source. Inject stale parse, save and reload completions, permission failures, deleted files and late draft writes.
- In the running Windows GPUI app, compare focused and unfocused captures at multiple widths and DPI scales with caret and selection masked. Exercise wrapped dragging, offscreen selection, keyboard-only navigation, IME placement and cancellation, context menus, outline jumps, checkbox edits, tab restore, crash recovery and close during a pending save. Verify accessibility focus and selection reporting. Repeat native input checks on Fedora where available.
- Run the repository format, test and Clippy checks from README.md across core, CLI and GPUI with lockfiles where available. Update architecture, decisions, development notes and memory for changed boundaries or verified baselines. Record measured performance and any unverified platform behavior.
