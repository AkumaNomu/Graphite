import type { StructuredError } from "../lib/errors/appError.ts";
import { createNavigationCore } from "./navigationCore.ts";
import {
  DEFAULT_FEATURE_ID,
  featureRegistry,
  type FeatureId,
} from "./registry.ts";
import { windowService } from "./windowService.ts";

/**
 * Reactive navigation state controller for the desktop shell.
 */
export function createNavigationController() {
  const core = createNavigationCore<FeatureId>({
    defaultId: DEFAULT_FEATURE_ID,
    validIds: featureRegistry.ids,
  });

  let activeId = $state<FeatureId>(core.getSnapshot().activeId);
  let history = $state<readonly FeatureId[]>(core.getSnapshot().history);
  let lastError = $state<StructuredError | null>(core.getSnapshot().lastError);

  const activeFeature = $derived(
    featureRegistry.getById(activeId) ??
      featureRegistry.getById(DEFAULT_FEATURE_ID)!,
  );
  const canGoBack = $derived(history.length > 0);

  function syncSnapshot(): void {
    const snap = core.getSnapshot();
    activeId = snap.activeId;
    history = snap.history;
    lastError = snap.lastError;
  }

  async function syncTitleFor(id: FeatureId): Promise<void> {
    const feature = featureRegistry.getById(id);
    if (!feature) {
      return;
    }

    const result = await windowService.syncMainWindowTitle(feature.name);
    if (!result.ok && result.error.category !== "ipc") {
      console.warn(
        `[window] Failed to sync window title (${result.error.code}): ${result.error.message}`,
      );
    }
  }

  function navigate(targetId: string): boolean {
    const ok = core.navigate(targetId);
    syncSnapshot();
    if (ok) {
      void syncTitleFor(activeId);
    }
    return ok;
  }

  function restoreInitial(targetId: string): boolean {
    const ok = core.restoreInitial(targetId);
    syncSnapshot();
    if (ok) {
      void syncTitleFor(activeId);
    }
    return ok;
  }

  function goBack(): boolean {
    const ok = core.goBack();
    syncSnapshot();
    if (ok) {
      void syncTitleFor(activeId);
    }
    return ok;
  }

  function clearError(): void {
    core.clearError();
    syncSnapshot();
  }

  return {
    get activeId() {
      return activeId;
    },
    get activeFeature() {
      return activeFeature;
    },
    get history() {
      return history;
    },
    get canGoBack() {
      return canGoBack;
    },
    get lastError() {
      return lastError;
    },
    navigate,
    restoreInitial,
    goBack,
    clearError,
    syncCurrentTitle: () => syncTitleFor(activeId),
  };
}
