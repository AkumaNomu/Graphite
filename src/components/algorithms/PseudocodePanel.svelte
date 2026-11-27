<script lang="ts">
  import type {
    AlgorithmComplexity,
    PseudocodeLine,
  } from "../../lib/algorithms/types.ts";

  interface Props {
    pseudocode: readonly PseudocodeLine[];
    activeLineId: string;
    explanation: string;
    invariants?: readonly string[] | undefined;
    complexity?: AlgorithmComplexity | undefined;
    prerequisites?: readonly string[] | undefined;
  }

  let {
    pseudocode,
    activeLineId,
    explanation,
    invariants,
    complexity,
    prerequisites,
  }: Props = $props();
</script>

<div class="pseudo-panel">
  <section class="card" aria-label="Current step explanation">
    <div class="card-label">Step Explanation</div>
    <p class="explanation">{explanation}</p>
  </section>

  <section class="card" aria-label="Synchronized pseudocode">
    <div class="card-label">Pseudocode</div>
    <ol class="code-lines">
      {#each pseudocode as line (line.id)}
        <li
          class="code-line"
          class:active={line.id === activeLineId}
          style:padding-left="{10 + line.indent * 16}px"
        >
          <code>{line.text}</code>
        </li>
      {/each}
    </ol>
  </section>

  {#if invariants && invariants.length > 0}
    <section class="card" aria-label="Algorithm invariants">
      <div class="card-label">Invariants</div>
      <ul class="notes-list">
        {#each invariants as inv (inv)}
          <li>{inv}</li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if complexity}
    <section class="card" aria-label="Complexity and prerequisites">
      <div class="card-label">Complexity</div>
      <div class="cx-grid">
        <span>Best: <code>{complexity.timeBest}</code></span>
        <span>Avg: <code>{complexity.timeAvg}</code></span>
        <span>Worst: <code>{complexity.timeWorst}</code></span>
        <span>Space: <code>{complexity.space}</code></span>
      </div>
      {#if prerequisites && prerequisites.length > 0}
        <div class="prereqs">
          <strong>Prerequisites:</strong>
          {prerequisites.join("; ")}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .pseudo-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .card {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 10px 12px;
  }

  .card-label {
    font-size: 0.74rem;
    font-weight: 600;
    text-transform: uppercase;
    color: var(--color-text-muted);
    margin-bottom: 6px;
  }

  .explanation {
    margin: 0;
    font-size: 0.88rem;
    line-height: 1.4;
  }

  .code-lines {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .code-line {
    font-family: var(--font-mono);
    font-size: 0.78rem;
    padding: 4px 8px;
    border-radius: 4px;
    color: var(--color-text);
  }

  .code-line.active {
    background: color-mix(
      in srgb,
      var(--color-accent) 18%,
      var(--color-surface)
    );
    border-left: 3px solid var(--color-accent);
    font-weight: 600;
  }

  .notes-list {
    margin: 0;
    padding-left: 16px;
    font-size: 0.8rem;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .cx-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    font-size: 0.78rem;
  }

  .prereqs {
    margin-top: 8px;
    font-size: 0.77rem;
    color: var(--color-text-muted);
  }
</style>
