import type { BlueprintResource } from "../ipc/vault.ts";

export const PAGE_FLOW_WIDTH = 252;
const ROW = 32;
const HEADER = 68;
const MAX_PREVIEW_ROWS = 7;

interface ElementRow {
  id: string;
  label: string;
  kind: string;
  destinations: { target: string; conditional: boolean }[];
}

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function navigation(
  action: unknown,
  conditional = false,
): ElementRow["destinations"] {
  if (Array.isArray(action)) {
    return action.flatMap((item) => navigation(item, conditional));
  }
  if (!action || typeof action !== "object") return [];
  const value = record(action);
  const target = record(value.target);
  if (
    value.type === "navigate" &&
    target.kind === "page" &&
    typeof target.id === "string"
  ) {
    return [{ target: "page:" + target.id, conditional }];
  }
  return [
    ...navigationBranch(value.onSuccess),
    ...navigationBranch(value.onError),
    ...navigationBranch(value.then),
    ...navigationBranch(value.else),
    ...navigation(value.actions, conditional),
  ];
}

function navigationBranch(value: unknown): ElementRow["destinations"] {
  return navigation(value, true);
}

function pageRows(
  page: BlueprintResource,
  names: ReadonlyMap<string, string>,
): ElementRow[] {
  const rows: ElementRow[] = [];
  const interactions = Array.isArray(page.value.interactions)
    ? page.value.interactions
    : [];
  const actionsBySource = new Map<string, ElementRow["destinations"]>();
  for (const item of interactions) {
    const interaction = record(item);
    if (typeof interaction.source !== "string") continue;
    const actions = actionsBySource.get(interaction.source) ?? [];
    actions.push(...navigation(interaction.action));
    actionsBySource.set(interaction.source, actions);
  }
  function visit(items: unknown): void {
    if (!Array.isArray(items)) return;
    for (const item of items) {
      const element = record(item);
      if (typeof element.id !== "string") continue;
      const props = record(element.props);
      const component = record(element.component);
      const kind =
        typeof element.type === "string" ? element.type : "component";
      const label = [
        props.label,
        props.text,
        props.title,
        props.placeholder,
        names.get("component:" + String(component.id)),
        element.id,
      ].find(
        (value): value is string => typeof value === "string" && !!value.trim(),
      )!;
      const destinations = new Map<
        string,
        ElementRow["destinations"][number]
      >();
      for (const action of [
        ...navigation(element.action),
        ...(actionsBySource.get(element.id) ?? []),
      ]) {
        const existing = destinations.get(action.target);
        if (!existing || existing.conditional)
          destinations.set(action.target, action);
      }
      rows.push({
        id: element.id,
        label,
        kind,
        destinations: [...destinations.values()],
      });
      visit(element.children);
    }
  }
  visit(page.value.children);
  const required = rows.filter((row) => row.destinations.length);
  const context = new Set(
    rows
      .filter((row) => !row.destinations.length)
      .slice(0, Math.max(0, MAX_PREVIEW_ROWS - required.length)),
  );
  return rows.filter((row) => row.destinations.length || context.has(row));
}

export function projectPageFlow(
  resources: readonly BlueprintResource[],
  entry: string | undefined,
  positions: Readonly<Record<string, { x: number; y: number }>>,
) {
  const pages = resources.filter((resource) => resource.kind === "page");
  const identities = new Set(pages.map((page) => page.identity));
  const names = new Map(resources.map((item) => [item.identity, item.name]));
  const rows = new Map(
    pages.map((page) => [page.identity, pageRows(page, names)]),
  );
  const levels = new Map<string, number>();
  const first = entry && identities.has(entry) ? entry : pages[0]?.identity;
  if (first) {
    levels.set(first, 0);
    const queue = [first];
    for (let index = 0; index < queue.length; index++) {
      const id = queue[index]!;
      const next = levels.get(id)! + 1;
      for (const row of rows.get(id) ?? []) {
        for (const { target } of row.destinations) {
          if (!identities.has(target) || levels.has(target)) continue;
          levels.set(target, next);
          queue.push(target);
        }
      }
    }
  }
  const lastConnected = [...levels.values()].reduce(
    (maximum, level) => Math.max(maximum, level),
    0,
  );
  const offsets = new Map<number, number>();
  const nodes = pages.map((page) => {
    const level = levels.get(page.identity) ?? lastConnected + 1;
    const y = offsets.get(level) ?? (level === 0 ? 198 : 112);
    const content = rows.get(page.identity) ?? [];
    const height = HEADER + ROW * content.length + 12;
    offsets.set(level, y + height + 46);
    return {
      page,
      ...(positions[page.identity] ?? { x: 54 + level * 348, y }),
      rows: content.map((row, index) => ({
        ...row,
        y: HEADER + ROW * index + ROW / 2,
      })),
      height,
    };
  });
  const byIdentity = new Map(nodes.map((node) => [node.page.identity, node]));
  const edges = nodes.flatMap((node) =>
    node.rows.flatMap((row, index) =>
      row.destinations.flatMap(({ target, conditional }) => {
        const destination = byIdentity.get(target);
        if (!destination) return [];
        const x1 = node.x + PAGE_FLOW_WIDTH - 1;
        const y1 = node.y + row.y;
        const x2 = destination.x - 6;
        const y2 = destination.y + 37;
        const curve = Math.max(45, Math.abs(x2 - x1) * 0.43);
        const path =
          x2 > x1
            ? `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`
            : `M ${x1} ${y1} C ${x1 + 76} ${y1}, ${x1 + 76} ${node.y - 28}, ${x1} ${node.y - 28} H ${x2 - 24} Q ${x2 - 52} ${node.y - 28} ${x2 - 52} ${y2} H ${x2}`;
        return [
          {
            id: JSON.stringify([node.page.identity, index, target]),
            source: node.page.identity,
            target,
            conditional,
            path,
            label: row.label + " → " + destination.page.name,
          },
        ];
      }),
    ),
  );
  return { nodes, edges, entry: first };
}
