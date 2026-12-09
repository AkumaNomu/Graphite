<script lang="ts">
  import { onDestroy } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    message: string | null;
    tone?: "status" | "error";
  }

  let { message, tone = "status" }: Props = $props();
  let visible = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    if (timer) clearTimeout(timer);
    visible = Boolean(message);
    if (message) timer = setTimeout(() => (visible = false), 4200);
  });

  onDestroy(() => {
    if (timer) clearTimeout(timer);
  });
</script>

{#if message && visible}
  <div
    class="toast"
    class:is-error={tone === "error"}
    role={tone === "error" ? "alert" : "status"}
  >
    <Icon name={tone === "error" ? "warning" : "check"} size={16} />
    <span>{message}</span>
    <button
      type="button"
      aria-label="Dismiss notification"
      onclick={() => (visible = false)}
    >
      <Icon name="close" size={14} />
    </button>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    right: var(--space-5);
    bottom: var(--space-5);
    z-index: var(--z-toast, 1000);
    display: flex;
    max-width: min(480px, calc(100vw - 32px));
    align-items: center;
    gap: var(--space-3);
    padding: 12px 14px;
    border: var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    box-shadow: 0 8px 28px rgb(0 0 0 / 32%);
    font-size: var(--text-sm);
    animation: toast-enter 140ms ease-out;
  }
  .toast > :global(svg:first-child) {
    flex: none;
    color: var(--color-status-success);
  }
  .toast.is-error > :global(svg:first-child) {
    color: var(--color-status-error);
  }
  .toast > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .toast button {
    display: grid;
    width: 28px;
    height: 28px;
    flex: none;
    place-items: center;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
  }
  .toast button:hover {
    background: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }
  .toast button:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: 2px;
  }
  @keyframes toast-enter {
    from {
      opacity: 0;
      transform: translateY(5px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
</style>
