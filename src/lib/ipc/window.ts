import { invokeCommand } from "./client.ts";
import type { WindowInfo } from "./types.ts";

export function fetchWindowInfo(windowId?: string): Promise<WindowInfo> {
  return invokeCommand<WindowInfo, { windowId?: string }>(
    "get_window_info",
    windowId === undefined ? undefined : { windowId },
  );
}

export function updateWindowTitle(
  title: string,
  windowId?: string,
): Promise<void> {
  return invokeCommand<void, { title: string; windowId?: string }>(
    "set_window_title",
    windowId === undefined ? { title } : { title, windowId },
  );
}

export function updateWindowAlwaysOnTop(
  windowId: string,
  alwaysOnTop: boolean,
): Promise<void> {
  return invokeCommand<void, { windowId: string; alwaysOnTop: boolean }>(
    "set_window_always_on_top",
    { windowId, alwaysOnTop },
  );
}

export function startManagedWindowDrag(windowId?: string): Promise<void> {
  return invokeCommand<void, { windowId?: string }>(
    "window_start_dragging",
    windowId === undefined ? undefined : { windowId },
  );
}

export function minimizeManagedWindow(windowId?: string): Promise<void> {
  return invokeCommand<void, { windowId?: string }>(
    "window_minimize",
    windowId === undefined ? undefined : { windowId },
  );
}

export function toggleMaximizeManagedWindow(
  windowId?: string,
): Promise<boolean> {
  return invokeCommand<boolean, { windowId?: string }>(
    "window_toggle_maximize",
    windowId === undefined ? undefined : { windowId },
  );
}

export function closeManagedWindow(windowId?: string): Promise<void> {
  return invokeCommand<void, { windowId?: string }>(
    "window_close",
    windowId === undefined ? undefined : { windowId },
  );
}
