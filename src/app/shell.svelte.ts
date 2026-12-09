import { classifyError, type StructuredError } from "../lib/errors/appError.ts";
import { listenOpenDocumentEvents } from "../lib/ipc/events.ts";
import { listenNavigationEvents } from "../lib/ipc/notes.ts";
import { createNavigationController } from "./navigation.svelte.ts";
import { featureRegistry } from "./registry.ts";
import { settingsStore } from "./settings.svelte.ts";
import { workspaceIntent } from "./workspaceIntent.svelte.ts";
import { copyAppScreenshot, copyFullPageScreenshot } from "./screenshot.ts";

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
  let screenshotMessage = $state<string | null>(null);
  let screenshotBusy = false;

  async function captureScreenshot(): Promise<void> {
    if (screenshotBusy) return;
    screenshotBusy = true;
    try {
      await copyAppScreenshot();
      screenshotMessage = "Full-page screenshot copied to clipboard";
    } catch (err) {
      screenshotMessage =
        err instanceof Error ? err.message : "Screenshot capture failed";
    } finally {
      screenshotBusy = false;
      setTimeout(() => {
        screenshotMessage = null;
      }, 3500);
    }
  }

  async function captureFullPageScreenshot(): Promise<void> {
    if (screenshotBusy) return;
    screenshotBusy = true;
    screenshotMessage = "Preparing full-page screenshot…";
    try {
      await copyFullPageScreenshot();
      screenshotMessage = "Full-page screenshot copied to clipboard";
    } catch (err) {
      screenshotMessage =
        err instanceof Error ? err.message : "Screenshot capture failed";
    } finally {
      screenshotBusy = false;
      setTimeout(() => {
        screenshotMessage = null;
      }, 3500);
    }
  }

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
    if (ok && navigation.activeId !== "settings") {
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

  function returnFromSettings(): boolean {
    if (navigation.canGoBack) return goBack();
    return navigateTo("canvas");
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

  function handleGlobalKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented) {
      return;
    }

    if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "u") {
      event.preventDefault();
      void captureFullPageScreenshot();
      return;
    }

    if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "y") {
      event.preventDefault();
      void captureScreenshot();
      return;
    }

    if (isEditableTarget(event.target)) return;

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
    get screenshotMessage() {
      return screenshotMessage;
    },
    initialize,
    navigateTo,
    goBack,
    returnFromSettings,
    captureRenderError,
    resetRenderError,
    toggleDevInspector,
    triggerSimulatedViewCrash,
    clearSimulatedCrash,
    handleGlobalKeydown,
  };
}
