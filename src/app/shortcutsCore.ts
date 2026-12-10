import type { LayoutPreferences, ReadingWidth } from "../lib/ipc/types.ts";

export type ShortcutActionId =
  | "command_palette"
  | "quick_search"
  | "toggle_sidebar"
  | "new_quick_note"
  | "focus_mode"
  | "open_settings";

export interface ShortcutDefinition {
  readonly id: ShortcutActionId;
  readonly label: string;
  readonly defaultCombo: string;
  readonly category: "General" | "Navigation" | "Atlas" | "Typeset";
}

export interface GlobalShortcutDefinition {
  readonly id: "quick_capture";
  readonly label: string;
  readonly defaultCombo: string;
  readonly category: "Global Actions";
  readonly setting: "quickCaptureShortcut";
}

export interface ReferenceShortcutDefinition {
  readonly label: string;
  readonly combo: string;
  readonly category: "General" | "Atlas" | "Typeset";
  readonly description?: string;
}

export const GLOBAL_SHORTCUTS: readonly GlobalShortcutDefinition[] = [
  {
    id: "quick_capture",
    label: "Quick Capture",
    defaultCombo: "Alt+Shift+N",
    category: "Global Actions",
    setting: "quickCaptureShortcut",
  },
];

export const REFERENCE_SHORTCUTS: readonly ReferenceShortcutDefinition[] = [
  { label: "Undo Atlas change", combo: "Ctrl+Z", category: "Atlas" },
  { label: "Redo Atlas change", combo: "Ctrl+Shift+Z", category: "Atlas" },
  { label: "Zoom in", combo: "Ctrl++", category: "Atlas" },
  { label: "Zoom out", combo: "Ctrl+-", category: "Atlas" },
  { label: "Reset zoom", combo: "Ctrl+0", category: "Atlas" },
  { label: "Hold to pan board", combo: "Space", category: "Atlas" },
  { label: "Fit board", combo: "Shift+1", category: "Atlas" },
  { label: "Fit selection", combo: "Shift+2", category: "Atlas" },
  { label: "Center on entry", combo: "Home", category: "Atlas" },
  { label: "Toggle minimap", combo: "M", category: "Atlas" },
  { label: "Pan board", combo: "Arrow keys", category: "Atlas" },
  { label: "Select tool", combo: "V", category: "Atlas" },
  { label: "Pan tool", combo: "H", category: "Atlas" },
  { label: "Connect tool", combo: "C", category: "Atlas" },
  { label: "Insert tool", combo: "A", category: "Atlas" },
  { label: "Group tool", combo: "G", category: "Atlas" },
  { label: "Sticky note tool", combo: "N", category: "Atlas" },
  { label: "Open document", combo: "Ctrl+O", category: "Typeset" },
  { label: "Save document", combo: "Ctrl+S", category: "Typeset" },
  { label: "Toggle reading and editing", combo: "Ctrl+E", category: "Typeset" },
  {
    label: "Toggle document outline",
    combo: "Ctrl+Shift+O",
    category: "Typeset",
  },
  { label: "Close document tab", combo: "Ctrl+W", category: "Typeset" },
  {
    label: "Reopen closed document",
    combo: "Ctrl+Shift+T",
    category: "Typeset",
  },
  { label: "Open file actions", combo: "Alt+F", category: "Typeset" },
  { label: "Full-page screenshot", combo: "Ctrl+Shift+U", category: "General" },
  { label: "Window screenshot", combo: "Ctrl+Shift+Y", category: "General" },
  {
    label: "Development inspector",
    combo: "Ctrl+Shift+D",
    category: "General",
    description: "Development builds only.",
  },
];

export const SHORTCUT_GROUPS = [
  "General",
  "Navigation",
  "Atlas",
  "Typeset",
  ...new Set(GLOBAL_SHORTCUTS.map((shortcut) => shortcut.category)),
] as const;

export const WORKSPACE_SHORTCUTS: readonly ShortcutDefinition[] = [
  {
    id: "command_palette",
    label: "Open Command Palette",
    defaultCombo: "Ctrl+K",
    category: "General",
  },
  {
    id: "quick_search",
    label: "Global Search",
    defaultCombo: "Ctrl+Shift+F",
    category: "General",
  },
  {
    id: "toggle_sidebar",
    label: "Toggle Sidebar",
    defaultCombo: "Ctrl+B",
    category: "Atlas",
  },
  {
    id: "new_quick_note",
    label: "New Sticky Note",
    defaultCombo: "Ctrl+Shift+N",
    category: "Atlas",
  },
  {
    id: "focus_mode",
    label: "Toggle Focus Mode (Hide Sidebar)",
    defaultCombo: "F11",
    category: "Atlas",
  },
  {
    id: "open_settings",
    label: "Go to Settings",
    defaultCombo: "Alt+7",
    category: "General",
  },
];

export const DEFAULT_LAYOUT_PREFERENCES: LayoutPreferences = {
  sidebarCollapsed: false,
  sidebarWidth: 216,
  density: "comfortable",
  readingWidth: "medium",
  editorFontSize: 14,
};

export function normalizeShortcutCombo(raw: string): string {
  const parts = raw
    .split("+")
    .map((p) => p.trim())
    .filter((p) => p.length > 0);
  if (parts.length === 0) {
    return "";
  }

  let hasCtrl = false;
  let hasAlt = false;
  let hasShift = false;
  let keyToken = "";

  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "ctrl" || lower === "control") {
      hasCtrl = true;
    } else if (lower === "alt" || lower === "option") {
      hasAlt = true;
    } else if (lower === "shift") {
      hasShift = true;
    } else {
      keyToken = part.length === 1 ? part.toUpperCase() : capitalizeKey(part);
    }
  }

  if (!keyToken) {
    return "";
  }

  const ordered: string[] = [];
  if (hasCtrl) ordered.push("Ctrl");
  if (hasAlt) ordered.push("Alt");
  if (hasShift) ordered.push("Shift");
  ordered.push(keyToken);
  return ordered.join("+");
}

function capitalizeKey(key: string): string {
  const lower = key.toLowerCase();
  if (/^f\d{1,2}$/.test(lower)) {
    return lower.toUpperCase();
  }
  return key.charAt(0).toUpperCase() + key.slice(1);
}

export interface KeyEventLike {
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  readonly shiftKey: boolean;
  readonly metaKey?: boolean;
}

export function matchesShortcutEvent(
  event: KeyEventLike,
  combo: string,
): boolean {
  if (event.metaKey) {
    return false;
  }
  const normalized = normalizeShortcutCombo(combo);
  if (!normalized) {
    return false;
  }

  const parts = normalized.split("+");
  const expectCtrl = parts.includes("Ctrl");
  const expectAlt = parts.includes("Alt");
  const expectShift = parts.includes("Shift");
  const expectedKey = parts[parts.length - 1] ?? "";

  if (
    event.ctrlKey !== expectCtrl ||
    event.altKey !== expectAlt ||
    event.shiftKey !== expectShift
  ) {
    return false;
  }

  const actualKey =
    event.key.length === 1 ? event.key.toUpperCase() : capitalizeKey(event.key);
  return actualKey === expectedKey;
}

export function resolveEffectiveShortcuts(
  overrides: Readonly<Record<string, string>> | undefined,
): Readonly<Record<ShortcutActionId, string>> {
  const resolved: Record<string, string> = {};
  for (const def of WORKSPACE_SHORTCUTS) {
    const custom = overrides?.[def.id];
    const normalized = custom ? normalizeShortcutCombo(custom) : "";
    resolved[def.id] =
      custom?.trim() === "" ? "" : normalized || def.defaultCombo;
  }
  return resolved as Readonly<Record<ShortcutActionId, string>>;
}

export interface ShortcutConflict {
  readonly combo: string;
  readonly actionIds: readonly ShortcutActionId[];
}

export function detectShortcutConflicts(
  shortcuts: Readonly<Record<ShortcutActionId, string>>,
): readonly ShortcutConflict[] {
  const byCombo = new Map<string, ShortcutActionId[]>();
  for (const def of WORKSPACE_SHORTCUTS) {
    const combo = normalizeShortcutCombo(shortcuts[def.id]);
    if (!combo) continue;
    const list = byCombo.get(combo) ?? [];
    list.push(def.id);
    byCombo.set(combo, list);
  }
  const conflicts: ShortcutConflict[] = [];
  for (const [combo, actionIds] of byCombo.entries()) {
    if (actionIds.length > 1) {
      conflicts.push({ combo, actionIds });
    }
  }
  return conflicts;
}

export function readingWidthToCss(width: ReadingWidth): string {
  switch (width) {
    case "narrow":
      return "44rem";
    case "medium":
      return "56rem";
    case "wide":
      return "74rem";
  }
}
