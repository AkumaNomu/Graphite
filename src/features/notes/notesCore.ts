import type { StickyNoteRecord } from "../../lib/ipc/types.ts";

export interface ChecklistItem {
  readonly lineIndex: number;
  readonly checked: boolean;
  readonly text: string;
}

export function filterStickyNotes(
  notes: readonly StickyNoteRecord[],
  options: {
    readonly archived: boolean;
    readonly projectId?: string | null;
    readonly query?: string;
  },
): StickyNoteRecord[] {
  const q = options.query?.trim().toLowerCase() ?? "";
  return notes.filter((note) => {
    if (note.archived !== options.archived) return false;
    if (options.projectId && note.projectId !== options.projectId) {
      return false;
    }
    if (!q) return true;
    return (
      note.title.toLowerCase().includes(q) ||
      note.content.toLowerCase().includes(q)
    );
  });
}

export function extractChecklistItems(content: string): ChecklistItem[] {
  const items: ChecklistItem[] = [];
  const lines = content.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] ?? "";
    const match = /^\s*[-*]\s+\[( |x|X)\]\s+(.*)$/.exec(line);
    if (match?.[1] !== undefined) {
      items.push({
        lineIndex: i,
        checked: match[1].toLowerCase() === "x",
        text: match[2] ?? "",
      });
    }
  }
  return items;
}

export function toggleChecklistLine(
  content: string,
  lineIndex: number,
): string {
  const lines = content.split(/\r?\n/);
  const target = lines[lineIndex];
  if (target === undefined) return content;

  lines[lineIndex] = target.replace(
    /^(\s*[-*]\s+\[)( |x|X)(\]\s+)/,
    (_full, prefix: string, state: string, suffix: string) =>
      `${prefix}${state.toLowerCase() === "x" ? " " : "x"}${suffix}`,
  );
  return lines.join("\n");
}
