<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Compartment, EditorState } from "@codemirror/state";
  import type { EditorView } from "@codemirror/view";

  interface Props {
    value: string;
    readOnly?: boolean;
    wordWrap?: boolean;
    fontSizePx?: number;
    onchange: (nextValue: string) => void;
    onSaveShortcut?: () => void;
  }

  let {
    value,
    readOnly = false,
    wordWrap = true,
    fontSizePx = 14,
    onchange,
    onSaveShortcut,
  }: Props = $props();

  let hostEl = $state<HTMLDivElement | null>(null);
  let loadingEditor = $state(true);
  let loadError = $state<string | null>(null);

  let view: EditorView | null = null;
  let wrapCompartment: Compartment | null = null;
  let readOnlyCompartment: Compartment | null = null;
  let wrapExtFactory: (() => import("@codemirror/state").Extension) | null =
    null;
  let readOnlyExtFactory:
    ((ro: boolean) => import("@codemirror/state").Extension) | null = null;
  let ignoreNextSync = false;

  export function insertText(snippet: string): void {
    if (view) {
      const sel = view.state.selection.main;
      view.dispatch({
        changes: { from: sel.from, to: sel.to, insert: snippet },
        selection: { anchor: sel.from + snippet.length },
      });
      view.focus();
      return;
    }
    onchange(value ? `${value}\n${snippet}` : snippet);
  }

  function wrapSelection(
    editorView: EditorView,
    prefix: string,
    suffix: string,
    placeholder: string,
  ): boolean {
    const sel = editorView.state.selection.main;
    const selected = editorView.state.sliceDoc(sel.from, sel.to);
    const inner = selected || placeholder;
    const insert = `${prefix}${inner}${suffix}`;
    editorView.dispatch({
      changes: { from: sel.from, to: sel.to, insert },
      selection: {
        anchor: sel.from + prefix.length,
        head: sel.from + prefix.length + inner.length,
      },
    });
    return true;
  }

  onMount(async () => {
    try {
      const [
        { Compartment: CmCompartment, EditorState: CmState },
        {
          EditorView: CmView,
          drawSelection,
          highlightActiveLine,
          keymap,
          lineNumbers,
          rectangularSelection,
        },
        { defaultKeymap, history, historyKeymap, indentWithTab },
        { search, searchKeymap },
        { defaultHighlightStyle, indentUnit, syntaxHighlighting },
        { markdown },
      ] = await Promise.all([
        import("@codemirror/state"),
        import("@codemirror/view"),
        import("@codemirror/commands"),
        import("@codemirror/search"),
        import("@codemirror/language"),
        import("@codemirror/lang-markdown"),
      ]);

      if (!hostEl) return;

      wrapCompartment = new CmCompartment();
      readOnlyCompartment = new CmCompartment();
      wrapExtFactory = () => (wordWrap ? CmView.lineWrapping : []);
      readOnlyExtFactory = (ro: boolean) => CmState.readOnly.of(ro);

      const theme = CmView.theme({
        "&": {
          height: "100%",
          backgroundColor: "var(--color-bg-surface)",
          color: "var(--color-text-primary)",
          fontFamily: "var(--font-mono)",
          fontSize: `var(--editor-font-size, ${fontSizePx}px)`,
        },
        ".cm-scroller": {
          overflow: "auto",
          fontFamily: "var(--font-mono)",
        },
        ".cm-content": {
          padding: "var(--space-4) 0",
          caretColor: "var(--color-accent)",
        },
        ".cm-gutters": {
          backgroundColor: "var(--color-bg-surface)",
          color: "var(--color-text-muted)",
          borderRight: "var(--border-subtle)",
        },
        ".cm-activeLine": {
          backgroundColor: "var(--color-bg-subtle)",
        },
        ".cm-cursor": {
          borderLeftColor: "var(--color-accent)",
        },
      });

      const formattingKeymap = keymap.of([
        {
          key: "Mod-s",
          run: () => {
            onSaveShortcut?.();
            return true;
          },
        },
        {
          key: "Mod-b",
          run: (v) => wrapSelection(v, "**", "**", "bold"),
        },
        {
          key: "Mod-i",
          run: (v) => wrapSelection(v, "*", "*", "italic"),
        },
        {
          key: "Mod-Shift-k",
          run: (v) => wrapSelection(v, "`", "`", "code"),
        },
        {
          key: "Mod-l",
          run: (v) => wrapSelection(v, "[", "](https://)", "link"),
        },
      ]);

      const state: EditorState = CmState.create({
        doc: value,
        extensions: [
          lineNumbers(),
          highlightActiveLine(),
          drawSelection(),
          rectangularSelection(),
          CmState.allowMultipleSelections.of(true),
          history(),
          search(),
          indentUnit.of("  "),
          markdown(),
          syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
          theme,
          wrapCompartment.of(wrapExtFactory()),
          readOnlyCompartment.of(readOnlyExtFactory(readOnly)),
          formattingKeymap,
          keymap.of([
            indentWithTab,
            ...defaultKeymap,
            ...historyKeymap,
            ...searchKeymap,
          ]),
          CmView.updateListener.of((update) => {
            if (update.docChanged) {
              ignoreNextSync = true;
              onchange(update.state.doc.toString());
            }
          }),
        ],
      });

      view = new CmView({
        state,
        parent: hostEl,
      });
      loadingEditor = false;
    } catch (err) {
      loadError =
        err instanceof Error ? err.message : "Failed to initialize editor";
      loadingEditor = false;
    }
  });

  $effect(() => {
    const nextDoc = value;
    if (!view) return;
    if (ignoreNextSync) {
      ignoreNextSync = false;
      return;
    }
    const current = view.state.doc.toString();
    if (current !== nextDoc) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: nextDoc },
      });
    }
  });

  $effect(() => {
    if (view && wrapCompartment && wrapExtFactory) {
      view.dispatch({
        effects: wrapCompartment.reconfigure(wordWrap ? wrapExtFactory() : []),
      });
    }
  });

  $effect(() => {
    if (view && readOnlyCompartment && readOnlyExtFactory) {
      view.dispatch({
        effects: readOnlyCompartment.reconfigure(readOnlyExtFactory(readOnly)),
      });
    }
  });

  onDestroy(() => {
    view?.destroy();
    view = null;
  });
</script>

<div class="editor-shell" style={`--editor-font-size: ${fontSizePx}px;`}>
  {#if loadError}
    <div class="editor-error" role="alert">
      <p>CodeMirror failed to load ({loadError}). Using plain text fallback:</p>
      <textarea
        class="fallback-textarea"
        {value}
        readonly={readOnly}
        oninput={(e) => onchange((e.target as HTMLTextAreaElement).value)}
      ></textarea>
    </div>
  {:else}
    {#if loadingEditor}
      <div class="editor-loading">Loading Markdown editor…</div>
    {/if}
    <div bind:this={hostEl} class="editor-host"></div>
  {/if}
</div>

<style>
  .editor-shell {
    height: 100%;
    min-height: 22rem;
    display: flex;
    flex-direction: column;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    overflow: hidden;
  }

  .editor-host {
    flex: 1;
    min-height: 0;
    font-size: var(--editor-font-size, 14px);
  }

  .editor-host :global(.cm-editor) {
    height: 100%;
    font-size: var(--editor-font-size, 14px);
  }

  .editor-loading {
    padding: var(--space-3);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .editor-error {
    padding: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    font-size: var(--text-xs);
    color: var(--color-status-error);
  }

  .fallback-textarea {
    width: 100%;
    min-height: 18rem;
    font-family: var(--font-mono);
    font-size: var(--editor-font-size, 14px);
    padding: var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
  }
</style>
