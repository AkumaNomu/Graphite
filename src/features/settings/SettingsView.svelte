<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { settingsStore } from "../../app/settings.svelte.ts";
  import {
    typesetFontStack,
    typesetPreferences,
  } from "../../app/typesetPreferences.svelte.ts";
  import {
    isWindowsUiBridgePlatform,
    uiPreferencesBridge,
  } from "../../app/uiPreferences.svelte.ts";
  import {
    DEFAULT_LAYOUT_PREFERENCES,
    GLOBAL_SHORTCUTS,
    normalizeShortcutCombo,
    REFERENCE_SHORTCUTS,
    SHORTCUT_GROUPS,
    WORKSPACE_SHORTCUTS,
  } from "../../app/shortcutsCore.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import Icon from "../../components/Icon.svelte";
  import type { IconName } from "../../components/Icon.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import SettingsRow from "./components/SettingsRow.svelte";
  import SettingsRange from "./components/SettingsRange.svelte";
  import SettingsSwitch from "./components/SettingsSwitch.svelte";
  import Toast from "../../components/Toast.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import {
    getSearchIndexStatus,
    rebuildSearchIndex,
  } from "../../lib/ipc/search.ts";
  import {
    chooseExternalEditorPath,
    exportWorkspaceBackupWithDialog,
    fetchPersistenceStatus,
    openAppDirectory,
    restoreWorkspaceBackupWithDialog,
    runStorageMaintenance,
  } from "../../lib/ipc/storage.ts";
  import type {
    PersistenceStatus,
    ReadingWidth,
    SearchIndexStatus,
    UiDensity,
  } from "../../lib/ipc/types.ts";
  import DocumentViewer from "../../lib/renderer/DocumentViewer.svelte";
  import { formatLocalTimestamp, parseUiScale } from "./settingsCore.ts";

  interface SettingsNavItem {
    readonly id:
      | "appearance"
      | "typeset"
      | "shortcuts"
      | "system"
      | "integrations"
      | "storage";
    readonly label: string;
    readonly icon: IconName;
    readonly description: string;
  }

  let { onBack }: FeatureViewProps = $props();

  const navItems: readonly SettingsNavItem[] = [
    {
      id: "appearance",
      label: "Interface & Atlas",
      icon: "settings",
      description: "Shared interface scale and Atlas display controls.",
    },
    {
      id: "typeset",
      label: "Reading",
      icon: "text",
      description: "Reading typography and document width.",
    },
    {
      id: "shortcuts",
      label: "Shortcuts",
      icon: "command",
      description: "Global and workspace keyboard bindings.",
    },
    {
      id: "system",
      label: "System & tray",
      icon: "graphite",
      description: "Tray behavior and notifications.",
    },
    {
      id: "integrations",
      label: "Integrations",
      icon: "upload",
      description: "External editor preferences.",
    },
    {
      id: "storage",
      label: "Storage & index",
      icon: "folder-open",
      description: "Search index, backups, and storage paths.",
    },
  ];

  const previewMarkdown = `# A quieter workspace\n\nThe **Typeset reader** uses the same Markdown renderer here as it does for your documents. Adjust font, spacing, and reading width above to preview your changes.\n\n## Clear hierarchy\n\nReadable line lengths and consistent spacing make longer notes easier to follow.`;
  const workspaceGroups = SHORTCUT_GROUPS.filter(
    (group) => group !== "Global Actions",
  );
  const globalDefinition = GLOBAL_SHORTCUTS[0]!;

  let activeCategory = $state<SettingsNavItem["id"]>("appearance");
  let mainScroll = $state<HTMLElement>();
  let persistence = $state<PersistenceStatus | null>(null);
  let searchStatus = $state<SearchIndexStatus | null>(null);
  let rebuildingIndex = $state(false);
  let runningMaintenance = $state(false);
  let loadingStorage = $state(false);
  let actionError = $state<StructuredError | null>(null);
  let appearanceNotice = $state<string | null>(null);
  let backupNotice = $state<string | null>(null);
  let shortcutNotice = $state<string | null>(null);
  let editorPathNotice = $state<string | null>(null);
  let copiedPath = $state<string | null>(null);
  let uiScale = $state(100);
  let editorFontSizeDraft = $state(DEFAULT_LAYOUT_PREFERENCES.editorFontSize);
  let sidebarWidthDraft = $state(DEFAULT_LAYOUT_PREFERENCES.sidebarWidth);
  let typesetFontSizeDraft = $state(16);
  let lineHeightDraft = $state(1.65);
  let editorPathInput = $state("");
  let editorPathInitialized = false;
  let quickCaptureInput = $state(
    settingsStore.settings?.quickCaptureShortcut ??
      GLOBAL_SHORTCUTS[0]?.defaultCombo ??
      "Alt+Shift+N",
  );
  let shortcutDrafts = $state<Record<string, string>>({});
  let recordingShortcut = $state<string | null>(null);
  let shortcutSearch = $state("");
  let fontSearch = $state("");
  let fontAddedNotice = $state<string | null>(null);
  const globalMatches = $derived(
    `${globalDefinition.label} ${quickCaptureInput}`
      .toLowerCase()
      .includes(shortcutSearch.toLowerCase()),
  );

  const layout = $derived(
    settingsStore.settings?.layout ?? DEFAULT_LAYOUT_PREFERENCES,
  );
  const activePage = $derived(
    navItems.find((item) => item.id === activeCategory) ?? navItems[0]!,
  );
  const visibleFonts = $derived(
    [
      ...new Set([
        ...typesetPreferences.fontFamilies,
        typesetPreferences.fontFamily,
      ]),
    ]
      .filter((family) =>
        family.toLowerCase().includes(fontSearch.toLowerCase()),
      )
      .sort((left, right) => left.localeCompare(right)),
  );
  const shortcutConflictMessage = $derived(
    settingsStore.shortcutConflicts.length
      ? `Shortcut conflict: ${settingsStore.shortcutConflicts
          .map(
            (conflict) =>
              `${conflict.combo} (${conflict.actionIds.join(", ")})`,
          )
          .join("; ")}`
      : globalShortcutConflict()
        ? `Quick Capture conflicts with ${globalShortcutConflict()}.`
        : null,
  );
  const toastMessage = $derived(
    typesetPreferences.error ??
      settingsStore.shortcutWarning ??
      (editorPathNotice && editorPathNotice !== "External editor saved."
        ? editorPathNotice
        : null) ??
      (shortcutNotice?.toLowerCase().includes("conflict") ||
      shortcutNotice?.startsWith("Could not")
        ? shortcutNotice
        : null) ??
      shortcutConflictMessage ??
      editorPathNotice ??
      shortcutNotice ??
      appearanceNotice ??
      backupNotice ??
      fontAddedNotice ??
      (copiedPath ? `${copiedPath} copied to clipboard.` : null),
  );
  const toastTone = $derived(
    Boolean(
      typesetPreferences.error ||
      settingsStore.shortcutWarning ||
      actionError ||
      (editorPathNotice && editorPathNotice !== "External editor saved.") ||
      shortcutConflictMessage ||
      shortcutNotice?.toLowerCase().includes("conflict") ||
      shortcutNotice?.startsWith("Could not"),
    )
      ? "error"
      : "status",
  );

  $effect(() => {
    editorFontSizeDraft = layout.editorFontSize;
    sidebarWidthDraft = layout.sidebarWidth;
  });

  $effect(() => {
    typesetFontSizeDraft = typesetPreferences.fontSize;
    lineHeightDraft = typesetPreferences.lineHeight;
  });

  $effect(() => {
    const effective = settingsStore.effectiveShortcuts;
    const next: Record<string, string> = {};
    for (const def of WORKSPACE_SHORTCUTS) next[def.id] = effective[def.id];
    shortcutDrafts = next;
  });

  $effect(() => {
    const settings = settingsStore.settings;
    if (!settings || editorPathInitialized) return;
    editorPathInput = settings.preferredEditorPath ?? "";
    quickCaptureInput = settings.quickCaptureShortcut;
    editorPathInitialized = true;
  });

  function selectCategory(category: SettingsNavItem["id"]): void {
    activeCategory = category;
    recordingShortcut = null;
    if (mainScroll) mainScroll.scrollTop = 0;
  }

  function applyUiScale(value: number): void {
    const supported = [90, 100, 110, 120].includes(value) ? value : 100;
    uiScale = supported;
    document.documentElement.style.zoom = `${supported}%`;
    if (isWindowsUiBridgePlatform()) {
      void uiPreferencesBridge.setUiScale(supported);
    }
    try {
      localStorage.setItem("graphite:ui-scale", String(supported));
      appearanceNotice = null;
    } catch {
      appearanceNotice = isWindowsUiBridgePlatform()
        ? null
        : "Could not save the interface scale preference.";
    }
  }

  function handleShortcutKeydown(event: KeyboardEvent): void {
    if (!recordingShortcut) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      recordingShortcut = null;
      return;
    }
    if (event.key === "Backspace") {
      if (recordingShortcut === "global_capture") {
        quickCaptureInput = "";
      } else {
        shortcutDrafts[recordingShortcut] = "";
      }
      recordingShortcut = null;
      return;
    }
    if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;

    const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
    const combo = [
      event.ctrlKey ? "Ctrl" : "",
      event.altKey ? "Alt" : "",
      event.shiftKey ? "Shift" : "",
      key,
    ]
      .filter(Boolean)
      .join("+");

    if (recordingShortcut === "global_capture") {
      quickCaptureInput = normalizeShortcutCombo(combo);
    } else {
      shortcutDrafts[recordingShortcut] = normalizeShortcutCombo(combo);
    }
    recordingShortcut = null;
  }

  function shortcutConflict(id: string): string | null {
    const combo = normalizeShortcutCombo(shortcutDrafts[id] ?? "");
    if (!combo) return null;
    const workspaceConflict = WORKSPACE_SHORTCUTS.find(
      (def) =>
        def.id !== id &&
        normalizeShortcutCombo(shortcutDrafts[def.id] ?? "") === combo,
    );
    if (workspaceConflict) return workspaceConflict.label;
    if (
      id !== "global_capture" &&
      normalizeShortcutCombo(quickCaptureInput) === combo
    )
      return GLOBAL_SHORTCUTS[0]?.label ?? "Quick Capture";
    return null;
  }

  function globalShortcutConflict(): string | null {
    const combo = normalizeShortcutCombo(quickCaptureInput);
    if (!combo) return null;
    return (
      WORKSPACE_SHORTCUTS.find(
        (def) => normalizeShortcutCombo(shortcutDrafts[def.id] ?? "") === combo,
      )?.label ?? null
    );
  }

  async function loadStorageSummary(): Promise<void> {
    loadingStorage = true;
    actionError = null;
    try {
      const [persistResult, searchResult] = await Promise.all([
        fetchPersistenceStatus(),
        getSearchIndexStatus().catch(() => null),
      ]);
      persistence = persistResult;
      searchStatus = searchResult;
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings" });
    } finally {
      loadingStorage = false;
    }
  }

  async function handleRebuildSearchIndex(): Promise<void> {
    rebuildingIndex = true;
    actionError = null;
    try {
      searchStatus = await rebuildSearchIndex();
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings:index" });
    } finally {
      rebuildingIndex = false;
    }
  }

  async function saveWorkspaceShortcuts(): Promise<void> {
    const cleaned: Record<string, string> = {};
    for (const def of WORKSPACE_SHORTCUTS) {
      const draft = shortcutDrafts[def.id];
      if (draft === undefined) continue;
      const normalized = normalizeShortcutCombo(draft);
      if ((draft.trim() === "" || normalized) && normalized !== def.defaultCombo) {
        cleaned[def.id] = normalized;
      }
    }
    if (
      WORKSPACE_SHORTCUTS.some((def) => shortcutConflict(def.id)) ||
      globalShortcutConflict()
    ) {
      shortcutNotice = "Resolve shortcut conflicts before saving.";
      return;
    }
    await settingsStore.setShortcuts(cleaned);
    shortcutNotice = settingsStore.error
      ? "Could not save shortcuts."
      : "Shortcuts saved.";
  }

  async function saveGlobalShortcut(): Promise<void> {
    const normalized = normalizeShortcutCombo(quickCaptureInput);
    if (globalShortcutConflict()) {
      shortcutNotice = `Quick Capture conflicts with ${globalShortcutConflict()}.`;
      return;
    }
    quickCaptureInput = normalized;
    await settingsStore.setTrayAndShortcut({
      quickCaptureShortcut: normalized,
    });
    shortcutNotice = settingsStore.error
      ? "Could not save the global shortcut."
      : "Global shortcut saved.";
  }

  async function resetWorkspaceShortcuts(): Promise<void> {
    await settingsStore.setShortcuts({});
    shortcutNotice = settingsStore.error
      ? "Could not reset shortcuts."
      : "Workspace shortcuts reset.";
  }

  async function resetShortcut(id: string): Promise<void> {
    const def = WORKSPACE_SHORTCUTS.find((item) => item.id === id);
    if (!def) return;
    shortcutDrafts[id] = def.defaultCombo;
  }

  async function chooseEditorPath(): Promise<void> {
    actionError = null;
    try {
      const selectedPath = await chooseExternalEditorPath();
      if (selectedPath) {
        editorPathInput = selectedPath;
        editorPathNotice = null;
      }
    } catch (err) {
      actionError = classifyError(err, {
        source: "feature:settings:editor-picker",
      });
    }
  }

  async function addFontFile(): Promise<void> {
    fontAddedNotice = null;
    if (await typesetPreferences.addFont()) {
      fontAddedNotice = `Added ${typesetPreferences.fontFamily}.`;
    }
  }

  async function saveEditorPath(): Promise<void> {
    editorPathNotice = null;
    await settingsStore.setTrayAndShortcut({
      preferredEditorPath: editorPathInput.trim() || null,
    });
    if (settingsStore.error) {
      editorPathNotice = settingsStore.error.message;
    } else {
      editorPathInput = settingsStore.settings?.preferredEditorPath ?? "";
      editorPathNotice = "External editor saved.";
    }
  }

  async function handleExportBackup(): Promise<void> {
    actionError = null;
    backupNotice = null;
    try {
      const summary = await exportWorkspaceBackupWithDialog();
      if (summary) {
        backupNotice = `Exported ${summary.projectCount} projects, ${summary.taskCount} tasks, ${summary.noteCount} notes, and ${summary.appDocumentCount} owned documents to ${summary.outputPath}.${summary.externalLinkedPaths.length > 0 ? ` ${summary.externalLinkedPaths.length} linked paths were recorded without copying their files.` : ""}`;
      }
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings:backup" });
    }
  }

  async function handleRestoreBackup(): Promise<void> {
    if (
      !window.confirm(
        "Restore a backup? Graphite will replace matching workspace data and save a safety snapshot first.",
      )
    )
      return;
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

  async function handleOpenDataDir(): Promise<void> {
    actionError = null;
    try {
      await openAppDirectory("data");
    } catch (err) {
      actionError = classifyError(err, { source: "feature:settings:storage" });
    }
  }

  async function copyPath(label: string, value: string): Promise<void> {
    actionError = null;
    try {
      if (!navigator.clipboard?.writeText) {
        throw new Error("Clipboard access is unavailable in this window.");
      }
      await navigator.clipboard.writeText(value);
      copiedPath = label;
      setTimeout(() => {
        if (copiedPath === label) copiedPath = null;
      }, 1600);
    } catch (err) {
      actionError = classifyError(err, {
        source: "feature:settings:clipboard",
      });
    }
  }

  function densityName(value: string): string {
    return value.charAt(0).toUpperCase() + value.slice(1);
  }

  onMount(() => {
    typesetPreferences.load();
    if (isWindowsUiBridgePlatform()) {
      void uiPreferencesBridge.ensureLoaded().then((prefs) => {
        uiScale = prefs.uiScale;
        document.documentElement.style.zoom = `${prefs.uiScale}%`;
      });
    } else {
      const scale = parseUiScale(localStorage.getItem("graphite:ui-scale"));
      applyUiScale(scale);
    }
    void loadStorageSummary();
  });
</script>

<svelte:window onkeydown={handleShortcutKeydown} />

<div class="settings-shell">
  <aside class="settings-sidebar" aria-label="Settings navigation">
    <div class="sidebar-heading">
      <div class="sidebar-title-row">
        <h1>Settings</h1>
        <Button
          variant="ghost"
          size="sm"
          title="Return to the previous workspace"
          onclick={() => onBack?.()}
        >
          <Icon name="chevron-right" size={15} />
          Back
        </Button>
      </div>
    </div>

    <nav class="settings-nav" aria-label="Settings pages">
      {#each navItems as item (item.id)}
        <button
          class="settings-nav-item"
          class:is-active={activeCategory === item.id}
          type="button"
          aria-current={activeCategory === item.id ? "page" : undefined}
          aria-label={item.label}
          title={item.description}
          onclick={() => selectCategory(item.id)}
        >
          <Icon name={item.icon} size={17} />
          <span>{item.label}</span>
        </button>
      {/each}
    </nav>
  </aside>

  <main class="settings-main" bind:this={mainScroll}>
    <div class="settings-content">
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

      <header class="page-heading">
        <h2>{activePage.label}</h2>
      </header>

      {#if activeCategory === "appearance"}
        <section class="settings-section" aria-label="Appearance settings">
          <div class="section-heading">
            <h3>Interface</h3>
            <p>Adjust how Graphite fits your screen and working style.</p>
          </div>

          <SettingsRow
            title="Interface density"
            description="Choose the spacing used by Atlas controls."
          >
            <div
              class="segmented-control"
              role="group"
              aria-label="Interface density"
            >
              {#each ["compact", "comfortable", "spacious"] as density}
                <button
                  type="button"
                  class:is-selected={layout.density === density}
                  aria-pressed={layout.density === density}
                  onclick={() =>
                    void settingsStore.setLayout({
                      density: density as UiDensity,
                    })}>{densityName(density)}</button
                >
              {/each}
            </div>
          </SettingsRow>

          <SettingsRow
            title="Interface scale"
            description="Scale the full interface without changing stored layout values."
          >
            <label class="control-label" for="settings-ui-scale">Scale</label>
            <select
              id="settings-ui-scale"
              class="field field-select scale-select"
              bind:value={uiScale}
              onchange={(event) =>
                applyUiScale(
                  Number((event.currentTarget as HTMLSelectElement).value),
                )}
            >
              <option value={90}>90%</option>
              <option value={100}>100%</option>
              <option value={110}>110%</option>
              <option value={120}>120%</option>
            </select>
          </SettingsRow>

          <div class="section-heading section-heading-nested">
            <h3>Atlas display</h3>
            <p>Atlas-specific text and inspector sizing.</p>
          </div>
          <SettingsRow
            title="Atlas text size"
            description="Set the default text size used in the Atlas inspector."
          >
            <div class="range-control">
              <SettingsRange
                bind:value={editorFontSizeDraft}
                min={12}
                max={22}
                label="Atlas text size"
                onchange={(value) =>
                  void settingsStore.setLayout({ editorFontSize: value })}
              />
              <input
                class="field field-number"
                type="number"
                min="12"
                max="22"
                bind:value={editorFontSizeDraft}
                aria-label="Atlas text size in pixels"
                onchange={() =>
                  void settingsStore.setLayout({
                    editorFontSize: editorFontSizeDraft,
                  })}
              />
              <span class="unit-label">px</span>
              <button
                class="icon-action"
                type="button"
                aria-label="Reset Atlas text size"
                title="Reset"
                onclick={() => {
                  editorFontSizeDraft =
                    DEFAULT_LAYOUT_PREFERENCES.editorFontSize;
                  void settingsStore.setLayout({
                    editorFontSize: editorFontSizeDraft,
                  });
                }}>↺</button
              >
            </div>
          </SettingsRow>

          <SettingsRow
            title="Inspector width"
            description="Set the width of Atlas's resource inspector."
          >
            <div class="range-control">
              <SettingsRange
                bind:value={sidebarWidthDraft}
                min={170}
                max={360}
                step={4}
                label="Inspector width"
                onchange={(value) =>
                  void settingsStore.setLayout({ sidebarWidth: value })}
              />
              <input
                class="field field-number"
                type="number"
                min="170"
                max="360"
                step="4"
                bind:value={sidebarWidthDraft}
                aria-label="Inspector width in pixels"
                onchange={() =>
                  void settingsStore.setLayout({
                    sidebarWidth: sidebarWidthDraft,
                  })}
              />
              <span class="unit-label">px</span>
              <button
                class="icon-action"
                type="button"
                aria-label="Reset inspector width"
                title="Reset"
                onclick={() => {
                  sidebarWidthDraft = DEFAULT_LAYOUT_PREFERENCES.sidebarWidth;
                  void settingsStore.setLayout({
                    sidebarWidth: sidebarWidthDraft,
                  });
                }}>↺</button
              >
            </div>
          </SettingsRow>
        </section>
      {:else if activeCategory === "typeset"}
        <section
          class="settings-section"
          aria-label="Typeset typography settings"
        >
          <div class="section-heading">
            <h3>Reading typography</h3>
            <p>Preview how Markdown documents appear in the Typeset reader.</p>
          </div>

          <SettingsRow
            title="Reading width"
            description="Set the maximum line length for rendered documents."
          >
            <select
              class="field field-select"
              aria-label="Reading width"
              value={layout.readingWidth}
              onchange={(event) =>
                void settingsStore.setLayout({
                  readingWidth: (event.currentTarget as HTMLSelectElement)
                    .value as ReadingWidth,
                })}
            >
              <option value="narrow">Narrow</option>
              <option value="medium">Medium</option>
              <option value="wide">Wide</option>
            </select>
          </SettingsRow>

          <SettingsRow
            title="Font family"
            description="Search installed fonts or add a local font file."
          >
            <div class="font-picker-control">
              <input
                class="field font-search"
                type="search"
                placeholder="Search installed fonts"
                aria-label="Search installed fonts"
                bind:value={fontSearch}
              />
              <select
                class="field field-select"
                aria-label="Typeset font family"
                value={typesetPreferences.fontFamily}
                onchange={(event) =>
                  typesetPreferences.setFontFamily(
                    (event.currentTarget as HTMLSelectElement).value,
                  )}
              >
                {#each visibleFonts as family (family)}
                  <option value={family}>{family}</option>
                {/each}
              </select>
              <Button
                variant="secondary"
                size="sm"
                onclick={() => void addFontFile()}
              >
                <Icon name="upload" size={14} /> Add font file…
              </Button>
            </div>
          </SettingsRow>

          <SettingsRow
            title="Font size"
            description="Set the body text size in the document reader."
          >
            <div class="range-control">
              <SettingsRange
                bind:value={typesetFontSizeDraft}
                min={12}
                max={24}
                label="Typeset font size"
                onchange={typesetPreferences.setFontSize}
              />
              <input
                class="field field-number"
                type="number"
                min="12"
                max="24"
                bind:value={typesetFontSizeDraft}
                aria-label="Typeset font size in pixels"
                onchange={() =>
                  typesetPreferences.setFontSize(typesetFontSizeDraft)}
              />
              <span class="unit-label">px</span>
              <button
                class="icon-action"
                type="button"
                aria-label="Reset Typeset font size"
                title="Reset"
                onclick={() => {
                  typesetFontSizeDraft = 16;
                  typesetPreferences.setFontSize(16);
                }}>↺</button
              >
            </div>
          </SettingsRow>

          <SettingsRow
            title="Line spacing"
            description="Adjust the vertical space between lines."
          >
            <div class="range-control">
              <SettingsRange
                bind:value={lineHeightDraft}
                min={1.3}
                max={2}
                step={0.05}
                label="Typeset line spacing"
                onchange={typesetPreferences.setLineHeight}
              />
              <input
                class="field field-number"
                type="number"
                min="1.3"
                max="2"
                step="0.05"
                bind:value={lineHeightDraft}
                aria-label="Typeset line spacing"
                onchange={() =>
                  typesetPreferences.setLineHeight(lineHeightDraft)}
              />
              <button
                class="icon-action"
                type="button"
                aria-label="Reset line spacing"
                title="Reset"
                onclick={() => {
                  lineHeightDraft = 1.65;
                  typesetPreferences.setLineHeight(1.65);
                }}>↺</button
              >
            </div>
          </SettingsRow>

          <div
            class="typeset-preview"
            style={`--typeset-font-family: ${typesetFontStack(typesetPreferences.fontFamily)}; --typeset-font-size: ${typesetPreferences.fontSize}px; --typeset-line-height: ${typesetPreferences.lineHeight}`}
          >
            <div class="preview-label">
              <span class="preview-dot"></span> Reader preview
            </div>
            <DocumentViewer
              source={{
                content: previewMarkdown,
                title: "Typography preview.mdx",
                untrusted: true,
              }}
              readingWidth={layout.readingWidth === "medium"
                ? "comfortable"
                : layout.readingWidth}
            />
          </div>
        </section>
      {:else if activeCategory === "shortcuts"}
        <section class="settings-section" aria-label="Keyboard shortcuts">
          <div class="section-heading section-heading-with-actions">
            <div>
              <h3>Keyboard shortcuts</h3>
              <p>
                Click a binding to record keys. Escape cancels; Backspace
                clears.
              </p>
            </div>
            <div class="action-group">
              <Button
                variant="secondary"
                onclick={() => void saveWorkspaceShortcuts()}
                >Save changes</Button
              >
              <Button
                variant="ghost"
                onclick={() => void resetWorkspaceShortcuts()}>Reset all</Button
              >
            </div>
          </div>

          <label class="search-field">
            <Icon name="search" size={16} />
            <input
              type="search"
              placeholder="Search shortcuts"
              aria-label="Search keyboard shortcuts"
              bind:value={shortcutSearch}
            />
            {#if shortcutSearch}<button
                type="button"
                aria-label="Clear search"
                onclick={() => (shortcutSearch = "")}>×</button
              >{/if}
          </label>

          {#each workspaceGroups as group}
            {@const matches = WORKSPACE_SHORTCUTS.filter(
              (definition) =>
                definition.category === group &&
                `${definition.label} ${shortcutDrafts[definition.id] ?? ""}`
                  .toLowerCase()
                  .includes(shortcutSearch.toLowerCase()),
            )}
            {@const referenceMatches = REFERENCE_SHORTCUTS.filter(
              (shortcut) =>
                shortcut.category === group &&
                `${shortcut.label} ${shortcut.combo} ${shortcut.description ?? ""}`
                  .toLowerCase()
                  .includes(shortcutSearch.toLowerCase()),
            )}
            {#if matches.length + referenceMatches.length > 0}
              <details class="shortcut-group" open>
                <summary>
                  <strong>{group}</strong>
                  <span
                    >{matches.length + referenceMatches.length} shortcuts</span
                  >
                </summary>
                {#each matches as definition (definition.id)}
                  {@const conflict = shortcutConflict(definition.id)}
                  <div class="shortcut-row">
                    <div class="shortcut-description">
                      <strong>{definition.label}</strong>
                      {#if conflict}<span class="shortcut-error"
                          >Conflicts with {conflict}</span
                        >{/if}
                    </div>
                    <div class="shortcut-actions">
                      <button
                        class="key-binding"
                        class:is-recording={recordingShortcut === definition.id}
                        type="button"
                        aria-label={`Record shortcut for ${definition.label}`}
                        aria-pressed={recordingShortcut === definition.id}
                        onclick={() => (recordingShortcut = definition.id)}
                      >
                        {recordingShortcut === definition.id
                          ? "Press keys…"
                          : (shortcutDrafts[definition.id] || "Unassigned")
                              .split("+")
                              .join(" + ")}
                      </button>
                      <button
                        class="icon-action"
                        type="button"
                        title={`Reset ${definition.label}`}
                        aria-label={`Reset ${definition.label}`}
                        onclick={() => void resetShortcut(definition.id)}
                        >↺</button
                      >
                    </div>
                  </div>
                {/each}
                {#each referenceMatches as shortcut (`${shortcut.category}:${shortcut.combo}:${shortcut.label}`)}
                  <div class="shortcut-row is-reference">
                    <div class="shortcut-description">
                      <strong>{shortcut.label}</strong>
                      {#if shortcut.description}<p>
                          {shortcut.description}
                        </p>{/if}
                    </div>
                    <kbd>{shortcut.combo.split("+").join(" + ")}</kbd>
                  </div>
                {/each}
              </details>
            {/if}
          {/each}

          {#if globalMatches}
            <details class="shortcut-group" open>
              <summary>
                <strong>{globalDefinition.category}</strong>
                <span>1 shortcut</span>
              </summary>
              <div class="shortcut-row">
                <div class="shortcut-description">
                  <strong>{globalDefinition.label}</strong>
                  <p>Works when Graphite is not focused.</p>
                </div>
                <div class="shortcut-actions">
                  <button
                    class="key-binding"
                    class:is-recording={recordingShortcut === "global_capture"}
                    type="button"
                    aria-label="Record Quick Capture shortcut"
                    aria-pressed={recordingShortcut === "global_capture"}
                    onclick={() => (recordingShortcut = "global_capture")}
                  >
                    {recordingShortcut === "global_capture"
                      ? "Press keys…"
                      : (quickCaptureInput || "Unassigned")
                          .split("+")
                          .join(" + ")}
                  </button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onclick={() => void saveGlobalShortcut()}>Save</Button
                  >
                </div>
              </div>
            </details>
          {/if}

          {#if shortcutSearch && !WORKSPACE_SHORTCUTS.some( (definition) => `${definition.label} ${shortcutDrafts[definition.id] ?? ""}`
                  .toLowerCase()
                  .includes(shortcutSearch.toLowerCase()) ) && !REFERENCE_SHORTCUTS.some( (shortcut) => `${shortcut.label} ${shortcut.combo}`
                  .toLowerCase()
                  .includes(shortcutSearch.toLowerCase()) ) && !globalMatches}
            <p class="empty-search">No shortcuts match “{shortcutSearch}”.</p>
          {/if}
        </section>
      {:else if activeCategory === "system"}
        <section class="settings-section" aria-label="System and tray settings">
          <div class="section-heading">
            <h3>Tray behavior</h3>
            <p>Choose how Graphite behaves when you close the main window.</p>
          </div>
          <SettingsRow
            title="Keep Graphite in the tray"
            description="Closing the window hides Graphite so it can keep running."
          >
            <SettingsSwitch
              label="Close to system tray"
              checked={settingsStore.settings?.closeToTray ?? true}
              onchange={(checked) =>
                void settingsStore.setTrayAndShortcut({ closeToTray: checked })}
            />
          </SettingsRow>
        </section>

        <section class="settings-section" aria-label="Notification settings">
          <div class="section-heading">
            <h3>Notifications</h3>
            <p>Control which incoming items can notify you.</p>
          </div>
          <SettingsRow
            title="Inbox notifications"
            description="Notify when new items arrive in Inbox."
          >
            <SettingsSwitch
              label="Inbox notifications"
              checked={settingsStore.settings?.notifyOnInbox ?? true}
              onchange={(checked) =>
                void settingsStore.setTrayAndShortcut({
                  notifyOnInbox: checked,
                })}
            />
          </SettingsRow>
          <SettingsRow
            title="High priority only"
            description="Limit Inbox notifications to high-priority items."
          >
            <SettingsSwitch
              label="High priority notifications only"
              checked={settingsStore.settings?.notifyHighPriorityOnly ?? false}
              disabled={!(settingsStore.settings?.notifyOnInbox ?? true)}
              onchange={(checked) =>
                void settingsStore.setTrayAndShortcut({
                  notifyHighPriorityOnly: checked,
                })}
            />
          </SettingsRow>
        </section>
      {:else if activeCategory === "integrations"}
        <section
          class="settings-section"
          aria-label="External editor integration"
        >
          <div class="section-heading">
            <h3>External editor</h3>
            <p>
              Choose the application Graphite opens for files and project
              folders.
            </p>
          </div>
          <SettingsRow
            title="Editor executable"
            description="Choose an installed application or enter a supported editor command."
          >
            <div class="editor-path-control">
              <input
                class="field editor-path-input"
                type="text"
                bind:value={editorPathInput}
                placeholder="code.exe"
                aria-label="Preferred external editor command or path"
              />
              <div class="action-group">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => void chooseEditorPath()}>Browse…</Button
                >
                <Button
                  variant="primary"
                  size="sm"
                  onclick={() => void saveEditorPath()}>Save</Button
                >
              </div>
            </div>
          </SettingsRow>
        </section>
      {:else if activeCategory === "storage"}
        <section class="settings-section" aria-label="Search index settings">
          <div class="section-heading section-heading-with-actions">
            <div>
              <h3>Workspace search index</h3>
              <p>SQLite FTS5 index for local workspace search.</p>
            </div>
            <Button
              variant="secondary"
              disabled={rebuildingIndex}
              onclick={() => void handleRebuildSearchIndex()}
            >
              {rebuildingIndex ? "Rebuilding…" : "Rebuild index"}
            </Button>
          </div>
          <div class="index-status" role="status">
            {#if searchStatus}
              <span class="status-indicator"></span>
              <span
                >{searchStatus.totalItems.toLocaleString()} items indexed</span
              >
              {#if searchStatus.lastRebuiltAt}<span class="status-divider"
                  >·</span
                ><span
                  >Last rebuilt {formatLocalTimestamp(
                    searchStatus.lastRebuiltAt,
                  )}</span
                >{/if}
            {:else if loadingStorage}
              <LoadingState label="Reading index status…" />
            {:else}
              <span>Search index status unavailable.</span>
            {/if}
          </div>
        </section>

        <section class="settings-section" aria-label="Backup and maintenance">
          <div class="section-heading">
            <h3>Backup &amp; maintenance</h3>
            <p>
              Export or restore workspace data, or clear cached files and old
              logs.
            </p>
          </div>
          <div class="action-row">
            <Button
              variant="secondary"
              onclick={() => void handleExportBackup()}>Export backup…</Button
            >
            <Button
              variant="secondary"
              onclick={() => void handleRestoreBackup()}>Restore backup…</Button
            >
            <Button
              variant="ghost"
              disabled={runningMaintenance}
              onclick={() => void handleMaintenance()}
              >{runningMaintenance
                ? "Cleaning…"
                : "Clear cache & prune logs"}</Button
            >
          </div>
        </section>

        <section class="settings-section" aria-label="Storage locations">
          <div class="section-heading section-heading-with-actions">
            <div>
              <h3>Storage locations</h3>
              <p>
                Paths managed by Graphite on this device. Select a path to copy
                it.
              </p>
            </div>
            <Button variant="secondary" onclick={() => void handleOpenDataDir()}
              >Open data folder</Button
            >
          </div>

          {#if loadingStorage && !persistence}
            <LoadingState label="Reading storage configuration…" />
          {:else if persistence}
            <dl class="path-list">
              <div class="path-row">
                <dt>Data directory</dt>
                <dd>
                  <button
                    type="button"
                    class="path-value"
                    title="Copy data directory"
                    onclick={() =>
                      void copyPath(
                        "Data directory",
                        persistence!.paths.dataDir,
                      )}>{persistence.paths.dataDir}</button
                  >{#if copiedPath === "Data directory"}<span
                      class="copied-label">Copied</span
                    >{/if}
                </dd>
              </div>
              <div class="path-row">
                <dt>Settings file</dt>
                <dd>
                  <button
                    type="button"
                    class="path-value"
                    title="Copy settings file"
                    onclick={() =>
                      void copyPath(
                        "Settings file",
                        persistence!.paths.settingsPath,
                      )}>{persistence.paths.settingsPath}</button
                  >{#if copiedPath === "Settings file"}<span
                      class="copied-label">Copied</span
                    >{/if}
                </dd>
              </div>
              <div class="path-row">
                <dt>SQLite database</dt>
                <dd>
                  <button
                    type="button"
                    class="path-value"
                    title="Copy database path"
                    onclick={() =>
                      void copyPath(
                        "SQLite database",
                        persistence!.paths.databasePath,
                      )}>{persistence.paths.databasePath}</button
                  >{#if copiedPath === "SQLite database"}<span
                      class="copied-label">Copied</span
                    >{/if}
                </dd>
              </div>
              <div class="path-row">
                <dt>Templates</dt>
                <dd>
                  <button
                    type="button"
                    class="path-value"
                    title="Copy templates directory"
                    onclick={() =>
                      void copyPath(
                        "Templates",
                        persistence!.paths.templatesDir,
                      )}>{persistence.paths.templatesDir}</button
                  >{#if copiedPath === "Templates"}<span class="copied-label"
                      >Copied</span
                    >{/if}
                </dd>
              </div>
            </dl>
            <details class="advanced-paths">
              <summary>Advanced storage paths</summary>
              <dl class="path-list">
                {#each [["Config directory", persistence.paths.configDir], ["Documents", persistence.paths.documentsDir], ["Diagrams", persistence.paths.diagramsDir], ["Inbox", persistence.paths.inboxDir], ["Backups", persistence.paths.backupsDir], ["Cache", persistence.paths.cacheDir], ["Logs", persistence.paths.logsDir], ["Temporary files", persistence.paths.tempDir]] as [label, path] (label)}
                  <div class="path-row">
                    <dt>{label}</dt>
                    <dd>
                      <button
                        type="button"
                        class="path-value"
                        title={`Copy ${label}`}
                        onclick={() => void copyPath(label ?? "", path ?? "")}
                        >{path}</button
                      >{#if copiedPath === label}<span class="copied-label"
                          >Copied</span
                        >{/if}
                    </dd>
                  </div>
                {/each}
              </dl>
            </details>
          {:else}
            <p class="empty-state">Storage paths are not available.</p>
          {/if}
        </section>
      {/if}
    </div>
  </main>
  <Toast message={toastMessage} tone={toastTone} />
</div>

<style>
  .settings-shell {
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-family: var(--font-sans), sans-serif;
  }

  .settings-sidebar {
    display: flex;
    width: 224px;
    min-width: 224px;
    height: 100%;
    flex: none;
    flex-direction: column;
    gap: var(--space-6);
    padding: 28px 14px 16px;
    border-right: var(--border-subtle);
    background: var(--color-bg-surface);
  }

  .sidebar-heading {
    padding: 0 8px;
  }

  .sidebar-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1);
  }

  .sidebar-title-row h1 {
    margin: 0;
    font-size: 21px;
    font-weight: var(--weight-semibold);
    letter-spacing: -0.02em;
  }

  .sidebar-title-row :global(.ui-btn) {
    gap: 4px;
    padding: 5px 6px;
    font-size: 13px;
  }

  .sidebar-title-row :global(.ui-btn svg) {
    transform: rotate(180deg);
  }

  .sidebar-heading > p {
    margin: 7px 0 0;
    color: var(--color-text-muted);
    font-size: 13px;
  }

  .settings-nav {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .settings-nav-item {
    position: relative;
    display: flex;
    min-height: 42px;
    align-items: center;
    gap: 11px;
    padding: 0 12px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
    text-align: left;
    font: inherit;
    font-size: 14px;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard);
  }

  .settings-nav-item:hover {
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }

  .settings-nav-item.is-active {
    border-color: rgb(180 35 53 / 0.28);
    background: var(--color-accent-subtle);
    color: var(--color-text-primary);
  }

  .settings-nav-item.is-active::before {
    position: absolute;
    top: 8px;
    bottom: 8px;
    left: -1px;
    width: 2px;
    border-radius: 2px;
    background: var(--color-accent-hover);
    content: "";
  }

  .settings-nav-item.is-active :global(svg) {
    color: var(--color-accent-hover);
  }

  .settings-nav-item:focus-visible,
  .settings-shell :global(button:focus-visible),
  .settings-shell :global(input:focus-visible),
  .settings-shell :global(select:focus-visible),
  .settings-shell :global(summary:focus-visible) {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: 2px;
  }

  .settings-main {
    min-width: 0;
    height: 100%;
    flex: 1;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
  }

  .settings-content {
    width: 100%;
    max-width: 956px;
    min-height: 100%;
    margin: 0 auto;
    padding: 40px 48px 64px;
  }

  .page-heading {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    margin-bottom: 40px;
  }

  .page-heading h2 {
    margin: 0;
    font-size: 27px;
    font-weight: var(--weight-semibold);
    letter-spacing: -0.025em;
    line-height: var(--leading-tight);
  }

  .settings-section + .settings-section {
    margin-top: 44px;
    padding-top: 34px;
    border-top: var(--border-subtle);
  }

  .section-heading {
    margin-bottom: 10px;
  }

  .section-heading h3 {
    margin: 0;
    font-size: 18px;
    font-weight: var(--weight-semibold);
    letter-spacing: -0.01em;
  }

  .section-heading-nested {
    margin-top: 28px;
  }

  .section-heading p {
    margin: 6px 0 0;
    color: var(--color-text-secondary);
    font-size: 14px;
    line-height: var(--leading-normal);
  }

  .section-heading-with-actions {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .control-label,
  .unit-label {
    color: var(--color-text-muted);
    font-size: 13px;
  }

  .field {
    width: 100%;
    min-width: 0;
    height: 40px;
    padding: 0 12px;
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 14px;
    transition:
      border-color var(--duration-fast) var(--ease-standard),
      background-color var(--duration-fast) var(--ease-standard);
  }

  .field:hover {
    border-color: var(--color-border-strong-raw);
    background: var(--color-bg-elevated);
  }

  .field-select {
    max-width: 270px;
    padding-right: 32px;
    color-scheme: dark;
  }

  .scale-select {
    width: 110px;
  }

  .field-number {
    width: 76px;
    height: 36px;
    padding: 0 8px;
    font-variant-numeric: tabular-nums;
  }

  .range-control {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 9px;
  }

  .font-picker-control {
    display: grid;
    width: 100%;
    max-width: 400px;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--space-2);
  }
  .font-picker-control .font-search {
    grid-column: 1 / -1;
  }
  .font-picker-control .field-select {
    width: 100%;
    max-width: none;
  }
  .font-picker-control :global(.ui-btn) {
    min-height: 40px;
  }

  .icon-action {
    display: grid;
    width: 34px;
    height: 34px;
    flex: none;
    place-items: center;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    font: inherit;
    font-size: 18px;
  }

  .icon-action:hover {
    border-color: var(--color-border-subtle-raw);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }

  .segmented-control {
    display: inline-flex;
    max-width: 100%;
    padding: 3px;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
  }

  .segmented-control button {
    min-height: 32px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
  }

  .segmented-control button:hover {
    color: var(--color-text-primary);
  }

  .segmented-control button.is-selected {
    border-color: rgb(180 35 53 / 0.24);
    background: var(--color-accent-subtle);
    color: var(--color-text-primary);
  }

  .shortcut-error {
    color: var(--color-status-error);
  }

  .typeset-preview {
    margin-top: 26px;
    padding: 20px 24px 22px;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
  }

  .preview-label {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 16px;
    color: var(--color-text-muted);
    font-size: 13px;
    font-weight: var(--weight-medium);
    letter-spacing: 0.025em;
    text-transform: uppercase;
  }

  .preview-dot,
  .status-indicator {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--color-accent-hover);
  }

  .typeset-preview :global(.viewer-root) {
    --typeset-font-family: inherit;
  }

  .typeset-preview :global(.viewer-root > :first-child) {
    margin-top: 0;
  }

  .action-group,
  .action-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .section-heading-with-actions :global(.ui-btn) {
    flex: none;
  }

  .search-field {
    display: flex;
    min-height: 42px;
    align-items: center;
    gap: 10px;
    margin: 22px 0 14px;
    padding: 0 12px;
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
    color: var(--color-text-muted);
  }

  .search-field:focus-within {
    border-color: var(--color-accent-hover);
  }

  .search-field input {
    width: 100%;
    height: 38px;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--color-text-primary);
    font: inherit;
    font-size: 14px;
  }

  .search-field input:focus-visible {
    outline: 0 !important;
  }

  .search-field input::placeholder {
    color: var(--color-text-muted);
  }

  .search-field > button {
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
    font: inherit;
    font-size: 20px;
  }

  .shortcut-group {
    margin-top: 24px;
    border-top: var(--border-subtle);
  }

  .shortcut-group summary {
    display: flex;
    min-height: 50px;
    align-items: center;
    gap: var(--space-2);
    cursor: pointer;
    list-style: none;
  }
  .shortcut-group summary::-webkit-details-marker {
    display: none;
  }
  .shortcut-group summary::before {
    content: "›";
    color: var(--color-text-muted);
    font-size: 20px;
    transition: transform 120ms ease;
  }
  .shortcut-group[open] summary::before {
    transform: rotate(90deg);
  }
  .shortcut-group summary strong {
    color: var(--color-text-primary);
    font-size: 15px;
    font-weight: var(--weight-semibold);
  }
  .shortcut-group summary span {
    margin-left: auto;
    color: var(--color-text-secondary);
    font-size: 13px;
  }
  .shortcut-group summary + .shortcut-row {
    border-top: var(--border-subtle);
  }
  .shortcut-row.is-reference kbd {
    padding: 5px 9px;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--color-text-secondary);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
  }

  .shortcut-row {
    display: flex;
    min-height: 64px;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    border-top: var(--border-subtle);
  }

  .shortcut-description {
    min-width: 0;
  }

  .shortcut-description strong {
    font-size: 14px;
    font-weight: var(--weight-medium);
  }

  .shortcut-description p {
    margin: 5px 0 0;
    color: var(--color-text-secondary);
    font-size: 13px;
  }

  .shortcut-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  .key-binding {
    min-width: 150px;
    min-height: 38px;
    padding: 0 12px;
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
    cursor: pointer;
    font: inherit;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  .key-binding:hover,
  .key-binding.is-recording {
    border-color: var(--color-accent-hover);
    background: var(--color-accent-subtle);
  }

  .shortcut-error {
    display: block;
    margin-top: 3px;
    font-size: 13px;
  }

  .empty-search,
  .empty-state {
    margin: 18px 0 0;
    color: var(--color-text-secondary);
    font-size: 14px;
  }

  .editor-path-control {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 8px;
  }

  .editor-path-input {
    min-width: 120px;
    flex: 1;
    font-family: var(--font-mono), monospace;
  }

  .index-status {
    display: flex;
    min-height: 50px;
    align-items: center;
    gap: 10px;
    color: var(--color-text-secondary);
    font-size: 14px;
  }

  .index-status .status-indicator {
    background: var(--color-status-success);
  }

  .status-divider {
    color: var(--color-text-muted);
  }

  .path-list {
    display: flex;
    flex-direction: column;
    margin: 14px 0 0;
  }

  .path-row {
    display: grid;
    grid-template-columns: 160px minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    min-height: 54px;
    border-top: var(--border-subtle);
  }

  .path-row dt {
    color: var(--color-text-secondary);
    font-size: 14px;
  }

  .path-row dd {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 9px;
    margin: 0;
  }

  .path-value {
    min-width: 0;
    overflow: hidden;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--color-text-primary);
    cursor: copy;
    font: inherit;
    font-family: var(--font-mono), monospace;
    font-size: 13px;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .path-value:hover {
    color: var(--color-accent-hover);
  }

  .copied-label {
    flex: none;
    color: var(--color-status-success);
    font-size: 13px;
  }

  .advanced-paths {
    margin-top: 18px;
    border-top: var(--border-subtle);
    border-bottom: var(--border-subtle);
  }

  .advanced-paths summary {
    min-height: 48px;
    padding: 14px 0;
    color: var(--color-text-secondary);
    cursor: pointer;
    font-size: 14px;
    font-weight: var(--weight-medium);
  }

  .advanced-paths[open] summary {
    color: var(--color-text-primary);
  }

  .advanced-paths .path-list {
    margin-top: 0;
    padding-bottom: 10px;
  }

  @media (max-width: 1120px) {
    .section-heading-with-actions {
      flex-wrap: wrap;
    }
  }

  @media (max-width: 900px) {
    .settings-content {
      padding: 32px 32px 56px;
    }
  }

  @media (max-width: 700px) {
    .settings-sidebar {
      width: 224px;
      min-width: 224px;
    }
    .settings-content {
      padding: 40px 48px 64px;
    }

    .shortcut-row {
      align-items: flex-start;
      flex-direction: column;
      justify-content: center;
      padding: 12px 0;
    }

    .shortcut-actions,
    .editor-path-control {
      width: 100%;
      flex-wrap: wrap;
    }

    .editor-path-input {
      flex-basis: 100%;
    }

    .path-row {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
      align-content: center;
      padding: 8px 0;
    }
  }
</style>
