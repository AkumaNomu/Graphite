import assert from "node:assert/strict";
import test from "node:test";
import {
  containingBoardFrame,
  collapsedAncestor,
  fitFrameToContents,
  moveFrameSubtree,
  reparentMovedFrame,
} from "./boardFrameCore.ts";

test("collapsed visibility uses the outermost collapsed ancestor", () => {
  const frames = [
    { id: "outer", name: "Outer", x: 0, y: 0, width: 200, height: 200 },
    {
      id: "inner",
      name: "Inner",
      x: 10,
      y: 10,
      width: 100,
      height: 100,
      parentFrameId: "outer",
    },
  ];
  assert.equal(
    collapsedAncestor(frames, "inner", { inner: true, outer: true })?.id,
    "outer",
  );
  assert.equal(
    collapsedAncestor(frames, "inner", { inner: true })?.id,
    "inner",
  );
  assert.equal(collapsedAncestor(frames, "inner", {}), null);
});

test("fits direct cards and nested frames with padding without moving contents", () => {
  const board = {
    version: 1,
    frames: [
      { id: "root", name: "Root", x: 0, y: 0, width: 900, height: 900 },
      {
        id: "child",
        name: "Child",
        x: 400,
        y: 200,
        width: 100,
        height: 80,
        parentFrameId: "root",
      },
    ],
    positions: { "page:a": { x: 100, y: 120, parentFrameId: "root" } },
  };
  const fitted = fitFrameToContents(board, "root", {
    "page:a": { width: 200, height: 100 },
  });
  assert.deepEqual(fitted?.frames[0], {
    id: "root",
    name: "Root",
    x: 76,
    y: 96,
    width: 448,
    height: 208,
  });
  assert.equal(fitFrameToContents(board, "root", {}), null);
  assert.deepEqual(fitted?.positions, board.positions);
});

test("moves the full frame subtree once and reparents without cycles", () => {
  const board = {
    version: 1,
    frames: [
      { id: "outer", name: "Outer", x: 0, y: 0, width: 600, height: 600 },
      { id: "root", name: "Root", x: 700, y: 10, width: 200, height: 200 },
      {
        id: "child",
        name: "Child",
        x: 720,
        y: 30,
        width: 100,
        height: 100,
        parentFrameId: "root",
      },
    ],
    positions: {
      "page:a": { x: 730, y: 40, parentFrameId: "child", extra: true },
      "page:b": { x: 50, y: 50 },
    },
  };
  const moved = moveFrameSubtree(board, "root", -600, 0);
  assert.equal(moved.frames[2]?.x, 120);
  assert.deepEqual(moved.positions["page:a"], {
    x: 130,
    y: 40,
    parentFrameId: "child",
    extra: true,
  });
  assert.equal(moved.positions["page:b"]?.x, 50);
  const nested = reparentMovedFrame(moved, "root");
  assert.equal(nested.frames[1]?.parentFrameId, "outer");
  assert.equal(nested.frames[2]?.parentFrameId, "root");
  assert.equal(board.frames[1]?.x, 700);
});

test("chooses deepest containing frame and uses draw order to break ties", () => {
  const frames = [
    { id: "parent", name: "Parent", x: 0, y: 0, width: 300, height: 300 },
    {
      id: "child",
      name: "Child",
      x: 20,
      y: 20,
      width: 120,
      height: 120,
      parentFrameId: "parent",
    },
    {
      id: "peer",
      name: "Peer",
      x: 20,
      y: 20,
      width: 120,
      height: 120,
      parentFrameId: "parent",
    },
  ];
  assert.equal(containingBoardFrame(frames, 50, 50), "peer");
  assert.equal(containingBoardFrame(frames, 250, 250), "parent");
  assert.equal(containingBoardFrame(frames, 400, 400), null);
});

test("ignores cyclic or missing parent chains", () => {
  assert.equal(
    containingBoardFrame(
      [
        {
          id: "cycle",
          name: "Cycle",
          x: 0,
          y: 0,
          width: 100,
          height: 100,
          parentFrameId: "cycle",
        },
        {
          id: "missing",
          name: "Missing",
          x: 0,
          y: 0,
          width: 100,
          height: 100,
          parentFrameId: "unknown",
        },
      ],
      50,
      50,
    ),
    null,
  );
});
