<script lang="ts">
  import { tick } from "svelte";
  import { openStickyNoteWindow } from "../lib/ipc/notes.ts";
  import { openProjectUrl } from "../lib/ipc/projects.ts";
  import { searchWorkspace } from "../lib/ipc/search.ts";
  import type { SearchHit } from "../lib/ipc/types.ts";
  import {
    filterPaletteCommands,
    type PaletteCommand,
    type PaletteCommandAction,
  } from "./paletteCore.ts";
  import { featureRegistry } from "./registry.ts";
  import { workspaceIntent } from "./workspaceIntent.svelte.ts";

  interface Props {
    open: boolean;
    onClose: () => void;
    onNavigate: (featureId: string) => void;
    onExecuteAction: (action: PaletteCommandAction) => Promise<void>;
  }

  let { open, onClose, onNavigate, onExecuteAction }: Props = $props();

  let query = $state("");
  let activeIndex = $state(0);
  let searchHits = $state<SearchHit[]>([]);
  let inputEl: HTMLInputElement | undefined = $state();
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  const baseCommands = $derived.by((): readonly PaletteCommand[] => {
    const navCommands: PaletteCommand[] = featureRegistry.navItems.map((f) => ({
      id: `nav:${f.id}`,
      title: `Go to ${f.nav?.label ?? f.name}`,
      category: "Navigation",
      keywords: [f.id, f.description],
      ...(f.nav?.shortcutHint ? { shortcutHint: f.nav.shortcutHint } : {}),
      action: { type: "navigate", featureId: f.id },
    }));

    return [
      ...navCommands,
      {
        id: "doc:new",
        title: "New Markdown Document",
        category: "Documents",
        keywords: ["file", "create", "editor"],
        action: { type: "new_document" },
      },
      {
        id: "doc:open",
        title: "Open Document from Disk…",
        category: "Documents",
        keywords: ["file", "browse", "markdown"],
        action: { type: "open_document_dialog" },
      },
      {
        id: "note:quick",
        title: "Create Quick Sticky Note",
        category: "Notes",
        keywords: ["sticky", "capture", "floating"],
        action: { type: "create_quick_note" },
      },
      {
        id: "ws:sidebar",
        title: "Toggle Workspace Sidebar",
        category: "Workspace",
        keywords: ["focus", "collapse", "expand", "layout"],
        shortcutHint: "Ctrl+B",
        action: { type: "toggle_sidebar" },
      },
      {
        id: "ws:reindex",
        title: "Rebuild Workspace Search Index",
        category: "Workspace",
        keywords: ["fts5", "sqlite", "refresh", "search"],
        action: { type: "rebuild_search_index" },
      },
      {
        id: "theme:system",
        title: "Appearance: Follow System",
        category: "Appearance",
        keywords: ["theme", "mode"],
        action: { type: "set_appearance", appearance: "system" },
      },
      {
        id: "theme:light",
        title: "Appearance: Light Theme",
        category: "Appearance",
        keywords: ["theme", "day"],
        action: { type: "set_appearance", appearance: "light" },
      },
      {
        id: "theme:dark",
        title: "Appearance: Dark Theme",
        category: "Appearance",
        keywords: ["theme", "night"],
        action: { type: "set_appearance", appearance: "dark" },
      },
    ];
  });

  const matchingCommands = $derived(filterPaletteCommands(baseCommands, query));

  type PaletteRow =
    | { readonly kind: "command"; readonly cmd: PaletteCommand }
    | { readonly kind: "hit"; readonly hit: SearchHit };

  const allRows = $derived.by((): readonly PaletteRow[] => [
    ...matchingCommands.map((cmd) => ({ kind: "command" as const, cmd })),
    ...searchHits.map((hit) => ({ kind: "hit" as const, hit })),
  ]);

  $effect(() => {
    if (open) {
      query = "";
      searchHits = [];
      activeIndex = 0;
      void tick().then(() => inputEl?.focus());
    }
  });

  function handleQueryInput(next: string): void {
    query = next;
    activeIndex = 0;
    if (debounceTimer !== null) {
      clearTimeout(debounceTimer);
    }
    if (!next.trim()) {
      searchHits = [];
      return;
    }
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      void searchWorkspace(next, "all", 12)
        .then((res) => {
          searchHits = [...res.hits];
        })
        .catch(() => {
          searchHits = [];
        });
    }, 110);
  }

  async function triggerRow(row: PaletteRow): Promise<void> {
    onClose();
    if (row.kind === "command") {
      await onExecuteAction(row.cmd.action);
      return;
    }

    const hit = row.hit;
    switch (hit.kind) {
      case "project":
      case "task":
        workspaceIntent.requestSelectProject(hit.projectId ?? hit.itemId);
        onNavigate("projects");
        break;
      case "document":
        workspaceIntent.requestOpenDocument(hit.target ?? hit.itemId);
        onNavigate("documents");
        break;
      case "note":
        try {
          await openStickyNoteWindow(hit.itemId);
        } catch {
          onNavigate("notes");
        }
        break;
      case "inbox":
        if (hit.target) {
          workspaceIntent.requestOpenDocument(hit.target);
          onNavigate("documents");
        }
        break;
      case "resource":
        if (
          hit.target &&
          (hit.target.startsWith("https://") ||
            hit.target.startsWith("http://"))
        ) {
          await openProjectUrl(hit.target);
        } else if (hit.projectId) {
          workspaceIntent.requestSelectProject(hit.projectId);
          onNavigate("projects");
        }
        break;
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (allRows.length > 0) {
        activeIndex = (activeIndex + 1) % allRows.length;
      }
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      if (allRows.length > 0) {
        activeIndex = (activeIndex - 1 + allRows.length) % allRows.length;
      }
      return;
    }
    if (event.key === "Enter") {
      const selected = allRows[activeIndex];
      if (selected) {
        event.preventDefault();
        void triggerRow(selected);
      }
    }
  }
</script>

{#if open}
  <div
    class="palette-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) {
        onClose();
      }
    }}
  >
    <div
      class="palette-dialog"
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
    >
      <input
        bind:this={inputEl}
        type="search"
        class="palette-input"
        value={query}
        placeholder="Type a command or search projects, notes, docs…"
        oninput={(e) => handleQueryInput((e.target as HTMLInputElement).value)}
        onkeydown={handleKeydown}
      />

      <ul class="palette-results" role="listbox">
        {#each allRows as row, idx (row.kind === "command" ? row.cmd.id : `hit:${row.hit.kind}:${row.hit.itemId}`)}
          <li>
            <button
              type="button"
              class="palette-row"
              class:selected={idx === activeIndex}
              role="option"
              aria-selected={idx === activeIndex}
              onclick={() => void triggerRow(row)}
              onmouseenter={() => (activeIndex = idx)}
            >
              {#if row.kind === "command"}
                <span class="row-main">
                  <span class="row-badge">{row.cmd.category}</span>
                  <span>{row.cmd.title}</span>
                </span>
                {#if row.cmd.shortcutHint}
                  <kbd>{row.cmd.shortcutHint}</kbd>
                {/if}
              {:else}
                <span class="row-main">
                  <span class="row-badge">{row.hit.kind}</span>
                  <span>{row.hit.title}</span>
                </span>
                <span class="row-sub">{row.hit.subtitle}</span>
              {/if}
            </button>
          </li>
        {:else}
          <li class="palette-empty">
            No matching commands or workspace items.
          </li>
        {/each}
      </ul>
    </div>
  </div>
{/if}

<style>
  .palette-backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.45);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
    z-index: var(--z-overlay);
  }

  .palette-dialog {
    width: min(38rem, calc(100vw - 2rem));
    background: var(--color-bg-surface);
    border: var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
    overflow: hidden;
  }

  .palette-input {
    width: 100%;
    padding: var(--space-3) var(--space-4);
    border: none;
    border-bottom: var(--border-subtle);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-md);
    outline: none;
  }

  .palette-results {
    list-style: none;
    margin: 0;
    padding: var(--space-2);
    max-height: 22rem;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .palette-row {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    font: inherit;
    font-size: var(--text-sm);
  }

  .palette-row.selected {
    background: var(--color-bg-subtle);
  }

  .row-main {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .row-badge {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
    background: var(--color-bg-canvas);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 0 var(--space-1);
    text-transform: uppercase;
  }

  .row-sub {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 14rem;
  }

  .palette-empty {
    padding: var(--space-4);
    text-align: center;
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
</style>
