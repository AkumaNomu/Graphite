import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import {
  deriveAtlasCollections,
  projectAtlasScopeGraph,
  resourcesInAtlasCollection,
  safeCssColor,
  tokenSwatchValue,
} from "./atlasPresentationCore.ts";
import type {
  BlueprintGraph,
  BlueprintGraphNode,
} from "./graphProjectionCore.ts";

function resource(
  kind: string,
  id: string,
  references: readonly string[] = [],
  value: Readonly<Record<string, unknown>> = {},
): BlueprintResource {
  return {
    identity: `${kind}:${id}`,
    kind,
    id,
    name: id,
    relativePath: `${kind}/${id}.json`,
    value,
    references,
    fingerprint: `${id}-fingerprint`,
    stale: false,
  };
}

function graphFor(resources: readonly BlueprintResource[]): BlueprintGraph {
  const nodes: BlueprintGraphNode[] = resources.map((item, index) => ({
    identity: item.identity,
    kind: item.kind,
    name: item.name,
    x: 100 + index * 200,
    y: 80,
    degree: 0,
  }));
  return {
    nodes,
    edges: [
      {
        id: "page-home->page-settings",
        source: "page:home",
        target: "page:settings",
        kind: "direct",
        origin: "reference",
        referenceCount: 1,
      },
      {
        id: "page-home->component-header",
        source: "page:home",
        target: "component:header",
        kind: "direct",
        origin: "reference",
        referenceCount: 1,
      },
      {
        id: "page-settings->asset-logo",
        source: "page:settings",
        target: "asset:logo",
        kind: "direct",
        origin: "reference",
        referenceCount: 1,
      },
    ],
    width: 900,
    height: 620,
  };
}

test("overview collections are derived and do not create resource entries", () => {
  const resources = [
    resource("page", "home"),
    resource("component", "header"),
    resource("token", "accent", [], { value: "#b42335" }),
    resource("asset", "logo", [], {}),
    resource("unknown", "extra"),
  ];
  const cards = deriveAtlasCollections(resources);

  assert.equal(cards.find((card) => card.id === "pages")?.count, 1);
  assert.equal(cards.find((card) => card.id === "components")?.count, 1);
  assert.equal(cards.find((card) => card.id === "design")?.count, 1);
  assert.equal(cards.find((card) => card.id === "assets")?.count, 1);
  assert.equal(
    cards.reduce((sum, card) => sum + card.count, 0),
    4,
  );
  assert.deepEqual(
    resourcesInAtlasCollection(resources, "pages").map((item) => item.identity),
    ["page:home"],
  );
});

test("the Skills count, resource list, and projection use the same selection", () => {
  const resources = [
    resource("documentation", "reader-guide"),
    resource("documentation", "skill-triage"),
    resource("documentation", "editing", [], { category: "skill" }),
    {
      ...resource("documentation", "review"),
      relativePath: "skills/review.json",
    },
    resource("requirement", "skill-required"),
  ];
  const identities = [
    "documentation:skill-triage",
    "documentation:editing",
    "documentation:review",
  ];
  assert.equal(
    deriveAtlasCollections(resources).find((card) => card.id === "skills")
      ?.count,
    3,
  );
  assert.deepEqual(
    resourcesInAtlasCollection(resources, "skills").map(
      (item) => item.identity,
    ),
    identities,
  );
  assert.deepEqual(
    projectAtlasScopeGraph(graphFor(resources), "skills", resources).nodes.map(
      (item) => item.identity,
    ),
    identities,
  );
});

test("page scope retains navigation edges and filters component and asset links", () => {
  const resources = [
    resource("page", "home", ["page:settings", "component:header"]),
    resource("page", "settings", ["asset:logo"]),
    resource("component", "header"),
    resource("asset", "logo"),
  ];
  const scoped = projectAtlasScopeGraph(
    graphFor(resources),
    "pages",
    resources,
  );

  assert.deepEqual(
    scoped.nodes.map((node) => node.identity),
    ["page:home", "page:settings"],
  );
  assert.deepEqual(
    scoped.edges.map((edge) => edge.id),
    ["page-home->page-settings"],
  );
});

test("asset scope includes only asset nodes and their direct users", () => {
  const resources = [
    resource("page", "home", ["asset:logo"]),
    resource("component", "header", ["asset:logo"]),
    resource("asset", "logo"),
    resource("endpoint", "search"),
  ];
  const scoped = projectAtlasScopeGraph(
    graphFor(resources),
    "assets",
    resources,
  );

  assert(scoped.nodes.some((node) => node.identity === "asset:logo"));
  assert(scoped.nodes.some((node) => node.identity === "page:home"));
  assert(scoped.nodes.some((node) => node.identity === "component:header"));
  assert(!scoped.nodes.some((node) => node.identity === "endpoint:search"));
  assert(scoped.edges.every((edge) => edge.target === "asset:logo"));
});

test("token swatches accept literal CSS colors and reject unsafe values", () => {
  assert.equal(
    tokenSwatchValue(resource("token", "accent", [], { value: "#b42335" })),
    "#b42335",
  );
  assert.equal(
    tokenSwatchValue(resource("token", "muted", [], { value: "rgb(1 2 3)" })),
    "rgb(1 2 3)",
  );
  assert.equal(
    tokenSwatchValue(
      resource("token", "unsafe", [], { value: "url(javascript:alert(1))" }),
    ),
    null,
  );
  assert.equal(safeCssColor("#ggg"), null);
});
