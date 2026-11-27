import type { SearchHit, SearchKind } from "../../lib/ipc/types.ts";

export interface HighlightSegment {
  readonly text: string;
  readonly highlighted: boolean;
}

/**
 * Safely splits `[[...]]` match markers emitted by SQLite FTS5 `snippet(...)`
 * so Svelte renders highlighted spans as escaped text nodes instead of `@html`.
 */
export function parseHighlightedSegments(
  raw: string,
): readonly HighlightSegment[] {
  if (!raw) {
    return [];
  }

  const segments: HighlightSegment[] = [];
  let cursor = 0;

  while (cursor < raw.length) {
    const start = raw.indexOf("[[", cursor);
    if (start === -1) {
      segments.push({ text: raw.slice(cursor), highlighted: false });
      break;
    }

    if (start > cursor) {
      segments.push({ text: raw.slice(cursor, start), highlighted: false });
    }

    const end = raw.indexOf("]]", start + 2);
    if (end === -1) {
      segments.push({ text: raw.slice(start), highlighted: false });
      break;
    }

    const matchText = raw.slice(start + 2, end);
    if (matchText.length > 0) {
      segments.push({ text: matchText, highlighted: true });
    }
    cursor = end + 2;
  }

  return segments;
}

export function searchKindLabel(
  kind: SearchKind | Exclude<SearchKind, "all">,
): string {
  switch (kind) {
    case "all":
      return "All";
    case "project":
      return "Projects";
    case "task":
      return "Tasks";
    case "note":
      return "Notes";
    case "document":
      return "Documents";
    case "inbox":
      return "Agent Inbox";
    case "resource":
      return "Resources";
  }
}

export function groupSearchHits(hits: readonly SearchHit[]): ReadonlyArray<{
  readonly kind: Exclude<SearchKind, "all">;
  readonly label: string;
  readonly items: readonly SearchHit[];
}> {
  const order: Array<Exclude<SearchKind, "all">> = [
    "project",
    "document",
    "note",
    "inbox",
    "task",
    "resource",
  ];
  const grouped = new Map<Exclude<SearchKind, "all">, SearchHit[]>();
  for (const hit of hits) {
    const bucket = grouped.get(hit.kind) ?? [];
    bucket.push(hit);
    grouped.set(hit.kind, bucket);
  }
  return order
    .filter((kind) => (grouped.get(kind)?.length ?? 0) > 0)
    .map((kind) => ({
      kind,
      label: searchKindLabel(kind),
      items: grouped.get(kind) ?? [],
    }));
}
