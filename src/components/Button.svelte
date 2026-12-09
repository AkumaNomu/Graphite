<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    variant?: "primary" | "secondary" | "ghost";
    size?: "sm" | "md";
    type?: "button" | "submit" | "reset";
    disabled?: boolean;
    ariaPressed?: boolean;
    title?: string;
    onclick?: (event: MouseEvent) => void;
    children: Snippet;
  }

  let {
    variant = "secondary",
    size = "md",
    type = "button",
    disabled = false,
    ariaPressed,
    title,
    onclick,
    children,
  }: Props = $props();
</script>

<button
  {type}
  {disabled}
  aria-pressed={ariaPressed}
  {title}
  {onclick}
  class={`ui-btn ui-btn--${variant} ui-btn--${size}`}
>
  {@render children()}
</button>

<style>
  .ui-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    border-radius: var(--radius-sm);
    font-weight: var(--weight-medium);
    line-height: var(--leading-tight);
    white-space: nowrap;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  .ui-btn--sm {
    padding: var(--space-1) var(--space-3);
    font-size: var(--text-xs);
  }

  .ui-btn--md {
    padding: var(--space-2) var(--space-3);
    font-size: var(--text-sm);
  }

  .ui-btn--primary {
    border: var(--border-width) solid var(--color-accent);
    background-color: var(--color-accent);
    color: var(--color-accent-contrast);
  }

  .ui-btn--primary:hover:not(:disabled) {
    background-color: var(--color-accent-hover);
    border-color: var(--color-accent-hover);
  }

  .ui-btn--secondary {
    border: var(--border-strong);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }

  .ui-btn--secondary:hover:not(:disabled) {
    background-color: var(--color-bg-subtle);
  }

  .ui-btn--ghost {
    border: var(--border-width) solid transparent;
    background-color: transparent;
    color: var(--color-text-secondary);
  }

  .ui-btn--ghost:hover:not(:disabled) {
    background-color: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }

  .ui-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }
</style>
