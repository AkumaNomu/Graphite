<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    createStickyNote,
    deleteStickyNote,
    duplicateStickyNote,
    hideMainWindowToTray,
    listStickyNotes,
    openStickyNoteWindow,
    updateStickyNote,
  } from "../../lib/ipc/notes.ts";
  import { listProjects } from "../../lib/ipc/projects.ts";
  import type {
    NoteColor,
    ProjectRecord,
    StickyNoteRecord,
  } from "../../lib/ipc/types.ts";
  import { filterStickyNotes } from "./notesCore.ts";

  let { onNavigate: _onNavigate }: FeatureViewProps = $props();

  let notes = $state<StickyNoteRecord[]>([]);
  let projects = $state<ProjectRecord[]>([]);
  let showArchived = $state(false);
  let projectFilter = $state<string>("");
  let searchQuery = $state("");
  let loading = $state(false);
  let error = $state<StructuredError | null>(null);
  let pendingDeleteId = $state<string | null>(null);

  const visibleNotes = $derived(
    filterStickyNotes(notes, {
      archived: showArchived,
      projectId: projectFilter || null,
      query: searchQuery,
    }),
  );

  async function refresh(): Promise<void> {
    loading = true;
    error = null;
    try {
      const [loadedNotes, loadedProjects] = await Promise.all([
        listStickyNotes(),
        listProjects().catch(() => []),
      ]);
      notes = loadedNotes;
      projects = loadedProjects;
    } catch (err) {
      error = classifyError(err, { source: "feature:notes" });
    } finally {
      loading = false;
    }
  }

  async function handleQuickCreate(color: NoteColor = "amber"): Promise<void> {
    error = null;
    try {
      await createStickyNote(
        {
          color,
          ...(projectFilter ? { projectId: projectFilter } : {}),
        },
        true,
      );
      await refresh();
    } catch (err) {
      error = classifyError(err, { source: "feature:notes:create" });
    }
  }

  onMount(() => {
    void refresh();
  });
</script>

<div class="notes-view">
  <header class="view-header">
    <div>
      <h2 class="view-title">Sticky Notes</h2>
      <p class="view-description">
        Persistent desktop notes with quick capture, always-on-top windows, and
        autosave.
      </p>
    </div>

    <div class="actions-row">
      <Button
        variant="primary"
        size="sm"
        onclick={() => void handleQuickCreate()}
      >
        + New Sticky Note
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => void hideMainWindowToTray().catch(() => {})}
      >
        Hide to Tray
      </Button>
    </div>
  </header>

  <div class="filter-row">
    <input
      type="search"
      class="text-input"
      placeholder="Search notes…"
      bind:value={searchQuery}
    />
    <select class="select-input" bind:value={projectFilter}>
      <option value="">All projects</option>
      {#each projects as proj (proj.id)}
        <option value={proj.id}>{proj.name}</option>
      {/each}
    </select>
    <Button
      variant={showArchived ? "primary" : "secondary"}
      size="sm"
      onclick={() => (showArchived = !showArchived)}
    >
      {showArchived ? "Showing Archived" : "Show Archived"}
    </Button>
  </div>

  {#if error}
    <ErrorState
      {error}
      title="Notes operation failed"
      primaryLabel="Retry"
      onPrimary={() => void refresh()}
    />
  {/if}

  {#if pendingDeleteId}
    <div class="confirm-banner" role="alert">
      <span>Delete this sticky note permanently?</span>
      <div class="actions-row">
        <Button
          variant="primary"
          size="sm"
          onclick={async () => {
            if (pendingDeleteId) {
              await deleteStickyNote(pendingDeleteId);
              pendingDeleteId = null;
              await refresh();
            }
          }}
        >
          Confirm Delete
        </Button>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (pendingDeleteId = null)}
        >
          Cancel
        </Button>
      </div>
    </div>
  {/if}

  {#if loading && notes.length === 0}
    <LoadingState label="Loading sticky notes…" />
  {:else if visibleNotes.length === 0}
    <div class="empty-card">
      <p>No {showArchived ? "archived" : "active"} sticky notes match.</p>
    </div>
  {:else}
    <div class="notes-grid">
      {#each visibleNotes as note (note.id)}
        <article class="note-card">
          <div class="note-card-header">
            <strong>{note.title || "Untitled Note"}</strong>
            <span class="badge">{note.color}</span>
          </div>

          <p class="note-preview">
            {note.content || "Empty note"}
          </p>

          <div class="note-meta">
            <select
              class="select-input"
              aria-label="Associate project"
              value={note.projectId ?? ""}
              onchange={async (e) => {
                const val = (e.target as HTMLSelectElement).value;
                await updateStickyNote({
                  id: note.id,
                  projectId: val || null,
                });
                await refresh();
              }}
            >
              <option value="">No project</option>
              {#each projects as proj (proj.id)}
                <option value={proj.id}>{proj.name}</option>
              {/each}
            </select>
          </div>

          <div class="actions-row">
            <Button
              variant="secondary"
              size="sm"
              onclick={async () => {
                await openStickyNoteWindow(note.id);
                await refresh();
              }}
            >
              {note.isOpen ? "Focus" : "Open"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onclick={async () => {
                await updateStickyNote({ id: note.id, pinned: !note.pinned });
                await refresh();
              }}
            >
              {note.pinned ? "Unpin" : "Pin"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onclick={async () => {
                await duplicateStickyNote(note.id);
                await refresh();
              }}
            >
              Duplicate
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onclick={async () => {
                await updateStickyNote({
                  id: note.id,
                  archived: !note.archived,
                });
                await refresh();
              }}
            >
              {note.archived ? "Restore" : "Archive"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onclick={() => (pendingDeleteId = note.id)}
            >
              Delete
            </Button>
          </div>
        </article>
      {/each}
    </div>
  {/if}
</div>

<style>
  .notes-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .view-header,
  .filter-row,
  .actions-row,
  .note-card-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .actions-row {
    justify-content: flex-start;
  }

  .view-title {
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
  }

  .view-description {
    margin-top: var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
  }

  .text-input,
  .select-input {
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .text-input {
    flex: 1;
    min-width: 12rem;
  }

  .notes-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(17rem, 1fr));
    gap: var(--space-4);
  }

  .note-card,
  .empty-card {
    padding: var(--space-4);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .note-preview {
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
    white-space: pre-wrap;
    max-height: 5.5rem;
    overflow: hidden;
  }

  .badge {
    font-size: var(--text-xs);
    padding: 0.1rem var(--space-1);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-subtle);
    color: var(--color-text-muted);
  }

  .confirm-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-3);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-status-warning-bg);
    font-size: var(--text-xs);
  }
</style>
