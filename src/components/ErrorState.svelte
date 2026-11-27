<script lang="ts">
  import type { StructuredError } from "../lib/errors/appError.ts";
  import Button from "./Button.svelte";

  interface Props {
    error: StructuredError;
    title?: string;
    primaryLabel?: string;
    onPrimary?: () => void;
    secondaryLabel?: string;
    onSecondary?: () => void;
  }

  let {
    error,
    title = "Operation failed",
    primaryLabel = "Retry",
    onPrimary,
    secondaryLabel,
    onSecondary,
  }: Props = $props();

  const categoryLabels: Record<StructuredError["category"], string> = {
    rendering: "Rendering Error",
    ipc: "IPC Error",
    application: "Application Error",
    native_runtime: "Native Runtime Error",
  };
</script>

<section class="error-state" role="alert" aria-live="assertive">
  <header class="error-header">
    <span class="error-badge">{categoryLabels[error.category]}</span>
    <span class="error-code">{error.code}</span>
  </header>

  <div class="error-body">
    <h2 class="error-title">{title}</h2>
    <p class="error-message">{error.message}</p>
    <p class="error-meta">
      Source: <code>{error.source}</code>
    </p>
  </div>

  {#if import.meta.env.DEV && error.details}
    <details class="error-details">
      <summary>Diagnostic trace (dev)</summary>
      <pre>{error.details}</pre>
    </details>
  {/if}

  {#if onPrimary || (secondaryLabel && onSecondary)}
    <div class="error-actions">
      {#if onPrimary}
        <Button variant="primary" size="sm" onclick={onPrimary}>
          {primaryLabel}
        </Button>
      {/if}
      {#if secondaryLabel && onSecondary}
        <Button variant="secondary" size="sm" onclick={onSecondary}>
          {secondaryLabel}
        </Button>
      {/if}
    </div>
  {/if}
</section>

<style>
  .error-state {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    border: var(--border-width) solid var(--color-status-error);
    border-radius: var(--radius-md);
    background-color: var(--color-status-error-bg);
  }

  .error-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-xs);
  }

  .error-badge {
    font-weight: var(--weight-semibold);
    color: var(--color-status-error);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .error-code {
    font-family: var(--font-mono);
    color: var(--color-text-secondary);
  }

  .error-body {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .error-title {
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--color-text-primary);
  }

  .error-message {
    font-size: var(--text-sm);
    color: var(--color-text-primary);
  }

  .error-meta {
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .error-meta code {
    font-family: var(--font-mono);
  }

  .error-details {
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .error-details summary {
    cursor: pointer;
    font-weight: var(--weight-medium);
  }

  .error-details pre {
    margin: var(--space-2) 0 0;
    padding: var(--space-2);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-x: auto;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .error-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
