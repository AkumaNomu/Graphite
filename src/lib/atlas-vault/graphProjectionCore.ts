import type { BlueprintResource } from "../ipc/vault.ts";

export interface BlueprintGraphNode {
  readonly identity: string;
  readonly kind: string;
  readonly name: string;
  readonly x: number;
  readonly y: number;
  readonly degree: number;
}

export interface BlueprintGraphEdge {
  readonly id: string;
  readonly source: string;
  readonly target: string;
  readonly kind: "direct" | "derived" | "aggregated";
  readonly origin: "reference" | "relationship";
  readonly referenceCount: number;
  readonly label?: string;
}

export interface BlueprintGraph {
  readonly nodes: readonly BlueprintGraphNode[];
  readonly edges: readonly BlueprintGraphEdge[];
  readonly width: number;
  readonly height: number;
}

export interface BlueprintGraphViewport {
  readonly width: number;
  readonly height: number;
  readonly zoom: number;
  readonly panX: number;
  readonly panY: number;
  readonly overscan?: number;
}

export type BlueprintGraphLens =
  | "all"
  | "overview"
  | "pages"
  | "navigation"
  | "composition"
  | "behavior"
  | "components"
  | "design"
  | "architecture"
  | "documentation"
  | "tokens"
  | "assets"
  | "data"
  | "requirements"
  | "skills";

/** Stable kind bands keep the first overview legible while the graph grows. */
const KIND_ORDER = [
  "page",
  "flow",
  "component",
  "instance",
  "state",
  "tokenCollection",
  "theme",
  "token",
  "asset",
  "model",
  "endpoint",
  "requirement",
  "relationship",
  "documentation",
  "data",
];

export function projectBlueprintGraph(
  resources: readonly BlueprintResource[],
): BlueprintGraph {
  const byId = new Map(
    resources.map((resource) => [resource.identity, resource]),
  );
  const edgeGroups = new Map<
    string,
    {
      source: string;
      target: string;
      origin: "reference" | "relationship";
      count: number;
      label?: string;
    }
  >();
  const addEdge = (
    source: string,
    target: string,
    origin: "reference" | "relationship",
    label?: string,
  ): void => {
    if (!byId.has(source) || !byId.has(target)) return;
    const key = `${origin}:${source}->${target}`;
    const existing = edgeGroups.get(key);
    if (existing) existing.count += 1;
    else
      edgeGroups.set(key, {
        source,
        target,
        origin,
        count: 1,
        ...(label ? { label } : {}),
      });
  };
  for (const resource of resources) {
    for (const target of resource.references) {
      addEdge(resource.identity, target, "reference");
    }
    if (resource.kind === "relationship") {
      const from = resource.value.from;
      const to = resource.value.to;
      if (
        from &&
        typeof from === "object" &&
        "kind" in from &&
        typeof from.kind === "string" &&
        "id" in from &&
        typeof from.id === "string" &&
        to &&
        typeof to === "object" &&
        "kind" in to &&
        typeof to.kind === "string" &&
        "id" in to &&
        typeof to.id === "string"
      ) {
        addEdge(
          `${from.kind}:${from.id}`,
          `${to.kind}:${to.id}`,
          "relationship",
          typeof resource.value.type === "string"
            ? resource.value.type
            : typeof resource.value.label === "string"
              ? resource.value.label
              : undefined,
        );
      }
    }
  }
  const edges: BlueprintGraphEdge[] = [...edgeGroups.entries()].map(
    ([key, group]) => ({
      id: key,
      source: group.source,
      target: group.target,
      origin: group.origin,
      referenceCount: group.count,
      ...(group.count === 1 && group.label ? { label: group.label } : {}),
      kind:
        group.count > 1
          ? "aggregated"
          : group.origin === "relationship"
            ? "derived"
            : "direct",
    }),
  );
  const degree = new Map<string, number>();
  for (const edge of edges) {
    degree.set(edge.source, (degree.get(edge.source) ?? 0) + 1);
    degree.set(edge.target, (degree.get(edge.target) ?? 0) + 1);
  }
  const kinds = [...new Set(resources.map((resource) => resource.kind))].sort(
    (a, b) => {
      const ai = KIND_ORDER.indexOf(a);
      const bi = KIND_ORDER.indexOf(b);
      return (
        (ai < 0 ? KIND_ORDER.length : ai) - (bi < 0 ? KIND_ORDER.length : bi) ||
        a.localeCompare(b)
      );
    },
  );
  const lane = new Map(kinds.map((kind, index) => [kind, index]));
  const offsets = new Map<string, number>();
  const nodes = [...resources]
    .sort(
      (a, b) =>
        a.kind.localeCompare(b.kind) ||
        a.name.localeCompare(b.name) ||
        a.id.localeCompare(b.id),
    )
    .map((resource) => {
      const row = offsets.get(resource.kind) ?? 0;
      offsets.set(resource.kind, row + 1);
      return {
        identity: resource.identity,
        kind: resource.kind,
        name: resource.name,
        x: 100 + (lane.get(resource.kind) ?? 0) * 260,
        y: 80 + row * 142,
        degree: degree.get(resource.identity) ?? 0,
      };
    });
  return {
    nodes,
    edges,
    width: Math.max(900, 220 + kinds.length * 260),
    height: Math.max(
      620,
      160 +
        [...offsets.values()].reduce((max, value) => Math.max(max, value), 1) *
          142,
    ),
  };
}

export function graphViewportTransform(
  zoom: number,
  panX: number,
  panY: number,
): string {
  return `translate(${panX} ${panY}) scale(${zoom})`;
}

export function applyBlueprintGraphLens(
  graph: BlueprintGraph,
  lens: BlueprintGraphLens,
): BlueprintGraph {
  if (lens === "all" || lens === "overview") return graph;
  const kinds: Readonly<
    Record<Exclude<BlueprintGraphLens, "all" | "overview">, readonly string[]>
  > = {
    pages: ["page", "flow", "state"],
    navigation: ["page", "flow", "state"],
    composition: [
      "module",
      "page",
      "layout",
      "section",
      "component",
      "instance",
    ],
    behavior: ["page", "flow", "state", "endpoint", "relationship"],
    components: ["component", "instance"],
    design: ["component", "token", "tokenCollection", "theme", "asset"],
    architecture: [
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
    ],
    documentation: ["documentation", "requirement"],
    tokens: ["token", "tokenCollection", "theme"],
    assets: ["asset"],
    data: ["data", "model", "endpoint"],
    requirements: ["requirement", "documentation"],
    skills: ["documentation"],
  };
  const included = new Set(
    graph.nodes
      .filter((node) => kinds[lens].includes(node.kind))
      .map((node) => node.identity),
  );
  return {
    ...graph,
    nodes: graph.nodes.filter((node) => included.has(node.identity)),
    edges: graph.edges.filter(
      (edge) => included.has(edge.source) && included.has(edge.target),
    ),
  };
}

/**
 * Keep only nodes whose transformed cards intersect the SVG viewport plus an
 * overscan margin. Edges with at least one visible endpoint remain mounted so
 * the SVG clip can draw a connection entering from an offscreen node.
 */
export function cullBlueprintGraphToViewport(
  graph: BlueprintGraph,
  viewport: BlueprintGraphViewport,
): BlueprintGraph {
  const zoom =
    Number.isFinite(viewport.zoom) && viewport.zoom > 0 ? viewport.zoom : 1;
  const panX = Number.isFinite(viewport.panX) ? viewport.panX : 0;
  const panY = Number.isFinite(viewport.panY) ? viewport.panY : 0;
  const width = Math.max(0, viewport.width);
  const height = Math.max(0, viewport.height);
  const overscan = Math.max(0, viewport.overscan ?? 188);
  const minX = -overscan;
  const minY = -overscan;
  const maxX = width + overscan;
  const maxY = height + overscan;
  const visibleNodes = graph.nodes.filter((node) => {
    const left = node.x * zoom + panX;
    const top = node.y * zoom + panY;
    const right = left + 188 * zoom;
    const bottom = top + 68 * zoom;
    return right >= minX && left <= maxX && bottom >= minY && top <= maxY;
  });
  const visibleIds = new Set(visibleNodes.map((node) => node.identity));
  return {
    ...graph,
    nodes: visibleNodes,
    edges: graph.edges.filter(
      (edge) => visibleIds.has(edge.source) || visibleIds.has(edge.target),
    ),
  };
}
