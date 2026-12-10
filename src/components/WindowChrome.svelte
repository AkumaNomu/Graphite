<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { windowService } from "../app/windowService.ts";
  import Icon from "./Icon.svelte";

  interface Props {
    workspaceNavigation?: Snippet | undefined;
    topBarActions?: Snippet | null;
    documentTitle: string;
    documentKindLabel?: string;
    saveState?: "idle" | "saving" | "saved" | "error";
    saveErrorMessage?: string | undefined;
    railOpen?: boolean;
    onToggleRail?: () => void;
    onOpenPalette?: () => void;
    onRetrySave?: () => void;
  }

  let {
    workspaceNavigation,
    topBarActions,
    documentTitle,
    documentKindLabel = "Workspace",
    saveState = "saved",
    saveErrorMessage,
    railOpen = false,
    onToggleRail,
    onOpenPalette,
    onRetrySave,
  }: Props = $props();

  let maximized = $state(false);

  async function refreshWindowState(): Promise<void> {
    const info = await windowService.getMainWindowInfo();
    if (info.ok) {
      maximized = info.value.maximized;
    }
  }

  onMount(() => {
    void refreshWindowState();
    const timer = setTimeout(() => void refreshWindowState(), 250);
    const onResize = () => void refreshWindowState();
    window.addEventListener("resize", onResize);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("resize", onResize);
    };
  });

  function handleDragPointerDown(event: PointerEvent): void {
    if (event.button !== 0 || event.detail > 1) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, a, [data-no-drag='true']")) return;
    void windowService.startMainWindowDrag();
  }

  async function handleToggleMaximize(): Promise<void> {
    const res = await windowService.toggleMaximizeMainWindow();
    if (res.ok) {
      maximized = res.value;
    } else {
      await refreshWindowState();
    }
  }
</script>

<header class="win-chrome" aria-label="Graphite window title bar">
  <div class="win-chrome__left" data-no-drag="true">
    {#if onToggleRail}
      <button
        type="button"
        class="chrome-tool-btn"
        class:is-active={railOpen}
        aria-label={railOpen
          ? "Hide workspace tabs (Ctrl+B)"
          : "Show workspace tabs (Ctrl+B)"}
        aria-pressed={railOpen}
        title="Workspace tabs (Ctrl+B)"
        onclick={onToggleRail}
      >
        <Icon name="rail" size={14} />
      </button>
    {/if}
    <div class="brand-mark" aria-hidden="true">
      <Icon name="graphite" size={14} />
    </div>
    {#if workspaceNavigation}
      {@render workspaceNavigation()}
    {:else}
      <span class="doc-title" title={documentTitle}>{documentTitle}</span>
      <span class="doc-kind">{documentKindLabel}</span>
    {/if}
    {@render topBarActions?.()}
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="win-chrome__drag"
    onpointerdown={handleDragPointerDown}
    ondblclick={() => void handleToggleMaximize()}
  ></div>

  <div class="win-chrome__right" data-no-drag="true">
    {#if onRetrySave}
      {#if saveState === "error"}
        <button
          type="button"
          class="chrome-status is-error"
          title={saveErrorMessage ?? "Retry save"}
          onclick={onRetrySave}
        >
          Save error · Retry
        </button>
      {:else}
        <button
          type="button"
          class="chrome-status"
          class:is-saving={saveState === "saving"}
          title="Save workspace (Ctrl+S)"
          onclick={onRetrySave}
        >
          <span class="status-dot" aria-hidden="true"></span>
          <span>{saveState === "saving" ? "Saving" : "Saved"}</span>
        </button>
      {/if}
    {/if}

    {#if onOpenPalette}
      <button
        type="button"
        class="chrome-cmd-btn"
        aria-label="Open command palette (Ctrl+K)"
        title="Command Palette (Ctrl+K)"
        onclick={onOpenPalette}
      >
        <Icon name="search" size={12} />
        <span>Ctrl+K</span>
      </button>
    {/if}

    <div class="win-caption-group" role="group" aria-label="Window controls">
      <button
        type="button"
        class="win-cap-btn"
        aria-label="Minimize window"
        title="Minimize"
        onclick={() => void windowService.minimizeMainWindow()}
      >
        <Icon name="minimize" size={12} />
      </button>
      <button
        type="button"
        class="win-cap-btn"
        aria-label={maximized ? "Restore window" : "Maximize window"}
        title={maximized ? "Restore" : "Maximize"}
        onclick={() => void handleToggleMaximize()}
      >
        <Icon name={maximized ? "restore" : "maximize"} size={12} />
      </button>
      <button
        type="button"
        class="win-cap-btn win-cap-btn--close"
        aria-label="Close window"
        title="Close"
        onclick={() => void windowService.closeMainWindow()}
      >
        <Icon name="close" size={12} />
      </button>
    </div>
  </div>
</header>

<style>
  .win-chrome {
    height: var(--chrome-height);
    min-height: var(--chrome-height);
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 8px;
    background: var(--color-bg-surface);
    border-bottom: 1px solid var(--color-border-subtle-raw);
    user-select: none;
    z-index: var(--z-overlay);
  }

  .win-chrome__left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .win-chrome__drag {
    flex: 1;
    min-width: 32px;
    height: 100%;
    cursor: default;
  }

  .win-chrome__right {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 100%;
  }

  .chrome-tool-btn {
    width: 26px;
    height: 24px;
    display: grid;
    place-items: center;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
  }

  .chrome-tool-btn:hover,
  .chrome-tool-btn.is-active {
    background: var(--color-bg-subtle);
    color: var(--color-text-primary);
    border-color: var(--color-border-subtle-raw);
  }

  .chrome-tool-btn.is-active {
    color: var(--color-accent-hover);
  }

  .brand-mark {
    display: grid;
    place-items: center;
    color: var(--color-accent-hover);
    opacity: 0.9;
  }

  .doc-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--color-text-primary);
    letter-spacing: 0.01em;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .doc-kind {
    font-size: 10px;
    font-weight: var(--weight-medium);
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--color-text-muted);
    padding: 1px 6px;
    border: 1px solid var(--color-border-subtle-raw);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
  }

  .chrome-status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--color-text-muted);
    font-size: 11px;
  }

  .chrome-status:hover {
    color: var(--color-text-secondary);
    background: var(--color-bg-elevated);
  }

  .status-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--color-text-muted);
  }

  .chrome-status.is-saving .status-dot {
    background: var(--color-accent-hover);
    box-shadow: none;
  }

  .chrome-status.is-error {
    color: var(--color-status-error);
    background: var(--color-accent-subtle);
    border-color: var(--color-accent);
  }

  .chrome-cmd-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-border-subtle-raw);
    background: var(--color-bg-elevated);
    color: var(--color-text-secondary);
    font-size: 11px;
    font-family: var(--font-sans);
  }

  .chrome-cmd-btn:hover {
    color: var(--color-text-primary);
    border-color: var(--color-border-strong-raw);
  }

  .win-caption-group {
    display: flex;
    align-items: stretch;
    height: 100%;
    margin-left: 2px;
  }

  .win-cap-btn {
    width: 42px;
    height: 100%;
    display: grid;
    place-items: center;
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  .win-cap-btn:hover {
    background: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }

  .win-cap-btn--close:hover {
    background: var(--color-accent);
    color: var(--color-accent-contrast);
  }

  .win-cap-btn:focus-visible,
  .chrome-tool-btn:focus-visible,
  .chrome-cmd-btn:focus-visible,
  .chrome-status:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: -2px;
  }
</style>
