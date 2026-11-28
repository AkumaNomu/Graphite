import {
  isBlueprintCompositionTree,
  type BlueprintCompositionElement,
} from "./compositionCore.ts";

export type CollectionOrder = "asProvided" | "newestFirst" | "oldestFirst";
export interface CollectionDraft {
  sourceLabel: string;
  sourceId: string;
  order: CollectionOrder;
  filterState: string;
  templateName: string;
  templateChildren: BlueprintCompositionElement[];
  addLoading: boolean;
  addEmpty: boolean;
}

export function collectionPreviewRowId(owner: string, path: string): string {
  return JSON.stringify(["template-preview", owner, path]);
}

const object = (value: unknown): Record<string, unknown> | null =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;

function hasValidTemplateIds(template: Record<string, unknown>): boolean {
  const ids = new Set<string>();
  const visit = (value: unknown): boolean => {
    if (Array.isArray(value)) return value.every(visit);
    const item = object(value);
    if (!item || typeof item.id !== "string" || !item.id || ids.has(item.id))
      return false;
    ids.add(item.id);
    return (
      (item.children === undefined ||
        (Array.isArray(item.children) && visit(item.children))) &&
      (item.itemTemplate === undefined || visit(item.itemTemplate))
    );
  };
  return visit(template);
}

export function readCollectionDraft(
  row: Readonly<Record<string, unknown>>,
): CollectionDraft | null {
  if (row.type !== "collection") return null;
  const source =
    row.source === undefined || row.source === null ? null : object(row.source);
  const template =
    row.itemTemplate === undefined ? null : object(row.itemTemplate);
  const order = row.order ?? "asProvided";
  if (
    (row.source != null &&
      (!source || source.kind !== "model" || typeof source.id !== "string")) ||
    (row.sourceLabel !== undefined && typeof row.sourceLabel !== "string") ||
    (row.filterState !== undefined &&
      row.filterState !== null &&
      typeof row.filterState !== "string") ||
    !["asProvided", "newestFirst", "oldestFirst"].includes(String(order)) ||
    (row.itemTemplate !== undefined &&
      (!template ||
        typeof template.id !== "string" ||
        typeof template.name !== "string" ||
        !isBlueprintCompositionTree(template.children) ||
        !hasValidTemplateIds(template))) ||
    (row.states !== undefined && !Array.isArray(row.states))
  )
    return null;
  return {
    sourceLabel: String(row.sourceLabel ?? ""),
    sourceId: typeof source?.id === "string" ? source.id : "",
    order: order as CollectionOrder,
    filterState: typeof row.filterState === "string" ? row.filterState : "",
    templateName: typeof template?.name === "string" ? template.name : "Item",
    templateChildren: Array.isArray(template?.children)
      ? ([...template.children] as BlueprintCompositionElement[])
      : [],
    addLoading: false,
    addEmpty: false,
  };
}

export function collectionHasState(
  row: Readonly<Record<string, unknown>>,
  name: "loading" | "empty",
): boolean {
  return (
    Array.isArray(row.states) &&
    row.states.some((item) => {
      if (typeof item === "string") return item.toLowerCase() === name;
      const state = object(item);
      return [state?.id, state?.name].some(
        (value) => typeof value === "string" && value.toLowerCase() === name,
      );
    })
  );
}

/** Preserve unknown fields, existing template children, and unrelated states. */
export function applyCollectionDraft(
  row: Readonly<Record<string, unknown>>,
  draft: CollectionDraft,
  templateId: string,
): Record<string, unknown> | null {
  if (
    !readCollectionDraft(row) ||
    !draft.templateName.trim() ||
    !templateId ||
    !isBlueprintCompositionTree(draft.templateChildren) ||
    !["asProvided", "newestFirst", "oldestFirst"].includes(draft.order)
  )
    return null;
  const updated = { ...row };
  if (draft.sourceLabel.trim()) updated.sourceLabel = draft.sourceLabel.trim();
  else delete updated.sourceLabel;
  if (draft.sourceId)
    updated.source = {
      ...(object(row.source) ?? {}),
      kind: "model",
      id: draft.sourceId,
    };
  else delete updated.source;
  updated.order = draft.order;
  if (draft.filterState) updated.filterState = draft.filterState;
  else delete updated.filterState;
  const template = object(row.itemTemplate);
  updated.itemTemplate = {
    ...(template ?? {}),
    id: typeof template?.id === "string" ? template.id : templateId,
    name: draft.templateName.trim(),
    children: draft.templateChildren,
  };
  const states = Array.isArray(row.states) ? [...row.states] : [];
  if (draft.addLoading && !collectionHasState(row, "loading"))
    states.push({ id: "loading", name: "Loading" });
  if (draft.addEmpty && !collectionHasState(row, "empty"))
    states.push({ id: "empty", name: "Empty" });
  if (row.states !== undefined || states.length) updated.states = states;
  return updated;
}

/** Project template children in document order for the collection editor. */
export function collectionTemplateRows(
  children: readonly BlueprintCompositionElement[],
): { id: string; depth: number; label: string; kind: string }[] {
  const rows: { id: string; depth: number; label: string; kind: string }[] = [];
  const visit = (
    items: readonly BlueprintCompositionElement[],
    depth: number,
  ): void => {
    for (const item of items) {
      const props = object(item.props);
      const label =
        typeof item.name === "string"
          ? item.name
          : typeof props?.text === "string"
            ? props.text
            : typeof item.type === "string"
              ? item.type
              : "Element";
      if (typeof item.id === "string" && item.id)
        rows.push({
          id: item.id,
          depth,
          label,
          kind: typeof item.type === "string" ? item.type : "component",
        });
      if (isBlueprintCompositionTree(item.children))
        visit(item.children, depth + 1);
    }
  };
  visit(children, 0);
  return rows;
}
