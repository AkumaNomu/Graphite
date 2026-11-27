<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import { openStickyNoteWindow } from "../../lib/ipc/notes.ts";
  import { openProjectUrl } from "../../lib/ipc/projects.ts";
  import type { SearchHit, SearchKind } from "../../lib/ipc/types.ts";
  import { createSearchController } from "./search.svelte.ts";
  import { parseHighlightedSegments, searchKindLabel } from "./searchCore.ts";

  let { onNavigate }: FeatureViewProps = $props();
  const search = createSearchController();
  let inputEl: HTMLInputElement | undefined = $state();
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  const KIND_TABS: readonly SearchKind[] = [
    "all",
    "project",
    "document",
    "note",
    "task",
    "resource",
  ];

  onMount(async () => {
    await search.refreshStatus();
    inputEl?.focus();
  });

  function scheduleSearch(value: string): void {
    search.query = value;
    if (debounceTimer !== null) {
      clearTimeout(debounceTimer);
    }
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      void search.runSearch(value, search.kindFilter);
    }, 150);
  }

  async function openHit(hit: SearchHit): Promise<void> {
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
</script>

<div class="search-view">
  <header class="view-header">
    <div>
      <h2>Search Workspace</h2>
      <p class="subtitle">
        Full-text SQLite FTS5 search across projects, tasks, sticky notes,
        registered Markdown documents, and Agent Inbox outputs.
      </p>
    </div>
    <div class="header-actions">
      <Button
        variant="secondary"
        size="sm"
        disabled={search.rebuilding}
        onclick={() => void search.rebuildIndex()}
      >
        {search.rebuilding ? "Rebuilding…" : "Rebuild Index"}
      </Button>
    </div>
  </header>

  {#if search.error}
    <ErrorState
      error={search.error}
      title="Search operation failed"
      primaryLabel="Dismiss"
      onPrimary={() => search.clearError()}
    />
  {/if}

  <section class="search-bar-card">
    <form
      class="search-form"
      onsubmit={(e) => {
        e.preventDefault();
        void search.runSearch(search.query, search.kindFilter);
      }}
    >
      <input
        bind:this={inputEl}
        type="search"
        class="search-input"
        value={search.query}
        placeholder="Search titles, Markdown notes, tasks, or inbox reports…"
        aria-label="Global workspace search query"
        oninput={(e) => scheduleSearch((e.target as HTMLInputElement).value)}
      />
      <Button type="submit" variant="primary" size="sm">Search</Button>
    </form>

    <div class="kind-filters" role="tablist" aria-label="Filter by category">
      {#each KIND_TABS as kind (kind)}
        <Button
          variant={search.kindFilter === kind ? "primary" : "ghost"}
          size="sm"
          onclick={() => {
            void search.runSearch(search.query, kind);
          }}
        >
          {searchKindLabel(kind)}
          {#if kind !== "all" && search.indexStatus?.countsByKind[kind]}
            ({search.indexStatus.countsByKind[kind]})
          {/if}
        </Button>
      {/each}
    </div>

    {#if search.indexStatus}
      <p class="index-meta">
        Indexed {search.indexStatus.totalItems} items (FTS5
        {search.indexStatus.fts5Enabled ? "ready" : "unavailable"}){search
          .indexStatus.lastRebuiltAt
          ? ` · Updated ${search.indexStatus.lastRebuiltAt}`
          : ""}
      </p>
    {/if}
  </section>

  {#if search.searching}
    <LoadingState label="Searching workspace index…" />
  {:else if !search.query.trim()}
    <div class="empty-card">
      <p>
        Type keywords above to search across your workspace, or press
        <kbd>Ctrl+K</kbd> anytime to open the Command Palette.
      </p>
    </div>
  {:else if search.groupedHits.length === 0}
    <div class="empty-card">
      <p>No matches found for "{search.query}".</p>
    </div>
  {:else}
    <div class="results-stack">
      {#each search.groupedHits as group (group.kind)}
        <section class="result-group">
          <h3>{group.label} ({group.items.length})</h3>
          <ul class="hit-list">
            {#each group.items as hit (`${hit.kind}:${hit.itemId}`)}
              <li>
                <button
                  type="button"
                  class="hit-button"
                  onclick={() => void openHit(hit)}
                >
                  <div class="hit-top">
                    <strong>{hit.title}</strong>
                    <span class="hit-sub">{hit.subtitle}</span>
                  </div>
                  {#if hit.excerpt}
                    <p class="hit-excerpt">
                      {#each parseHighlightedSegments(hit.excerpt) as seg, i (i)}
                        {#if seg.highlighted}
                          <mark>{seg.text}</mark>
                        {:else}
                          {seg.text}
                        {/if}
                      {/each}
                    </p>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
    </div>
  {/if}
</div>

<style>
  .search-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
  }

  .subtitle {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .search-bar-card,
  .empty-card,
  .result-group {
    background: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    padding: var(--space-4);
    box-shadow: var(--shadow-sm);
  }

  .search-form {
    display: flex;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .search-input {
    flex: 1;
    min-width: 0;
    padding: var(--space-2) var(--space-3);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-sm);
  }

  .kind-filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-bottom: var(--space-2);
  }

  .index-meta {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-xs);
  }

  .empty-card p {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .results-stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .result-group h3 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--color-text-secondary);
  }

  .hit-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .hit-button {
    width: 100%;
    text-align: left;
    padding: var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
    color: var(--color-text-primary);
    cursor: pointer;
    font: inherit;
    transition: border-color var(--duration-fast) var(--ease-standard);
  }

  .hit-button:hover {
    border-color: var(--color-accent);
  }

  .hit-top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .hit-sub {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .hit-excerpt {
    margin: var(--space-1) 0 0;
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
    line-height: var(--leading-normal);
  }

  .hit-excerpt mark {
    background: var(--color-status-warning-bg);
    color: var(--color-text-primary);
    padding: 0 2px;
    border-radius: 2px;
  }
</style>
