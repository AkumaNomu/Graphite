import { classifyError, type StructuredError } from "../lib/errors/appError.ts";
import type { WindowInfo } from "../lib/ipc/types.ts";
import {
  closeManagedWindow,
  fetchWindowInfo,
  minimizeManagedWindow,
  startManagedWindowDrag,
  toggleMaximizeManagedWindow,
  updateWindowAlwaysOnTop,
  updateWindowTitle,
} from "../lib/ipc/window.ts";

export const MAIN_WINDOW_ID = "main" as const;
export type ManagedWindowId = typeof MAIN_WINDOW_ID | `viewer_${string}`;

export interface WindowDependencies {
  readonly getWindowInfo: (windowId?: string) => Promise<WindowInfo>;
  readonly setWindowTitle: (title: string, windowId?: string) => Promise<void>;
  readonly setAlwaysOnTop?: (
    windowId: string,
    alwaysOnTop: boolean,
  ) => Promise<void>;
  readonly startDragging?: (windowId?: string) => Promise<void>;
  readonly minimizeWindow?: (windowId?: string) => Promise<void>;
  readonly toggleMaximizeWindow?: (windowId?: string) => Promise<boolean>;
  readonly closeWindow?: (windowId?: string) => Promise<void>;
}

export type WindowResult<T> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly error: StructuredError };

export function formatWindowTitle(viewName?: string): string {
  const trimmed = viewName?.trim();
  return trimmed ? `Graphite — ${trimmed}` : "Graphite";
}

/**
 * Centralized frontend window operations service for main and standalone viewer windows.
 */
export function createWindowService(
  deps: WindowDependencies = {
    getWindowInfo: fetchWindowInfo,
    setWindowTitle: updateWindowTitle,
    setAlwaysOnTop: updateWindowAlwaysOnTop,
    startDragging: startManagedWindowDrag,
    minimizeWindow: minimizeManagedWindow,
    toggleMaximizeWindow: toggleMaximizeManagedWindow,
    closeWindow: closeManagedWindow,
  },
) {
  async function getMainWindowInfo(): Promise<WindowResult<WindowInfo>> {
    try {
      const value = await deps.getWindowInfo(MAIN_WINDOW_ID);
      return { ok: true, value };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:getMainWindowInfo" }),
      };
    }
  }

  async function syncMainWindowTitle(
    viewName?: string,
  ): Promise<WindowResult<string>> {
    const title = formatWindowTitle(viewName);
    try {
      await deps.setWindowTitle(title, MAIN_WINDOW_ID);
      return { ok: true, value: title };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:syncMainWindowTitle" }),
      };
    }
  }

  async function setWindowTitle(
    windowId: string,
    title: string,
  ): Promise<WindowResult<string>> {
    try {
      await deps.setWindowTitle(title, windowId);
      return { ok: true, value: title };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:setWindowTitle" }),
      };
    }
  }

  async function setWindowAlwaysOnTop(
    windowId: string,
    alwaysOnTop: boolean,
  ): Promise<WindowResult<boolean>> {
    try {
      if (!deps.setAlwaysOnTop) {
        throw new Error("Always-on-top handler is unavailable");
      }
      await deps.setAlwaysOnTop(windowId, alwaysOnTop);
      return { ok: true, value: alwaysOnTop };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:setWindowAlwaysOnTop" }),
      };
    }
  }

  async function startMainWindowDrag(): Promise<WindowResult<void>> {
    try {
      if (!deps.startDragging) {
        return { ok: true, value: undefined };
      }
      await deps.startDragging(MAIN_WINDOW_ID);
      return { ok: true, value: undefined };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:startMainWindowDrag" }),
      };
    }
  }

  async function minimizeMainWindow(): Promise<WindowResult<void>> {
    try {
      if (!deps.minimizeWindow) {
        return { ok: true, value: undefined };
      }
      await deps.minimizeWindow(MAIN_WINDOW_ID);
      return { ok: true, value: undefined };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:minimizeMainWindow" }),
      };
    }
  }

  async function toggleMaximizeMainWindow(): Promise<WindowResult<boolean>> {
    try {
      if (!deps.toggleMaximizeWindow) {
        return { ok: true, value: false };
      }
      const maximized = await deps.toggleMaximizeWindow(MAIN_WINDOW_ID);
      return { ok: true, value: maximized };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, {
          source: "window:toggleMaximizeMainWindow",
        }),
      };
    }
  }

  async function closeMainWindow(): Promise<WindowResult<void>> {
    try {
      if (!deps.closeWindow) {
        return { ok: true, value: undefined };
      }
      await deps.closeWindow(MAIN_WINDOW_ID);
      return { ok: true, value: undefined };
    } catch (err) {
      return {
        ok: false,
        error: classifyError(err, { source: "window:closeMainWindow" }),
      };
    }
  }

  return {
    mainWindowId: MAIN_WINDOW_ID,
    getMainWindowInfo,
    syncMainWindowTitle,
    setWindowTitle,
    setWindowAlwaysOnTop,
    startMainWindowDrag,
    minimizeMainWindow,
    toggleMaximizeMainWindow,
    closeMainWindow,
  };
}

export const windowService = createWindowService();
