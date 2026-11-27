<script lang="ts">
  import { onMount } from "svelte";
  import { DEFAULT_FEATURE_ID } from "./app/registry.ts";
  import { createShellController } from "./app/shell.svelte.ts";
  import ErrorState from "./components/ErrorState.svelte";
  import LoadingState from "./components/LoadingState.svelte";
  import WindowChrome from "./components/WindowChrome.svelte";
  import { classifyError } from "./lib/errors/appError.ts";

  const shell = createShellController();

  onMount(() => {
    void shell.initialize();
  });
</script>

<svelte:window onkeydown={(e) => shell.handleGlobalKeydown(e)} />

<div class="app-shell">
  <WindowChrome
    documentTitle={shell.navigation.activeFeature.name}
    documentKindLabel="Workspace"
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
    <main class="canvas-only-shell">
      {#key shell.navigation.activeFeature.id}
        {@const activeFeature = shell.navigation.activeFeature}
        <svelte:boundary
          onerror={(err) =>
            shell.captureRenderError(err, `feature:${activeFeature.id}`)}
        >
          {@const ActiveView = activeFeature.view}
          <ActiveView onNavigate={(id) => shell.navigateTo(id)} />

          {#snippet failed(err, reset)}
            <div class="fatal-shell">
              <div class="fatal-container">
                <ErrorState
                  error={shell.renderError ??
                    classifyError(err, {
                      source: `feature:${activeFeature.id}`,
                      phase: "render",
                    })}
                  title={`${activeFeature.name} failed to render`}
                  primaryLabel="Retry"
                  onPrimary={() => {
                    shell.clearSimulatedCrash();
                    shell.resetRenderError();
                    reset();
                    shell.navigateTo(DEFAULT_FEATURE_ID);
                  }}
                />
              </div>
            </div>
          {/snippet}
        </svelte:boundary>
      {/key}
    </main>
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

  .canvas-only-shell {
    width: 100%;
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow: hidden;
    background-color: var(--color-bg-canvas);
  }
</style>
