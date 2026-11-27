<script lang="ts">
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";
  import MathBlock from "../../lib/renderer/MathBlock.svelte";
  import MermaidBlock from "../../lib/renderer/MermaidBlock.svelte";
  import type { TemplateRenderViewModel } from "../../lib/templates/rendererRegistry.ts";

  interface Props {
    model: TemplateRenderViewModel | null;
  }

  let { model }: Props = $props();
</script>

{#if !model}
  <p class="empty-msg">Select a preset to preview rendered output.</p>
{:else if model.kind === "unsupported"}
  <div class="fallback-box" role="status">
    <p class="fallback-msg">{model.fallbackMessage}</p>
    <pre class="source-pre">{model.sourceContent}</pre>
  </div>
{:else if model.kind === "markdown"}
  <DocumentViewer
    source={{
      title: model.title,
      content: model.sourceContent,
      mimeType: "text/markdown",
      untrusted: true,
    }}
    showFrontmatter={false}
    readingWidth="comfortable"
  />
{:else if model.kind === "mermaid" && model.mermaidSource}
  <MermaidBlock
    spec={{ id: `tpl-mmd-${model.title}`, source: model.mermaidSource }}
  />
{:else if model.kind === "latex" && model.latexSource}
  <div class="math-center">
    <MathBlock
      spec={{
        id: `tpl-tex-${model.title}`,
        tex: model.latexSource,
        displayMode: true,
      }}
    />
  </div>
{:else if model.kind === "svg" && model.sanitizedSvg}
  <div class="svg-frame">
    <img
      src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(model.sanitizedSvg)}`}
      alt={model.title}
    />
  </div>
{:else}
  <pre class="source-pre">{model.sourceContent}</pre>
{/if}

<style>
  .empty-msg {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-sm);
  }

  .fallback-box {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .fallback-msg {
    margin: 0;
    padding: var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--color-status-warning-bg);
    color: var(--color-status-warning);
    font-size: var(--text-xs);
  }

  .math-center {
    padding: var(--space-4);
    text-align: center;
  }

  .svg-frame {
    padding: var(--space-3);
    background: var(--color-bg-canvas);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    overflow: auto;
  }

  .svg-frame img {
    display: block;
    max-width: 100%;
    height: auto;
  }

  .source-pre {
    margin: 0;
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
    border: var(--border-subtle);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
