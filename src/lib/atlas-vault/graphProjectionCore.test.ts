import assert from "node:assert/strict";
import test from "node:test";

import {
  applyBlueprintGraphLens,
  cullBlueprintGraphToViewport,
  projectBlueprintGraph,
} from "./graphProjectionCore.ts";
import type { BlueprintResource } from "../ipc/vault.ts";

function resource(
  identity: string,
  kind: string,
  references: string[] = [],
): BlueprintResource {
  const [resourceKind, id] = identity.split(":");
  return {
    identity,
    kind: resourceKind ?? kind,
    id: id ?? identity,
    name: identity,
    relativePath: `${identity}.json`,
    value: {},
    references,
    fingerprint: "x",
    stale: false,
  };
}

test("projects typed references into one stable, direct graph edge", () => {
  const graph = projectBlueprintGraph([
    resource("page:home", "page", ["component:header", "page:missing"]),
    resource("component:header", "component"),
  ]);
  assert.deepEqual(
    graph.edges.map(({ source, target, kind }) => [source, target, kind]),
    [["page:home", "component:header", "direct"]],
  );
  assert.equal(
    graph.nodes.find((node) => node.identity === "page:home")?.degree,
    1,
  );
  assert.deepEqual(
    projectBlueprintGraph([
      resource("component:header", "component"),
      resource("page:home", "page", ["component:header"]),
    ]).nodes,
    graph.nodes,
  );
});

test("distinguishes derived relationships and labels repeated references as aggregates", () => {
  const repeatedPage = resource("page:home", "page", [
    "component:header",
    "component:header",
  ]);
  const relationship = resource("relationship:navigates", "relationship", [
    "page:home",
    "page:search",
  ]);
  const graph = projectBlueprintGraph([
    repeatedPage,
    resource("page:search", "page"),
    resource("component:header", "component"),
    {
      ...relationship,
      value: {
        from: { kind: "page", id: "home" },
        to: { kind: "page", id: "search" },
        type: "navigatesTo",
      },
    },
  ]);

  assert.deepEqual(
    graph.edges.map(({ source, target, kind, origin, referenceCount }) => [
      source,
      target,
      kind,
      origin,
      referenceCount,
    ]),
    [
      ["page:home", "component:header", "aggregated", "reference", 2],
      ["relationship:navigates", "page:home", "direct", "reference", 1],
      ["relationship:navigates", "page:search", "direct", "reference", 1],
      ["page:home", "page:search", "derived", "relationship", 1],
    ],
  );
  assert.equal(
    graph.edges.find((edge) => edge.origin === "relationship")?.label,
    "navigatesTo",
  );
});

test("moves only node presentation when graph resource order changes", () => {
  const first = projectBlueprintGraph([
    resource("page:a", "page"),
    resource("page:b", "page"),
  ]);
  const second = projectBlueprintGraph([
    resource("page:b", "page"),
    resource("page:a", "page"),
  ]);
  assert.deepEqual(first.nodes, second.nodes);
  assert.equal(first.height, second.height);
});

test("graph lenses filter projection only and retain reference edges within the lens", () => {
  const graph = projectBlueprintGraph([
    resource("page:home", "page", ["component:header"]),
    resource("component:header", "component"),
    resource("token:brand", "token"),
  ]);
  const componentLens = applyBlueprintGraphLens(graph, "components");
  assert.deepEqual(
    componentLens.nodes.map((node) => node.identity),
    ["component:header"],
  );
  assert.equal(componentLens.edges.length, 0);
  assert.equal(applyBlueprintGraphLens(graph, "all"), graph);
  assert.equal(graph.nodes.length, 3);
});

test("provides every blueprint lens without copying graph semantics", () => {
  const kinds = [
    "module",
    "page",
    "flow",
    "state",
    "layout",
    "section",
    "component",
    "instance",
    "endpoint",
    "relationship",
    "tokenCollection",
    "token",
    "theme",
    "asset",
    "model",
    "data",
    "requirement",
    "documentation",
  ];
  const graph = projectBlueprintGraph(
    kinds.map((kind) => resource(`${kind}:sample`, kind)),
  );
  const includedKinds = (lens: Parameters<typeof applyBlueprintGraphLens>[1]) =>
    new Set(
      applyBlueprintGraphLens(graph, lens).nodes.map((node) => node.kind),
    );

  assert.equal(applyBlueprintGraphLens(graph, "overview"), graph);
  assert.deepEqual(
    includedKinds("navigation"),
    new Set(["page", "flow", "state"]),
  );
  assert.deepEqual(
    includedKinds("composition"),
    new Set(["module", "page", "layout", "section", "component", "instance"]),
  );
  assert.deepEqual(
    includedKinds("behavior"),
    new Set(["page", "flow", "state", "endpoint", "relationship"]),
  );
  assert.deepEqual(
    includedKinds("design"),
    new Set(["component", "tokenCollection", "token", "theme", "asset"]),
  );
  assert.deepEqual(
    includedKinds("architecture"),
    new Set([
      "module",
      "page",
      "layout",
      "section",
      "component",
      "instance",
      "model",
      "endpoint",
      "data",
      "requirement",
      "documentation",
    ]),
  );
  assert.deepEqual(
    includedKinds("documentation"),
    new Set(["documentation", "requirement"]),
  );
});

test("keeps multiple explicit relationships visibly aggregated", () => {
  const endpoints = [
    resource("page:home", "page"),
    resource("page:search", "page"),
  ];
  const relationships = ["navigatesTo", "opens"].map((type, index) => ({
    ...resource(`relationship:${index}`, "relationship"),
    value: {
      from: { kind: "page", id: "home" },
      to: { kind: "page", id: "search" },
      type,
    },
  }));
  const graph = projectBlueprintGraph([...endpoints, ...relationships]);
  const aggregated = graph.edges.find(
    (edge) => edge.origin === "relationship" && edge.kind === "aggregated",
  );

  assert.equal(aggregated?.referenceCount, 2);
  assert.equal(aggregated?.label, undefined);
});

test("viewport culling keeps visible cards and crossing edges only", () => {
  const graph = projectBlueprintGraph([
    resource("page:a", "page", ["page:b"]),
    resource("page:b", "page", ["page:c"]),
    resource("page:c", "page", ["page:d"]),
    resource("page:d", "page", ["page:e"]),
    resource("page:e", "page"),
  ]);
  const culled = cullBlueprintGraphToViewport(graph, {
    width: 1000,
    height: 380,
    zoom: 1,
    panX: 0,
    panY: 0,
    overscan: 0,
  });

  assert.deepEqual(
    culled.nodes.map((node) => node.identity),
    ["page:a", "page:b", "page:c"],
  );
  assert.deepEqual(
    culled.edges.map(({ source, target }) => [source, target]),
    [
      ["page:a", "page:b"],
      ["page:b", "page:c"],
      ["page:c", "page:d"],
    ],
  );
  assert.equal(graph.nodes.length, 5);
  assert.equal(graph.edges.length, 4);
});

test("viewport culling accounts for zoom and pan and uses bounded fallback values", () => {
  const graph = projectBlueprintGraph([
    resource("page:a", "page"),
    resource("page:b", "page"),
    resource("page:c", "page"),
    resource("page:d", "page"),
  ]);
  const panned = cullBlueprintGraphToViewport(graph, {
    width: 1000,
    height: 380,
    zoom: 2,
    panX: 0,
    panY: -560,
    overscan: 0,
  });
  assert.deepEqual(
    panned.nodes.map((node) => node.identity),
    ["page:b", "page:c"],
  );

  const invalid = cullBlueprintGraphToViewport(graph, {
    width: 1000,
    height: 380,
    zoom: Number.NaN,
    panX: Number.NaN,
    panY: Number.NaN,
    overscan: -10,
  });
  assert.equal(invalid.nodes.length, 3);
});
