import type { AppearanceMode, LayoutPreferences } from "../lib/ipc/types.ts";
import { readingWidthToCss } from "./shortcutsCore.ts";
import { resolveAppearance } from "./themeCore.ts";

let stopListening: (() => void) | null = null;

function setDocumentTheme(
  mode: AppearanceMode,
  systemPrefersDark: boolean,
): void {
  const resolved = resolveAppearance(mode, systemPrefersDark);
  document.documentElement.dataset.theme = mode;
  document.documentElement.dataset.resolvedTheme = resolved;
  document.documentElement.style.colorScheme = resolved;
}

/**
 * Applies appearance preference to the document root and listens for OS theme changes when set to `system`.
 */
export function applyAppearance(mode: AppearanceMode): void {
  stopListening?.();
  stopListening = null;

  const media =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)")
      : null;

  setDocumentTheme(mode, media?.matches ?? false);

  if (mode === "system" && media) {
    const onChange = (event: MediaQueryListEvent) => {
      setDocumentTheme("system", event.matches);
    };
    media.addEventListener("change", onChange);
    stopListening = () => media.removeEventListener("change", onChange);
  }
}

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
}
