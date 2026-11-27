<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    icon: IconName;
    label: string;
    title?: string;
    active?: boolean;
    disabled?: boolean;
    size?: "sm" | "md";
    showLabel?: boolean;
    compactLabel?: string;
    variant?: "ghost" | "subtle" | "accent";
    onclick?: (event: MouseEvent) => void;
  }

  let {
    icon,
    label,
    title = label,
    active = false,
    disabled = false,
    size = "md",
    showLabel = false,
    compactLabel,
    variant = "ghost",
    onclick,
  }: Props = $props();
</script>

<button
  type="button"
  class={`g-icon-btn g-icon-btn--${size} g-icon-btn--${variant}`}
  class:is-active={active}
  class:with-label={showLabel}
  aria-label={label}
  aria-pressed={active ? "true" : undefined}
  {title}
  {disabled}
  {onclick}
>
  <Icon name={icon} size={size === "sm" ? 14 : 15} />
  {#if showLabel}
    <span class="g-icon-btn__label">{compactLabel ?? label}</span>
  {/if}
</button>

<style>
  .g-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    line-height: 1;
    white-space: nowrap;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard),
      box-shadow var(--duration-fast) var(--ease-standard);
  }

  .g-icon-btn--sm {
    height: 26px;
    min-width: 26px;
    padding: 0 6px;
  }

  .g-icon-btn--md {
    height: 30px;
    min-width: 30px;
    padding: 0 8px;
  }

  .g-icon-btn.with-label {
    padding: 0 10px;
  }

  .g-icon-btn--subtle {
    border-color: var(--color-border-subtle-raw);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }

  .g-icon-btn--accent {
    border-color: var(--color-accent);
    background: var(--color-accent);
    color: var(--color-accent-contrast);
  }

  .g-icon-btn:hover:not(:disabled):not(.is-active) {
    background: var(--color-bg-subtle);
    color: var(--color-text-primary);
    border-color: var(--color-border-subtle-raw);
  }

  .g-icon-btn.is-active {
    background: var(--color-accent-subtle);
    border-color: var(--color-accent);
    color: var(--color-text-primary);
    box-shadow: none;
  }

  .g-icon-btn:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: 1px;
  }

  .g-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .g-icon-btn__label {
    letter-spacing: 0.01em;
  }
</style>
