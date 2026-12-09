<script lang="ts">
  import { mount, unmount } from "svelte";
  import CodeBlock from "./CodeBlock.svelte";
  import ImageBlock from "./ImageBlock.svelte";
  import MathBlock from "./MathBlock.svelte";
  import MermaidBlock from "./MermaidBlock.svelte";
  import WorkspaceVizBlock from "./WorkspaceVizBlock.svelte";
  import "./markdown.css";
  import { prepareDocumentForView } from "./specialized.ts";
  import type {
    AssetResolver,
    DocumentSource,
    LinkClickHandler,
    LinkClickKind,
    OutlineHeading,
    RenderedDocument,
  } from "./types.ts";

  interface Props {
    source: DocumentSource;
    renderedDocument?: RenderedDocument;
    assetResolver?: AssetResolver;
    sidecarResolver?: AssetResolver;
    onLinkClick?: LinkClickHandler;
    onOpenExternalAsset?: (rawSrc: string) => void;
    onOutlineChange?: (outline: readonly OutlineHeading[]) => void;
    showFrontmatter?: boolean;
    readingWidth?: "narrow" | "standard" | "comfortable" | "wide" | "full";
  }

  let {
    source,
    renderedDocument,
    assetResolver,
    sidecarResolver,
    onLinkClick,
    onOpenExternalAsset,
    onOutlineChange,
    showFrontmatter = true,
    readingWidth = "comfortable",
  }: Props = $props();

  let containerEl = $state<HTMLDivElement | null>(null);
  let showFullRawText = $state(false);

  const rendered = $derived(renderedDocument ?? prepareDocumentForView(source));

  $effect(() => {
    onOutlineChange?.(rendered.outline);
  });

  $effect(() => {
    const root = containerEl;
    const doc = rendered;
    const resolver = assetResolver;
    const sidecar = sidecarResolver ?? assetResolver;
    const openExternal = onOpenExternalAsset;
    const basePath = source.basePath;

    if (!root || showFullRawText) {
      return;
    }

    const mounted: Array<Record<string, unknown>> = [];

    for (const slot of root.querySelectorAll<HTMLElement>(
      "[data-graphite-math]",
    )) {
      const id = slot.dataset.graphiteMath;
      const spec = id ? doc.mathBlocks.get(id) : undefined;
      if (spec) {
        mounted.push(mount(MathBlock, { target: slot, props: { spec } }));
      }
    }

    for (const slot of root.querySelectorAll<HTMLElement>(
      "[data-graphite-code]",
    )) {
      const id = slot.dataset.graphiteCode;
      const spec = id ? doc.codeBlocks.get(id) : undefined;
      if (spec) {
        mounted.push(mount(CodeBlock, { target: slot, props: { spec } }));
      }
    }

    for (const slot of root.querySelectorAll<HTMLElement>(
      "[data-graphite-mermaid]",
    )) {
      const id = slot.dataset.graphiteMermaid;
      const spec = id ? doc.mermaidBlocks.get(id) : undefined;
      if (spec) {
        mounted.push(mount(MermaidBlock, { target: slot, props: { spec } }));
      }
    }

    for (const slot of root.querySelectorAll<HTMLElement>(
      "[data-graphite-viz]",
    )) {
      const id = slot.dataset.graphiteViz;
      const spec = id ? doc.vizBlocks.get(id) : undefined;
      if (spec) {
        mounted.push(
          mount(WorkspaceVizBlock, {
            target: slot,
            props: {
              spec,
              ...(basePath ? { basePath } : {}),
              ...(sidecar ? { assetResolver: sidecar } : {}),
            },
          }),
        );
      }
    }

    for (const slot of root.querySelectorAll<HTMLElement>(
      "[data-graphite-image]",
    )) {
      const id = slot.dataset.graphiteImage;
      const spec = id ? doc.images.get(id) : undefined;
      if (spec) {
        mounted.push(
          mount(ImageBlock, {
            target: slot,
            props: {
              spec,
              ...(basePath ? { basePath } : {}),
              ...(resolver ? { assetResolver: resolver } : {}),
              ...(openExternal ? { onOpenExternal: openExternal } : {}),
            },
          }),
        );
      }
    }

    return () => {
      for (const instance of mounted) {
        void unmount(instance);
      }
    };
  });

  function handleContainerClick(event: MouseEvent): void {
    const anchor = (event.target as HTMLElement | null)?.closest("a");
    if (!anchor) return;

    const kind = anchor.dataset.linkKind as
      LinkClickKind | "blocked" | undefined;
    const href = anchor.getAttribute("href") ?? "";
    event.preventDefault();

    if (kind === "blocked") {
      return;
    }

    if (kind === "anchor" || href.startsWith("#")) {
      const targetId = anchor.dataset.anchorId ?? href.slice(1);
      const targetEl = containerEl?.querySelector<HTMLElement>(
        `#${CSS.escape(targetId)}`,
      );
      targetEl?.scrollIntoView({ behavior: "smooth", block: "start" });
      if (anchor.classList.contains("md-anchor")) {
        void navigator.clipboard?.writeText(`#${targetId}`).catch(() => {});
      }
      onLinkClick?.(`#${targetId}`, "anchor");
      return;
    }

    onLinkClick?.(href, kind === "external" ? "external" : "local");
  }
</script>

<div class={`viewer-root width-${readingWidth}`}>
  {#if rendered.warnings.length > 0}
    <div class="viewer-warnings" role="status">
      {#each rendered.warnings as warning, idx (idx)}
        <p>{warning}</p>
      {/each}
      {#if rendered.isLargeDocument && rendered.plainText}
        <button
          type="button"
          class="raw-toggle"
          onclick={() => (showFullRawText = !showFullRawText)}
        >
          {showFullRawText ? "Back to preview" : "View full plain text"}
        </button>
      {/if}
    </div>
  {/if}

  {#if showFrontmatter && rendered.frontmatter.hasFrontmatter}
    <details class="frontmatter-box">
      <summary>Metadata ({rendered.frontmatter.entries.length})</summary>
      <dl class="frontmatter-grid">
        {#each rendered.frontmatter.entries as [key, value] (key)}
          <div class="frontmatter-item">
            <dt>{key}</dt>
            <dd>{value}</dd>
          </div>
        {/each}
      </dl>
    </details>
  {/if}

  {#if showFullRawText && rendered.plainText}
    <pre class="md-plain-pre"><code>{rendered.plainText}</code></pre>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={containerEl}
      class="graphite-doc"
      onclick={handleContainerClick}
    >
      {@html rendered.html}
    </div>
  {/if}
</div>

<style>
  .viewer-root {
    width: 100%;
    margin: 0 auto;
  }

  .viewer-root.width-narrow {
    max-width: 40rem;
  }

  .viewer-root.width-standard,
  .viewer-root.width-comfortable {
    max-width: 52rem;
  }

  .viewer-root.width-wide {
    max-width: 72rem;
  }

  .viewer-root.width-full {
    max-width: none;
  }

  .viewer-warnings {
    margin-bottom: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background-color: var(--color-status-warning-bg);
    color: var(--color-status-warning);
    font-size: var(--text-xs);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .viewer-warnings p {
    margin: 0;
  }

  .raw-toggle {
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .frontmatter-box {
    margin-bottom: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    font-size: var(--text-xs);
  }

  .frontmatter-box summary {
    cursor: pointer;
    font-weight: var(--weight-semibold);
    color: var(--color-text-secondary);
  }

  .frontmatter-grid {
    margin-top: var(--space-3);
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
    gap: var(--space-3);
  }

  .frontmatter-item {
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
  }

  .frontmatter-item dt {
    color: var(--color-text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .frontmatter-item dd {
    font-family: var(--font-mono);
    color: var(--color-text-primary);
    word-break: break-word;
  }
</style>
