import type {
  BlueprintBoard,
  BlueprintBoardFrame,
  BlueprintResource,
} from "../ipc/vault.ts";
import { resourceDataDependencies } from "./behaviorCore.ts";
import { dependencyWire, navigationWire, sampleWire } from "./boardWireCore.ts";
import { PAGE_FLOW_WIDTH } from "./pageFlowCore.ts";
import type {
  BoardArrangementItem,
  BoardPoint,
  SupplementaryBoardCard,
} from "./unifiedBoardCore.ts";
import type { projectPageFlow } from "./pageFlowCore.ts";

export interface ArrangeCard extends BoardArrangementItem {
  readonly kind: string;
  readonly overlay?: boolean;
}

export interface ArrangeWire {
  readonly source: string;
  readonly target: string;
  readonly kind: "navigate" | "open" | "dependency";
  readonly sourceY: number;
  readonly conditional?: boolean;
  readonly drawn?: boolean;
}

export function projectArrangementInputs(
  flow: ReturnType<typeof projectPageFlow>,
  supplementary: readonly SupplementaryBoardCard[],
  resources: readonly BlueprintResource[],
): { cards: ArrangeCard[]; wires: ArrangeWire[] } {
  const cards = [
    ...flow.nodes.map(({ page, x, y, height }) => ({
      identity: page.identity,
      kind: page.kind,
      overlay: page.value.presentation === "overlay",
      x,
      y,
      width: PAGE_FLOW_WIDTH,
      height,
    })),
    ...supplementary.map(({ resource, x, y, width, height }) => ({
      identity: resource.identity,
      kind: resource.kind,
      x,
      y,
      width,
      height,
    })),
  ];
  const byId = new Map(cards.map((card) => [card.identity, card]));
  const wires: ArrangeWire[] = flow.edges.map((edge) => ({
    source: edge.source,
    target: edge.target,
    kind: edge.kind,
    conditional: edge.conditional,
    sourceY: edge.y1 - byId.get(edge.source)!.y,
  }));
  const seen = new Set<string>();
  const dependency = (
    source: string,
    target: string,
    sourceY: number,
    drawn: boolean,
  ) => {
    const key = JSON.stringify([source, target, sourceY]);
    if (seen.has(key)) return;
    seen.add(key);
    wires.push({ source, target, sourceY, kind: "dependency", drawn });
  };
  const visualDependencies = new Set([
    "component",
    "asset",
    "tokenCollection",
    "theme",
  ]);
  for (const resource of resources) {
    for (const ref of resource.references) {
      const target = byId.get(ref);
      if (!target || target.identity === resource.identity) continue;
      if (resource.kind === "page" && target.kind !== "page")
        dependency(
          resource.identity,
          ref,
          37,
          visualDependencies.has(target.kind),
        );
      else if (resource.kind !== "page" && target.kind === "page")
        dependency(
          ref,
          resource.identity,
          37,
          visualDependencies.has(resource.kind),
        );
      else if (resource.kind !== "page")
        dependency(resource.identity, ref, 37, false);
    }
    if (resource.kind === "page")
      for (const dep of resourceDataDependencies(resource, resources))
        if (byId.has(dep.targetIdentity))
          dependency(resource.identity, dep.targetIdentity, 52, true);
  }
  return { cards, wires };
}

type Item = ArrangeCard & { frame?: BlueprintBoardFrame };
const ROW_GAP = 68;
const FRAME_PADDING = 32;

function ordered(a: Item, b: Item): number {
  return a.y - b.y || a.x - b.x || a.identity.localeCompare(b.identity);
}

function middle(values: number[]): number {
  values.sort((a, b) => a - b);
  return (
    (values[Math.floor((values.length - 1) / 2)]! +
      values[Math.floor(values.length / 2)]!) /
    2
  );
}

function placeLevel(
  items: readonly Item[],
  wires: readonly ArrangeWire[],
  entry: string | undefined,
  sweeps: number,
  swapNeighbors: boolean,
  columnGap: number,
): Map<string, BoardPoint> {
  const byId = new Map(items.map((item) => [item.identity, item]));
  const outgoing = new Map<string, Set<string>>();
  const incoming = new Map<string, Set<string>>();
  const incident = new Map<string, ArrangeWire[]>();
  const main = (item: Item) =>
    item.identity === entry ||
    (item.kind === "page" && !item.overlay) ||
    (!!item.frame && item.kind === "page-frame");
  for (const wire of wires) {
    if (wire.source === wire.target) continue;
    for (const id of [wire.source, wire.target]) {
      if (!incident.has(id)) incident.set(id, []);
      incident.get(id)!.push(wire);
    }
    if (
      wire.kind !== "navigate" ||
      !main(byId.get(wire.source)!) ||
      !main(byId.get(wire.target)!)
    )
      continue;
    if (!outgoing.has(wire.source)) outgoing.set(wire.source, new Set());
    if (!incoming.has(wire.target)) incoming.set(wire.target, new Set());
    outgoing.get(wire.source)!.add(wire.target);
    incoming.get(wire.target)!.add(wire.source);
  }

  const rootOrder = items
    .filter(
      (item) =>
        main(item) &&
        (item.identity === entry ||
          incoming.has(item.identity) ||
          outgoing.has(item.identity)),
    )
    .sort(
      (a, b) =>
        Number(b.identity === entry) - Number(a.identity === entry) ||
        Number(incoming.has(a.identity)) - Number(incoming.has(b.identity)) ||
        ordered(a, b),
    );
  const remaining = new Set(rootOrder.map((item) => item.identity));
  const bands: Item[][][] = [];
  const columnById = new Map<string, number>();
  for (const root of rootOrder) {
    if (!remaining.delete(root.identity)) continue;
    const queue = [root.identity];
    const band: Item[][] = [];
    columnById.set(root.identity, 0);
    const add = (id: string, col: number) => {
      if (!remaining.delete(id)) return;
      columnById.set(id, col);
      queue.push(id);
    };
    let forwardIndex = 0;
    // Follow directed navigation before attaching upstream branches. A return
    // wire cannot cause an earlier rank for a page reachable from the entry.
    for (let reverseIndex = 0; reverseIndex < queue.length; reverseIndex++) {
      while (forwardIndex < queue.length) {
        const id = queue[forwardIndex++]!;
        const col = columnById.get(id)!;
        (band[col] ??= []).push(byId.get(id)!);
        for (const neighbor of outgoing.get(id) ?? []) add(neighbor, col + 1);
      }
      const id = queue[reverseIndex]!;
      const col = columnById.get(id)!;
      for (const neighbor of incoming.get(id) ?? [])
        add(neighbor, Math.max(root.identity === entry ? 1 : 0, col - 1));
    }
    for (const col of band) col.sort(ordered);
    bands.push(band);
  }

  const positions = new Map<string, BoardPoint>();
  let bandTop = 0;
  const stack = (column: readonly Item[], x: number, top: number) => {
    let y = top;
    for (const item of column) {
      positions.set(item.identity, { x, y });
      y += item.height + ROW_GAP;
    }
    return y;
  };
  const bandById = new Map<string, number>();
  bands.forEach((band, index) => {
    for (const column of band)
      for (const item of column) bandById.set(item.identity, index);
  });
  const support = new Map<number, Item[]>();
  const shared: Item[] = [];
  for (const item of items
    .filter((item) => !bandById.has(item.identity))
    .sort(ordered)) {
    const callers = new Set(
      (incident.get(item.identity) ?? []).flatMap((wire) => {
        const index = bandById.get(
          wire.source === item.identity ? wire.target : wire.source,
        );
        return index === undefined ? [] : [index];
      }),
    );
    if (callers.size === 1) {
      const index = [...callers][0]!;
      if (!support.has(index)) support.set(index, []);
      support.get(index)!.push(item);
    } else shared.push(item);
  }
  for (const [index, band] of bands.entries()) {
    const attached = support.get(index) ?? [];
    const under: Item[][] = band.map(() => []);
    for (const item of attached) {
      const callers = new Set(
        (incident.get(item.identity) ?? []).map((wire) =>
          wire.source === item.identity ? wire.target : wire.source,
        ),
      );
      const columns = [...callers].flatMap((id) => {
        const col = columnById.get(id);
        return col === undefined ? [] : [col];
      });
      const col =
        Math.round(middle(columns)) +
        Number(item.overlay === true && columns.length === 1);
      while (under.length <= col) under.push([]);
      under[col]!.push(item);
    }
    let nextX = 0;
    const lefts = under.map((row, col) => {
      const left = nextX;
      nextX +=
        Math.max(...[...(band[col] ?? []), ...row].map((item) => item.width)) +
        columnGap;
      return left;
    });
    band.forEach((column, col) => stack(column, lefts[col]!, bandTop));
    for (let pass = 0; pass < sweeps; pass++) {
      const cols = band.map((_, col) => col);
      const forward = pass % 2 === 0;
      if (!forward) cols.reverse();
      for (const col of cols) {
        const column = band[col]!;
        const adjacent = swapNeighbors && pass === sweeps - 1;
        const preferences = new Map(
          column.map((item) => {
            const values = (incident.get(item.identity) ?? []).flatMap(
              (wire) => {
                if (wire.kind !== "navigate") return [];
                const source = wire.source === item.identity;
                const other = source ? wire.target : wire.source;
                const otherCol = columnById.get(other);
                if (
                  bandById.get(other) !== index ||
                  otherCol === undefined ||
                  otherCol === col ||
                  (!adjacent && (forward ? otherCol > col : otherCol < col))
                )
                  return [];
                return [
                  positions.get(other)!.y +
                    (source ? 37 - wire.sourceY : wire.sourceY - 37),
                ];
              },
            );
            return [
              item.identity,
              values.length ? middle(values) : positions.get(item.identity)!.y,
            ];
          }),
        );
        const compare = (a: Item, b: Item) =>
          Number(b.identity === entry) - Number(a.identity === entry) ||
          preferences.get(a.identity)! - preferences.get(b.identity)! ||
          ordered(a, b);
        if (adjacent) {
          for (let i = 1; i < column.length; i++) {
            if (compare(column[i - 1]!, column[i]!) <= 0) continue;
            [column[i - 1], column[i]] = [column[i]!, column[i - 1]!];
          }
        } else column.sort(compare);
        stack(column, lefts[col]!, bandTop);
      }
    }
    bandTop =
      Math.max(
        ...under.map((row, col) => {
          const last = band[col]?.at(-1);
          return stack(
            row,
            lefts[col]!,
            last
              ? positions.get(last.identity)!.y + last.height + ROW_GAP
              : bandTop,
          );
        }),
      ) + ROW_GAP;
  }

  const targetWidth = Math.max(
    680,
    Math.sqrt(
      shared.reduce(
        (area, item) => area + (item.width + ROW_GAP) * (item.height + ROW_GAP),
        0,
      ),
    ) * 1.45,
  );
  const affinity = new Map(
    shared.map((item) => {
      const neighbors = (incident.get(item.identity) ?? []).flatMap((wire) => {
        const point = positions.get(
          item.identity === wire.source ? wire.target : wire.source,
        );
        return point ? [point.x] : [];
      });
      return [item.identity, neighbors.length ? middle(neighbors) : Infinity];
    }),
  );
  shared.sort(
    (a, b) =>
      affinity.get(a.identity)! - affinity.get(b.identity)! ||
      a.kind.localeCompare(b.kind) ||
      ordered(a, b),
  );
  let x = 0;
  let rowHeight = 0;
  for (const item of shared) {
    if (x > 0 && x + item.width > targetWidth) {
      x = 0;
      bandTop += rowHeight + ROW_GAP;
      rowHeight = 0;
    }
    positions.set(item.identity, { x, y: bandTop });
    x += item.width + ROW_GAP;
    rowHeight = Math.max(rowHeight, item.height);
  }
  return positions;
}

type Segment = readonly [BoardPoint, BoardPoint];

function intersects([a, b]: Segment, [c, d]: Segment): boolean {
  const cross = (p: BoardPoint, q: BoardPoint, r: BoardPoint) =>
    (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  if (
    Math.max(a.x, b.x) < Math.min(c.x, d.x) ||
    Math.max(c.x, d.x) < Math.min(a.x, b.x) ||
    Math.max(a.y, b.y) < Math.min(c.y, d.y) ||
    Math.max(c.y, d.y) < Math.min(a.y, b.y)
  )
    return false;
  const cSide = cross(a, b, c);
  const dSide = cross(a, b, d);
  const aSide = cross(c, d, a);
  const bSide = cross(c, d, b);
  return (
    cSide * dSide <= 0 &&
    aSide * bSide <= 0 &&
    (cSide !== 0 ||
      dSide !== 0 ||
      aSide !== 0 ||
      bSide !== 0 ||
      Math.min(Math.max(a.x, b.x), Math.max(c.x, d.x)) >
        Math.max(Math.min(a.x, b.x), Math.min(c.x, d.x)) ||
      Math.min(Math.max(a.y, b.y), Math.max(c.y, d.y)) >
        Math.max(Math.min(a.y, b.y), Math.min(c.y, d.y)))
  );
}

function hitsCard([a, b]: Segment, card: ArrangeCard): boolean {
  const left = card.x + 2,
    right = card.x + card.width - 2;
  const top = card.y + 2,
    bottom = card.y + card.height - 2;
  if (
    Math.max(a.x, b.x) < left ||
    Math.min(a.x, b.x) > right ||
    Math.max(a.y, b.y) < top ||
    Math.min(a.y, b.y) > bottom
  )
    return false;
  const corners = [
    { x: left, y: top },
    { x: right, y: top },
    { x: right, y: bottom },
    { x: left, y: bottom },
  ];
  const inside = (p: BoardPoint) =>
    p.x > left && p.x < right && p.y > top && p.y < bottom;
  return (
    inside(a) ||
    inside(b) ||
    corners.some((point, i) =>
      intersects([a, b], [point, corners[(i + 1) % 4]!]),
    )
  );
}

export function measureArrangeWires(
  cards: readonly ArrangeCard[],
  wires: readonly ArrangeWire[],
) {
  const byId = new Map(cards.map((item) => [item.identity, item]));
  // Bound geometry work on dense boards. Prefer primary page links in the sample.
  const routes = wires
    .filter(
      (wire) =>
        wire.drawn !== false && byId.has(wire.source) && byId.has(wire.target),
    )
    .sort(
      (a, b) =>
        Number(a.kind === "dependency") - Number(b.kind === "dependency") ||
        Number(!!a.conditional) - Number(!!b.conditional) ||
        a.source.localeCompare(b.source) ||
        a.target.localeCompare(b.target) ||
        a.sourceY - b.sourceY,
    )
    .slice(0, 144)
    .map((wire) => {
      const a = byId.get(wire.source)!,
        b = byId.get(wire.target)!;
      const right = a.x + a.width / 2 <= b.x + b.width / 2;
      const points = sampleWire(
        wire.kind === "dependency"
          ? dependencyWire(
              right ? a.x + a.width : a.x,
              a.y + wire.sourceY,
              right ? b.x : b.x + b.width,
              b.y + b.height / 2,
              right,
            )
          : navigationWire(
              a.x + PAGE_FLOW_WIDTH - 1,
              a.y + wire.sourceY,
              b.x - 6,
              b.y + 37,
              a.y,
            ),
      );
      return {
        ...wire,
        left: Math.min(...points.map((point) => point.x)),
        top: Math.min(...points.map((point) => point.y)),
        right: Math.max(...points.map((point) => point.x)),
        bottom: Math.max(...points.map((point) => point.y)),
        segments: points
          .slice(1)
          .map((point, i): Segment => [points[i]!, point]),
      };
    });
  let obstructions = 0,
    crossings = 0,
    length = 0;
  for (const [index, wire] of routes.entries()) {
    const weight = wire.kind === "dependency" ? 1 : wire.conditional ? 2 : 4;
    for (const segment of wire.segments)
      length +=
        weight *
        Math.hypot(segment[0].x - segment[1].x, segment[0].y - segment[1].y);
    for (const card of cards)
      if (
        card.identity !== wire.source &&
        card.identity !== wire.target &&
        card.x < wire.right &&
        card.x + card.width > wire.left &&
        card.y < wire.bottom &&
        card.y + card.height > wire.top &&
        wire.segments.some((segment) => hitsCard(segment, card))
      )
        obstructions += weight;
    for (let i = 0; i < index; i++) {
      const other = routes[i]!;
      if (
        wire.right < other.left ||
        wire.left > other.right ||
        wire.bottom < other.top ||
        wire.top > other.bottom
      )
        continue;
      const sharedEndpoint =
        wire.source === other.source ||
        wire.source === other.target ||
        wire.target === other.source ||
        wire.target === other.target;
      if (
        wire.segments.some((segment, first) =>
          other.segments.some(
            (candidate, second) =>
              // Connecting at a shared port is expected. Still count later conflicts.
              (!sharedEndpoint ||
                ((first > 0 || second > 0) &&
                  (first < wire.segments.length - 1 ||
                    second < other.segments.length - 1))) &&
              intersects(segment, candidate),
          ),
        )
      )
        crossings +=
          weight *
          (other.kind === "dependency" ? 1 : other.conditional ? 2 : 4);
    }
  }
  return { obstructions, crossings, length, scoredWires: routes.length };
}

export function arrangeAtlasBoard(
  board: BlueprintBoard,
  cards: readonly ArrangeCard[],
  wires: readonly ArrangeWire[],
  entry: string | undefined,
  viewportRatio: number,
): BlueprintBoard | null {
  const frames = new Map(board.frames.map((frame) => [frame.id, frame]));
  const groups = new Map<string | null, Item[]>([[null, []]]);
  for (const id of frames.keys()) groups.set(id, []);
  for (const card of cards)
    groups
      .get(board.positions[card.identity]?.parentFrameId ?? null)
      ?.push(card);
  for (const frame of frames.values())
    groups.get(frame.parentFrameId ?? null)!.push({
      ...frame,
      identity: "\0frame:" + frame.id,
      kind: "frame",
      frame,
    });

  const representatives = new Map<string, Map<string | null, string>>();
  const containsPages = new Set<string>();
  const cardIds = new Set(cards.map((card) => card.identity));
  const unknownFrames = new Set(
    Object.entries(board.positions).flatMap(([id, point]) =>
      !cardIds.has(id) && point.parentFrameId ? [point.parentFrameId] : [],
    ),
  );
  for (const card of cards) {
    const path = new Map<string | null, string>();
    let id = card.identity;
    let parent = board.positions[id]?.parentFrameId ?? null;
    while (parent && !path.has(parent)) {
      path.set(parent, id);
      if (card.kind === "page" && !card.overlay) containsPages.add(parent);
      id = "\0frame:" + parent;
      parent = frames.get(parent)?.parentFrameId ?? null;
    }
    path.set(null, id);
    representatives.set(card.identity, path);
  }
  const scopedWires = new Map<string | null, ArrangeWire[]>();
  for (const wire of [...wires].sort(
    (a, b) =>
      a.source.localeCompare(b.source) ||
      a.target.localeCompare(b.target) ||
      a.sourceY - b.sourceY ||
      a.kind.localeCompare(b.kind),
  )) {
    const source = representatives.get(wire.source),
      target = representatives.get(wire.target);
    if (!source || !target) continue;
    for (const [group, id] of source) {
      const dest = target.get(group);
      if (!dest || dest === id) continue;
      if (!scopedWires.has(group)) scopedWires.set(group, []);
      scopedWires.get(group)!.push({
        ...wire,
        source: id,
        target: dest,
        sourceY: id === wire.source ? wire.sourceY : 37,
      });
      break;
    }
  }

  let best: { board: BlueprintBoard; score: number[] } | undefined;
  for (const { sweeps, swapNeighbors, columnGap } of [
    { sweeps: 0, swapNeighbors: false, columnGap: 148 },
    { sweeps: 1, swapNeighbors: false, columnGap: 148 },
    { sweeps: 2, swapNeighbors: false, columnGap: 148 },
    { sweeps: 3, swapNeighbors: true, columnGap: 148 },
    { sweeps: 5, swapNeighbors: true, columnGap: 148 },
    { sweeps: 3, swapNeighbors: true, columnGap: 216 },
    { sweeps: 3, swapNeighbors: true, columnGap: 116 },
  ]) {
    const positions = { ...board.positions };
    const arranged = new Map<string, BlueprintBoardFrame>();
    const offsets = new Map<string | null, Map<string, BoardPoint>>();
    const pack = (group: string | null): { width: number; height: number } => {
      const items = groups.get(group)!.map((item) => {
        if (!item.frame) return item;
        const size = pack(item.frame.id);
        return {
          ...item,
          ...size,
          kind: containsPages.has(item.frame.id) ? "page-frame" : item.kind,
        };
      });
      const local = placeLevel(
        items,
        scopedWires.get(group) ?? [],
        entry ? representatives.get(entry)?.get(group) : undefined,
        sweeps,
        swapNeighbors,
        columnGap,
      );
      offsets.set(group, local);
      const frame = group === null ? undefined : frames.get(group);
      const contained = items.length > 0 && !unknownFrames.has(group ?? "");
      let width = contained ? 0 : (frame?.width ?? 0);
      let height = contained ? 0 : (frame?.height ?? 0);
      for (const item of items) {
        const point = local.get(item.identity)!;
        width = Math.max(width, point.x + item.width + FRAME_PADDING * 2);
        height = Math.max(
          height,
          point.y + item.height + FRAME_PADDING * 2 + 24,
        );
        if (item.frame)
          arranged.set(item.frame.id, {
            ...item.frame,
            width: item.width,
            height: item.height,
          });
      }
      return { width, height };
    };
    const bounds = pack(null);
    const place = (group: string | null, origin: BoardPoint): void => {
      for (const item of groups.get(group)!) {
        const local = offsets.get(group)!.get(item.identity)!;
        const point = { x: origin.x + local.x, y: origin.y + local.y };
        if (item.frame) {
          const frame = arranged.get(item.frame.id)!;
          arranged.set(frame.id, { ...frame, ...point });
          place(frame.id, {
            x: point.x + FRAME_PADDING,
            y: point.y + FRAME_PADDING + 24,
          });
        } else
          positions[item.identity] = { ...positions[item.identity], ...point };
      }
    };
    place(null, { x: 54, y: 112 });
    // Match the board coordinate limit before offering a preview.
    if (bounds.width + 54 > 100_000 || bounds.height + 112 > 100_000) continue;
    const metrics = measureArrangeWires(
      cards.map((card) => ({ ...card, ...positions[card.identity] })),
      wires,
    );
    const score = [
      metrics.obstructions,
      metrics.crossings,
      Math.max(bounds.width / Math.max(0.5, viewportRatio), bounds.height) +
        metrics.length / 120,
    ];
    if (
      !best ||
      score.some(
        (value, i) =>
          value < best!.score[i]! &&
          score.slice(0, i).every((prev, j) => prev === best!.score[j]),
      )
    ) {
      best = {
        score,
        board: {
          ...board,
          positions,
          frames: board.frames.map((frame) => arranged.get(frame.id)!),
        },
      };
    }
  }
  return best?.board ?? null;
}
