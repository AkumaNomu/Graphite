<script lang="ts">
  import { onMount } from "svelte";
  import { applyAppearance } from "../../app/theme.ts";
  import { windowService } from "../../app/windowService.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    getStandaloneWindowConfig,
    openDocumentFile,
    readDocumentAsset,
    saveDocumentFile,
  } from "../../lib/ipc/documents.ts";
  import { fetchSettings } from "../../lib/ipc/storage.ts";
  import type { DocumentFileData } from "../../lib/ipc/types.ts";
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import type { DocumentViewMode } from "./tabCore.ts";

  interface Props {
    windowId: string;
  }

  let { windowId }: Props = $props();

  let doc = $state<DocumentFileData | null>(null);
  let content = $state("");
  let savedContent = $state("");
  let mode = $state<DocumentViewMode>("reading");
  let alwaysOnTop = $state(false);
  let error = $state<StructuredError | null>(null);
  let loading = $state(true);

  const dirty = $derived(content !== savedContent);

  onMount(async () => {
    try {
      const [settings, config] = await Promise.all([
        fetchSettings().catch(() => null),
        getStandaloneWindowConfig(windowId),
      ]);
      if (settings) {
        applyAppearance(settings.appearance);
      }
      alwaysOnTop = config.alwaysOnTop;
      mode =
        config.mode === "source" || config.mode === "split"
          ? config.mode
          : "reading";

      const loaded = await openDocumentFile(config.docPath);
      doc = loaded;
      content = loaded.content;
      savedContent = loaded.content;
    } catch (err) {
      error = classifyError(err, { source: `standalone:${windowId}` });
    } finally {
      loading = false;
    }
  });

  async function toggleAlwaysOnTop(): Promise<void> {
    const next = !alwaysOnTop;
    const res = await windowService.setWindowAlwaysOnTop(windowId, next);
    if (res.ok) {
      alwaysOnTop = res.value;
    } else {
      error = res.error;
    }
  }

  async function saveStandalone(): Promise<void> {
    if (!doc) return;
    error = null;
    try {
      const saved = await saveDocumentFile({
        path: doc.path,
        content,
        lineEnding: doc.lineEnding,
        hasBom: doc.hasBom,
        expectedFingerprint: doc.fingerprint,
        overwriteConflict: false,
      });
      doc = { ...doc, fingerprint: saved.fingerprint };
      savedContent = content;
    } catch (err) {
      error = classifyError(err, { source: `standalone:${windowId}:save` });
    }
  }
</script>

<svelte:window
  onbeforeunload={(e) => {
    if (dirty) e.preventDefault();
  }}
/>

<main class="standalone-shell">
  <header class="standalone-bar">
    <div class="standalone-title">
      <strong>{doc?.title ?? "Document Viewer"}</strong>
      {#if dirty}<span class="dirty-tag">Unsaved</span>{/if}
    </div>

    <div class="standalone-actions">
      <Button
        variant={alwaysOnTop ? "primary" : "secondary"}
        size="sm"
        onclick={() => void toggleAlwaysOnTop()}
      >
        {alwaysOnTop ? "Pinned On Top" : "Pin On Top"}
      </Button>
      <Button
        variant={mode === "reading" ? "primary" : "ghost"}
        size="sm"
        onclick={() => (mode = "reading")}
      >
        Reading
      </Button>
      <Button
        variant={mode === "split" ? "primary" : "ghost"}
        size="sm"
        disabled={Boolean(doc?.isLarge)}
        onclick={() => (mode = "split")}
      >
        Split
      </Button>
      {#if dirty}
        <Button
          variant="primary"
          size="sm"
          onclick={() => void saveStandalone()}
        >
          Save
        </Button>
      {/if}
    </div>
  </header>

  {#if error}
    <ErrorState {error} title="Viewer error" />
  {/if}

  {#if loading}
    <LoadingState label="Opening document…" />
  {:else if doc}
    <div class="standalone-body" class:is-split={mode === "split"}>
      {#if mode === "split"}
        <MarkdownEditor
          value={content}
          readOnly={doc.readOnly || doc.isLarge}
          onchange={(v) => (content = v)}
          onSaveShortcut={() => void saveStandalone()}
        />
      {/if}
      <div class="standalone-preview">
        <DocumentViewer
          source={{
            content,
            title: doc.title,
            basePath: doc.path,
            allowRemoteImages: false,
            untrusted: true,
          }}
          assetResolver={(rel) =>
            doc ? readDocumentAsset(doc.path, rel).catch(() => null) : null}
        />
      </div>
    </div>
  {/if}
</main>

<style>
  .standalone-shell {
    min-height: 100vh;
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .standalone-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
  }

  .standalone-title {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
  }

  .dirty-tag {
    font-size: var(--text-xs);
    color: var(--color-accent);
  }

  .standalone-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .standalone-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    flex: 1;
  }

  .standalone-body.is-split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .standalone-preview {
    padding: var(--space-5);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    overflow: auto;
  }
</style>
