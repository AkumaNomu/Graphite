<script lang="ts">
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import Button from "../../components/Button.svelte";

  let { onNavigate }: FeatureViewProps = $props();
</script>

<div class="home-view">
  <header class="view-header">
    <h2 class="view-title">Home</h2>
    <p class="view-description">
      Minimal desktop workspace shell. Features register independently and
      communicate with the native backend through typed IPC boundaries.
    </p>
  </header>

  <section class="card" aria-label="Workspace actions">
    <p class="card-copy">
      Use the navigation rail, keyboard shortcuts (<code>Alt+1</code>,
      <code>Alt+2</code>), or programmatic navigation to switch views.
    </p>
    <div class="card-actions">
      <Button variant="primary" onclick={() => onNavigate("projects")}>
        Open Projects
      </Button>
      <Button variant="secondary" onclick={() => onNavigate("documents")}>
        Open Documents
      </Button>
      <Button variant="ghost" onclick={() => onNavigate("diagnostics")}>
        Open Diagnostics
      </Button>
    </div>
  </section>
</div>

<style>
  .home-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .view-header {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .view-title {
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    line-height: var(--leading-tight);
  }

  .view-description {
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
    max-width: 48ch;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-sm);
  }

  .card-copy {
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
  }

  .card-copy code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    padding: 0.1rem var(--space-1);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }

  .card-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
