<script lang="ts">
  import { onMount } from "svelte";
  import { readBlueprintAsset } from "../../../lib/ipc/vault.ts";
  import { sanitizeSvgMarkup } from "../../../lib/templates/escaping.ts";

  interface Props {
    handle: string;
    identity: string;
    name: string;
    path: string;
    assetType: string;
    selected?: boolean;
    onOpen: (identity: string) => void;
  }

  let {
    handle,
    identity,
    name,
    path,
    assetType,
    selected = false,
    onOpen,
  }: Props = $props();

  let element: HTMLElement | undefined = $state();
  let imageUrl = $state("");
  let loadError = $state(false);
  let loading = $state(false);

  async function loadPreview(): Promise<void> {
    if (loading || imageUrl || loadError) return;
    loading = true;
    try {
      const asset = await readBlueprintAsset(handle, identity);
      if (asset.mimeType === "image/svg+xml") {
        const svg = sanitizeSvgMarkup(
          new TextDecoder().decode(
            Uint8Array.from(atob(asset.contentBase64), (char) =>
              char.charCodeAt(0),
            ),
          ),
        );
        imageUrl = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
      } else if (
        ["image/png", "image/jpeg", "image/webp", "image/gif"].includes(
          asset.mimeType,
        )
      ) {
        imageUrl = `data:${asset.mimeType};base64,${asset.contentBase64}`;
      } else {
        loadError = true;
      }
    } catch {
      loadError = true;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    const target = element;
    if (!target) return;
    if (typeof IntersectionObserver === "undefined") {
      void loadPreview();
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          void loadPreview();
          observer.disconnect();
        }
      },
      { rootMargin: "180px" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  });
</script>

<article
  bind:this={element}
  class="asset-card"
  class:selected
  class:icon={assetType.toLowerCase() === "icon"}
  aria-label={`${assetType}: ${name}`}
>
  <button
    type="button"
    class="asset-preview"
    aria-label={`Open ${name} asset`}
    onclick={() => onOpen(identity)}
  >
    {#if imageUrl}
      <img src={imageUrl} alt="" loading="lazy" />
    {:else if assetType.toLowerCase() === "font"}
      <span class="font-sample">Aa Bb 0123</span>
    {:else if loadError}
      <span class="asset-placeholder">Preview unavailable</span>
    {:else if loading}
      <span class="asset-placeholder">Loading preview…</span>
    {:else}
      <span class="asset-placeholder">{assetType || "Asset"}</span>
    {/if}
  </button>
  <div class="asset-copy">
    <strong>{name}</strong>
    <small>{path}</small>
  </div>
</article>

<style>
  .asset-card {
    min-width: 0;
    overflow: hidden;
    border: 1px solid #292929;
    border-radius: 10px;
    background: #111;
    color: #eee;
    transition:
      border-color 120ms ease-out,
      background-color 120ms ease-out;
  }
  .asset-card.selected,
  .asset-card:hover {
    border-color: #674047;
    background: #171314;
  }
  .asset-preview {
    width: 100%;
    height: 132px;
    display: grid;
    place-items: center;
    overflow: hidden;
    border: 0;
    background-color: #0b0b0b;
    background-image: radial-gradient(#292929 0.6px, transparent 0.6px);
    background-size: 14px 14px;
    cursor: pointer;
  }
  .asset-preview img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .asset-card.icon .asset-preview {
    height: 78px;
  }
  .font-sample {
    color: #e5dfe0;
    font-size: 28px;
    letter-spacing: -0.05em;
  }
  .asset-placeholder {
    color: #8d8d8d;
    font-size: 11px;
  }
  .asset-copy {
    min-width: 0;
    display: grid;
    gap: 3px;
    padding: 9px 10px 10px;
  }
  .asset-copy strong,
  .asset-copy small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .asset-copy strong {
    font-size: 12px;
    font-weight: 560;
  }
  .asset-copy small {
    color: #818181;
    font: 10px var(--font-mono);
  }
</style>
