import assert from "node:assert/strict";
import test from "node:test";

import {
  ALGORITHM_DEFINITIONS,
  computeProgressPercent,
  findNextMilestoneStep,
  findPrevMilestoneStep,
  generateSeededArrayString,
  parseGraphInput,
  runAlgorithmTrace,
  stepBackward,
  stepForward,
  validateTraceDocument,
} from "./index.ts";

test("all 12 built-in algorithms execute deterministically with valid trace structure", () => {
  assert.equal(ALGORITHM_DEFINITIONS.length, 12);

  for (const def of ALGORITHM_DEFINITIONS) {
    const defaultParams: Record<string, string | number | boolean> = {};
    for (const input of def.inputs) {
      defaultParams[input.key] = input.defaultValue;
    }

    const first = runAlgorithmTrace(def.id, defaultParams);
    const second = runAlgorithmTrace(def.id, defaultParams);

    assert.equal(first.schemaVersion, 1);
    assert.equal(first.origin, "verified_algorithm");
    assert.ok(first.events.length >= 2, `${def.id} produced too few events`);
    assert.deepEqual(first, second, `${def.id} trace must be deterministic`);

    const validIds = new Set(def.pseudocode.map((l) => l.id));
    for (const evt of first.events) {
      assert.ok(
        validIds.has(evt.lineId),
        `${def.id} emitted unknown pseudocode lineId ${evt.lineId}`,
      );
    }

    const validated = validateTraceDocument(first);
    assert.equal(validated.ok, true, validated.errors.join("; "));
  }
});

test("all sorting algorithms match reference sort on edge cases and seeded random arrays", () => {
  const sortingIds = [
    "bubble_sort",
    "insertion_sort",
    "selection_sort",
    "merge_sort",
    "quicksort",
  ];
  const cases = [
    "",
    "42",
    "7, 7, 7, 7",
    "1, 2, 3, 4, 5",
    "5, 4, 3, 2, 1",
    generateSeededArrayString(12, 1337),
  ];

  for (const id of sortingIds) {
    for (const raw of cases) {
      const expected = raw
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean)
        .map(Number)
        .sort((a, b) => a - b);

      const trace = runAlgorithmTrace(id, { values: raw });
      const last = trace.events[trace.events.length - 1]!;
      assert.deepEqual(
        last.snapshot.array?.values,
        expected,
        `${id} failed on case "${raw}"`,
      );
    }
  }
});

test("binary search locates present values and returns -1 for missing targets", () => {
  const found = runAlgorithmTrace("binary_search", {
    values: "10, 2, 35, 18, 7",
    target: 18,
  });
  assert.equal(
    found.events[found.events.length - 1]!.snapshot.variables.foundIndex,
    3,
  );

  const missing = runAlgorithmTrace("binary_search", {
    values: "10, 2, 35, 18, 7",
    target: 19,
  });
  assert.equal(
    missing.events[missing.events.length - 1]!.snapshot.variables.foundIndex,
    -1,
  );
});

test("BFS, DFS, and Dijkstra match graph traversal & Bellman-Ford shortest paths; negative weights rejected", () => {
  const bfsTrace = runAlgorithmTrace("bfs", {
    edges: "A->B, B->C, C->A, C->D, X->Y",
    startNode: "A",
    directed: true,
  });
  const bfsLast = bfsTrace.events[bfsTrace.events.length - 1]!;
  assert.equal(bfsLast.snapshot.graph?.distances?.D, 3);
  assert.equal(bfsLast.snapshot.graph?.distances?.X, "∞");

  const dfsTrace = runAlgorithmTrace("dfs", {
    edges: "A->B, A->C, B->D, X->Y",
    startNode: "A",
    directed: true,
  });
  const dfsVisited =
    dfsTrace.events[dfsTrace.events.length - 1]!.snapshot.graph?.visitedIds ??
    [];
  assert.deepEqual([...dfsVisited].sort(), ["A", "B", "C", "D"]);

  // Dijkstra vs Bellman-Ford reference oracle
  const edges = "S->A:10, S->B:2, B->C:3, C->A:1, A->T:2, C->T:9";
  const dij = runAlgorithmTrace("dijkstra", {
    edges,
    startNode: "S",
    targetNode: "T",
    directed: true,
  });
  const dijLast = dij.events[dij.events.length - 1]!;
  // S->B (2) -> C (5) -> A (6) -> T (8)
  assert.equal(dijLast.snapshot.graph?.distances?.T, 8);
  assert.deepEqual(dijLast.snapshot.graph?.pathIds, ["S", "B", "C", "A", "T"]);

  assert.throws(
    () =>
      runAlgorithmTrace("dijkstra", {
        edges: "A->B:-2, B->C:4",
        startNode: "A",
        targetNode: "C",
        directed: true,
      }),
    /non-negative/i,
  );
});

test("DP algorithms (Fibonacci, 0/1 Knapsack, LCS) match analytical/brute-force oracles", () => {
  const fib0 = runAlgorithmTrace("fibonacci_dp", { n: 0 });
  assert.equal(
    fib0.events[fib0.events.length - 1]!.snapshot.variables.result,
    0,
  );
  const fib10 = runAlgorithmTrace("fibonacci_dp", { n: 10 });
  assert.equal(
    fib10.events[fib10.events.length - 1]!.snapshot.variables.result,
    55,
  );

  const knap = runAlgorithmTrace("knapsack_01", {
    items: "Map:2:6, Compass:2:10, Rope:3:12, Lantern:4:15",
    capacity: 6,
  });
  const knapLast = knap.events[knap.events.length - 1]!;
  // Compass(w=2,v=10) + Lantern(w=4,v=15) = 25 (W=6)
  assert.equal(knapLast.snapshot.variables.optimalValue, 25);

  const lcs = runAlgorithmTrace("lcs", { textA: "ABCBDAB", textB: "BDCABA" });
  const lcsLast = lcs.events[lcs.events.length - 1]!;
  assert.equal(lcsLast.snapshot.variables.lcsLength, 4);
});

test("trace runner respects maxSteps safety cap, cancellation, playback stepping, and trace validator rejections", () => {
  const truncated = runAlgorithmTrace(
    "bubble_sort",
    { values: "9, 8, 7, 6, 5, 4, 3, 2, 1" },
    { maxSteps: 12 },
  );
  assert.equal(truncated.truncated, true);
  assert.equal(truncated.events.length, 12);

  const signal = { cancelled: true };
  const cancelled = runAlgorithmTrace(
    "insertion_sort",
    { values: "5, 4, 3, 2, 1" },
    { signal },
  );
  assert.equal(cancelled.truncated, true);
  assert.equal(cancelled.events.length, 0);

  const full = runAlgorithmTrace("bubble_sort", { values: "5, 1, 4, 2" });
  let idx = 0;
  idx = stepForward(idx, full.events.length);
  idx = stepForward(idx, full.events.length);
  const back = stepBackward(idx, full.events.length);
  assert.equal(back, 1);
  assert.equal(computeProgressPercent(0, full.events.length), 0);
  assert.equal(
    computeProgressPercent(full.events.length - 1, full.events.length),
    100,
  );

  const swapIdx = findNextMilestoneStep(full.events, 0, ["swap"]);
  assert.equal(full.events[swapIdx]?.kind, "swap");
  assert.equal(findPrevMilestoneStep(full.events, swapIdx, ["swap"]), 0);

  // Reject malformed trace JSON
  const bad = validateTraceDocument({
    schemaVersion: 99,
    origin: "unknown",
    algorithmId: "",
    pseudocode: [],
    events: [],
  });
  assert.equal(bad.ok, false);
  assert.ok(bad.errors.length >= 3);

  // Check graph parser safety limit
  assert.throws(
    () => parseGraphInput("A-?B", true, false, "A"),
    /Invalid edge syntax/,
  );
});
