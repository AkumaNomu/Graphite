<script lang="ts">
  import type { AssetResolver, ImageAssetSpec } from "./types.ts";

  interface Props {
    spec: ImageAssetSpec;
    basePath?: string;
    assetResolver?: AssetResolver;
    onOpenExternal?: (rawSrc: string) => void;
  }

  let { spec, basePath, assetResolver, onOpenExternal }: Props = $props();

  let resolvedSrc = $state<string | null>(null);
  let loadFailed = $state(false);
  let resolving = $state(false);
  let zoomed = $state(false);

  $effect(() => {
    let cancelled = false;
    loadFailed = false;

    if (spec.blockedReason) {
      resolvedSrc = null;
      return;
    }

    if (spec.isRemote || spec.rawSrc.startsWith("data:")) {
      resolvedSrc = spec.rawSrc;
      return;
    }

    if (assetResolver) {
      resolving = true;
      void Promise.resolve(assetResolver(spec.rawSrc, basePath))
        .then((url) => {
          if (!cancelled) {
            resolvedSrc = url;
            if (!url) loadFailed = true;
          }
        })
        .catch(() => {
          if (!cancelled) {
            resolvedSrc = null;
            loadFailed = true;
          }
        })
        .finally(() => {
          if (!cancelled) resolving = false;
        });
    } else {
      resolvedSrc = null;
      loadFailed = true;
    }

    return () => {
      cancelled = true;
    };
  });

  const captionText = $derived(spec.title ?? (spec.alt || undefined));
</script>

<figure class="image-figure">
  {#if spec.blockedReason}
    <div class="image-placeholder">
      <span class="placeholder-title">{spec.blockedReason}</span>
      <code class="placeholder-path">{spec.rawSrc}</code>
    </div>
  {:else if resolving}
    <div class="image-placeholder">Loading asset…</div>
  {:else if loadFailed || !resolvedSrc}
    <div class="image-placeholder">
      <span class="placeholder-title">Missing or unresolved image</span>
      <code class="placeholder-path">{spec.rawSrc}</code>
      {#if onOpenExternal}
        <button
          type="button"
          class="image-action"
          onclick={() => onOpenExternal?.(spec.rawSrc)}
        >
          Open attachment externally
        </button>
      {/if}
    </div>
  {:else}
    <button
      type="button"
      class="image-trigger"
      title="Click to toggle zoom"
      onclick={() => (zoomed = !zoomed)}
    >
      <img
        src={resolvedSrc}
        alt={spec.alt}
        loading="lazy"
        class="rendered-image"
        class:is-zoomed={zoomed}
        onerror={() => (loadFailed = true)}
      />
    </button>
  {/if}

  {#if captionText}
    <figcaption class="image-caption">{captionText}</figcaption>
  {/if}
</figure>

<style>
  .image-figure {
    margin: var(--space-4) 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .image-trigger {
    padding: 0;
    border: none;
    background: transparent;
    text-align: left;
    max-width: 100%;
  }

  .rendered-image {
    max-width: 100%;
    height: auto;
    border-radius: var(--radius-md);
    border: var(--border-subtle);
    display: block;
  }

  .rendered-image.is-zoomed {
    position: fixed;
    inset: var(--space-6);
    margin: auto;
    max-width: calc(100vw - 4rem);
    max-height: calc(100vh - 4rem);
    z-index: var(--z-overlay);
    background-color: var(--color-bg-surface);
    box-shadow: var(--shadow-md);
    padding: var(--space-2);
  }

  .image-placeholder {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-subtle);
    font-size: var(--text-xs);
  }

  .placeholder-title {
    font-weight: var(--weight-semibold);
    color: var(--color-text-secondary);
  }

  .placeholder-path {
    font-family: var(--font-mono);
    color: var(--color-text-muted);
    word-break: break-all;
  }

  .image-action {
    margin-top: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .image-caption {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }
</style>
