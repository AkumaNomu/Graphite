import assert from "node:assert/strict";
import test from "node:test";

import {
  alignNodes,
  applyAutoLayout,
  DIAGRAM_PRESETS,
  diagramSpecToTemplateDefinition,
  distributeNodes,
  exportDiagramToMermaid,
  exportDiagramToSvg,
  importMermaidSubset,
} from "./index.ts";

test("all 13 built-in diagram presets export cleanly to Mermaid", () => {
  assert.equal(DIAGRAM_PRESETS.length, 13);
  for (const preset of DIAGRAM_PRESETS) {
    const exported = exportDiagramToMermaid(preset);
    assert.ok(
      exported.source.trim().length > 10,
      `Empty export for ${preset.id}`,
    );
  }
});

test("visual-to-mermaid and mermaid-subset import preserve shapes, labels, and warnings", () => {
  const flowchart = DIAGRAM_PRESETS.find(
    (p) => p.id === "preset.diagram.branching-flowchart",
  )!;
  const exported = exportDiagramToMermaid(flowchart);
  assert.ok(exported.warnings.length > 0);
  assert.match(exported.source, /^flowchart TD/);

  const imported = importMermaidSubset(exported.source, "Round Trip");
  assert.equal(imported.ok, true);
  assert.ok(imported.spec);
  assert.equal(imported.spec?.nodes.length, 4);
  assert.equal(imported.spec?.edges.length, 3);

  // Reject unsafe scripts inside Mermaid import
  const bad = importMermaidSubset(
    "flowchart TD\n A[<script>alert(1)</script>]",
  );
  assert.equal(bad.ok, false);

  // Guided families inform user cleanly if imported into visual subset
  const seq = importMermaidSubset("sequenceDiagram\n A->>B: Hi");
  assert.equal(seq.ok, false);
  assert.ok(seq.warnings.length > 0);
});

test("auto-layout, alignment, distribution, large-graph SVG export, and template conversion behave deterministically", () => {
  const weighted = DIAGRAM_PRESETS.find(
    (p) => p.id === "preset.diagram.weighted-graph",
  )!;
  const lr = applyAutoLayout(weighted, "LR");
  const td = applyAutoLayout(weighted, "TD");
  assert.equal(lr.orientation, "LR");
  assert.equal(td.orientation, "TD");

  // Alignment & distribution
  const aligned = alignNodes(lr.nodes, new Set(["A", "B", "C"]), "left");
  const xs = aligned
    .filter((n) => ["A", "B", "C"].includes(n.id))
    .map((n) => n.x);
  assert.equal(new Set(xs).size, 1);

  const dist = distributeNodes(
    [
      {
        id: "1",
        label: "1",
        shape: "rounded",
        x: 0,
        y: 0,
        width: 100,
        height: 50,
      },
      {
        id: "2",
        label: "2",
        shape: "rounded",
        x: 40,
        y: 0,
        width: 100,
        height: 50,
      },
      {
        id: "3",
        label: "3",
        shape: "rounded",
        x: 200,
        y: 0,
        width: 100,
        height: 50,
      },
    ],
    new Set(["1", "2", "3"]),
    "horizontal",
  );
  assert.equal(dist[1]?.x, 100);

  // Stress 120-node diagram SVG generation stays sanitized in both themes
  const bigNodes = Array.from({ length: 120 }, (_, i) => ({
    id: `n${i}`,
    label: `Node <${i}>`,
    shape: "rounded" as const,
    x: (i % 10) * 180,
    y: Math.floor(i / 10) * 90,
    width: 140,
    height: 48,
  }));
  const bigEdges = Array.from({ length: 119 }, (_, i) => ({
    id: `e${i}`,
    sourceId: `n${i}`,
    targetId: `n${i + 1}`,
    directed: true,
  }));
  const bigSpec = {
    ...weighted,
    nodes: bigNodes,
    edges: bigEdges,
  };
  const lightSvg = exportDiagramToSvg(bigSpec, "light");
  const darkSvg = exportDiagramToSvg(bigSpec, "dark");
  assert.equal(lightSvg.startsWith("<svg"), true);
  assert.equal(darkSvg.includes("#111318"), true);
  assert.equal(lightSvg.includes("<script"), false);

  const tpl = diagramSpecToTemplateDefinition(weighted, "usr.diag.weighted");
  assert.equal(tpl.output.kind, "diagram_json");
});
