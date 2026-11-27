<script lang="ts">
  import { renderMathLatex, type MathRenderResult } from "./math.ts";
  import type { MathBlockSpec } from "./types.ts";

  interface Props {
    spec: MathBlockSpec;
  }

  let { spec }: Props = $props();
  let result = $state<MathRenderResult | null>(null);

  $effect(() => {
    let cancelled = false;
    const { tex, displayMode } = spec;
    void renderMathLatex(tex, displayMode).then((res) => {
      if (!cancelled) {
        result = res;
      }
    });
    return () => {
      cancelled = true;
    };
  });
</script>

{#if result?.ok}
  {#if spec.displayMode}
    <div class="math-block">{@html result.html}</div>
  {:else}
    <span class="math-inline">{@html result.html}</span>
  {/if}
{:else if result && !result.ok}
  <span
    class="math-error"
    class:math-error-block={spec.displayMode}
    title={result.error}
  >
    <span class="math-error-label">Math error:</span>
    <code>{result.tex}</code>
    <span class="math-error-msg">({result.error})</span>
  </span>
{:else}
  <code class="math-pending">{spec.tex}</code>
{/if}

<style>
  .math-block {
    margin: var(--space-4) 0;
    padding: var(--space-2) 0;
    overflow-x: auto;
    text-align: center;
  }

  .math-inline {
    display: inline-block;
    vertical-align: middle;
  }

  .math-error {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    padding: 0.125rem var(--space-2);
    border-radius: var(--radius-sm);
    background-color: var(--color-status-error-bg);
    color: var(--color-status-error);
    font-size: var(--text-xs);
  }

  .math-error-block {
    display: flex;
    margin: var(--space-3) 0;
    padding: var(--space-2) var(--space-3);
  }

  .math-error-label {
    font-weight: var(--weight-semibold);
  }

  .math-error-msg {
    color: var(--color-text-secondary);
  }

  .math-pending {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }
</style>
