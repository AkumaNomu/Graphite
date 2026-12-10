import type { BlueprintResource } from "../ipc/vault.ts";
import type { BlueprintGraphLens } from "./graphProjectionCore.ts";
import { collectionPreviewRowId } from "./collectionCore.ts";

export interface BlueprintPaletteResult {
  readonly id: string;
  readonly label: string;
  readonly detail: string;
}

const COMMANDS: readonly BlueprintPaletteResult[] = [
  { id: "create:page", label: "Create page", detail: "New resource" },
  { id: "create:overlay", label: "Create overlay", detail: "New resource" },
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
  { id: "lens:components", label: "Show components", detail: "Atlas view" },
  { id: "lens:design", label: "Show design system", detail: "Atlas view" },
  { id: "scope:skills", label: "Show Skills", detail: "Atlas view" },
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
  const rows = term
    ? resources
        .flatMap((resource) =>
          boardSearchRows(resource)
            .filter((row) =>
              `${row.label} ${row.kind} ${row.id}`.toLowerCase().includes(term),
            )
            .map((row) => ({
              id: `row:${encodeURIComponent(resource.identity)}|${encodeURIComponent(row.id)}`,
              label: row.label,
              detail: `${resource.name} · ${row.kind}`,
            })),
        )
        .slice(0, 12)
    : [];
  return [...matches, ...rows, ...commands].slice(0, 16);
}

export interface BoardSearchRow {
  readonly id: string;
  readonly label: string;
  readonly kind: string;
  readonly ancestors: readonly string[];
}

export function boardSearchRows(
  resource: BlueprintResource,
): readonly BoardSearchRow[] {
  if (resource.kind !== "page" && resource.kind !== "component") return [];
  const root = Array.isArray(resource.value.children)
    ? resource.value.children
    : resource.value.composition;
  if (!Array.isArray(root)) return [];
  const rows: BoardSearchRow[] = [];
  function visitTemplate(
    item: unknown,
    owner: string,
    ancestors: readonly string[],
    path: string,
    depth: number,
  ): void {
    if (
      depth > 64 ||
      rows.length >= 20_000 ||
      !item ||
      typeof item !== "object" ||
      Array.isArray(item)
    )
      return;
    const value = item as Record<string, unknown>;
    const props =
      value.props &&
      typeof value.props === "object" &&
      !Array.isArray(value.props)
        ? (value.props as Record<string, unknown>)
        : {};
    const label =
      [value.name, props.label, props.text, props.title, value.id].find(
        (part): part is string => typeof part === "string" && !!part.trim(),
      ) ?? "Element";
    rows.push({
      id: collectionPreviewRowId(owner, path),
      label,
      kind: "item template",
      ancestors,
    });
    if (Array.isArray(value.children))
      value.children.forEach((child, index) =>
        visitTemplate(child, owner, ancestors, `${path}.${index}`, depth + 1),
      );
  }
  function visit(
    items: readonly unknown[],
    ancestors: readonly string[],
    depth: number,
  ): void {
    if (depth > 64 || rows.length >= 20_000) return;
    for (const item of items) {
      if (rows.length >= 20_000) return;
      if (!item || typeof item !== "object" || Array.isArray(item)) continue;
      const value = item as Record<string, unknown>;
      if (typeof value.id !== "string") continue;
      const props =
        value.props &&
        typeof value.props === "object" &&
        !Array.isArray(value.props)
          ? (value.props as Record<string, unknown>)
          : {};
      const kind = typeof value.type === "string" ? value.type : "component";
      const label =
        [value.name, props.label, props.text, props.title, value.id].find(
          (part): part is string => typeof part === "string" && !!part.trim(),
        ) ?? value.id;
      rows.push({ id: value.id, label, kind, ancestors });
      if (
        resource.kind === "page" &&
        value.type === "collection" &&
        value.itemTemplate &&
        typeof value.itemTemplate === "object" &&
        !Array.isArray(value.itemTemplate)
      )
        visitTemplate(
          value.itemTemplate,
          value.id,
          [...ancestors, value.id],
          "root",
          depth + 1,
        );
      if (Array.isArray(value.children))
        visit(value.children, [...ancestors, value.id], depth + 1);
    }
  }
  visit(root, [], 0);
  return rows;
}
