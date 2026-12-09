import type { BoardPoint } from "./unifiedBoardCore.ts";

type Segment = readonly BoardPoint[];

export function navigationWire(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  cardTop: number,
): readonly Segment[] {
  const start = { x: x1, y: y1 };
  const end = { x: x2, y: y2 };
  if (x2 > x1) {
    const bend = Math.max(45, (x2 - x1) * 0.43);
    return [[start, { x: x1 + bend, y: y1 }, { x: x2 - bend, y: y2 }, end]];
  }
  const y = cardTop - 28;
  const exit = { x: x1, y };
  const turn = { x: x2 - 24, y };
  const approach = { x: x2 - 52, y: y2 };
  return [
    [start, { x: x1 + 76, y: y1 }, { x: x1 + 76, y }, exit],
    [exit, turn],
    [turn, { x: x2 - 52, y }, approach],
    [approach, end],
  ];
}

export function dependencyWire(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  toRight: boolean,
): readonly Segment[] {
  const bend = Math.max(40, Math.abs(x2 - x1) * 0.45) * (toRight ? 1 : -1);
  return [
    [
      { x: x1, y: y1 },
      { x: x1 + bend, y: y1 },
      { x: x2 - bend, y: y2 },
      { x: x2, y: y2 },
    ],
  ];
}

export function wirePath(segments: readonly Segment[]): string {
  const xy = ({ x, y }: BoardPoint) => `${x} ${y}`;
  return (
    `M ${xy(segments[0]![0]!)} ` +
    segments
      .map(
        (segment) =>
          `${segment.length === 4 ? "C" : segment.length === 3 ? "Q" : "L"} ${segment.slice(1).map(xy).join(" ")}`,
      )
      .join(" ")
  );
}

export function sampleWire(segments: readonly Segment[]): BoardPoint[] {
  const points = [segments[0]![0]!];
  for (const segment of segments) {
    const steps = segment.length === 2 ? 1 : 8;
    for (let step = 1; step <= steps; step++) {
      const t = step / steps;
      let row = [...segment];
      while (row.length > 1)
        row = row.slice(1).map((point, i) => ({
          x: row[i]!.x * (1 - t) + point.x * t,
          y: row[i]!.y * (1 - t) + point.y * t,
        }));
      points.push(row[0]!);
    }
  }
  return points;
}
