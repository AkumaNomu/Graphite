<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { settingsStore } from "../../app/settings.svelte.ts";
  import {
    DEFAULT_LAYOUT_PREFERENCES,
    normalizeShortcutCombo,
    WORKSPACE_SHORTCUTS,
  } from "../../app/shortcutsCore.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    getSearchIndexStatus,
    rebuildSearchIndex,
  } from "../../lib/ipc/search.ts";
  import {
    exportWorkspaceBackupWithDialog,
    fetchPersistenceStatus,
    openAppDirectory,
    restoreWorkspaceBackupWithDialog,
    runStorageMaintenance,
  } from "../../lib/ipc/storage.ts";
  import type {
    AppearanceMode,
    PersistenceStatus,
    ReadingWidth,
    SearchIndexStatus,
    UiDensity,
  } from "../../lib/ipc/types.ts";

  let { onNavigate }: FeatureViewProps = $props();

  let activeCategory = $state<
    "appearance" | "shortcuts" | "integrations" | "storage"
  >("appearance");
  let persistence = $state<PersistenceStatus | null>(null);
  let searchStatus = $state<SearchIndexStatus | null>(null);
  let rebuildingIndex = $state(false);
  let backupNotice = $state<string | null>(null);
  let runningMaintenance = $state(false);
  let actionError = $state<StructuredError | null>(null);
  let loading = $state(false);
  let shortcutInput = $state(
    settingsStore.settings?.quickCaptureShortcut ?? "Alt+Shift+N",
  );
  let editorPathInput = $state(
    settingsStore.settings?.preferredEditorPath ?? "",
  );
  let shortcutDrafts = $state<Record<string, string>>({});

  const layout = $derived(
    settingsStore.settings?.layout ?? DEFAULT_LAYOUT_PREFERENCES,
  );

  $effect(() => {
    const effective = settingsStore.effectiveShortcuts;
    const next: Record<string, string> = {};
    for (const def of WORKSPACE_SHORTCUTS) {
      next[def.id] = effective[def.id];
    }
    shortcutDrafts = next;
  });

  const appearanceOptions: ReadonlyArray<{
    readonly value: AppearanceMode;
    readonly label: string;
  }> = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  async function loadStorageSummary(): Promise<void> {
    loading = true;
    actionError = null;
    try {
      const [persistRes, searchRes] = await Promise.all([
        fetchPersistenceStatus(),
        getSearchIndexStatus().catch(() => null),
      ]);
      persistence = persistRes;
      searchStatus = searchRes;
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings" });
    } finally {
      loading = false;
    }
  }

  async function handleRebuildSearchIndex(): Promise<void> {
    rebuildingIndex = true;
    actionError = null;
    try {
      searchStatus = await rebuildSearchIndex();
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings" });
    } finally {
      rebuildingIndex = false;
    }
  }

  async function saveWorkspaceShortcuts(): Promise<void> {
    const cleaned: Record<string, string> = {};
    for (const def of WORKSPACE_SHORTCUTS) {
      const normalized = normalizeShortcutCombo(shortcutDrafts[def.id] ?? "");
      if (normalized && normalized !== def.defaultCombo) {
        cleaned[def.id] = normalized;
      }
    }
    await settingsStore.setShortcuts(cleaned);
  }

  async function handleExportBackup(): Promise<void> {
    actionError = null;
    backupNotice = null;
    try {
      const summary = await exportWorkspaceBackupWithDialog();
      if (summary) {
        backupNotice = `Exported ${summary.projectCount} projects, ${summary.taskCount} tasks, ${summary.noteCount} notes, and ${summary.appDocumentCount} owned documents to ${summary.outputPath}.${summary.externalLinkedPaths.length > 0 ? ` (${summary.externalLinkedPaths.length} external linked paths recorded as references, not copied.)` : ""}`;
      }
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings:backup" });
    }
  }

  async function handleRestoreBackup(): Promise<void> {
    actionError = null;
    backupNotice = null;
    try {
      const summary = await restoreWorkspaceBackupWithDialog();
      if (summary) {
        await settingsStore.load();
        await loadStorageSummary();
        backupNotice = `Restored ${summary.projectsImported} projects, ${summary.tasksImported} tasks, ${summary.notesImported} notes, and ${summary.appDocumentsRestored} documents. Safety snapshot saved to ${summary.safetyBackupPath}.`;
      }
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings:restore" });
    }
  }

  async function handleMaintenance(): Promise<void> {
    runningMaintenance = true;
    actionError = null;
    backupNotice = null;
    try {
      const summary = await runStorageMaintenance();
      await loadStorageSummary();
      backupNotice = `Cleared ${summary.clearedCacheEntries} cache entries, pruned ${summary.prunedLogFiles} rotated logs, and re-indexed ${summary.indexedSearchItems} search items.`;
    } catch (err) {
      actionError = classifyError(err, {
        source: "feature:settings:maintenance",
      });
    } finally {
      runningMaintenance = false;
    }
  }

  async function resetWorkspaceShortcuts(): Promise<void> {
    await settingsStore.setShortcuts({});
  }

  async function handleOpenDataDir(): Promise<void> {
    actionError = null;
    try {
      await openAppDirectory("data");
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings" });
    }
  }

  onMount(() => {
    void loadStorageSummary();
  });
</script>

<div class="settings-view">
  <header class="view-header">
    <div>
      <h2 class="view-title">Settings</h2>
      <p class="view-description">
        Local preferences, appearance mode, and data directory configuration.
      </p>
    </div>

    <Button variant="ghost" onclick={() => onNavigate("home")}>
      Back to Home
    </Button>
  </header>

  {#if settingsStore.error || actionError}
    <ErrorState
      error={(settingsStore.error ?? actionError)!}
      title="Settings operation failed"
      primaryLabel="Reload"
      onPrimary={() => {
        void settingsStore.load();
        void loadStorageSummary();
      }}
    />
  {/if}

  <div class="settings-tabs" role="tablist" aria-label="Settings categories">
    <Button
      variant={activeCategory === "appearance" ? "primary" : "ghost"}
      size="sm"
      onclick={() => (activeCategory = "appearance")}
    >
      Appearance &amp; Layout
    </Button>
    <Button
      variant={activeCategory === "shortcuts" ? "primary" : "ghost"}
      size="sm"
      onclick={() => (activeCategory = "shortcuts")}
    >
      Shortcuts
    </Button>
    <Button
      variant={activeCategory === "integrations" ? "primary" : "ghost"}
      size="sm"
      onclick={() => (activeCategory = "integrations")}
    >
      Tray &amp; Integrations
    </Button>
    <Button
      variant={activeCategory === "storage" ? "primary" : "ghost"}
      size="sm"
      onclick={() => (activeCategory = "storage")}
    >
      Storage &amp; Index
    </Button>
  </div>

  {#if activeCategory === "appearance"}
    <section class="card" aria-label="Appearance settings">
      <h3 class="section-title">Appearance</h3>
      <p class="section-copy">
        Select theme preference. Stored atomically in <code>settings.json</code
        >.
      </p>
      <div class="appearance-group" role="group" aria-label="Theme mode">
        {#each appearanceOptions as option (option.value)}
          <Button
            variant={settingsStore.settings?.appearance === option.value
              ? "primary"
              : "secondary"}
            size="sm"
            disabled={settingsStore.saving}
            onclick={() => void settingsStore.setAppearance(option.value)}
          >
            {option.label}
          </Button>
        {/each}
      </div>

      <h3 class="section-title">Workspace Layout</h3>
      <div class="layout-controls">
        <label class="control-item">
          <span>UI Density</span>
          <select
            class="shortcut-input"
            value={layout.density}
            onchange={(e) =>
              void settingsStore.setLayout({
                density: (e.target as HTMLSelectElement).value as UiDensity,
              })}
          >
            <option value="comfortable">Comfortable</option>
            <option value="compact">Compact</option>
          </select>
        </label>

        <label class="control-item">
          <span>Reading Width</span>
          <select
            class="shortcut-input"
            value={layout.readingWidth}
            onchange={(e) =>
              void settingsStore.setLayout({
                readingWidth: (e.target as HTMLSelectElement)
                  .value as ReadingWidth,
              })}
          >
            <option value="narrow">Narrow (44rem)</option>
            <option value="medium">Medium (56rem)</option>
            <option value="wide">Wide (74rem)</option>
          </select>
        </label>

        <label class="control-item">
          <span>Editor Font Size ({layout.editorFontSize}px)</span>
          <input
            type="range"
            min="12"
            max="22"
            value={layout.editorFontSize}
            onchange={(e) =>
              void settingsStore.setLayout({
                editorFontSize: Number((e.target as HTMLInputElement).value),
              })}
          />
        </label>

        <label class="control-item">
          <span>Sidebar Width ({layout.sidebarWidth}px)</span>
          <input
            type="range"
            min="170"
            max="340"
            step="4"
            value={layout.sidebarWidth}
            onchange={(e) =>
              void settingsStore.setLayout({
                sidebarWidth: Number((e.target as HTMLInputElement).value),
              })}
          />
        </label>
      </div>
    </section>
  {:else if activeCategory === "shortcuts"}
    <section class="card" aria-label="Workspace keyboard shortcuts">
      <div class="section-row">
        <div>
          <h3 class="section-title">Workspace Shortcuts</h3>
          <p class="section-copy">
            Customize keyboard shortcuts inside Graphite (e.g.
            <code>Ctrl+K</code>, <code>Ctrl+Shift+F</code>).
          </p>
        </div>
        <div class="appearance-group">
          <Button
            variant="primary"
            size="sm"
            onclick={() => void saveWorkspaceShortcuts()}
          >
            Save Bindings
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void resetWorkspaceShortcuts()}
          >
            Reset Defaults
          </Button>
        </div>
      </div>

      {#if settingsStore.shortcutConflicts.length > 0}
        <p class="warn-note" role="alert">
          Duplicate shortcut conflict detected:
          {settingsStore.shortcutConflicts
            .map((c) => `${c.combo} (${c.actionIds.join(", ")})`)
            .join("; ")}
        </p>
      {/if}

      <div class="shortcut-grid">
        {#each WORKSPACE_SHORTCUTS as def (def.id)}
          <label class="shortcut-grid-row">
            <span>{def.label}</span>
            <input
              type="text"
              class="shortcut-input"
              bind:value={shortcutDrafts[def.id]}
              aria-label={def.label}
            />
          </label>
        {/each}
      </div>
    </section>
  {:else if activeCategory === "integrations"}
    <section class="card" aria-label="Quick capture and system tray">
      <h3 class="section-title">Quick Capture &amp; Tray</h3>
      <label class="toggle-row">
        <input
          type="checkbox"
          checked={settingsStore.settings?.closeToTray ?? true}
          onchange={(e) =>
            void settingsStore.setTrayAndShortcut({
              closeToTray: (e.target as HTMLInputElement).checked,
            })}
        />
        <span>Closing main window hides to system tray</span>
      </label>

      <form
        class="shortcut-row"
        onsubmit={(e) => {
          e.preventDefault();
          void settingsStore.setTrayAndShortcut({
            quickCaptureShortcut: shortcutInput,
          });
        }}
      >
        <input
          type="text"
          class="shortcut-input"
          bind:value={shortcutInput}
          aria-label="Global quick capture shortcut"
        />
        <Button type="submit" variant="secondary" size="sm">
          Apply Shortcut
        </Button>
      </form>

      {#if settingsStore.shortcutWarning}
        <p class="warn-note" role="status">{settingsStore.shortcutWarning}</p>
      {/if}

      <form
        class="shortcut-row"
        onsubmit={(e) => {
          e.preventDefault();
          const trimmed = editorPathInput.trim();
          void settingsStore.setTrayAndShortcut({
            preferredEditorPath: trimmed.length > 0 ? trimmed : null,
          });
        }}
      >
        <input
          type="text"
          class="shortcut-input"
          bind:value={editorPathInput}
          placeholder="Optional editor path (e.g. code.cmd or path/to/Code.exe)"
          aria-label="Preferred external editor command or path"
        />
        <Button type="submit" variant="secondary" size="sm">Save Editor</Button>
      </form>
    </section>
  {:else if activeCategory === "storage"}
    <section class="card" aria-label="Search index">
      <div class="section-row">
        <div>
          <h3 class="section-title">Workspace Search Index (FTS5)</h3>
          <p class="section-copy">
            {#if searchStatus}
              {searchStatus.totalItems} indexed items{searchStatus.lastRebuiltAt
                ? ` · Last rebuilt ${searchStatus.lastRebuiltAt}`
                : ""}
            {:else}
              SQLite FTS5 workspace index status unavailable.
            {/if}
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          disabled={rebuildingIndex}
          onclick={() => void handleRebuildSearchIndex()}
        >
          {rebuildingIndex ? "Rebuilding…" : "Rebuild Index"}
        </Button>
      </div>
    </section>

    <section class="card" aria-label="Backup and maintenance">
      <div class="section-row">
        <div>
          <h3 class="section-title">Backup, Restore &amp; Maintenance</h3>
          <p class="section-copy">
            Export workspace metadata and app-owned documents to JSON, restore
            safely with an automatic pre-restore SQLite snapshot, or clear
            caches and rotate logs.
          </p>
        </div>
        <div class="appearance-group">
          <Button
            variant="secondary"
            size="sm"
            onclick={() => void handleExportBackup()}
          >
            Export Backup…
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => void handleRestoreBackup()}
          >
            Restore Backup…
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={runningMaintenance}
            onclick={() => void handleMaintenance()}
          >
            {runningMaintenance ? "Cleaning…" : "Clear Cache & Prune Logs"}
          </Button>
        </div>
      </div>

      {#if backupNotice}
        <p class="section-copy" role="status">{backupNotice}</p>
      {/if}
    </section>

    <section class="card" aria-label="Storage locations">
      <div class="section-row">
        <div>
          <h3 class="section-title">Storage Locations</h3>
          <p class="section-copy">
            Platform-resolved directories managed by Graphite.
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => void handleOpenDataDir()}
        >
          Open Data Folder
        </Button>
      </div>

      {#if loading && !persistence}
        <LoadingState label="Reading storage configuration…" />
      {:else if persistence}
        <dl class="path-list">
          <div class="path-item">
            <dt>Data Directory</dt>
            <dd>{persistence.paths.dataDir}</dd>
          </div>
          <div class="path-item">
            <dt>Config File</dt>
            <dd>{persistence.paths.settingsPath}</dd>
          </div>
          <div class="path-item">
            <dt>SQLite Database</dt>
            <dd>{persistence.paths.databasePath}</dd>
          </div>
          <div class="path-item">
            <dt>Templates Directory</dt>
            <dd>{persistence.paths.templatesDir}</dd>
          </div>
          <div class="path-item">
            <dt>Logs Directory</dt>
            <dd>{persistence.paths.logsDir}</dd>
          </div>
        </dl>
      {/if}
    </section>
  {/if}
</div>

<style>
  .settings-view {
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

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-5);
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-sm);
  }

  .section-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .section-title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  .section-copy {
    font-size: var(--text-sm);
    color: var(--color-text-secondary);
  }

  .section-copy code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .appearance-group {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .toggle-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
  }

  .shortcut-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .settings-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .layout-controls {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
    gap: var(--space-3);
  }

  .control-item {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .shortcut-grid {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .shortcut-grid-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    font-size: var(--text-sm);
  }

  .shortcut-input {
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .warn-note {
    font-size: var(--text-xs);
    color: var(--color-status-warning);
  }

  .path-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-top: var(--space-2);
    border-top: var(--border-subtle);
  }

  .path-item {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .path-item dt {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--color-text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .path-item dd {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-primary);
    word-break: break-all;
  }
</style>
