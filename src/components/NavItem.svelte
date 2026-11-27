<script lang="ts">
  interface Props {
    label: string;
    active?: boolean;
    shortcutHint?: string;
    onclick: () => void;
  }

  let { label, active = false, shortcutHint, onclick }: Props = $props();
</script>

<button
  type="button"
  class="nav-item"
  class:is-active={active}
  aria-current={active ? "page" : undefined}
  {onclick}
>
  <span class="nav-label">{label}</span>
  {#if shortcutHint}
    <kbd class="nav-shortcut">{shortcutHint}</kbd>
  {/if}
</button>

<style>
  .nav-item {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: var(--border-width) solid transparent;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--color-text-secondary);
    text-align: left;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard);
  }

  .nav-item:hover {
    background-color: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }

  .nav-item.is-active {
    background-color: var(--color-bg-elevated);
    color: var(--color-text-primary);
    border-color: var(--color-border-strong-raw);
    box-shadow: var(--shadow-sm);
  }

  .nav-shortcut {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }
</style>
