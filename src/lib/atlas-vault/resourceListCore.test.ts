import assert from "node:assert/strict";
import test from "node:test";

import { computeResourceListRange } from "./resourceListCore.ts";

test("resource list range limits mounted rows and adds overscan around scroll", () => {
  assert.deepEqual(computeResourceListRange(2000, 0, 480), {
    start: 0,
    end: 26,
  });
  assert.deepEqual(computeResourceListRange(2000, 4800, 480), {
    start: 92,
    end: 118,
  });
});

test("resource list range clamps empty, end-of-list, and invalid measurements", () => {
  assert.deepEqual(computeResourceListRange(5, 10000, 300), {
    start: 0,
    end: 5,
  });
  assert.deepEqual(
    computeResourceListRange(Number.NaN, Number.NaN, Number.NaN, 0, -1),
    { start: 0, end: 0 },
  );
});
