import type { AppearanceMode } from "../lib/ipc/types.ts";

export type ResolvedTheme = "light" | "dark";

export function resolveAppearance(
  mode: AppearanceMode,
  systemPrefersDark: boolean,
): ResolvedTheme {
  if (mode === "light" || mode === "dark") {
    return mode;
  }
  return systemPrefersDark ? "dark" : "light";
}
