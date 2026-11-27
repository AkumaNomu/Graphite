import type { BlueprintResource } from "../ipc/vault.ts";
import type { BlueprintGraphLens } from "./graphProjectionCore.ts";

export interface BlueprintPaletteResult {
  readonly id: string;
  readonly label: string;
  readonly detail: string;
}

const COMMANDS: readonly BlueprintPaletteResult[] = [
  { id: "create:page", label: "Create page", detail: "New resource" },
  {
    id: "create:component",
    label: "Create component",
    detail: "New resource",
  },
  { id: "create:token", label: "Create design token", detail: "New resource" },
  {
    id: "create:asset",
    label: "Create asset reference",
    detail: "New resource",
  },
  { id: "create:model", label: "Create data model", detail: "New resource" },
  { id: "focus", label: "Toggle focused subgraph", detail: "Atlas view" },
  { id: "lens:overview", label: "Show project overview", detail: "Lens" },
  { id: "lens:pages", label: "Show pages and flows", detail: "Lens" },
  { id: "lens:navigation", label: "Show navigation", detail: "Lens" },
  { id: "lens:composition", label: "Show composition", detail: "Lens" },
  { id: "lens:behavior", label: "Show behavior", detail: "Lens" },
  { id: "lens:components", label: "Show components", detail: "Lens" },
  { id: "lens:design", label: "Show design system", detail: "Lens" },
  { id: "lens:architecture", label: "Show architecture", detail: "Lens" },
  { id: "lens:documentation", label: "Show documentation", detail: "Lens" },
  { id: "lens:tokens", label: "Show tokens and themes", detail: "Lens" },
  { id: "lens:assets", label: "Show assets", detail: "Lens" },
  { id: "lens:data", label: "Show models and endpoints", detail: "Lens" },
  {
    id: "lens:requirements",
    label: "Show requirements",
    detail: "Lens",
  },
  { id: "undo", label: "Undo resource edit", detail: "Edit" },
  { id: "redo", label: "Redo resource edit", detail: "Edit" },
];

export function blueprintPaletteCommandLens(
  id: string,
): BlueprintGraphLens | null {
  if (!id.startsWith("lens:")) return null;
  const lens = id.slice("lens:".length);
  return [
    "all",
    "overview",
    "pages",
    "navigation",
    "composition",
    "behavior",
    "components",
    "design",
    "architecture",
    "documentation",
    "tokens",
    "assets",
    "data",
    "requirements",
  ].includes(lens)
    ? (lens as BlueprintGraphLens)
    : null;
}

export function buildBlueprintPaletteResults(
  resources: readonly BlueprintResource[],
  query: string,
): readonly BlueprintPaletteResult[] {
  const term = query.trim().toLowerCase();
  const commands = COMMANDS.filter((item) =>
    `${item.label} ${item.detail}`.toLowerCase().includes(term),
  );
  const matches = resources
    .filter((resource) =>
      `${resource.kind} ${resource.id} ${resource.name} ${resource.relativePath}`
        .toLowerCase()
        .includes(term),
    )
    .slice(0, 12)
    .map((resource) => ({
      id: `resource:${resource.identity}`,
      label: resource.name,
      detail: resource.identity,
    }));
  return [...matches, ...commands].slice(0, 16);
}
