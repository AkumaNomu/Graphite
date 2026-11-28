import type { BlueprintBoard, BlueprintBoardFrame } from "../ipc/vault.ts";

/** Return the outermost collapsed ancestor visible on the board. */
export function collapsedAncestor(
  frames: readonly BlueprintBoardFrame[],
  parentFrameId: string | null | undefined,
  collapsed: Readonly<Record<string, boolean>>,
): BlueprintBoardFrame | null {
  const byId = new Map(frames.map((frame) => [frame.id, frame]));
  const seen = new Set<string>();
  let id = parentFrameId;
  let result: BlueprintBoardFrame | null = null;
  while (id && !seen.has(id)) {
    seen.add(id);
    const frame = byId.get(id);
    if (!frame) break;
    if (collapsed[id]) result = frame;
    id = frame.parentFrameId;
  }
  return result;
}

export function fitFrameToContents(
  board: BlueprintBoard,
  id: string,
  sizes: Readonly<
    Record<string, { readonly width: number; readonly height: number }>
  >,
): BlueprintBoard | null {
  const children = board.frames.filter((frame) => frame.parentFrameId === id);
  const members = Object.entries(board.positions).filter(
    ([, position]) => position.parentFrameId === id,
  );
  if (members.some(([identity]) => !sizes[identity])) return null;
  const bounds = [
    ...children,
    ...members.map(([identity, position]) => ({
      ...position,
      ...sizes[identity]!,
    })),
  ];
  if (!board.frames.some((frame) => frame.id === id) || bounds.length === 0)
    return null;
  const left = Math.min(...bounds.map((item) => item.x)) - 24;
  const top = Math.min(...bounds.map((item) => item.y)) - 24;
  const right = Math.max(...bounds.map((item) => item.x + item.width)) + 24;
  const bottom = Math.max(...bounds.map((item) => item.y + item.height)) + 24;
  return {
    ...board,
    frames: board.frames.map((frame) =>
      frame.id === id
        ? {
            ...frame,
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
          }
        : frame,
    ),
  };
}

export function frameSubtree(
  frames: readonly BlueprintBoardFrame[],
  root: string,
): Set<string> {
  const result = new Set([root]);
  let changed = true;
  while (changed) {
    changed = false;
    for (const frame of frames) {
      if (
        frame.parentFrameId &&
        result.has(frame.parentFrameId) &&
        !result.has(frame.id)
      ) {
        result.add(frame.id);
        changed = true;
      }
    }
  }
  return result;
}

/** Move absolute coordinates of each descendant exactly once. */
export function moveFrameSubtree(
  board: BlueprintBoard,
  root: string,
  dx: number,
  dy: number,
): BlueprintBoard {
  const descendants = frameSubtree(board.frames, root);
  return {
    ...board,
    frames: board.frames.map((frame) =>
      descendants.has(frame.id)
        ? { ...frame, x: frame.x + dx, y: frame.y + dy }
        : frame,
    ),
    positions: Object.fromEntries(
      Object.entries(board.positions).map(([identity, position]) => [
        identity,
        position.parentFrameId && descendants.has(position.parentFrameId)
          ? { ...position, x: position.x + dx, y: position.y + dy }
          : position,
      ]),
    ),
  };
}

export function reparentMovedFrame(
  board: BlueprintBoard,
  root: string,
): BlueprintBoard {
  const frame = board.frames.find((item) => item.id === root);
  if (!frame) return board;
  const descendants = frameSubtree(board.frames, root);
  const parentFrameId = containingBoardFrame(
    board.frames.filter((item) => !descendants.has(item.id)),
    frame.x + frame.width / 2,
    frame.y + frame.height / 2,
  );
  return {
    ...board,
    frames: board.frames.map((item) =>
      item.id === root ? { ...item, parentFrameId } : item,
    ),
  };
}

/** Return the deepest containing frame; later frames win at equal depth. */
export function containingBoardFrame(
  frames: readonly BlueprintBoardFrame[],
  x: number,
  y: number,
): string | null {
  const byId = new Map(frames.map((frame) => [frame.id, frame]));
  let winner: string | null = null;
  let winnerDepth = -1;
  for (const frame of frames) {
    if (
      x < frame.x ||
      y < frame.y ||
      x > frame.x + frame.width ||
      y > frame.y + frame.height
    )
      continue;
    const seen = new Set<string>();
    let depth = 0;
    let current: BlueprintBoardFrame | undefined = frame;
    while (current) {
      if (seen.has(current.id)) {
        depth = -1;
        break;
      }
      seen.add(current.id);
      depth += 1;
      if (!current.parentFrameId) break;
      current = byId.get(current.parentFrameId);
      if (!current) depth = -1;
    }
    if (depth >= winnerDepth && depth > 0) {
      winner = frame.id;
      winnerDepth = depth;
    }
  }
  return winner;
}
