<script lang="ts">
  import { onMount } from "svelte";
  import { windowService } from "../../app/windowService.ts";
  import ErrorState from "../../components/ErrorState.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    getStandaloneWindowConfig,
    openDocumentFile,
    openRelativeDocumentFile,
    readDocumentAsset,
  } from "../../lib/ipc/documents.ts";
  import type { DocumentFileData } from "../../lib/ipc/types.ts";
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";

  interface Props {
    windowId: string;
  }
  let { windowId }: Props = $props();
  let doc = $state<DocumentFileData | null>(null);
  let alwaysOnTop = $state(false);
  let error = $state<StructuredError | null>(null);
  let loading = $state(true);

  function resolveAsset(relative: string): Promise<string | null> | null {
    return doc ? readDocumentAsset(doc.path, relative).catch(() => null) : null;
  }

  function resolveSidecar(relative: string): Promise<string | null> | null {
    return doc
      ? openRelativeDocumentFile(doc.path, relative)
          .then((file) => file.content)
          .catch(() => null)
      : null;
  }

  onMount(async () => {
    try {
      const config = await getStandaloneWindowConfig(windowId);
      alwaysOnTop = config.alwaysOnTop;
      doc = await openDocumentFile(config.docPath);
    } catch (err) {
      error = classifyError(err, { source: `standalone:${windowId}` });
    } finally {
      loading = false;
    }
  });

  async function toggleAlwaysOnTop(): Promise<void> {
    const res = await windowService.setWindowAlwaysOnTop(
      windowId,
      !alwaysOnTop,
    );
    if (res.ok) alwaysOnTop = res.value;
    else error = res.error;
  }
</script>

<main class="standalone-shell">
  <header class="standalone-bar">
    <strong>{doc?.title ?? "Document Viewer"}</strong>
    <IconButton
      icon="pin"
      label={alwaysOnTop ? "Unpin window" : "Pin window on top"}
      active={alwaysOnTop}
      onclick={() => void toggleAlwaysOnTop()}
    />
  </header>

  {#if error}<ErrorState {error} title="Viewer error" />{/if}
  {#if loading}
    <LoadingState label="Opening document…" />
  {:else if doc}
    <div class="standalone-preview">
      <DocumentViewer
        source={{
          content: doc.content,
          title: doc.title,
          basePath: doc.path,
          allowRemoteImages: false,
          untrusted: true,
        }}
        assetResolver={resolveAsset}
        sidecarResolver={resolveSidecar}
      />
    </div>
  {/if}
</main>

<style>
  .standalone-shell {
    height: 100vh;
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .standalone-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
  }
  .standalone-preview {
    flex: 1;
    min-height: 0;
    padding: var(--space-5);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    overflow: auto;
  }
</style>
