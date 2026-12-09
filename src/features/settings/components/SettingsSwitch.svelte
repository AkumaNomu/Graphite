<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    disabled?: boolean;
    onchange: (checked: boolean) => void;
  }

  let { checked, label, disabled = false, onchange }: Props = $props();
</script>

<button
  class="switch"
  class:is-on={checked}
  type="button"
  role="switch"
  aria-label={label}
  aria-checked={checked}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="switch-thumb"></span>
</button>

<style>
  .switch {
    display: inline-flex;
    width: 44px;
    height: 26px;
    flex: none;
    align-items: center;
    padding: 3px;
    border: 1px solid var(--color-border-strong-raw);
    border-radius: 999px;
    background: var(--color-bg-elevated);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard);
  }

  .switch.is-on {
    border-color: var(--color-accent);
    background: var(--color-accent-subtle);
  }

  .switch-thumb {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--color-text-secondary);
    transition:
      transform var(--duration-fast) var(--ease-standard),
      background-color var(--duration-fast) var(--ease-standard);
  }

  .switch.is-on .switch-thumb {
    transform: translateX(17px);
    background: var(--color-accent-hover);
  }

  .switch:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  .switch:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: 3px;
  }
</style>
