<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import {
    typesetFontStack,
    typesetPreferences,
  } from "../../app/typesetPreferences.svelte.ts";
  import {
    isWindowsUiBridgePlatform,
    readDocumentWidth,
    uiPreferencesBridge,
  } from "../../app/uiPreferences.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import Icon from "../../components/Icon.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import Toast from "../../components/Toast.svelte";
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";
  import { parseMarkdownDocument } from "../../lib/renderer/markdown.ts";
  import type {
    FrontmatterResult,
    LinkClickHandler,
    OutlineHeading,
  } from "../../lib/renderer/types.ts";
  import { createDocumentsController } from "./documents.svelte.ts";

  let { active = true, setTopBarActions }: FeatureViewProps = $props();
  const docs = createDocumentsController(() => active);
  let ready = $state(false);
  let menuOpen = $state(false);
  let menuRoot = $state<HTMLDivElement>();
  let menuToggle = $state<HTMLButtonElement>();
  let tabMenuRoot = $state<HTMLDivElement>();
  let documentBody = $state<HTMLDivElement>();
  let renaming = $state(false);
  let renameInput = $state("");
  let tabMenu = $state<{ id: string; x: number; y: number } | null>(null);
  let draggingTabId = $state<string | null>(null);
  let outlineOpen = $state(false);
  let editingView = $state(false);
  let editText = $state(false);
  let preferencesReady = $state(false);
  let outline = $state<readonly OutlineHeading[]>([]);
  let documentMetadata = $state<FrontmatterResult | null>(null);
  let activeHeadingId = $state("");
  let actionFeedback = $state("");
  let actionFeedbackTone = $state<"status" | "error">("status");
  let documentWidth = $state<"narrow" | "standard" | "wide" | "full">(
    "standard",
  );
  const fontFamily = $derived(typesetPreferences.fontFamily);
  const fontSize = $derived(typesetPreferences.fontSize);
  const lineHeight = $derived(typesetPreferences.lineHeight);

  const handleLinkClick: LinkClickHandler = (href, kind) => {
    if (kind === "local") void docs.openRelativeLink(href);
    if (kind === "external" && /^https?:\/\//i.test(href))
      void docs.openWebLink(href);
  };
  const title = $derived(docs.activeTab?.title ?? "");
  const isMarkdown = $derived(/\.(?:md|mdx|markdown|mdown|mkd)$/i.test(title));
  onMount(async () => {
    documentWidth = await readDocumentWidth();
    preferencesReady = true;
    typesetPreferences.load();
    await docs.initialize();
    ready = true;
  });

  onDestroy(docs.dispose);

  $effect(() => {
    const content = docs.activeTab?.content;
    if (content === undefined || !isMarkdown) {
      outline = [];
      documentMetadata = null;
      return;
    }
    const activeTab = docs.activeTab;
    const rendered = parseMarkdownDocument({
      content,
      ...(activeTab ? { title: activeTab.title } : {}),
    });
    outline = rendered.outline;
    documentMetadata = rendered.frontmatter;
  });

  $effect(() => {
    if (!preferencesReady) return;
    if (isWindowsUiBridgePlatform()) {
      void uiPreferencesBridge.setDocumentWidth(documentWidth);
    }
    try {
      localStorage.setItem("graphite:document-width", documentWidth);
    } catch {
      // Width is also available for the current session when storage is unavailable.
    }
  });

  $effect(() => {
    const body = documentBody;
    const headings = outline;
    if (!body || !headings.length || !("IntersectionObserver" in window))
      return;
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
        if (visible[0]?.target instanceof HTMLElement) {
          activeHeadingId = visible[0].target.id;
        }
      },
      { root: body, rootMargin: "-12% 0px -78% 0px", threshold: 0 },
    );
    for (const heading of headings) {
      const target = body.querySelector<HTMLElement>(
        `#${CSS.escape(heading.id)}`,
      );
      if (target) observer.observe(target);
    }
    return () => observer.disconnect();
  });

  $effect(() => {
    if (!active || !setTopBarActions) return;
    setTopBarActions(typesetActions);
    return () => {
      setTopBarActions?.(null);
      menuOpen = false;
    };
  });

  $effect(() => {
    if (!ready || !active || !workspaceIntent.pendingDocumentPath) return;
    const path = workspaceIntent.consumeOpenDocument();
    if (path) void docs.openPath(path);
  });

  async function toggleMenu(): Promise<void> {
    menuOpen = !menuOpen;
    if (menuOpen) {
      await tick();
      menuRoot
        ?.querySelector<HTMLButtonElement>(
          ".file-popover button:not(:disabled)",
        )
        ?.focus();
    } else {
      menuToggle?.focus();
    }
  }

  function useFileAction(action: () => unknown): void {
    menuOpen = false;
    menuToggle?.focus();
    action();
  }

  async function copyDocumentText(): Promise<void> {
    const tab = docs.activeTab;
    if (!tab || tab.pdfDataUrl) return;
    try {
      await navigator.clipboard.writeText(tab.content);
      actionFeedback = "Copied document text";
      actionFeedbackTone = "status";
    } catch {
      actionFeedback = "Could not copy document text";
      actionFeedbackTone = "error";
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (!active || event.defaultPrevented) return;
    const key = event.key.toLowerCase();
    if (
      (event.ctrlKey || event.metaKey) &&
      !event.shiftKey &&
      key === "e" &&
      isMarkdown &&
      docs.activeTab &&
      !docs.activeTab.readOnly
    ) {
      event.preventDefault();
      editingView = false;
      editText = !editText;
      return;
    }
    if (
      (event.ctrlKey || event.metaKey) &&
      !event.shiftKey &&
      key === "s" &&
      docs.activeTab &&
      !docs.activeTab.readOnly
    ) {
      event.preventDefault();
      void docs.saveActive();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && key === "o") {
      event.preventDefault();
      outlineOpen = !outlineOpen;
      return;
    }
    if (key === "escape" && menuOpen) {
      event.preventDefault();
      menuOpen = false;
      menuToggle?.focus();
      return;
    }
    if (event.altKey && !event.ctrlKey && !event.metaKey && key === "f") {
      event.preventDefault();
      void toggleMenu();
      return;
    }
    if (!ready || event.altKey || !(event.ctrlKey || event.metaKey)) return;
    const action =
      key === "o" && !event.shiftKey
        ? docs.openWithDialog
        : key === "t" && event.shiftKey && docs.recentlyClosed.length
          ? docs.reopenLastClosed
          : key === "w" && docs.activeTab && !event.shiftKey
            ? () => docs.requestCloseTab(docs.activeTab!.id)
            : null;
    if (action) {
      event.preventDefault();
      menuOpen = false;
      void action();
    }
  }

  function startRename(): void {
    if (!docs.activeTab) return;
    renameInput = docs.activeTab.title;
    renaming = true;
  }

  function showTabMenu(event: MouseEvent, id: string): void {
    event.preventDefault();
    docs.selectTab(id);
    tabMenu = {
      id,
      x: Math.min(event.clientX, window.innerWidth - 230),
      y: Math.min(event.clientY, window.innerHeight - 330),
    };
  }

  function navigateToHeading(id: string): void {
    activeHeadingId = id;
    documentBody
      ?.querySelector<HTMLElement>(`#${CSS.escape(id)}`)
      ?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function closeTabGroup(ids: string[]): void {
    docs.closeTabs(ids);
  }

  const wordCount = $derived(
    docs.activeTab?.content.trim()
      ? docs.activeTab.content.trim().split(/\s+/).length
      : 0,
  );
</script>

<svelte:window
  onbeforeunload={(event) => {
    if (docs.hasDirtyTabs) event.preventDefault();
  }}
  onkeydown={handleKeydown}
  onpointerdown={(event) => {
    if (
      menuOpen &&
      event.target instanceof Node &&
      !menuRoot?.contains(event.target) &&
      !tabMenuRoot?.contains(event.target)
    )
      menuOpen = false;
    if (
      tabMenu &&
      event.target instanceof Node &&
      !tabMenuRoot?.contains(event.target)
    )
      tabMenu = null;
  }}
/>

{#snippet typesetActions()}
  {@render fileActions()}
{/snippet}

{#snippet fileActions()}
  <div bind:this={menuRoot} class="file-actions">
    <button
      bind:this={menuToggle}
      class="file-toggle"
      type="button"
      aria-label="Typeset file actions"
      aria-expanded={menuOpen}
      aria-controls={menuOpen ? "markdown-file-actions" : undefined}
      title="Typeset file actions (Alt+F)"
      onclick={() => void toggleMenu()}
    >
      <Icon name="more" size={17} />
    </button>
    {#if menuOpen}
      <div
        id="markdown-file-actions"
        class="file-popover"
        role="group"
        aria-label="Typeset file actions"
      >
        <IconButton
          icon="folder-open"
          label="Open files"
          title="Open files (Ctrl+O)"
          disabled={!ready}
          onclick={() => useFileAction(docs.openWithDialog)}
        />
        <IconButton
          icon="undo"
          label="Reopen closed document"
          title="Reopen closed document (Ctrl+Shift+T)"
          disabled={docs.recentlyClosed.length === 0}
          onclick={() => useFileAction(docs.reopenLastClosed)}
        />
        {#if docs.activeTab?.path}
          <span class="menu-divider" aria-hidden="true"></span>
          <IconButton
            icon="edit"
            label="Rename file"
            onclick={() => useFileAction(startRename)}
          />
          <IconButton
            icon="folder-open"
            label="Reveal file in folder"
            onclick={() => useFileAction(docs.revealActiveInExplorer)}
          />
          <IconButton
            icon="copy"
            label="Copy file path"
            onclick={() => useFileAction(docs.copyActivePath)}
          />
          <IconButton
            icon="upload"
            label="Open in external editor"
            onclick={() => useFileAction(docs.openActiveExternally)}
          />
          {#if !docs.activeTab?.pdfDataUrl}
            <IconButton
              icon="restore"
              label="Open in a separate window"
              onclick={() => useFileAction(docs.popOutActiveStandalone)}
            />
          {/if}
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<div class="markdown-workspace">
  <div class="tab-strip" role="group" aria-label="Open documents">
    {#each docs.tabs as tab (tab.id)}
      <div
        class="document-tab"
        role="group"
        class:is-active={tab.id === docs.activeId}
        class:is-pinned={tab.pinned}
        draggable="true"
        oncontextmenu={(event) => showTabMenu(event, tab.id)}
        onauxclick={(event) => {
          if (event.button === 1) {
            event.preventDefault();
            docs.requestCloseTab(tab.id);
          }
        }}
        ondragstart={(event) => {
          draggingTabId = tab.id;
          event.dataTransfer?.setData("text/plain", tab.id);
          if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
        }}
        ondragover={(event) => {
          if (draggingTabId && draggingTabId !== tab.id) event.preventDefault();
        }}
        ondrop={(event) => {
          event.preventDefault();
          if (draggingTabId) docs.moveTab(draggingTabId, tab.id);
          draggingTabId = null;
        }}
        ondragend={() => (draggingTabId = null)}
      >
        <button
          type="button"
          class="tab-select"
          title={tab.path ?? tab.title}
          aria-pressed={tab.id === docs.activeId}
          onclick={() => {
            renaming = false;
            editingView = false;
            editText = false;
            docs.selectTab(tab.id);
          }}
        >
          {#if tab.pinned}<Icon name="pin" size={12} />{/if}
          <span class="tab-title">{tab.title}</span>
          {#if tab.dirty}<span class="dirty-dot" aria-label="Unsaved changes"
              >●</span
            >{/if}
        </button>
        <IconButton
          icon="close"
          label={`Close ${tab.title}`}
          size="sm"
          onclick={() => docs.requestCloseTab(tab.id)}
        />
      </div>
    {/each}
  </div>

  {#if tabMenu}
    {@const tab = docs.tabs.find((item) => item.id === tabMenu?.id)}
    {#if tab}
      <div
        bind:this={tabMenuRoot}
        class="tab-context-menu"
        role="menu"
        aria-label={`Actions for ${tab.title}`}
        style={`left:${tabMenu.x}px;top:${tabMenu.y}px`}
      >
        <button
          role="menuitem"
          type="button"
          onclick={() => {
            docs.pinTab(tab.id);
            tabMenu = null;
          }}>{tab.pinned ? "Unpin tab" : "Pin tab"}</button
        >
        <button
          role="menuitem"
          type="button"
          disabled={!tab.path}
          onclick={() => {
            tabMenu = null;
            void docs.copyActivePath();
          }}>Copy file path</button
        >
        <button
          role="menuitem"
          type="button"
          disabled={!tab.path}
          onclick={() => {
            tabMenu = null;
            void docs.revealActiveInExplorer();
          }}>Reveal in File Explorer</button
        >
        <div class="context-divider" role="separator"></div>
        <button
          role="menuitem"
          type="button"
          onclick={() => {
            tabMenu = null;
            docs.requestCloseTab(tab.id);
          }}>Close</button
        >
        <button
          role="menuitem"
          type="button"
          onclick={() => {
            tabMenu = null;
            closeTabGroup(
              docs.tabs
                .filter((item) => item.id !== tab.id)
                .map((item) => item.id),
            );
          }}>Close other tabs</button
        >
        <button
          role="menuitem"
          type="button"
          onclick={() => {
            const index = docs.tabs.findIndex((item) => item.id === tab.id);
            tabMenu = null;
            closeTabGroup(docs.tabs.slice(index + 1).map((item) => item.id));
          }}>Close tabs to the right</button
        >
      </div>
    {/if}
  {/if}

  {#if docs.activeTab?.externalConflict}
    <div class="notice" role="alert">
      <span>The file changed on disk.</span>
      <Button size="sm" onclick={() => void docs.reloadActiveFromDisk()}
        >Reload from Disk</Button
      >
    </div>
  {/if}

  {#if renaming}
    <form
      class="notice"
      onsubmit={(event) => {
        event.preventDefault();
        renaming = false;
        void docs.renameActive(renameInput);
      }}
    >
      <input type="text" bind:value={renameInput} aria-label="New file name" />
      <Button type="submit" variant="primary" size="sm">Rename</Button>
      <Button size="sm" onclick={() => (renaming = false)}>Cancel</Button>
    </form>
  {/if}

  {#if docs.pendingCloseTabId}
    <div class="notice" role="alert">
      <span>This recovered draft has unsaved changes.</span>
      <Button
        variant="primary"
        size="sm"
        onclick={() => docs.requestCloseTab(docs.pendingCloseTabId!, true)}
        >Discard &amp; Close</Button
      >
      <Button size="sm" onclick={docs.clearPendingClose}>Cancel</Button>
    </div>
  {/if}

  {#if docs.pendingCloseTabIds}
    <div class="notice" role="alert">
      <span>These recovered drafts have unsaved changes.</span>
      <Button
        variant="primary"
        size="sm"
        onclick={() => docs.closeTabs(docs.pendingCloseTabIds ?? [], true)}
        >Discard &amp; Close</Button
      >
      <Button size="sm" onclick={docs.clearPendingClose}>Cancel</Button>
    </div>
  {/if}

  {#if docs.error}
    <ErrorState
      error={docs.error}
      title="Document operation failed"
      primaryLabel="Dismiss"
      onPrimary={docs.clearError}
    />
  {/if}

  {#if docs.activeTab}
    {@const tab = docs.activeTab}
    <div class="document-toolbar">
      <div class="document-toolbar-start">
        {#if !tab.pdfDataUrl}
          <IconButton
            icon="tree"
            label="Toggle document outline"
            title="Document outline (Ctrl+Shift+O)"
            active={outlineOpen}
            onclick={() => (outlineOpen = !outlineOpen)}
          />
        {/if}
      </div>
    </div>
    <div
      class="document-body"
      class:read-only={tab.readOnly}
      class:pdf-document={Boolean(tab.pdfDataUrl)}
      class:has-outline={outlineOpen && outline.length > 0}
      bind:this={documentBody}
    >
      {#if outlineOpen && outline.length > 0}
        <aside class="document-outline" aria-label="Document outline">
          <header>
            <strong>Document outline</strong>
          </header>
          <nav>
            {#each outline as heading (heading.id)}
              <button
                type="button"
                class:is-current={activeHeadingId === heading.id}
                class={`outline-level-${heading.level}`}
                title={heading.text}
                onclick={() => navigateToHeading(heading.id)}
                >{heading.text}</button
              >
            {/each}
          </nav>
        </aside>
      {/if}
      {#key `${tab.id}:${isMarkdown}`}
        {#if tab.pdfDataUrl}
          <div class="pdf-reader-view">
            <iframe src={tab.pdfDataUrl} title={tab.title}></iframe>
          </div>
        {:else if editingView && !tab.readOnly}
          <div class="source-editor-wrap width-{documentWidth}">
            <label class="source-editor-label" for="typeset-source"
              >Markdown source</label
            >
            <textarea
              id="typeset-source"
              class="source-editor"
              spellcheck="false"
              aria-label={`Edit ${tab.title} source`}
              value={tab.content}
              oninput={(event) =>
                docs.editContent(
                  (event.currentTarget as HTMLTextAreaElement).value,
                )}
            ></textarea>
          </div>
        {:else if tab.readOnly}
          <div
            class={`reading-document width-${documentWidth}`}
            style={`--typeset-font-family: ${typesetFontStack(fontFamily)}; --typeset-font-size: ${fontSize}px; --typeset-line-height: ${lineHeight}`}
          >
            <DocumentViewer
              source={{
                content: tab.content,
                title: tab.title,
                ...(tab.path ? { basePath: tab.path } : {}),
                untrusted: true,
              }}
              assetResolver={docs.resolveAsset}
              sidecarResolver={docs.resolveSidecarText}
              onLinkClick={handleLinkClick}
              readingWidth={documentWidth}
              showFrontmatter={false}
            />
          </div>
        {:else if isMarkdown}
          <div
            class={`reading-document width-${documentWidth}`}
            style={`--typeset-font-family: ${typesetFontStack(fontFamily)}; --typeset-font-size: ${fontSize}px; --typeset-line-height: ${lineHeight}`}
          >
            <DocumentViewer
              source={{
                content: tab.content,
                title: tab.title,
                ...(tab.path ? { basePath: tab.path } : {}),
                untrusted: true,
              }}
              assetResolver={docs.resolveAsset}
              sidecarResolver={docs.resolveSidecarText}
              onLinkClick={handleLinkClick}
              readingWidth={documentWidth}
              showFrontmatter={false}
              {editText}
              onEditText={docs.editContent}
              onSaveText={() => void docs.saveActive()}
            />
          </div>
        {:else}
          <pre
            class={`reading-document width-${documentWidth}`}>{tab.content}</pre>
        {/if}
      {/key}
    </div>
  {:else if docs.loading || !ready}
    <LoadingState label="Loading Markdown workspace…" />
  {:else}
    <div class="empty-document">
      <h1>Typeset</h1>
      <p>Drop a file here or use the top-bar menu to open a document.</p>
    </div>
  {/if}

  <div
    class="document-status"
    role="group"
    aria-label="Document status and actions"
  >
    <div class="status-group status-primary">
      {#if docs.activeTab?.path}<span
          class="status-path"
          title={docs.activeTab.path}>{docs.activeTab.path}</span
        >{/if}
      <span class="status-kind"
        >{docs.activeTab?.pdfDataUrl
          ? "PDF"
          : isMarkdown
            ? "Markdown"
            : "Text"}</span
      >
      <span>{wordCount} words</span>
      {#if documentMetadata?.hasFrontmatter}
        <details class="metadata-details">
          <summary
            >Metadata <span>{documentMetadata.entries.length}</span></summary
          >
          <dl>
            {#each documentMetadata.entries as [key, value] (key)}
              <div>
                <dt>{key}</dt>
                <dd>{value}</dd>
              </div>
            {/each}
          </dl>
        </details>
      {/if}
    </div>
    {#if docs.activeTab && isMarkdown}
      <div
        class="typeset-action-bar"
        role="toolbar"
        aria-label="Document actions"
      >
        <button
          type="button"
          aria-label="Copy document text"
          onclick={() => void copyDocumentText()}
        >
          <Icon name="copy" size={16} />
        </button>
        {#if !docs.activeTab.readOnly}
          <span class="action-divider" aria-hidden="true"></span>
          <button
            type="button"
            class="view-action"
            aria-pressed={editText}
            onclick={() => {
              editingView = false;
              editText = !editText;
            }}
          >
            <Icon name="edit" size={16} />
            Edit text
          </button>
          <button
            type="button"
            class="view-action"
            aria-pressed={editingView}
            onclick={() => {
              editText = false;
              editingView = !editingView;
            }}
          >
            <Icon name="text" size={16} />
            Markdown source
          </button>
        {/if}
      </div>
    {/if}
    <div class="status-group status-secondary">
      {#if docs.activeTab?.readOnly}<span>Read-only</span>{/if}
      {#if docs.activeTab?.dirty}<span class="status-unsaved"
          >Unsaved changes</span
        >{/if}
      {#if docs.statusMessage}<span>{docs.statusMessage}</span>{/if}
    </div>
  </div>
  <Toast message={actionFeedback} tone={actionFeedbackTone} />
</div>

<style>
  .file-actions {
    position: relative;
  }

  .file-toggle {
    display: grid;
    width: 28px;
    height: 24px;
    place-items: center;
    background: transparent;
    color: var(--color-text-secondary);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
  }

  .file-toggle:hover,
  .file-toggle[aria-expanded="true"] {
    background: var(--color-bg-elevated);
    border-color: var(--color-border-subtle-raw);
    color: var(--color-text-primary);
  }

  .file-toggle:focus-visible {
    outline: 2px solid var(--color-accent-hover);
  }

  .file-popover {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    display: flex;
    width: max-content;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1);
    border: var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--color-bg-surface);
    box-shadow: 0 8px 24px rgb(0 0 0 / 35%);
  }

  .menu-divider {
    align-self: stretch;
    border-inline-start: var(--border-subtle);
  }

  .markdown-workspace {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .tab-strip {
    display: flex;
    flex: none;
    min-height: 38px;
    gap: 4px;
    padding: 4px var(--space-2);
    overflow: auto;
    border-bottom: var(--border-subtle);
    background: var(--color-bg-surface);
  }

  .document-tab {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: var(--space-1);
    border: 1px solid transparent;
    border-radius: 7px;
  }

  .document-tab.is-active {
    border-color: var(--color-border-subtle-raw);
    background: #252527;
    box-shadow: inset 0 1px rgb(255 255 255 / 4%);
  }

  .document-tab.is-pinned .tab-select {
    max-width: 10rem;
  }

  .tab-select {
    max-width: 15rem;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: var(--space-1) var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    background: transparent;
    border: 0;
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .dirty-dot {
    color: var(--color-accent-hover);
    font-size: 0.6rem;
  }

  .notice {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4);
    border-bottom: var(--border-subtle);
    background: var(--color-bg-surface);
    font-size: var(--text-sm);
  }

  .document-body {
    position: relative;
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
  }

  .document-body.has-outline {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  .document-body.has-outline > :not(.document-outline) {
    grid-area: 1 / 1;
    min-width: 0;
  }

  .document-body.read-only {
    padding: clamp(1rem, 4vw, 3rem);
  }

  .document-body.pdf-document {
    padding: 0;
  }

  .pdf-reader-view,
  .pdf-reader-view iframe {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 0;
    border: 0;
    background: var(--color-bg-canvas);
  }

  .document-toolbar {
    position: relative;
    z-index: 1;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
    padding: 2px var(--space-3);
    background: transparent;
  }

  .reading-document {
    width: 100%;
    box-sizing: border-box;
    min-height: 100%;
    margin: 0 auto;
    padding: 32px clamp(1.25rem, 4vw, 3rem) 56px;
    background: #0b0d10;
  }

  .reading-document.width-narrow {
    max-width: 42rem;
  }
  .reading-document.width-standard {
    max-width: 58rem;
  }
  .reading-document.width-wide {
    max-width: 76rem;
  }
  .reading-document.width-full {
    max-width: none;
  }

  .document-toolbar-start {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .document-outline {
    position: sticky;
    grid-area: 1 / 1;
    z-index: 5;
    top: 8px;
    align-self: start;
    justify-self: start;
    display: flex;
    width: min(270px, calc(100vw - 32px));
    height: fit-content;
    max-height: min(680px, calc(100vh - 110px));
    margin: 8px;
    flex-direction: column;
    overflow: hidden;
    border: var(--border-strong);
    border-radius: var(--radius-md);
    background: #111113;
    box-shadow: 0 12px 40px rgb(0 0 0 / 45%);
  }

  .document-outline header {
    display: flex;
    min-height: 40px;
    align-items: center;
    justify-content: flex-start;
    padding: 0 8px 0 12px;
    border-bottom: var(--border-subtle);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .document-outline nav {
    display: flex;
    min-height: 0;
    max-height: min(600px, calc(100vh - 160px));
    flex-direction: column;
    gap: 2px;
    overflow: auto;
    padding: 8px;
  }

  .document-outline nav button {
    min-height: 28px;
    overflow: hidden;
    padding: 4px 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
  }

  .document-outline nav button:hover,
  .document-outline nav button.is-current {
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }
  .document-outline nav button.is-current {
    border-color: var(--color-border-subtle-raw);
  }
  .document-outline .outline-level-2 {
    padding-left: 16px;
  }
  .document-outline .outline-level-3 {
    padding-left: 24px;
  }
  .document-outline .outline-level-4,
  .document-outline .outline-level-5,
  .document-outline .outline-level-6 {
    padding-left: 32px;
  }

  .tab-context-menu {
    position: fixed;
    z-index: var(--z-overlay);
    display: flex;
    width: 220px;
    flex-direction: column;
    padding: 5px;
    border: var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--color-bg-surface);
    box-shadow: 0 10px 30px rgb(0 0 0 / 45%);
  }
  .tab-context-menu button {
    min-height: 30px;
    padding: 5px 9px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    font-size: var(--text-xs);
  }
  .tab-context-menu button:hover:not(:disabled) {
    background: var(--color-bg-elevated);
  }
  .tab-context-menu button:disabled {
    color: var(--color-text-muted);
  }
  .context-divider {
    margin: 4px 2px;
    border-top: var(--border-subtle);
  }

  .document-status {
    position: relative;
    display: flex;
    min-height: 42px;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-5);
    padding: 0 var(--space-3);
    border-top: var(--border-subtle);
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .status-group {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }
  .status-group > span + span,
  .status-group > .metadata-details {
    padding-left: var(--space-3);
    border-left: var(--border-subtle);
  }
  .status-group .status-path {
    max-width: min(34vw, 420px);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status-kind {
    color: var(--color-text-primary);
  }
  .status-unsaved {
    color: var(--color-accent);
  }
  .metadata-details {
    position: relative;
  }
  .metadata-details summary {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    list-style: none;
  }
  .metadata-details summary::-webkit-details-marker {
    display: none;
  }
  .metadata-details summary span {
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .metadata-details dl {
    position: absolute;
    z-index: var(--z-overlay);
    bottom: calc(100% + 12px);
    left: 0;
    display: grid;
    gap: 8px;
    width: min(360px, calc(100vw - 32px));
    max-height: min(50vh, 320px);
    overflow: auto;
    margin: 0;
    padding: 12px 14px;
    border: var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--color-bg-surface);
    box-shadow: 0 12px 32px rgb(0 0 0 / 32%);
  }
  .metadata-details dl > div {
    display: grid;
    grid-template-columns: minmax(80px, 0.45fr) minmax(0, 1fr);
    gap: 12px;
  }
  .metadata-details dt {
    color: var(--color-text-muted);
  }
  .metadata-details dd {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--color-text-primary);
  }
  .typeset-action-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px;
    border: var(--border-strong);
    border-radius: 9px;
    background: var(--color-bg-surface);
    box-shadow: 0 8px 24px rgb(0 0 0 / 20%);
  }
  .typeset-action-bar button {
    display: inline-flex;
    height: 32px;
    min-width: 32px;
    align-items: center;
    justify-content: center;
    gap: 7px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .typeset-action-bar button:hover,
  .typeset-action-bar button:focus-visible {
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }
  .typeset-action-bar button:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }
  .typeset-action-bar .view-action {
    padding-inline: 10px;
  }
  .action-divider {
    width: 1px;
    height: 18px;
    background: var(--color-border-subtle-raw);
  }
  .source-editor-wrap {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: var(--space-2);
    width: min(100%, 860px);
    margin-inline: auto;
    padding: var(--space-5) var(--space-6);
  }
  .source-editor-label {
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }
  .source-editor {
    flex: 1;
    width: 100%;
    min-height: 0;
    resize: none;
    padding: var(--space-5);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
    font:
      14px/1.7 var(--font-mono),
      monospace;
    tab-size: 2;
  }
  .source-editor:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }
  @media (max-width: 760px) {
    .document-status {
      align-items: flex-start;
      flex-direction: column;
      padding-block: var(--space-2);
    }
    .status-group {
      flex-wrap: wrap;
    }
  }

  .empty-document {
    display: grid;
    align-content: center;
    align-items: center;
    justify-items: center;
    flex: 1;
    gap: var(--space-2);
    padding: var(--space-5);
    text-align: center;
  }

  .empty-document h1,
  .empty-document p {
    margin: 0;
  }

  .empty-document p,
  .document-status {
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }
</style>
