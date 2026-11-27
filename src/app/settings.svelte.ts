import { classifyError, type StructuredError } from "../lib/errors/appError.ts";
import {
  fetchSettings,
  fetchShortcutWarning,
  updateSettings,
} from "../lib/ipc/storage.ts";
import type {
  AppearanceMode,
  AppSettings,
  LayoutPreferences,
} from "../lib/ipc/types.ts";
import {
  DEFAULT_LAYOUT_PREFERENCES,
  detectShortcutConflicts,
  resolveEffectiveShortcuts,
} from "./shortcutsCore.ts";
import { applyAppearance, applyLayoutPreferences } from "./theme.ts";

const VIEW_PERSIST_DEBOUNCE_MS = 350;

/**
 * Application-scoped persistent preferences controller.
 */
export function createSettingsController() {
  let settings = $state<AppSettings | null>(null);
  let shortcutWarning = $state<string | null>(null);
  let saving = $state(false);
  let error = $state<StructuredError | null>(null);
  let viewPersistTimer: ReturnType<typeof setTimeout> | null = null;

  async function load(): Promise<AppSettings | null> {
    error = null;
    try {
      const [loaded, warning] = await Promise.all([
        fetchSettings(),
        fetchShortcutWarning().catch(() => null),
      ]);
      settings = loaded;
      shortcutWarning = warning;
      applyAppearance(loaded.appearance);
      applyLayoutPreferences(loaded.layout ?? DEFAULT_LAYOUT_PREFERENCES);
      return loaded;
    } catch (err) {
      const classified = classifyError(err, { source: "app:settings" });
      if (classified.category === "ipc") {
        // Allow pure Vite browser preview to fall back to system appearance without blocking the shell.
        applyAppearance("system");
        applyLayoutPreferences(DEFAULT_LAYOUT_PREFERENCES);
        return null;
      }
      error = classified;
      return null;
    }
  }

  async function setAppearance(appearance: AppearanceMode): Promise<void> {
    applyAppearance(appearance);
    saving = true;
    error = null;
    try {
      settings = await updateSettings({ appearance });
    } catch (err) {
      error = classifyError(err, { source: "app:settings" });
    } finally {
      saving = false;
    }
  }

  async function setTrayAndShortcut(patch: {
    readonly closeToTray?: boolean;
    readonly quickCaptureShortcut?: string;
    readonly notifyOnInbox?: boolean;
    readonly notifyHighPriorityOnly?: boolean;
    readonly preferredEditorPath?: string | null;
  }): Promise<void> {
    saving = true;
    error = null;
    try {
      settings = await updateSettings(patch);
      shortcutWarning = await fetchShortcutWarning().catch(() => null);
    } catch (err) {
      error = classifyError(err, { source: "app:settings" });
    } finally {
      saving = false;
    }
  }

  async function setLayout(patch: Partial<LayoutPreferences>): Promise<void> {
    const next: LayoutPreferences = {
      ...(settings?.layout ?? DEFAULT_LAYOUT_PREFERENCES),
      ...patch,
    };
    applyLayoutPreferences(next);
    saving = true;
    error = null;
    try {
      settings = await updateSettings({ layout: next });
    } catch (err) {
      const classified = classifyError(err, { source: "app:settings" });
      if (classified.category !== "ipc") {
        error = classified;
      }
    } finally {
      saving = false;
    }
  }

  async function setShortcuts(
    shortcuts: Readonly<Record<string, string>>,
  ): Promise<void> {
    saving = true;
    error = null;
    try {
      settings = await updateSettings({ shortcuts });
    } catch (err) {
      error = classifyError(err, { source: "app:settings" });
    } finally {
      saving = false;
    }
  }

  const effectiveShortcuts = $derived(
    resolveEffectiveShortcuts(settings?.shortcuts),
  );
  const shortcutConflicts = $derived(
    detectShortcutConflicts(effectiveShortcuts),
  );

  function schedulePersistLastActiveView(viewId: string): void {
    if (viewPersistTimer !== null) {
      clearTimeout(viewPersistTimer);
    }

    viewPersistTimer = setTimeout(() => {
      viewPersistTimer = null;
      void updateSettings({ lastActiveView: viewId })
        .then((updated) => {
          settings = updated;
        })
        .catch((err) => {
          const classified = classifyError(err, { source: "app:settings" });
          if (classified.category !== "ipc") {
            console.warn(
              `[settings] Failed to persist lastActiveView: ${classified.message}`,
            );
          }
        });
    }, VIEW_PERSIST_DEBOUNCE_MS);
  }

  return {
    get settings() {
      return settings;
    },
    get shortcutWarning() {
      return shortcutWarning;
    },
    get saving() {
      return saving;
    },
    get error() {
      return error;
    },
    get effectiveShortcuts() {
      return effectiveShortcuts;
    },
    get shortcutConflicts() {
      return shortcutConflicts;
    },
    load,
    setAppearance,
    setTrayAndShortcut,
    setLayout,
    setShortcuts,
    schedulePersistLastActiveView,
  };
}

export const settingsStore = createSettingsController();
