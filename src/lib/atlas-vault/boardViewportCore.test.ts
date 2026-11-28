import assert from "node:assert/strict";
import test from "node:test";
import {
  applyWheelGesture,
  panBoardBy,
  resolvePanArrowDelta,
  stepZoomLevel,
  zoomBoardAt,
} from "./boardViewportCore.ts";

test("zoom preserves the board point under the screen anchor", () => {
  const before = { zoom: 0.5, panX: 20, panY: -10 };
  const anchor = { x: 200, y: 120 };
  const after = zoomBoardAt(before, 1, anchor);
  assert.equal(
    (anchor.x - before.panX) / before.zoom,
    (anchor.x - after.panX) / after.zoom,
  );
  assert.equal(
    (anchor.y - before.panY) / before.zoom,
    (anchor.y - after.panY) / after.zoom,
  );
  assert.equal(zoomBoardAt(before, 10, anchor).zoom, 1.6);
});

test("stepZoomLevel avoids floating-point drift and clamps bounds", () => {
  assert.equal(stepZoomLevel(1.1, "in"), 1.2);
  assert.equal(stepZoomLevel(0.3, "out"), 0.2);
  assert.equal(stepZoomLevel(0.1, "out"), 0.1);
  assert.equal(stepZoomLevel(1.6, "in"), 1.6);
});

test("applyWheelGesture handles ctrl/meta zoom, shift horizontal pan, and trackpad pan", () => {
  const base = { zoom: 1, panX: 0, panY: 0 };
  const anchor = { x: 400, y: 300 };

  const zoomed = applyWheelGesture(base, {
    deltaX: 0,
    deltaY: -100,
    deltaMode: 0,
    ctrlKey: true,
    metaKey: false,
    shiftKey: false,
    viewportHeight: 720,
    anchor,
  });
  assert.ok(zoomed.zoom > 1);
  assert.equal(
    Math.round(((anchor.x - zoomed.panX) / zoomed.zoom) * 1000),
    400000,
  );

  const metaZoomed = applyWheelGesture(base, {
    deltaX: 0,
    deltaY: 100,
    deltaMode: 0,
    ctrlKey: false,
    metaKey: true,
    shiftKey: false,
    viewportHeight: 720,
    anchor,
  });
  assert.ok(metaZoomed.zoom < 1);

  const shiftPanned = applyWheelGesture(base, {
    deltaX: 0,
    deltaY: 120,
    deltaMode: 0,
    ctrlKey: false,
    metaKey: false,
    shiftKey: true,
    viewportHeight: 720,
    anchor,
  });
  assert.deepEqual(shiftPanned, { zoom: 1, panX: -120, panY: 0 });

  const linePanned = applyWheelGesture(base, {
    deltaX: 2,
    deltaY: 3,
    deltaMode: 1,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    viewportHeight: 720,
    anchor,
  });
  assert.deepEqual(linePanned, { zoom: 1, panX: -32, panY: -48 });
});

test("panBoardBy and resolvePanArrowDelta compute expected offsets", () => {
  assert.deepEqual(panBoardBy({ zoom: 0.8, panX: 10, panY: -20 }, 15, -5), {
    zoom: 0.8,
    panX: 25,
    panY: -25,
  });
  assert.deepEqual(resolvePanArrowDelta("ArrowRight", false), {
    dx: -48,
    dy: 0,
  });
  assert.deepEqual(resolvePanArrowDelta("ArrowUp", true), {
    dx: 0,
    dy: 160,
  });
  assert.equal(resolvePanArrowDelta("Enter", false), null);
});
