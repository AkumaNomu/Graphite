import type { AppearanceMode } from "../lib/ipc/types.ts";

export type PaletteCommandAction =
  | { readonly type: "navigate"; readonly featureId: string }
  | { readonly type: "toggle_sidebar" }
  | { readonly type: "set_appearance"; readonly appearance: AppearanceMode }
  | { readonly type: "create_quick_note" }
  | { readonly type: "open_document_dialog" }
  | { readonly type: "new_document" }
  | { readonly type: "rebuild_search_index" }
  | {
      readonly type: "canvas_action";
      readonly commandId: string;
      readonly arg?: string;
    };

export interface PaletteCommand {
  readonly id: string;
  readonly title: string;
  readonly category:
    | "Navigation"
    | "Workspace"
    | "Documents"
    | "Notes"
    | "Appearance"
    | "Canvas"
    | "Atlas"
    | "Presets"
    | "View"
    | "Files";
  readonly keywords: readonly string[];
  readonly shortcutHint?: string;
  readonly action: PaletteCommandAction;
}

export function filterPaletteCommands(
  commands: readonly PaletteCommand[],
  rawQuery: string,
): readonly PaletteCommand[] {
  const q = rawQuery.trim().toLowerCase();
  if (!q) {
    return commands;
  }

  const terms = q.split(/\s+/).filter(Boolean);
  return commands
    .map((cmd) => {
      const titleLower = cmd.title.toLowerCase();
      const catLower = cmd.category.toLowerCase();
      const haystack = `${titleLower} ${catLower} ${cmd.keywords.join(" ").toLowerCase()}`;
      if (!terms.every((t) => haystack.includes(t))) {
        return null;
      }
      let score = 0;
      if (titleLower.startsWith(q)) score += 30;
      else if (titleLower.includes(q)) score += 15;
      return { cmd, score };
    })
    .filter(
      (x): x is { readonly cmd: PaletteCommand; readonly score: number } =>
        x !== null,
    )
    .sort((a, b) => b.score - a.score || a.cmd.title.localeCompare(b.cmd.title))
    .map((x) => x.cmd);
}
