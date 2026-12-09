import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import type { BlueprintBoard, BlueprintResource } from "../ipc/vault.ts";
import {
  arrangeAtlasBoard,
  measureArrangeWires,
  projectArrangementInputs,
  type ArrangeCard,
  type ArrangeWire,
} from "./boardArrangeCore.ts";
import { indexVaultFiles } from "./contract.ts";
import { projectPageFlow } from "./pageFlowCore.ts";
import { projectSupplementaryCards } from "./unifiedBoardCore.ts";

const emptyBoard: BlueprintBoard = { version: 1, positions: {}, frames: [] };
const page = (id: string, x: number, y: number, height = 200): ArrangeCard => ({
  identity: "page:" + id,
  kind: "page",
  x,
  y,
  width: 288,
  height,
});
const link = (source: string, target: string, sourceY = 84): ArrangeWire => ({
  source: "page:" + source,
  target: "page:" + target,
  kind: "navigate",
  sourceY,
});

function moved(cards: readonly ArrangeCard[], board: BlueprintBoard) {
  return cards.map((card) => ({ ...card, ...board.positions[card.identity] }));
}

function assertClear(cards: readonly ArrangeCard[]) {
  for (const [i, a] of cards.entries())
    for (const b of cards.slice(i + 1))
      assert.ok(
        a.x + a.width <= b.x ||
          b.x + b.width <= a.x ||
          a.y + a.height <= b.y ||
          b.y + b.height <= a.y,
        a.identity + " overlaps " + b.identity,
      );
}

test("reorders branch targets to avoid crossing wires from real row ports", () => {
  const cards = [
    page("home", 0, 0),
    page("first", 500, 300),
    page("second", 500, 0),
  ];
  const wires = [link("home", "first", 84), link("home", "second", 148)];
  const next = arrangeAtlasBoard(emptyBoard, cards, wires, "page:home", 1.6);
  assert.ok(next);
  assert.ok(next.positions["page:first"]!.y < next.positions["page:second"]!.y);
  assert.ok(
    measureArrangeWires(moved(cards, next), wires).crossings <
      measureArrangeWires(cards, wires).crossings,
  );
  assert.deepEqual(
    arrangeAtlasBoard(
      emptyBoard,
      [...cards].reverse(),
      [...wires].reverse(),
      "page:home",
      1.6,
    ),
    next,
  );
  assertClear(moved(cards, next));
});

test("ranks reachable pages ahead of return and upstream links and keeps overlays nearby", () => {
  const cards = [
    page("home", 0, 0),
    page("step", 0, 250),
    page("done", 0, 500),
    page("upstream", 0, 750),
    { ...page("modal", 0, 1000), overlay: true },
  ];
  const next = arrangeAtlasBoard(
    emptyBoard,
    cards,
    [
      link("upstream", "step"),
      link("home", "step"),
      link("step", "done"),
      link("done", "home"),
      { ...link("step", "modal"), kind: "open" },
    ],
    "page:home",
    1.6,
  );
  assert.ok(next);
  const positions = next.positions;
  assert.ok(positions["page:home"]!.x < positions["page:step"]!.x);
  assert.ok(positions["page:step"]!.x < positions["page:done"]!.x);
  assert.equal(positions["page:modal"]!.x, positions["page:done"]!.x);
  assertClear(moved(cards, next));
});

test("packs nested frames and preserves membership, unresolved positions, and extensions", () => {
  const board: BlueprintBoard = {
    ...emptyBoard,
    extension: true,
    positions: {
      "page:home": { x: 40, y: 40, parentFrameId: "inner", extension: 42 },
      "page:lost": { x: 33, y: 99, parentFrameId: "outer" },
    },
    frames: [
      { id: "outer", name: "Outer", x: 0, y: 0, width: 100, height: 100 },
      {
        id: "inner",
        name: "Inner",
        x: 40,
        y: 40,
        width: 50,
        height: 50,
        parentFrameId: "outer",
        custom: true,
      },
    ],
  };
  const cards = [page("home", 40, 40, 400), page("other", 0, 0)];
  const next = arrangeAtlasBoard(
    board,
    cards,
    [link("home", "other")],
    "page:home",
    1.6,
  );
  assert.ok(next);
  const [outer, inner] = next.frames;
  const [home, other] = moved(cards, next);
  assert.ok(home && other && outer && inner);
  assert.ok(
    home.x >= inner.x &&
      home.y >= inner.y &&
      home.y + home.height <= inner.y + inner.height,
  );
  assert.ok(
    inner.x >= outer.x && inner.x + inner.width <= outer.x + outer.width,
  );
  assert.ok(other.x >= outer.x + outer.width);
  assert.equal(inner.parentFrameId, "outer");
  assert.equal(inner.custom, true);
  assert.equal(next.positions["page:home"]?.parentFrameId, "inner");
  assert.equal(next.positions["page:home"]?.extension, 42);
  assert.deepEqual(next.positions["page:lost"], board.positions["page:lost"]);
  assert.equal(next.extension, true);
});

for (const name of ["blueprint-vault", "polebook"]) {
  test(`arranges the ${name} sample without card overlap`, (t) => {
    const root = join("examples", name);
    const files = new Map<string, unknown>();
    function read(directory: string, prefix: string): void {
      for (const entry of readdirSync(directory, { withFileTypes: true })) {
        if (entry.name.startsWith(".") || entry.name === "schemas") continue;
        const path = join(directory, entry.name);
        const relative = prefix + entry.name;
        if (entry.isDirectory()) read(path, relative + "/");
        else if (entry.name.endsWith(".json"))
          files.set(relative, JSON.parse(readFileSync(path, "utf8")));
      }
    }
    read(root, "");
    const index = indexVaultFiles(files);
    const entry = (files.get("graphite.json") as { entry?: string }).entry;
    const board =
      (files.get("board.json") as BlueprintBoard | undefined) ?? emptyBoard;
    const resources: BlueprintResource[] = [...index.resources.values()].map(
      ({ identity, resource, location }) => ({
        identity,
        kind: resource.kind,
        id: resource.id,
        name: resource.name,
        relativePath: location.relativePath,
        value: resource,
        references: index.references.get(identity) ?? [],
        fingerprint: "sample",
        stale: false,
      }),
    );
    const flow = projectPageFlow(resources, entry, board.positions);
    const supplementary = projectSupplementaryCards(
      resources,
      flow.nodes,
      board.frames,
      board.positions,
      {},
    ).cards;
    const { cards, wires } = projectArrangementInputs(
      flow,
      supplementary,
      resources,
    );
    assert.ok(
      cards.length > 10 && wires.some(({ kind }) => kind === "navigate"),
    );
    const next = arrangeAtlasBoard(board, cards, wires, entry, 1.6);
    assert.ok(next);
    const arranged = moved(cards, next);
    assertClear(arranged);
    const before = measureArrangeWires(cards, wires);
    const after = measureArrangeWires(arranged, wires);
    t.diagnostic(
      `weighted card obstructions ${before.obstructions} to ${after.obstructions}, weighted wire crossings ${before.crossings} to ${after.crossings} (${after.scoredWires} wires)`,
    );
  });
}
