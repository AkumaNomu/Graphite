<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { featureRegistry, type FeatureId } from "./app/registry.ts";
  import { createShellController } from "./app/shell.svelte.ts";
  import ErrorState from "./components/ErrorState.svelte";
  import LoadingState from "./components/LoadingState.svelte";
  import WindowChrome from "./components/WindowChrome.svelte";
  import Icon from "./components/Icon.svelte";
  import { classifyError } from "./lib/errors/appError.ts";

  const shell = createShellController();
  const visited = new SvelteSet<FeatureId>();
  let topBarActions = $state<Snippet | null>(null);

  $effect(() => {
    if (shell.initialized) visited.add(shell.navigation.activeId);
  });

  onMount(() => {
    void shell.initialize();
  });
</script>

<svelte:window onkeydown={(e) => shell.handleGlobalKeydown(e)} />

{#snippet workspaceNavigation()}
  <nav class="workspace-navigation" aria-label="Workspaces">
    {#each featureRegistry.navItems as feature (feature.id)}
      <button
        type="button"
        aria-current={shell.navigation.activeId === feature.id
          ? "page"
          : undefined}
        onclick={() => shell.navigateTo(feature.id)}>{feature.name}</button
      >
    {/each}
    <button
      type="button"
      class="workspace-settings-button"
      aria-label="Open settings"
      title="Settings"
      onclick={() => shell.navigateTo("settings")}
      ><Icon name="settings" size={14} /></button
    >
  </nav>
{/snippet}

<div class="app-shell">
  <WindowChrome
    documentTitle={shell.navigation.activeFeature.name}
    documentKindLabel="Workspace"
    workspaceNavigation={shell.initialized ? workspaceNavigation : undefined}
    {topBarActions}
  />

  {#if shell.fatalError}
    <main class="fatal-shell">
      <div class="fatal-container">
        <ErrorState
          error={shell.fatalError}
          title="Application failed to initialize"
          primaryLabel="Retry initialization"
          onPrimary={() => void shell.initialize()}
        />
      </div>
    </main>
  {:else if !shell.initialized}
    <main class="fatal-shell">
      <LoadingState label="Initializing Graphite…" />
    </main>
  {:else}
    <main class="workspace-shell">
      {#each featureRegistry.items.filter( (feature) => visited.has(feature.id) ) as feature (feature.id)}
        {@const active = shell.navigation.activeId === feature.id}
        <div class="workspace-view" hidden={!active}>
          <svelte:boundary
            onerror={(err) =>
              shell.captureRenderError(err, `feature:${feature.id}`)}
          >
            {@const View = feature.view}
            <View
              {active}
              onNavigate={(id) => shell.navigateTo(id)}
              onBack={() => shell.returnFromSettings()}
              setTopBarActions={(actions) => (topBarActions = actions)}
            />

            {#snippet failed(err, reset)}
              <div class="fatal-shell">
                <div class="fatal-container">
                  <ErrorState
                    error={classifyError(err, {
                      source: `feature:${feature.id}`,
                      phase: "render",
                    })}
                    title={`${feature.name} failed to render`}
                    primaryLabel="Retry"
                    onPrimary={() => {
                      shell.clearSimulatedCrash();
                      shell.resetRenderError();
                      reset();
                    }}
                  />
                </div>
              </div>
            {/snippet}
          </svelte:boundary>
        </div>
      {/each}
    </main>
  {/if}
  {#if shell.screenshotMessage}
    <div class="screenshot-status" role="status">{shell.screenshotMessage}</div>
  {/if}
</div>

<style>
  .app-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background-color: var(--color-bg-canvas);
  }

  .fatal-shell {
    width: 100%;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    background-color: var(--color-bg-canvas);
  }

  .fatal-container {
    width: 100%;
    max-width: var(--shell-max-width);
  }

  .workspace-shell {
    width: 100%;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background-color: var(--color-bg-canvas);
  }

  .workspace-view {
    height: 100%;
  }

  .screenshot-status {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    z-index: var(--z-overlay);
    padding: var(--space-2) var(--space-3);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
  }

  .workspace-navigation {
    display: flex;
    gap: var(--space-1);
  }

  .workspace-navigation button {
    padding: 3px var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .workspace-navigation button:hover,
  .workspace-navigation button[aria-current="page"] {
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }

  .workspace-navigation button[aria-current="page"] {
    border-color: var(--color-border-subtle-raw);
  }

  .workspace-navigation button:focus-visible {
    outline: 2px solid var(--color-accent-hover);
  }

  .workspace-navigation .workspace-settings-button {
    display: inline-grid;
    width: 26px;
    height: 26px;
    place-items: center;
    margin-left: var(--space-1);
    padding: 0;
  }
</style>
