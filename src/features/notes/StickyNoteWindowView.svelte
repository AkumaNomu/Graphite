<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { applyAppearance } from "../../app/theme.ts";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    closeStickyNoteWindow,
    getStickyNote,
    updateStickyNote,
  } from "../../lib/ipc/notes.ts";
  import { fetchSettings } from "../../lib/ipc/storage.ts";
  import type { NoteColor, StickyNoteRecord } from "../../lib/ipc/types.ts";
  import { extractChecklistItems, toggleChecklistLine } from "./notesCore.ts";

  interface Props {
    noteId: string;
  }

  let { noteId }: Props = $props();

  let note = $state<StickyNoteRecord | null>(null);
  let title = $state("");
  let content = $state("");
  let color = $state<NoteColor>("default");
  let alwaysOnTop = $state(true);
  let saveState = $state<"idle" | "saving" | "saved">("idle");
  let error = $state<StructuredError | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  const checklist = $derived(extractChecklistItems(content));
  const colors: readonly NoteColor[] = [
    "default",
    "amber",
    "sage",
    "sky",
    "rose",
    "slate",
  ];

  async function persistNow(): Promise<void> {
    if (!note) return;
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    saveState = "saving";
    try {
      note = await updateStickyNote({
        id: note.id,
        title,
        content,
        color,
        alwaysOnTop,
      });
      saveState = "saved";
    } catch (err) {
      error = classifyError(err, { source: `sticky:${noteId}` });
      saveState = "idle";
    }
  }

  function scheduleAutosave(): void {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
    }
    saveTimer = setTimeout(() => {
      void persistNow();
    }, 350);
  }

  onMount(async () => {
    try {
      const [settings, loaded] = await Promise.all([
        fetchSettings().catch(() => null),
        getStickyNote(noteId),
      ]);
      if (settings) {
        applyAppearance(settings.appearance);
      }
      note = loaded;
      title = loaded.title;
      content = loaded.content;
      color = loaded.color;
      alwaysOnTop = loaded.alwaysOnTop;
    } catch (err) {
      error = classifyError(err, { source: `sticky:${noteId}:load` });
    }
  });

  onDestroy(() => {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
    }
  });
</script>

<main class={`sticky-shell tone-${color}`}>
  <header class="sticky-bar">
    <input
      type="text"
      class="sticky-title-input"
      placeholder="Note title (optional)"
      bind:value={title}
      oninput={scheduleAutosave}
      onblur={() => void persistNow()}
    />

    <div class="sticky-controls">
      <button
        type="button"
        class="sticky-btn"
        class:is-pinned={alwaysOnTop}
        title="Toggle always on top"
        onclick={() => {
          alwaysOnTop = !alwaysOnTop;
          void persistNow();
        }}
      >
        {alwaysOnTop ? "Pinned" : "Pin"}
      </button>
      <button
        type="button"
        class="sticky-btn"
        title="Insert checklist item"
        onclick={() => {
          content = content ? `${content.trimEnd()}\n- [ ] ` : "- [ ] ";
          scheduleAutosave();
        }}
      >
        + Task
      </button>
      <button
        type="button"
        class="sticky-btn"
        title="Close note window (keeps note saved)"
        onclick={async () => {
          await persistNow();
          await closeStickyNoteWindow(noteId);
        }}
      >
        Hide
      </button>
    </div>
  </header>

  <div class="color-strip" role="group" aria-label="Note color">
    {#each colors as swatch (swatch)}
      <button
        type="button"
        class={`swatch swatch-${swatch}`}
        class:is-active={color === swatch}
        aria-label={`Color ${swatch}`}
        onclick={() => {
          color = swatch;
          void persistNow();
        }}
      ></button>
    {/each}
    <span class="save-pill">
      {saveState === "saving"
        ? "Saving…"
        : saveState === "saved"
          ? "Saved"
          : ""}
    </span>
  </div>

  {#if error}
    <div class="sticky-error" role="alert">{error.message}</div>
  {/if}

  <textarea
    class="sticky-editor"
    placeholder="Quick note or Markdown checklist (- [ ] task)…"
    bind:value={content}
    oninput={scheduleAutosave}
    onblur={() => void persistNow()}
  ></textarea>

  {#if checklist.length > 0}
    <div class="checklist-strip" aria-label="Quick checklist">
      {#each checklist as item (item.lineIndex)}
        <label class="checklist-row">
          <input
            type="checkbox"
            checked={item.checked}
            onchange={() => {
              content = toggleChecklistLine(content, item.lineIndex);
              void persistNow();
            }}
          />
          <span class:is-done={item.checked}>{item.text}</span>
        </label>
      {/each}
    </div>
  {/if}
</main>

<style>
  .sticky-shell {
    height: 100vh;
    padding: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    background-color: var(--color-bg-surface);
  }

  .sticky-shell.tone-amber {
    background-color: color-mix(in srgb, var(--color-bg-surface) 88%, #f59e0b);
  }

  .sticky-shell.tone-sage {
    background-color: color-mix(in srgb, var(--color-bg-surface) 88%, #22c55e);
  }

  .sticky-shell.tone-sky {
    background-color: color-mix(in srgb, var(--color-bg-surface) 88%, #3b82f6);
  }

  .sticky-shell.tone-rose {
    background-color: color-mix(in srgb, var(--color-bg-surface) 88%, #f43f5e);
  }

  .sticky-shell.tone-slate {
    background-color: color-mix(in srgb, var(--color-bg-surface) 88%, #64748b);
  }

  .sticky-bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .sticky-title-input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    padding: var(--space-1) 0;
  }

  .sticky-controls {
    display: flex;
    gap: var(--space-1);
  }

  .sticky-btn {
    padding: 0.15rem var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .sticky-btn.is-pinned {
    border-color: var(--color-accent);
    color: var(--color-accent);
  }

  .color-strip {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .swatch {
    width: 0.85rem;
    height: 0.85rem;
    border-radius: 50%;
    border: var(--border-strong);
    padding: 0;
  }

  .swatch.is-active {
    outline: 2px solid var(--color-accent);
    outline-offset: 1px;
  }

  .swatch-default {
    background-color: var(--color-bg-surface);
  }
  .swatch-amber {
    background-color: #f59e0b;
  }
  .swatch-sage {
    background-color: #22c55e;
  }
  .swatch-sky {
    background-color: #3b82f6;
  }
  .swatch-rose {
    background-color: #f43f5e;
  }
  .swatch-slate {
    background-color: #64748b;
  }

  .save-pill {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .sticky-editor {
    flex: 1;
    min-height: 0;
    width: 100%;
    resize: none;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: var(--space-2);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-family: var(--font-sans);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .checklist-strip {
    max-height: 6.5rem;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding-top: var(--space-1);
    border-top: var(--border-subtle);
    font-size: var(--text-xs);
  }

  .checklist-row {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .is-done {
    text-decoration: line-through;
    color: var(--color-text-muted);
  }

  .sticky-error {
    font-size: var(--text-xs);
    color: var(--color-status-error);
  }
</style>
