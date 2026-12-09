<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    description?: string;
    children: Snippet;
  }

  let { title, description, children }: Props = $props();
</script>

<div class="setting-row">
  <div class="setting-copy">
    <strong>{title}</strong>
    {#if description}<p>{description}</p>{/if}
  </div>
  <div class="setting-control">{@render children()}</div>
</div>

<style>
  .setting-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(220px, 0.85fr);
    align-items: center;
    gap: var(--space-6);
    min-height: 72px;
    padding: var(--space-3) 0;
    border-bottom: var(--border-subtle);
  }

  .setting-copy {
    min-width: 0;
  }

  .setting-copy strong {
    display: block;
    color: var(--color-text-primary);
    font-size: var(--text-md);
    font-weight: var(--weight-medium);
  }

  .setting-copy p {
    margin: 5px 0 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .setting-control {
    display: flex;
    min-width: 0;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  @media (max-width: 1180px) {
    .setting-row {
      grid-template-columns: minmax(0, 1fr) minmax(190px, 0.8fr);
      gap: var(--space-4);
    }
  }

  @media (max-width: 900px) {
    .setting-row {
      grid-template-columns: minmax(0, 1fr);
      align-items: start;
      gap: var(--space-2);
    }

    .setting-control {
      justify-content: flex-start;
    }
  }
</style>
