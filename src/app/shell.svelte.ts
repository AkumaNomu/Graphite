import { classifyError, type StructuredError } from "../lib/errors/appError.ts";
import {
  listenOpenDocumentEvents,
  listenOpenProjectEvents,
} from "../lib/ipc/events.ts";
import { createStickyNote, listenNavigationEvents } from "../lib/ipc/notes.ts";
import { rebuildSearchIndex } from "../lib/ipc/search.ts";
import { createNavigationController } from "./navigation.svelte.ts";
import type { PaletteCommandAction } from "./paletteCore.ts";
import { featureRegistry } from "./registry.ts";
import { settingsStore } from "./settings.svelte.ts";
import { workspaceIntent } from "./workspaceIntent.svelte.ts";

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }

  const tag = target.tagName;
  return (
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    target.isContentEditable
  );
}

/**
 * Root application shell controller managing initialization, view error isolation,
 * global keyboard shortcuts, and dev-only diagnostics.
 */
export function createShellController() {
  const navigation = createNavigationController();

  let initialized = $state(false);
  let initializing = $state(false);
  let fatalError = $state<StructuredError | null>(null);
  let renderError = $state<StructuredError | null>(null);
  let devInspectorOpen = $state(false);
  let simulateViewCrash = $state(false);
  let paletteOpen = $state(false);

  async function initialize(): Promise<void> {
    if (initialized || initializing) {
      return;
    }

    initializing = true;
    fatalError = null;

    try {
      const loadedSettings = await settingsStore.load();
      if (
        loadedSettings &&
        featureRegistry.has(loadedSettings.lastActiveView)
      ) {
        navigation.restoreInitial(loadedSettings.lastActiveView);
      } else {
        await navigation.syncCurrentTitle();
      }
      void listenNavigationEvents((targetId) => {
        navigateTo(targetId);
      });
      void listenOpenDocumentEvents((path) => {
        workspaceIntent.requestOpenDocument(path);
        navigateTo("documents");
      });
      void listenOpenProjectEvents((projectId) => {
        workspaceIntent.requestSelectProject(projectId);
        navigateTo("projects");
      });
      initialized = true;
    } catch (err) {
      fatalError = classifyError(err, { source: "shell:initialize" });
    } finally {
      initializing = false;
    }
  }

  function navigateTo(targetId: string): boolean {
    simulateViewCrash = false;
    renderError = null;
    const ok = navigation.navigate(targetId);
    if (ok) {
      settingsStore.schedulePersistLastActiveView(navigation.activeId);
    }
    return ok;
  }

  function goBack(): boolean {
    simulateViewCrash = false;
    renderError = null;
    const ok = navigation.goBack();
    if (ok) {
      settingsStore.schedulePersistLastActiveView(navigation.activeId);
    }
    return ok;
  }

  function captureRenderError(err: unknown, source: string): void {
    const classified = classifyError(err, { source, phase: "render" });
    renderError = classified;
    console.error(
      `[Render:${source}] ${classified.code}: ${classified.message}`,
    );
  }

  function resetRenderError(): void {
    renderError = null;
  }

  function toggleDevInspector(): void {
    if (import.meta.env.DEV) {
      devInspectorOpen = !devInspectorOpen;
    }
  }

  function triggerSimulatedViewCrash(): void {
    if (import.meta.env.DEV) {
      simulateViewCrash = true;
    }
  }

  function clearSimulatedCrash(): void {
    simulateViewCrash = false;
  }

  function openPalette(): void {
    paletteOpen = true;
  }

  function closePalette(): void {
    paletteOpen = false;
  }

  function togglePalette(): void {
    paletteOpen = !paletteOpen;
  }

  function toggleSidebar(): void {
    const collapsed = settingsStore.settings?.layout.sidebarCollapsed ?? false;
    void settingsStore.setLayout({ sidebarCollapsed: !collapsed });
  }

  async function executePaletteAction(
    action: PaletteCommandAction,
  ): Promise<void> {
    switch (action.type) {
      case "navigate":
        navigateTo(action.featureId);
        break;
      case "toggle_sidebar":
        toggleSidebar();
        break;
      case "set_appearance":
        await settingsStore.setAppearance(action.appearance);
        break;
      case "create_quick_note":
        try {
          await createStickyNote({}, true);
        } catch (err) {
          renderError = classifyError(err, { source: "shell:quickNote" });
        }
        break;
      case "new_document":
        workspaceIntent.requestDocumentAction("new");
        navigateTo("documents");
        break;
      case "open_document_dialog":
        workspaceIntent.requestDocumentAction("open_dialog");
        navigateTo("documents");
        break;
      case "rebuild_search_index":
        try {
          await rebuildSearchIndex();
        } catch (err) {
          renderError = classifyError(err, { source: "shell:reindex" });
        }
        break;
    }
  }

  function handleGlobalKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented || isEditableTarget(event.target)) {
      return;
    }

    if (
      import.meta.env.DEV &&
      event.ctrlKey &&
      event.shiftKey &&
      event.key.toLowerCase() === "d"
    ) {
      event.preventDefault();
      toggleDevInspector();
    }
  }

  return {
    navigation,
    get initialized() {
      return initialized;
    },
    get initializing() {
      return initializing;
    },
    get fatalError() {
      return fatalError;
    },
    get renderError() {
      return renderError;
    },
    get devInspectorOpen() {
      return devInspectorOpen;
    },
    get simulateViewCrash() {
      return simulateViewCrash;
    },
    get paletteOpen() {
      return paletteOpen;
    },
    initialize,
    navigateTo,
    goBack,
    captureRenderError,
    resetRenderError,
    toggleDevInspector,
    triggerSimulatedViewCrash,
    clearSimulatedCrash,
    openPalette,
    closePalette,
    togglePalette,
    toggleSidebar,
    executePaletteAction,
    handleGlobalKeydown,
  };
}
