import type { BlueprintBoardFrame, BlueprintResource } from "../ipc/vault.ts";

export interface BoardPoint {
  readonly x: number;
  readonly y: number;
}

export function translateBoardSelection(
  positions: Readonly<Record<string, BoardPoint>>,
  dx: number,
  dy: number,
): Readonly<Record<string, BoardPoint>> {
  return Object.fromEntries(
    Object.entries(positions).map(([identity, point]) => [
      identity,
      { x: point.x + dx, y: point.y + dy },
    ]),
  );
}

export interface SupplementaryBoardCard extends BoardPoint {
  readonly resource: BlueprintResource;
  readonly width: number;
  readonly height: number;
}

export interface BoardArrangementItem extends BoardPoint {
  readonly identity: string;
  readonly width: number;
  readonly height: number;
}

/** Place an extracted component to the right, skipping occupied rectangles. */
export function extractionPlacement(
  source: BoardArrangementItem,
  occupied: readonly BoardArrangementItem[],
  frames: readonly BlueprintBoardFrame[],
  parentFrameId: string | null,
): { x: number; y: number; parentFrameId: string | null } | null {
  const width = 288,
    height = 144,
    gap = 24;
  const parent = frames.find((frame) => frame.id === parentFrameId);
  const ancestors = new Set<string>();
  let current = parent;
  while (current && !ancestors.has(current.id)) {
    ancestors.add(current.id);
    current = frames.find((frame) => frame.id === current!.parentFrameId);
  }
  const boxes = [
    ...occupied.filter((item) => item.identity !== source.identity),
    ...frames
      .filter((frame) => !ancestors.has(frame.id))
      .map((frame) => ({ ...frame, identity: `frame:${frame.id}` })),
  ];
  let x = source.x + source.width + gap;
  const y = source.y;
  for (let i = 0; i < 10_000; i++) {
    if (
      parent &&
      x < parent.x + parent.width &&
      x + width > parent.x &&
      y < parent.y + parent.height &&
      y + height > parent.y &&
      !(
        x >= parent.x &&
        y >= parent.y &&
        x + width <= parent.x + parent.width &&
        y + height <= parent.y + parent.height
      )
    ) {
      x = parent.x + parent.width + gap;
      continue;
    }
    const collision = boxes.find(
      (box) =>
        x < box.x + box.width + gap &&
        x + width + gap > box.x &&
        y < box.y + box.height + gap &&
        y + height + gap > box.y,
    );
    if (!collision) {
      const fits =
        parent &&
        x >= parent.x &&
        y >= parent.y &&
        x + width <= parent.x + parent.width &&
        y + height <= parent.y + parent.height;
      return { x, y, parentFrameId: fits ? parent!.id : null };
    }
    x = Math.max(x + 1, collision.x + collision.width + gap);
  }
  return null;
}

/** Arrange selected items deterministically while leaving membership to the caller. */
export function arrangeBoardItems(
  items: readonly BoardArrangementItem[],
): Readonly<Record<string, BoardPoint>> {
  if (!items.length) return {};
  const ordered = [...items].sort(
    (a, b) => a.y - b.y || a.x - b.x || a.identity.localeCompare(b.identity),
  );
  const columns = Math.ceil(Math.sqrt(items.length));
  const left = Math.min(...items.map((item) => item.x));
  const top = Math.min(...items.map((item) => item.y));
  const width = Math.max(...items.map((item) => item.width)) + 24;
  const height = Math.max(...items.map((item) => item.height)) + 24;
  return Object.fromEntries(
    ordered.map((item, index) => [
      item.identity,
      {
        x: left + (index % columns) * width,
        y: top + Math.floor(index / columns) * height,
      },
    ]),
  );
}

export function supplementaryCardWidth(kind: string): number {
  if (kind === "component") return 236;
  return kind === "design-system" || kind === "asset-collection" ? 336 : 288;
}

export function supplementaryCardHeight(kind: string): number {
  return kind === "component" ? 76 : 144;
}

/** Assign new cards outside existing extents without changing remembered positions. */
export function projectSupplementaryCards(
  resources: readonly BlueprintResource[],
  pages: readonly (BoardPoint & { readonly height: number })[],
  frames: readonly BlueprintBoardFrame[],
  positions: Readonly<Record<string, BoardPoint>>,
  remembered: Readonly<Record<string, BoardPoint>>,
): {
  readonly cards: readonly SupplementaryBoardCard[];
  readonly remembered: Readonly<Record<string, BoardPoint>>;
} {
  const next = { ...remembered };
  const candidates = resources
    .filter((resource) => resource.kind !== "page")
    .sort((a, b) => a.identity.localeCompare(b.identity));
  const right = Math.max(
    54,
    ...pages.map((page) => page.x + 288),
    ...frames.map((frame) => frame.x + frame.width),
    ...candidates.flatMap((resource) => {
      const point = positions[resource.identity] ?? next[resource.identity];
      return point ? [point.x + supplementaryCardWidth(resource.kind)] : [];
    }),
  );
  let added = 0;
  for (const resource of candidates) {
    if (positions[resource.identity] || next[resource.identity]) continue;
    next[resource.identity] = {
      x: right + 96 + Math.floor(added / 20) * 360,
      y: 80 + (added % 20) * 168,
    };
    added += 1;
  }
  return {
    cards: candidates.map((resource) => ({
      resource,
      ...(positions[resource.identity] ?? next[resource.identity]!),
      width: supplementaryCardWidth(resource.kind),
      height: supplementaryCardHeight(resource.kind),
    })),
    remembered: next,
  };
}
