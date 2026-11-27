import assert from "node:assert/strict";
import test from "node:test";

import { groupSearchHits, parseHighlightedSegments } from "./searchCore.ts";

test("parses FTS5 highlight markers safely without HTML injection", () => {
  const segments = parseHighlightedSegments(
    "Uses [[SQLite]] <script>alert(1)</script> [[FTS5]] index",
  );
  assert.deepEqual(segments, [
    { text: "Uses ", highlighted: false },
    { text: "SQLite", highlighted: true },
    { text: " <script>alert(1)</script> ", highlighted: false },
    { text: "FTS5", highlighted: true },
    { text: " index", highlighted: false },
  ]);
});

test("groups search hits in deterministic category order", () => {
  const grouped = groupSearchHits([
    {
      itemId: "n1",
      kind: "note",
      title: "Sticky",
      subtitle: "Note",
      excerpt: "body",
      projectId: null,
      target: "n1",
      score: -1,
    },
    {
      itemId: "p1",
      kind: "project",
      title: "Graphite",
      subtitle: "Project",
      excerpt: "desc",
      projectId: "p1",
      target: "p1",
      score: -2,
    },
  ]);
  assert.deepEqual(
    grouped.map((g) => g.kind),
    ["project", "note"],
  );
});
