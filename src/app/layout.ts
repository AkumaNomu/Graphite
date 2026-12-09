import type { LayoutPreferences } from "../lib/ipc/types.ts";
import { readingWidthToCss } from "./shortcutsCore.ts";
import {
  isWindowsUiBridgePlatform,
  uiPreferencesBridge,
} from "./uiPreferences.svelte.ts";

export function applyLayoutPreferences(layout: LayoutPreferences): void {
  if (typeof document === "undefined") {
    return;
  }
  const root = document.documentElement;
  root.dataset.density = layout.density;
  root.style.setProperty(
    "--reading-max-width",
    readingWidthToCss(layout.readingWidth),
  );
  root.style.setProperty("--editor-font-size", `${layout.editorFontSize}px`);
  root.style.setProperty("--sidebar-width", `${layout.sidebarWidth}px`);
  root.style.setProperty("--inspector-width", `${layout.sidebarWidth}px`);
  if (isWindowsUiBridgePlatform()) {
    void uiPreferencesBridge.ensureLoaded().then((prefs) => {
      root.style.zoom = `${prefs.uiScale}%`;
    });
    return;
  }
  try {
    const scale = Number(localStorage.getItem("graphite:ui-scale"));
    if (scale >= 90 && scale <= 120) root.style.zoom = `${scale}%`;
  } catch {
    // Keep browser default when local storage is unavailable.
  }
}
