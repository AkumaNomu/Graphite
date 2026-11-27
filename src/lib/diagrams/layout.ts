import type { DiagramNode, DiagramOrientation, DiagramSpec } from "./types.ts";

export function snapValueToGrid(
  value: number,
  gridSize: number,
  enabled: boolean,
): number {
  if (!enabled || gridSize <= 1) {
    return Math.round(value);
  }
  return Math.round(value / gridSize) * gridSize;
}

/**
 * Applies a deterministic topological layered layout to `spec` according to its orientation.
 * Only called on explicit user action; never overwrites manual coordinates on load/edit.
 */
export function applyAutoLayout(
  spec: DiagramSpec,
  overrideOrientation?: DiagramOrientation,
): DiagramSpec {
  const orientation = overrideOrientation ?? spec.orientation;
  const nodes = spec.nodes;
  if (nodes.length === 0) {
    return { ...spec, orientation };
  }

  const adj = new Map<string, string[]>();
  const inDegree = new Map<string, number>();
  for (const n of nodes) {
    adj.set(n.id, []);
    inDegree.set(n.id, 0);
  }
  for (const e of spec.edges) {
    if (e.sourceId === e.targetId) continue;
    if (!adj.has(e.sourceId) || !adj.has(e.targetId)) continue;
    adj.get(e.sourceId)!.push(e.targetId);
    inDegree.set(e.targetId, (inDegree.get(e.targetId) ?? 0) + 1);
  }

  // Kahn's topological layering with cycle fallback
  const level = new Map<string, number>();
  const queue: string[] = [];
  for (const n of nodes) {
    if ((inDegree.get(n.id) ?? 0) === 0) {
      queue.push(n.id);
      level.set(n.id, 0);
    }
  }

  const visited = new Set<string>();
  let head = 0;
  while (head < queue.length) {
    const u = queue[head++]!;
    visited.add(u);
    const curLvl = level.get(u) ?? 0;
    for (const v of adj.get(u) ?? []) {
      level.set(v, Math.max(level.get(v) ?? 0, curLvl + 1));
      const rem = (inDegree.get(v) ?? 1) - 1;
      inDegree.set(v, rem);
      if (rem <= 0 && !visited.has(v)) {
        queue.push(v);
      }
    }
  }

  // Assign remaining cycle nodes deterministically
  let fallbackLvl = 0;
  for (const n of nodes) {
    if (!level.has(n.id)) {
      level.set(
        n.id,
        fallbackLvl % Math.max(1, Math.ceil(Math.sqrt(nodes.length))),
      );
      fallbackLvl += 1;
    }
  }

  const byLayer = new Map<number, DiagramNode[]>();
  let maxLayer = 0;
  for (const n of nodes) {
    const l = level.get(n.id) ?? 0;
    maxLayer = Math.max(maxLayer, l);
    const list = byLayer.get(l) ?? [];
    list.push(n);
    byLayer.set(l, list);
  }

  const colGap = 210;
  const rowGap = 115;
  const originX = 60;
  const originY = 60;

  const positioned = new Map<
    string,
    { readonly x: number; readonly y: number }
  >();

  for (let l = 0; l <= maxLayer; l += 1) {
    const row = byLayer.get(l) ?? [];
    for (let idx = 0; idx < row.length; idx += 1) {
      const n = row[idx]!;
      let x = originX;
      let y = originY;
      switch (orientation) {
        case "TD":
          x = originX + idx * colGap;
          y = originY + l * rowGap;
          break;
        case "BT":
          x = originX + idx * colGap;
          y = originY + (maxLayer - l) * rowGap;
          break;
        case "LR":
          x = originX + l * colGap;
          y = originY + idx * rowGap;
          break;
        case "RL":
          x = originX + (maxLayer - l) * colGap;
          y = originY + idx * rowGap;
          break;
      }
      positioned.set(n.id, {
        x: snapValueToGrid(x, spec.layout.gridSize, spec.layout.snapToGrid),
        y: snapValueToGrid(y, spec.layout.gridSize, spec.layout.snapToGrid),
      });
    }
  }

  return {
    ...spec,
    orientation,
    nodes: nodes.map((n) => {
      const pos = positioned.get(n.id);
      return pos ? { ...n, x: pos.x, y: pos.y } : n;
    }),
  };
}

export type AlignmentMode = "left" | "center_x" | "top" | "center_y";

export function alignNodes(
  nodes: readonly DiagramNode[],
  selectedIds: ReadonlySet<string>,
  mode: AlignmentMode,
): readonly DiagramNode[] {
  const selected = nodes.filter((n) => selectedIds.has(n.id));
  if (selected.length < 2) return nodes;

  const minX = Math.min(...selected.map((n) => n.x));
  const minY = Math.min(...selected.map((n) => n.y));
  const avgCenterX =
    selected.reduce((acc, n) => acc + n.x + n.width / 2, 0) / selected.length;
  const avgCenterY =
    selected.reduce((acc, n) => acc + n.y + n.height / 2, 0) / selected.length;

  return nodes.map((n) => {
    if (!selectedIds.has(n.id)) return n;
    switch (mode) {
      case "left":
        return { ...n, x: Math.round(minX) };
      case "center_x":
        return { ...n, x: Math.round(avgCenterX - n.width / 2) };
      case "top":
        return { ...n, y: Math.round(minY) };
      case "center_y":
        return { ...n, y: Math.round(avgCenterY - n.height / 2) };
    }
  });
}

export function distributeNodes(
  nodes: readonly DiagramNode[],
  selectedIds: ReadonlySet<string>,
  axis: "horizontal" | "vertical",
): readonly DiagramNode[] {
  const selected = nodes.filter((n) => selectedIds.has(n.id));
  if (selected.length < 3) return nodes;

  const sorted = [...selected].sort((a, b) =>
    axis === "horizontal" ? a.x - b.x : a.y - b.y,
  );
  const first = sorted[0]!;
  const last = sorted[sorted.length - 1]!;
  const start = axis === "horizontal" ? first.x : first.y;
  const end = axis === "horizontal" ? last.x : last.y;
  const step = (end - start) / (sorted.length - 1);

  const overrides = new Map<string, number>();
  for (let i = 0; i < sorted.length; i += 1) {
    overrides.set(sorted[i]!.id, Math.round(start + i * step));
  }

  return nodes.map((n) => {
    const val = overrides.get(n.id);
    if (val === undefined) return n;
    return axis === "horizontal" ? { ...n, x: val } : { ...n, y: val };
  });
}

export function computeDiagramBounds(spec: DiagramSpec): {
  readonly minX: number;
  readonly minY: number;
  readonly maxX: number;
  readonly maxY: number;
  readonly width: number;
  readonly height: number;
} {
  if (spec.nodes.length === 0 && spec.groups.length === 0) {
    return { minX: 0, minY: 0, maxX: 640, maxY: 420, width: 640, height: 420 };
  }
  const xs = [...spec.nodes.map((n) => n.x), ...spec.groups.map((g) => g.x)];
  const ys = [...spec.nodes.map((n) => n.y), ...spec.groups.map((g) => g.y)];
  const xEnds = [
    ...spec.nodes.map((n) => n.x + n.width),
    ...spec.groups.map((g) => g.x + g.width),
  ];
  const yEnds = [
    ...spec.nodes.map((n) => n.y + n.height),
    ...spec.groups.map((g) => g.y + g.height),
  ];
  const minX = Math.min(...xs) - 32;
  const minY = Math.min(...ys) - 32;
  const maxX = Math.max(...xEnds) + 32;
  const maxY = Math.max(...yEnds) + 32;
  return {
    minX,
    minY,
    maxX,
    maxY,
    width: Math.max(200, maxX - minX),
    height: Math.max(160, maxY - minY),
  };
}
