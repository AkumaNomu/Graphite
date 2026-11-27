import { performance } from "node:perf_hooks";

import {
  cullBlueprintGraphToViewport,
  projectBlueprintGraph,
} from "../src/lib/atlas-vault/graphProjectionCore.ts";

const SIZES = [10, 300, 2_000];
const RUNS = 5;
const encoder = new TextEncoder();

function createFixture(count) {
  const resources = Array.from({ length: count }, (_, index) => {
    const id = `page-${String(index + 1).padStart(4, "0")}`;
    const nextId =
      index + 1 < count ? `page-${String(index + 2).padStart(4, "0")}` : null;
    const identity = `page:${id}`;
    return {
      identity,
      kind: "page",
      id,
      name: `Page ${index + 1}`,
      relativePath: `pages/${id}.json`,
      value: {
        kind: "page",
        id,
        name: `Page ${index + 1}`,
        route: `/page-${index + 1}`,
        states: ["default"],
        children: nextId
          ? [
              {
                id: `next-${index + 1}`,
                type: "button",
                props: { label: "Next" },
                action: {
                  type: "navigate",
                  target: { kind: "page", id: nextId },
                },
              },
            ]
          : [],
      },
      references: nextId ? [`page:${nextId}`] : [],
      fingerprint: "0".repeat(64),
      stale: false,
    };
  });

  const reverseReferences = {};
  for (let index = 1; index < resources.length; index += 1) {
    reverseReferences[resources[index].identity] = [
      resources[index - 1].identity,
    ];
  }

  const snapshot = {
    handle: "benchmark-vault",
    name: "Graph Benchmark",
    rootPath: "C:/benchmark/graphite-vault",
    revision: 1,
    resources,
    reverseReferences,
    conflicts: [],
    diagnostics: [],
    canUndo: false,
    canRedo: false,
  };

  return { resources, snapshot };
}

function summarize(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return {
    median: sorted[Math.floor(sorted.length / 2)],
    min: sorted[0],
    max: sorted.at(-1),
  };
}

for (const count of SIZES) {
  const { resources, snapshot } = createFixture(count);
  const snapshotBytes = encoder.encode(JSON.stringify(snapshot)).byteLength;
  const projectionTimes = [];
  const cullingTimes = [];
  let visibleNodes = 0;
  let visibleEdges = 0;
  let totalEdges = 0;

  for (let run = 0; run < RUNS + 1; run += 1) {
    const projectionStart = performance.now();
    const graph = projectBlueprintGraph(resources);
    const projectionElapsed = performance.now() - projectionStart;

    const cullingStart = performance.now();
    const culled = cullBlueprintGraphToViewport(graph, {
      width: 1024,
      height: 768,
      zoom: 0.65,
      panX: 0,
      panY: 0,
      overscan: 188,
    });
    const cullingElapsed = performance.now() - cullingStart;

    if (run > 0) {
      projectionTimes.push(projectionElapsed);
      cullingTimes.push(cullingElapsed);
    }
    visibleNodes = culled.nodes.length;
    visibleEdges = culled.edges.length;
    totalEdges = graph.edges.length;
  }

  const projection = summarize(projectionTimes);
  const culling = summarize(cullingTimes);
  console.log(
    [
      `resources=${count}`,
      `snapshot_json_bytes=${snapshotBytes}`,
      `project_ms=${projection.median.toFixed(3)} (${projection.min.toFixed(3)}-${projection.max.toFixed(3)})`,
      `cull_ms=${culling.median.toFixed(3)} (${culling.min.toFixed(3)}-${culling.max.toFixed(3)})`,
      `graph_nodes=${count}`,
      `graph_edges=${totalEdges}`,
      `mounted_nodes=${visibleNodes}`,
      `mounted_edges=${visibleEdges}`,
      `runs=${RUNS}`,
    ].join(" "),
  );
}
