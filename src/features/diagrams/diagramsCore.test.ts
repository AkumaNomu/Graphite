import assert from "node:assert/strict";
import test from "node:test";

import { DIAGRAM_PRESETS } from "../../lib/diagrams/index.ts";
import {
  commitDiagramSnapshot,
  copyDiagramSelection,
  createDiagramHistory,
  deleteDiagramSelection,
  pasteDiagramClipboard,
  redoDiagram,
  undoDiagram,
} from "./diagramsCore.ts";

test("supports diagram undo/redo, copy/paste, and cascading edge deletion", () => {
  const base = DIAGRAM_PRESETS[0]!;
  let hist = createDiagramHistory(base);
  const modified = { ...base, name: "Renamed" };
  hist = commitDiagramSnapshot(hist, modified);
  assert.equal(hist.present.name, "Renamed");
  hist = undoDiagram(hist);
  assert.equal(hist.present.name, base.name);
  hist = redoDiagram(hist);
  assert.equal(hist.present.name, "Renamed");

  const clip = copyDiagramSelection(base, new Set(["start", "check"]));
  assert.equal(clip.nodes.length, 2);
  assert.equal(clip.edges.length, 1);

  const pasted = pasteDiagramClipboard(base, clip, "cp1");
  assert.equal(pasted.spec.nodes.length, base.nodes.length + 2);
  assert.equal(pasted.spec.edges.length, base.edges.length + 1);

  const afterDel = deleteDiagramSelection(base, new Set(["check"]), null);
  assert.equal(
    afterDel.nodes.some((n) => n.id === "check"),
    false,
  );
  assert.equal(afterDel.edges.length, 0);
});
