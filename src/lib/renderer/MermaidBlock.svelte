<script lang="ts">
  import {
    renderMermaidDiagram,
    type MermaidRenderResult,
  } from "./diagrams.ts";
  import type { MermaidBlockSpec } from "./types.ts";

  interface Props {
    spec: MermaidBlockSpec;
  }

  let { spec }: Props = $props();

  let result = $state<MermaidRenderResult | null>(null);
  let showSource = $state(false);
  let fullscreen = $state(false);
  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let dragging = $state(false);
  let dragOriginX = 0;
  let dragOriginY = 0;

  function detectThemeMode(): "light" | "dark" {
    if (typeof document !== "undefined") {
      const resolved = document.documentElement.dataset.resolvedTheme;
      if (resolved === "dark" || resolved === "light") {
        return resolved;
      }
    }
    return "light";
  }

  $effect(() => {
    let cancelled = false;
    const theme = detectThemeMode();
    void renderMermaidDiagram(spec.source, theme).then((res) => {
      if (!cancelled) {
        result = res;
      }
    });
    return () => {
      cancelled = true;
    };
  });

  function resetTransform(): void {
    zoom = 1;
    panX = 0;
    panY = 0;
  }

  function onPointerDown(event: PointerEvent): void {
    dragging = true;
    dragOriginX = event.clientX - panX;
    dragOriginY = event.clientY - panY;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent): void {
    if (!dragging) return;
    panX = event.clientX - dragOriginX;
    panY = event.clientY - dragOriginY;
  }

  function onPointerUp(): void {
    dragging = false;
  }
</script>

<div class="mermaid-card">
  <div class="mermaid-header">
    <span class="mermaid-label">Mermaid Diagram</span>
    <div class="mermaid-actions">
      {#if result?.ok}
        <button
          type="button"
          class="mermaid-btn"
          onclick={() => (zoom = Math.max(0.4, +(zoom - 0.2).toFixed(2)))}
        >
          -
        </button>
        <button type="button" class="mermaid-btn" onclick={resetTransform}>
          {Math.round(zoom * 100)}%
        </button>
        <button
          type="button"
          class="mermaid-btn"
          onclick={() => (zoom = Math.min(3, +(zoom + 0.2).toFixed(2)))}
        >
          +
        </button>
        <button
          type="button"
          class="mermaid-btn"
          onclick={() => (fullscreen = !fullscreen)}
        >
          {fullscreen ? "Exit Fullscreen" : "Fullscreen"}
        </button>
      {/if}
      <button
        type="button"
        class="mermaid-btn"
        onclick={() => (showSource = !showSource)}
      >
        {showSource ? "Diagram" : "Source"}
      </button>
    </div>
  </div>

  {#if showSource}
    <pre class="mermaid-source"><code>{spec.source}</code></pre>
  {:else if result === null}
    <div class="mermaid-loading">Rendering diagram…</div>
  {:else if result.ok}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="mermaid-viewport"
      class:is-fullscreen={fullscreen}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    >
      {#if fullscreen}
        <button
          type="button"
          class="fullscreen-close"
          onclick={() => (fullscreen = false)}
        >
          Close
        </button>
      {/if}
      <div
        class="mermaid-stage"
        style={`transform: translate(${panX}px, ${panY}px) scale(${zoom});`}
      >
        {@html result.svg}
      </div>
    </div>
  {:else}
    <div class="mermaid-error" role="alert">
      <p class="mermaid-error-title">Diagram syntax error: {result.error}</p>
      <pre class="mermaid-source"><code>{result.source}</code></pre>
    </div>
  {/if}
</div>

<style>
  :global(.mermaid-stage .edgePath path),
  :global(.mermaid-stage .flowchart-link),
  :global(.mermaid-stage .messageLine0),
  :global(.mermaid-stage .messageLine1) {
    stroke: #94a3b8 !important;
  }

  :global(.mermaid-stage .label),
  :global(.mermaid-stage .nodeLabel),
  :global(.mermaid-stage .edgeLabel),
  :global(.mermaid-stage text) {
    color: #e2e8f0 !important;
    fill: #e2e8f0 !important;
  }

  :global(.mermaid-stage .edgeLabel rect) {
    fill: #111318 !important;
  }

  .mermaid-card {
    margin: var(--space-4) 0;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    overflow: hidden;
  }

  .mermaid-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background-color: var(--color-bg-subtle);
    border-bottom: var(--border-subtle);
  }

  .mermaid-label {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--color-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .mermaid-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .mermaid-btn {
    padding: 0.15rem var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .mermaid-btn:hover {
    color: var(--color-text-primary);
  }

  .mermaid-viewport {
    position: relative;
    overflow: hidden;
    padding: var(--space-4);
    min-height: 8rem;
    cursor: grab;
    display: flex;
    justify-content: center;
    align-items: center;
    touch-action: none;
  }

  .mermaid-viewport:active {
    cursor: grabbing;
  }

  .mermaid-viewport.is-fullscreen {
    position: fixed;
    inset: var(--space-4);
    z-index: var(--z-overlay);
    background-color: var(--color-bg-surface);
    border: var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }

  .fullscreen-close {
    position: absolute;
    top: var(--space-3);
    right: var(--space-3);
    z-index: 2;
    padding: var(--space-1) var(--space-3);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .mermaid-stage {
    transform-origin: center center;
    max-width: 100%;
  }

  .mermaid-loading {
    padding: var(--space-4);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .mermaid-source {
    margin: 0;
    padding: var(--space-3);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-x: auto;
    color: var(--color-text-primary);
  }

  .mermaid-error {
    padding: var(--space-3);
    background-color: var(--color-status-error-bg);
  }

  .mermaid-error-title {
    margin: 0 0 var(--space-2);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--color-status-error);
  }
</style>
