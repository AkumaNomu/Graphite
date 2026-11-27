<script lang="ts">
  interface Props {
    label?: string;
  }

  let { label = "Loading…" }: Props = $props();
</script>

<div class="loading-state" role="status" aria-live="polite">
  <span class="indicator" aria-hidden="true"></span>
  <span class="label">{label}</span>
</div>

<style>
  .loading-state {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .indicator {
    width: 0.75rem;
    height: 0.75rem;
    border-radius: 50%;
    border: 2px solid var(--color-border-strong-raw);
    border-top-color: var(--color-accent);
    animation: spin 750ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
