<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";
  import { exportPortableMarkdown } from "../../lib/renderer/vizBlock.ts";
  import type { LinkClickKind } from "../../lib/renderer/types.ts";
  import { exportGeneratedSourceWithDialog } from "../../lib/ipc/templates.ts";
  import { filterInsertItems } from "./authoringHelpers.ts";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import { createDocumentsController } from "./documents.svelte.ts";

  let { onNavigate: _onNavigate }: FeatureViewProps = $props();
  const docs = createDocumentsController();

  let renaming = $state(false);
  let renameInput = $state("");
  let showInsertPalette = $state(false);
  let insertQuery = $state("");
  let editorRef = $state<{ insertText?: (snippet: string) => void } | null>(
    null,
  );
  let insertOptions = $derived(filterInsertItems(insertQuery));

  onMount(async () => {
    await docs.initialize();
    const pendingPath = workspaceIntent.consumeOpenDocument();
    if (pendingPath) {
      await docs.openPath(pendingPath);
    }
    const pendingAction = workspaceIntent.consumeDocumentAction();
    if (pendingAction === "new") {
      docs.newDocument();
    } else if (pendingAction === "open_dialog") {
      await docs.openWithDialog();
    }
    const pendingDraft = workspaceIntent.consumeDraftDocument();
    if (pendingDraft) {
      docs.newDocumentFromContent(pendingDraft.title, pendingDraft.content);
    }
  });

  $effect(() => {
    const nextPath = workspaceIntent.pendingDocumentPath;
    if (nextPath) {
      const consumed = workspaceIntent.consumeOpenDocument();
      if (consumed) {
        void docs.openPath(consumed);
      }
    }
  });

  $effect(() => {
    const nextAction = workspaceIntent.pendingDocumentAction;
    if (nextAction) {
      const consumed = workspaceIntent.consumeDocumentAction();
      if (consumed === "new") {
        docs.newDocument();
      } else if (consumed === "open_dialog") {
        void docs.openWithDialog();
      }
    }
  });

  $effect(() => {
    const nextDraft = workspaceIntent.pendingDraftPayload;
    if (nextDraft) {
      const consumed = workspaceIntent.consumeDraftDocument();
      if (consumed) {
        docs.newDocumentFromContent(consumed.title, consumed.content);
      }
    }
  });

  onDestroy(() => {
    docs.dispose();
  });

  function handleWindowBeforeUnload(event: BeforeUnloadEvent): void {
    if (docs.hasDirtyTabs) {
      event.preventDefault();
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.ctrlKey && !event.altKey) {
      const key = event.key.toLowerCase();
      if (key === "o") {
        event.preventDefault();
        void docs.openWithDialog();
      } else if (key === "n" && !event.shiftKey) {
        event.preventDefault();
        docs.newDocument();
      } else if (key === "s" && !event.shiftKey && docs.activeTab) {
        event.preventDefault();
        void docs.saveActive();
      } else if (key === "w" && docs.activeTab) {
        event.preventDefault();
        docs.requestCloseTab(docs.activeTab.id);
      } else if (
        key === "/" &&
        docs.activeTab &&
        docs.activeTab.mode !== "reading"
      ) {
        event.preventDefault();
        showInsertPalette = !showInsertPalette;
      }
    }
  }

  function insertSnippet(snippet: string): void {
    if (!docs.activeTab) return;
    if (docs.activeTab.mode === "reading") {
      docs.setMode("split");
    }
    if (editorRef?.insertText) {
      editorRef.insertText(snippet);
    } else {
      const sep =
        docs.activeTab.content.endsWith("\n") || !docs.activeTab.content
          ? ""
          : "\n";
      docs.editContent(`${docs.activeTab.content}${sep}${snippet}`);
    }
    showInsertPalette = false;
    insertQuery = "";
  }

  async function exportActivePortableMarkdown(): Promise<void> {
    if (!docs.activeTab) return;
    const portable = exportPortableMarkdown(docs.activeTab.content);
    const name = docs.activeTab.title.replace(/\.md$/i, "") + ".portable.md";
    await exportGeneratedSourceWithDialog(name, portable);
  }

  function handleLinkClick(href: string, kind: LinkClickKind): void {
    if (kind === "local") {
      void docs.openRelativeLink(href);
    }
  }

  function startRename(): void {
    if (!docs.activeTab?.path) return;
    renameInput = docs.activeTab.title;
    renaming = true;
  }

  async function commitRename(): Promise<void> {
    renaming = false;
    await docs.renameActive(renameInput);
  }
</script>

<svelte:window
  onbeforeunload={handleWindowBeforeUnload}
  onkeydown={handleKeydown}
/>

<div class="docs-workspace" class:is-focus={docs.distractionFree}>
  <header class="docs-toolbar">
    <div class="toolbar-group">
      <Button variant="primary" size="sm" onclick={() => docs.newDocument()}>
        New
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => void docs.openWithDialog()}
      >
        Open
      </Button>
      {#if docs.recentlyClosed.length > 0}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => void docs.reopenLastClosed()}
        >
          Reopen Closed
        </Button>
      {/if}
    </div>

    {#if docs.activeTab}
      <div class="toolbar-group">
        <Button
          variant="secondary"
          size="sm"
          disabled={!docs.activeTab.dirty && Boolean(docs.activeTab.path)}
          onclick={() => void docs.saveActive()}
        >
          Save
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() => void docs.saveActiveAs()}
        >
          Save As
        </Button>
        {#if docs.activeTab.path}
          <Button variant="ghost" size="sm" onclick={startRename}>Rename</Button
          >
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void docs.revealActiveInExplorer()}
          >
            Reveal
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void docs.copyActivePath()}
          >
            Copy Path
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void docs.openActiveExternally()}
          >
            Open External
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void docs.popOutActiveStandalone()}
          >
            Pop Out
          </Button>
        {/if}
      </div>

      <div class="toolbar-group">
        <Button
          variant={docs.activeTab.mode === "reading" ? "primary" : "ghost"}
          size="sm"
          onclick={() => docs.setMode("reading")}
        >
          Reading
        </Button>
        <Button
          variant={docs.activeTab.mode === "source" ? "primary" : "ghost"}
          size="sm"
          disabled={docs.activeTab.isLarge}
          onclick={() => docs.setMode("source")}
        >
          Source
        </Button>
        <Button
          variant={docs.activeTab.mode === "split" ? "primary" : "ghost"}
          size="sm"
          disabled={docs.activeTab.isLarge}
          onclick={() => docs.setMode("split")}
        >
          Split
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() => (docs.showOutline = !docs.showOutline)}
        >
          {docs.showOutline ? "Hide Outline" : "Outline"}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() => (docs.distractionFree = !docs.distractionFree)}
        >
          {docs.distractionFree ? "Exit Focus" : "Focus"}
        </Button>
        <Button
          variant={showInsertPalette ? "primary" : "secondary"}
          size="sm"
          onclick={() => (showInsertPalette = !showInsertPalette)}
        >
          Insert / Blocks
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() => void exportActivePortableMarkdown()}
        >
          Export Portable MD
        </Button>
      </div>
    {/if}
  </header>

  {#if showInsertPalette && docs.activeTab}
    <div
      class="insert-palette"
      role="region"
      aria-label="Insert blocks and math helpers"
    >
      <div class="insert-top">
        <input
          type="search"
          class="insert-search"
          placeholder="Filter /frac, /matrix, /plot, /algorithm, /mermaid..."
          bind:value={insertQuery}
        />
        <span class="insert-hint">Tip: press Ctrl+/ anytime</span>
      </div>
      <div class="insert-grid">
        {#each insertOptions as item (item.id)}
          <button
            type="button"
            class="insert-chip"
            onclick={() => insertSnippet(item.snippet)}
          >
            <code>{item.command}</code>
            <span>{item.label}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  {#if docs.tabs.length > 0}
    <div class="tab-strip" role="tablist" aria-label="Open documents">
      {#each docs.tabs as tab, index (tab.id)}
        <div
          class="tab-pill"
          class:is-active={tab.id === docs.activeId}
          role="tab"
          aria-selected={tab.id === docs.activeId}
        >
          <button
            type="button"
            class="tab-select"
            onclick={() => docs.selectTab(tab.id)}
          >
            <span class="tab-title">{tab.title}</span>
            {#if tab.dirty}
              <span class="dirty-dot" title="Unsaved changes">●</span>
            {/if}
          </button>

          {#if index > 0}
            <button
              type="button"
              class="tab-mini"
              title="Move left"
              onclick={() => docs.moveTab(index, index - 1)}
            >
              ‹
            </button>
          {/if}
          {#if index < docs.tabs.length - 1}
            <button
              type="button"
              class="tab-mini"
              title="Move right"
              onclick={() => docs.moveTab(index, index + 1)}
            >
              ›
            </button>
          {/if}
          <button
            type="button"
            class="tab-close"
            aria-label={`Close ${tab.title}`}
            onclick={() => docs.requestCloseTab(tab.id)}
          >
            ×
          </button>
        </div>
      {/each}
    </div>
  {/if}

  {#if docs.pendingCloseTabId}
    <div class="confirm-banner" role="alert">
      <span>Close unsaved document? Unsaved edits will be discarded.</span>
      <div class="toolbar-group">
        <Button
          variant="primary"
          size="sm"
          onclick={() => {
            if (docs.pendingCloseTabId) {
              docs.requestCloseTab(docs.pendingCloseTabId, true);
            }
          }}
        >
          Discard &amp; Close
        </Button>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => docs.clearPendingClose()}
        >
          Cancel
        </Button>
      </div>
    </div>
  {/if}

  {#if renaming}
    <form
      class="rename-bar"
      onsubmit={(e) => {
        e.preventDefault();
        void commitRename();
      }}
    >
      <input
        type="text"
        class="rename-input"
        bind:value={renameInput}
        aria-label="New file name"
      />
      <Button type="submit" variant="primary" size="sm">Apply Rename</Button>
      <Button
        type="button"
        variant="ghost"
        size="sm"
        onclick={() => (renaming = false)}
      >
        Cancel
      </Button>
    </form>
  {/if}

  {#if docs.activeTab?.externalConflict}
    <div class="confirm-banner" role="alert">
      <span>
        File changed on disk externally. Choose whether to reload or overwrite:
      </span>
      <div class="toolbar-group">
        <Button
          variant="secondary"
          size="sm"
          onclick={() => void docs.reloadActiveFromDisk()}
        >
          Reload from Disk
        </Button>
        <Button
          variant="primary"
          size="sm"
          onclick={() => void docs.saveActive(true)}
        >
          Overwrite Disk
        </Button>
      </div>
    </div>
  {/if}

  {#if docs.error}
    <ErrorState
      error={docs.error}
      title="Document operation failed"
      primaryLabel="Dismiss"
      onPrimary={() => docs.clearError()}
    />
  {/if}

  {#if docs.statusMessage}
    <div class="status-toast" role="status">{docs.statusMessage}</div>
  {/if}

  {#if docs.loading && !docs.activeTab}
    <LoadingState label="Loading workspace…" />
  {:else if !docs.activeTab}
    <section class="empty-workspace">
      <div class="empty-card">
        <h3>Open or create a document</h3>
        <p>
          Open Markdown, plain text, or source files with <code>Ctrl+O</code>,
          drag and drop a file onto the window, or create a new note.
        </p>
        <div class="toolbar-group">
          <Button variant="primary" onclick={() => docs.newDocument()}>
            New Markdown Document
          </Button>
          <Button
            variant="secondary"
            onclick={() => void docs.openWithDialog()}
          >
            Browse Files…
          </Button>
        </div>
      </div>

      {#if docs.recentDocuments.length > 0}
        <div class="recent-card">
          <h4>Recent Documents</h4>
          <ul class="recent-list">
            {#each docs.recentDocuments as item (item.path)}
              <li>
                <button
                  type="button"
                  class="recent-btn"
                  onclick={() => void docs.openPath(item.path)}
                >
                  <span class="recent-title">{item.title}</span>
                  <span class="recent-path">{item.path}</span>
                </button>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
    </section>
  {:else}
    <div class="editor-settings-bar">
      <label class="mini-control">
        Width
        <select bind:value={docs.readingWidth}>
          <option value="narrow">Narrow</option>
          <option value="comfortable">Comfortable</option>
          <option value="wide">Wide</option>
        </select>
      </label>

      {#if docs.activeTab.mode !== "reading"}
        <label class="mini-control">
          <input type="checkbox" bind:checked={docs.wordWrap} />
          Wrap
        </label>
        <label class="mini-control">
          Font
          <input
            type="number"
            min="11"
            max="24"
            bind:value={docs.editorFontSize}
          />
        </label>
      {/if}

      <span class="meta-pill">
        {docs.activeTab.lineEnding.toUpperCase()}{docs.activeTab.hasBom
          ? " · BOM"
          : ""}{docs.activeTab.readOnly ? " · Read-Only" : ""}
      </span>
    </div>

    <div
      class="workspace-body"
      class:with-outline={docs.showOutline && docs.outline.length > 0}
    >
      {#if docs.showOutline && docs.outline.length > 0}
        <aside class="outline-pane" aria-label="Document outline">
          <h4 class="outline-heading">Outline</h4>
          <ul class="outline-list">
            {#each docs.outline as h (h.id)}
              <li style={`padding-left: ${(h.level - 1) * 0.65}rem`}>
                <a href={`#${h.id}`}>{h.text}</a>
              </li>
            {/each}
          </ul>
        </aside>
      {/if}

      <div class="panes" class:is-split={docs.activeTab.mode === "split"}>
        {#if docs.activeTab.mode === "source" || docs.activeTab.mode === "split"}
          <div class="pane-editor">
            {#key docs.activeTab.id}
              <MarkdownEditor
                bind:this={editorRef}
                value={docs.activeTab.content}
                readOnly={docs.activeTab.readOnly}
                wordWrap={docs.wordWrap}
                fontSizePx={docs.editorFontSize}
                onchange={(next) => docs.editContent(next)}
                onSaveShortcut={() => void docs.saveActive()}
              />
            {/key}
          </div>
        {/if}

        {#if docs.activeTab.mode === "reading" || docs.activeTab.mode === "split"}
          <div class="pane-preview">
            <DocumentViewer
              source={{
                content: docs.previewContent,
                ...(docs.activeTab.title
                  ? { title: docs.activeTab.title }
                  : {}),
                ...(docs.activeTab.path
                  ? { basePath: docs.activeTab.path }
                  : {}),
                allowRemoteImages: false,
                untrusted: true,
              }}
              readingWidth={docs.readingWidth}
              assetResolver={(rel) => docs.resolveAsset(rel)}
              sidecarResolver={(rel) => docs.resolveSidecarText(rel)}
              onLinkClick={handleLinkClick}
              onOutlineChange={(headings) => docs.setOutline(headings)}
            />
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .docs-workspace {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-height: calc(100vh - 4rem);
  }

  .docs-workspace.is-focus {
    position: fixed;
    inset: 0;
    z-index: var(--z-overlay);
    background-color: var(--color-bg-canvas);
    padding: var(--space-4);
    overflow: auto;
  }

  .docs-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .toolbar-group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }

  .tab-strip {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .tab-pill {
    display: inline-flex;
    align-items: center;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
  }

  .tab-pill.is-active {
    border-color: var(--color-accent);
    background-color: var(--color-bg-elevated);
  }

  .tab-select {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .dirty-dot {
    color: var(--color-accent);
  }

  .tab-mini,
  .tab-close {
    border: none;
    background: transparent;
    color: var(--color-text-muted);
    padding: 0 var(--space-1);
    font-size: var(--text-xs);
  }

  .tab-mini:hover,
  .tab-close:hover {
    color: var(--color-text-primary);
  }

  .confirm-banner,
  .rename-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-status-warning-bg);
    font-size: var(--text-xs);
  }

  .rename-input {
    flex: 1;
    min-width: 14rem;
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    color: var(--color-text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .status-toast {
    font-size: var(--text-xs);
    color: var(--color-status-success);
  }

  .empty-workspace {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .empty-card,
  .recent-card {
    padding: var(--space-5);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .empty-card h3,
  .recent-card h4 {
    margin: 0;
  }

  .empty-card p {
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
  }

  .recent-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .recent-btn {
    width: 100%;
    text-align: left;
    padding: var(--space-2) var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
  }

  .recent-btn:hover {
    background-color: var(--color-bg-subtle);
  }

  .recent-title {
    font-size: var(--text-sm);
    color: var(--color-text-primary);
  }

  .recent-path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
    word-break: break-all;
  }

  .editor-settings-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-4);
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .mini-control {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .mini-control select,
  .mini-control input[type="number"] {
    padding: 0.125rem var(--space-1);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .meta-pill {
    margin-left: auto;
    font-family: var(--font-mono);
    color: var(--color-text-muted);
  }

  .workspace-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    flex: 1;
    min-height: 0;
  }

  .workspace-body.with-outline {
    grid-template-columns: 13rem minmax(0, 1fr);
  }

  .outline-pane {
    padding: var(--space-3);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    align-self: start;
    max-height: 70vh;
    overflow-y: auto;
  }

  .outline-heading {
    margin: 0 0 var(--space-2);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--color-text-muted);
  }

  .outline-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-xs);
  }

  .outline-list a {
    color: var(--color-text-secondary);
    text-decoration: none;
  }

  .outline-list a:hover {
    color: var(--color-accent);
  }

  .panes {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    min-height: 24rem;
  }

  .panes.is-split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .pane-preview {
    padding: var(--space-5);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    overflow: auto;
  }

  @media (max-width: 900px) {
    .workspace-body.with-outline,
    .panes.is-split {
      grid-template-columns: 1fr;
    }
  }

  .insert-palette {
    padding: var(--space-3);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .insert-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .insert-search {
    flex: 1;
    min-width: 14rem;
    padding: var(--space-1) var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .insert-hint {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .insert-grid {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .insert-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: 4px 8px;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .insert-chip:hover {
    border-color: var(--color-accent);
  }
</style>
