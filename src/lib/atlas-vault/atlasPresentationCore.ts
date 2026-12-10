import type { BlueprintResource } from "../ipc/vault.ts";
import type {
  BlueprintGraph,
  BlueprintGraphNode,
} from "./graphProjectionCore.ts";

export const ATLAS_COLLECTIONS = [
  {
    id: "pages",
    name: "Pages",
    description: "Routes and navigation flow",
    kinds: ["page", "flow"],
  },
  {
    id: "components",
    name: "Components",
    description: "Reusable interface patterns",
    kinds: ["component", "instance"],
  },
  {
    id: "layouts",
    name: "Layouts",
    description: "Application structure",
    kinds: ["layout", "module"],
  },
  {
    id: "design",
    name: "Design system",
    description: "Tokens, themes, and visual language",
    kinds: ["tokenCollection", "theme", "token"],
  },
  {
    id: "assets",
    name: "Assets",
    description: "Icons, images, and typefaces",
    kinds: ["asset"],
  },
  {
    id: "data",
    name: "Data & services",
    description: "Models and service operations",
    kinds: ["model", "endpoint", "data"],
  },
  {
    id: "behavior",
    name: "Behavior",
    description: "States, actions, and relationships",
    kinds: ["state", "relationship"],
  },
  {
    id: "documentation",
    name: "Documentation",
    description: "Requirements and supporting context",
    kinds: ["documentation", "requirement"],
  },
  {
    id: "skills",
    name: "Skills",
    description: "Project Markdown rules and skill instructions",
    kinds: ["documentation"],
  },
] as const;

export type AtlasCollectionId = (typeof ATLAS_COLLECTIONS)[number]["id"];
export type AtlasScope =
  "overview" | "composition" | "settings" | AtlasCollectionId;

export interface AtlasCollectionCard {
  readonly id: AtlasCollectionId;
  readonly name: string;
  readonly description: string;
  readonly count: number;
  readonly staleCount: number;
}

function isSkill(resource: BlueprintResource): boolean {
  return (
    resource.kind === "documentation" &&
    (resource.value.category === "skill" ||
      resource.relativePath.startsWith("skills/") ||
      resource.id.startsWith("skill-"))
  );
}

function collectionMembers(
  resources: readonly BlueprintResource[],
  collection: (typeof ATLAS_COLLECTIONS)[number],
): readonly BlueprintResource[] {
  if (collection.id === "skills") return resources.filter(isSkill);
  const kinds: readonly string[] = collection.kinds;
  return resources.filter((resource) => kinds.includes(resource.kind));
}

export function deriveAtlasCollections(
  resources: readonly BlueprintResource[],
): readonly AtlasCollectionCard[] {
  return ATLAS_COLLECTIONS.map((collection) => {
    const members = collectionMembers(resources, collection);
    return {
      id: collection.id,
      name: collection.name,
      description: collection.description,
      count: members.length,
      staleCount: members.filter((resource) => resource.stale).length,
    };
  });
}

export function resourcesInAtlasCollection(
  resources: readonly BlueprintResource[],
  collectionId: AtlasCollectionId,
): readonly BlueprintResource[] {
  const collection = ATLAS_COLLECTIONS.find((item) => item.id === collectionId);
  return collection ? collectionMembers(resources, collection) : [];
}

const SCOPE_KINDS: Readonly<Record<AtlasCollectionId, readonly string[]>> = {
  pages: ["page", "flow"],
  components: ["component", "instance"],
  layouts: ["layout", "module", "page", "component", "instance"],
  design: ["tokenCollection", "theme", "token", "component"],
  assets: ["asset"],
  data: ["model", "endpoint", "data"],
  behavior: ["page", "flow", "state", "endpoint", "relationship"],
  documentation: ["documentation", "requirement"],
  skills: ["documentation"],
};

export function projectAtlasScopeGraph(
  graph: BlueprintGraph,
  scope: AtlasScope,
  resources: readonly BlueprintResource[],
): BlueprintGraph {
  if (scope === "overview" || scope === "composition" || scope === "settings") {
    return { ...graph, nodes: [], edges: [] };
  }

  const sourceByIdentity = new Map(
    resources.map((resource) => [resource.identity, resource]),
  );
  const included = new Set(
    graph.nodes
      .filter((node) => {
        if (scope !== "skills") return SCOPE_KINDS[scope].includes(node.kind);
        const resource = sourceByIdentity.get(node.identity);
        return resource !== undefined && isSkill(resource);
      })
      .map((node) => node.identity),
  );

  if (scope === "assets") {
    for (const resource of resources) {
      if (resource.references.some((identity) => included.has(identity))) {
        included.add(resource.identity);
      }
    }
  }

  const nodes = graph.nodes.filter((node) => included.has(node.identity));
  const edges = graph.edges.filter((edge) => {
    const source = sourceByIdentity.get(edge.source);
    const target = sourceByIdentity.get(edge.target);
    if (!source || !target) return false;
    if (scope === "pages") {
      return (
        (source.kind === "page" || source.kind === "flow") &&
        (target.kind === "page" || target.kind === "flow")
      );
    }
    if (scope === "assets") {
      return target.kind === "asset" || source.kind === "asset";
    }
    return included.has(edge.source) && included.has(edge.target);
  });

  return { ...graph, nodes, edges };
}

export function atlasNodeDescription(
  node: BlueprintGraphNode,
  resource: BlueprintResource | undefined,
): string {
  if (!resource) return node.kind;
  if (node.kind === "page") {
    const route = resource.value.route;
    return typeof route === "string" && route ? route : "Page · route not set";
  }
  if (node.kind === "endpoint") {
    const method = resource.value.method;
    const route = resource.value.path ?? resource.value.route;
    return [
      typeof method === "string" ? method.toUpperCase() : "ENDPOINT",
      typeof route === "string" ? route : "",
    ]
      .filter(Boolean)
      .join(" · ");
  }
  if (node.kind === "token") {
    const value = resource.value.value;
    if (resource.value.alias && typeof resource.value.alias === "object") {
      const alias = resource.value.alias as Record<string, unknown>;
      return `Alias · ${String(alias.kind ?? "token")}:${String(alias.id ?? "")}`;
    }
    return value === undefined ? "Design token" : String(value);
  }
  if (node.kind === "component") {
    const variants = Array.isArray(resource.value.variants)
      ? resource.value.variants.length
      : 0;
    const states = Array.isArray(resource.value.states)
      ? resource.value.states.length
      : 0;
    return [
      variants
        ? `${variants} variant${variants === 1 ? "" : "s"}`
        : "Component",
      states ? `${states} state${states === 1 ? "" : "s"}` : "",
    ]
      .filter(Boolean)
      .join(" · ");
  }
  if (node.kind === "asset") {
    return typeof resource.value.path === "string"
      ? resource.value.path
      : "Asset path not set";
  }
  return node.kind;
}

export function tokenSwatchValue(
  resource: BlueprintResource | undefined,
): string | null {
  if (!resource || resource.kind !== "token") return null;
  return safeCssColor(resource.value.value);
}

export function safeCssColor(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (/^#(?:[\da-f]{3}|[\da-f]{4}|[\da-f]{6}|[\da-f]{8})$/i.test(trimmed)) {
    return trimmed;
  }
  if (/^(?:rgb|rgba|hsl|hsla)\(\s*[\d.%\s,/-]+\)$/i.test(trimmed)) {
    return trimmed;
  }
  return null;
}
