import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import {
  arrangeBoardItems,
  extractionPlacement,
  projectSupplementaryCards,
  translateBoardSelection,
} from "./unifiedBoardCore.ts";

test("places extraction beside its source and respects occupied cards and frame bounds", () => {
  const source = {
    identity: "page:home",
    x: 20,
    y: 20,
    width: 288,
    height: 144,
  };
  const frame = {
    id: "frame",
    name: "Frame",
    x: 0,
    y: 0,
    width: 1000,
    height: 300,
  };
  assert.deepEqual(extractionPlacement(source, [source], [frame], "frame"), {
    x: 332,
    y: 20,
    parentFrameId: "frame",
  });
  assert.deepEqual(
    extractionPlacement(
      source,
      [
        source,
        { identity: "occupied", x: 332, y: 20, width: 288, height: 144 },
      ],
      [frame],
      "frame",
    ),
    { x: 644, y: 20, parentFrameId: "frame" },
  );
  assert.deepEqual(
    extractionPlacement(
      source,
      [
        source,
        { identity: "occupied", x: 332, y: 20, width: 600, height: 144 },
      ],
      [frame],
      "frame",
    ),
    { x: 1024, y: 20, parentFrameId: null },
  );
});

test("translates every selected card from its original position", () => {
  const positions = { a: { x: 10, y: 30 }, b: { x: -5, y: 9 } };
  assert.deepEqual(translateBoardSelection(positions, 20, -3), {
    a: { x: 30, y: 27 },
    b: { x: 15, y: 6 },
  });
  assert.deepEqual(positions.a, { x: 10, y: 30 });
});

test("arranges mixed sizes in stable top-left order with 24px gaps", () => {
  assert.deepEqual(
    arrangeBoardItems([
      { identity: "c", x: 80, y: 200, width: 288, height: 100 },
      { identity: "b", x: 80, y: 20, width: 336, height: 180 },
      { identity: "a", x: 80, y: 20, width: 288, height: 150 },
    ]),
    {
      a: { x: 80, y: 20 },
      b: { x: 440, y: 20 },
      c: { x: 80, y: 224 },
    },
  );
  assert.deepEqual(arrangeBoardItems([]), {});
});

function resource(identity: string): BlueprintResource {
  const [kind, id] = identity.split(":") as [string, string];
  return {
    identity,
    kind,
    id,
    name: id,
    relativePath: `${id}.json`,
    value: {},
    fingerprint: "",
    stale: false,
    references: [],
  };
}

test("places additional resources beyond pages and frames without moving remembered cards", () => {
  const pages = [{ x: 0, y: 0, height: 160 }];
  const frames = [
    { id: "f", name: "Frame", x: 400, y: 0, width: 300, height: 200 },
  ];
  const first = projectSupplementaryCards(
    [resource("component:z"), resource("asset:a")],
    pages,
    frames,
    {},
    {},
  );
  assert.ok(first.cards.every((item) => item.x >= 796));
  const next = projectSupplementaryCards(
    [resource("component:z"), resource("asset:a"), resource("component:a")],
    pages,
    frames,
    {},
    first.remembered,
  );
  assert.deepEqual(
    next.cards.find((item) => item.resource.identity === "component:z"),
    first.cards.find((item) => item.resource.identity === "component:z"),
  );
  assert.notDeepEqual(
    next.remembered["component:a"],
    next.remembered["component:z"],
  );
});

test("respects explicit placements and uses distinct sizes for components vs collections", () => {
  const projected = projectSupplementaryCards(
    [resource("design-system:main"), resource("component:navbar")],
    [],
    [],
    {
      "design-system:main": { x: 30, y: 40 },
      "component:navbar": { x: 400, y: 40 },
    },
    {},
  );
  const componentCard = projected.cards.find(
    (card) => card.resource.identity === "component:navbar",
  );
  const collectionCard = projected.cards.find(
    (card) => card.resource.identity === "design-system:main",
  );
  assert.equal(collectionCard?.x, 30);
  assert.equal(collectionCard?.width, 336);
  assert.equal(collectionCard?.height, 144);
  assert.equal(componentCard?.width, 236);
  assert.equal(componentCard?.height, 76);
});
