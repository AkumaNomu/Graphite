<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import { createDiagnosticsController } from "./diagnostics.svelte.ts";

  let { onNavigate }: FeatureViewProps = $props();
  const controller = createDiagnosticsController();

  onMount(() => {
    void controller.refresh();
  });
</script>

<div class="diagnostics-view">
  <header class="view-header">
    <div>
      <h2 class="view-title">Diagnostics</h2>
      <p class="view-description">
        Runtime, IPC, managed window, storage directories, and database health.
      </p>
    </div>

    <div class="header-actions">
      <Button variant="ghost" onclick={() => onNavigate("home")}>
        Back to Home
      </Button>
      <Button
        variant="secondary"
        onclick={() => controller.refresh()}
        disabled={controller.loading}
      >
        {controller.loading ? "Checking…" : "Re-check IPC"}
      </Button>
    </div>
  </header>

  {#if controller.error}
    <ErrorState
      error={controller.error}
      title="Diagnostics unavailable"
      primaryLabel="Retry check"
      onPrimary={() => controller.refresh()}
    />
  {/if}

  {#if controller.loading && !controller.diagnostics}
    <LoadingState label="Querying Rust backend…" />
  {:else if controller.diagnostics}
    <section class="card" aria-label="Backend runtime details">
      <div class="status-banner status-ok">
        <span class="status-heading">Backend connected</span>
        <span class="status-detail">
          Svelte 5 and Rust IPC are communicating normally.
        </span>
      </div>

      <dl class="metrics">
        <div class="metric">
          <dt>Application</dt>
          <dd>
            {controller.diagnostics.appName} v{controller.diagnostics
              .appVersion}
          </dd>
        </div>
        <div class="metric">
          <dt>Runtime</dt>
          <dd>
            Tauri {controller.diagnostics.tauriVersion} ({controller.diagnostics
              .buildMode})
          </dd>
        </div>
        <div class="metric">
          <dt>Platform</dt>
          <dd>
            {controller.diagnostics.os} ({controller.diagnostics.osFamily},
            {controller.diagnostics.arch})
          </dd>
        </div>
        <div class="metric">
          <dt>Backend Uptime</dt>
          <dd>{controller.diagnostics.uptimeMs} ms</dd>
        </div>
        {#if controller.windowInfo}
          <div class="metric">
            <dt>Managed Window</dt>
            <dd>
              {controller.windowInfo.id} ({controller.windowInfo.kind})
            </dd>
          </div>
          <div class="metric">
            <dt>Window Title</dt>
            <dd>{controller.windowInfo.title}</dd>
          </div>
        {/if}
      </dl>
    </section>

    {#if controller.persistence}
      <section class="card" aria-label="Storage and database status">
        <div class="section-row">
          <h3 class="section-title">Storage &amp; Database</h3>
          <div class="header-actions">
            <Button
              variant="secondary"
              size="sm"
              onclick={() => void controller.openDirectory("data")}
            >
              Open Data Directory
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onclick={() => void controller.openDirectory("logs")}
            >
              Open Logs
            </Button>
          </div>
        </div>

        {#if controller.persistence.settingsStatus.warning}
          <div class="status-banner status-warn" role="status">
            <span class="status-heading">
              Settings status: {controller.persistence.settingsStatus.status}
            </span>
            <span class="status-detail">
              {controller.persistence.settingsStatus.warning}
            </span>
          </div>
        {/if}

        <dl class="metrics">
          <div class="metric">
            <dt>SQLite</dt>
            <dd>
              v{controller.persistence.database.sqliteVersion} ({controller
                .persistence.database.journalMode})
            </dd>
          </div>
          <div class="metric">
            <dt>Core Schema</dt>
            <dd>
              v{controller.persistence.database.coreSchemaVersion} ({controller
                .persistence.database.appliedMigrationsCount} migrations)
            </dd>
          </div>
          <div class="metric">
            <dt>Foreign Keys</dt>
            <dd>
              {controller.persistence.database.foreignKeysEnabled
                ? "enabled"
                : "disabled"}
            </dd>
          </div>
          <div class="metric">
            <dt>Settings Status</dt>
            <dd>{controller.persistence.settingsStatus.status}</dd>
          </div>
        </dl>

        <dl class="paths">
          <div class="metric">
            <dt>Data Directory</dt>
            <dd>{controller.persistence.paths.dataDir}</dd>
          </div>
          <div class="metric">
            <dt>Config Directory</dt>
            <dd>{controller.persistence.paths.configDir}</dd>
          </div>
          <div class="metric">
            <dt>Documents Directory</dt>
            <dd>{controller.persistence.paths.documentsDir}</dd>
          </div>
          <div class="metric">
            <dt>Backups Directory</dt>
            <dd>{controller.persistence.paths.backupsDir}</dd>
          </div>
          <div class="metric">
            <dt>Cache Directory</dt>
            <dd>{controller.persistence.paths.cacheDir}</dd>
          </div>
          <div class="metric">
            <dt>Logs Directory</dt>
            <dd>{controller.persistence.paths.logsDir}</dd>
          </div>
          <div class="metric">
            <dt>Temp Directory</dt>
            <dd>{controller.persistence.paths.tempDir}</dd>
          </div>
        </dl>
      </section>
    {/if}
  {/if}
</div>

<style>
  .diagnostics-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .view-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .view-title {
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    line-height: var(--leading-tight);
  }

  .view-description {
    margin-top: var(--space-1);
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
  }

  .header-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-sm);
  }

  .section-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .section-title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  .status-banner {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-sm);
  }

  .status-ok {
    background-color: var(--color-status-success-bg);
    color: var(--color-status-success);
  }

  .status-warn {
    background-color: var(--color-status-warning-bg);
    color: var(--color-status-warning);
  }

  .status-heading {
    font-weight: var(--weight-semibold);
  }

  .status-detail {
    color: var(--color-text-primary);
  }

  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
    gap: var(--space-4);
  }

  .paths {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-top: var(--space-3);
    border-top: var(--border-subtle);
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .metric dt {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--color-text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .metric dd {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-primary);
    word-break: break-all;
  }
</style>
