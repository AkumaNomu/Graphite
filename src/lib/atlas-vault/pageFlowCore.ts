import type { BlueprintResource } from "../ipc/vault.ts";
import { collectionPreviewRowId } from "./collectionCore.ts";
import {
  collectInstanceBindings,
  resolveInstanceActions,
} from "./instanceActionCore.ts";
import {
  compositionField,
  isBlueprintCompositionTree,
  resolveComponentVariant,
} from "./compositionCore.ts";
import {
  derivePageNavigation,
  derivePageSchematicBlocks,
  type PageNodeDisplayMode,
} from "./pageSpecCore.ts";

export const PAGE_FLOW_WIDTH = 288;
const ROW = 32;
const HEADER = 68;

interface ElementRow {
  id: string;
  label: string;
  summary: string;
  kind: string;
  depth: number;
  childCount: number;
  expandable: boolean;
  expanded: boolean;
  templateOwner?: string;
  instanceOwner?: string;
  instancePath?: readonly string[];
  interactive?: boolean;
  destinations: {
    target: string;
    conditional: boolean;
    kind: "navigate" | "open";
  }[];
}
type ActionRule = Readonly<Record<string, unknown>>;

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
    (value.type === "navigate" || value.type === "open") &&
    target.kind === "page" &&
    typeof target.id === "string"
  ) {
    return [{ target: "page:" + target.id, conditional, kind: value.type }];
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
  components: ReadonlyMap<string, BlueprintResource>,
  expandedRows?: Readonly<Record<string, boolean>>,
): ElementRow[] {
  const rows: ElementRow[] = [];
  const interactions = Array.isArray(page.value.interactions)
    ? page.value.interactions
    : [];
  const actionsBySource = new Map<string, ElementRow["destinations"]>();
  const actionsByPath = new Map<string, ElementRow["destinations"]>();
  for (const item of interactions) {
    const interaction = record(item);
    if (
      Array.isArray(interaction.sourcePath) &&
      interaction.sourcePath.length > 1 &&
      interaction.sourcePath.every((part) => typeof part === "string" && part)
    ) {
      const key = JSON.stringify(interaction.sourcePath);
      const actions = actionsByPath.get(key) ?? [];
      actions.push(...navigation(interaction.action));
      actionsByPath.set(key, actions);
    }
    if (typeof interaction.source !== "string") continue;
    const actions = actionsBySource.get(interaction.source) ?? [];
    actions.push(...navigation(interaction.action));
    actionsBySource.set(interaction.source, actions);
  }
  function scopedActions(
    definition: BlueprintResource,
    prefix: readonly string[],
    inherited: ReadonlyMap<string, readonly ActionRule[]>,
  ): ReadonlyMap<string, readonly ActionRule[]> {
    const result = new Map(inherited);
    if (!Array.isArray(definition.value.interactions)) return result;
    for (const entry of definition.value.interactions) {
      const rule = record(entry);
      if (
        !Array.isArray(rule.sourcePath) ||
        rule.sourcePath.length < 2 ||
        !rule.sourcePath.every((part) => typeof part === "string" && part)
      )
        continue;
      const key = JSON.stringify([...prefix, ...rule.sourcePath]);
      result.set(key, [...(result.get(key) ?? []), rule]);
    }
    return result;
  }
  function childrenOf(
    element: Record<string, unknown>,
  ): Record<string, unknown>[] {
    return Array.isArray(element.children)
      ? element.children
          .map(record)
          .filter((item) => typeof item.id === "string")
      : [];
  }
  function actionsOf(
    element: Record<string, unknown>,
  ): ElementRow["destinations"] {
    const id = typeof element.id === "string" ? element.id : "";
    return [...navigation(element.action), ...(actionsBySource.get(id) ?? [])];
  }
  function descendantActions(
    element: Record<string, unknown>,
  ): ElementRow["destinations"] {
    return [
      ...childrenOf(element).flatMap((child) => [
        ...actionsOf(child),
        ...collapsedInstanceActions(child),
        ...descendantActions(child),
      ]),
      ...templateDescendantActions(element.itemTemplate),
    ];
  }
  function templateDescendantActions(
    value: unknown,
    depth = 0,
  ): ElementRow["destinations"] {
    if (
      depth > 64 ||
      !value ||
      typeof value !== "object" ||
      Array.isArray(value)
    )
      return [];
    const item = record(value);
    return [
      ...actionsOf(item),
      ...collapsedInstanceActions(item),
      ...childrenOf(item).flatMap((child) =>
        templateDescendantActions(child, depth + 1),
      ),
      ...templateDescendantActions(item.itemTemplate, depth + 1),
    ];
  }
  function collapsedInstanceActions(
    element: Record<string, unknown>,
    parentPath: readonly string[] = [],
    ancestors: ReadonlySet<string> = new Set(),
    nesting = 0,
    inheritedPaths: ReadonlyMap<string, readonly ActionRule[]> = new Map(),
    inheritedBindings: ReadonlyMap<string, readonly ActionRule[]> = new Map(),
  ): ElementRow["destinations"] {
    const ref = record(element.component);
    const definition =
      ref.kind === "component" && typeof ref.id === "string"
        ? components.get(`component:${ref.id}`)
        : undefined;
    if (
      !definition ||
      typeof element.id !== "string" ||
      ancestors.has(definition.identity) ||
      nesting >= 32
    )
      return [];
    const occurrencePath = [...parentPath, element.id];
    const paths = scopedActions(definition, occurrencePath, inheritedPaths);
    const bindings = collectInstanceBindings(
      element.actionBindings,
      occurrencePath,
      inheritedBindings,
    );
    const nextAncestors = new Set(ancestors).add(definition.identity);
    const base =
      definition.value[compositionField("component", definition.value)];
    if (!isBlueprintCompositionTree(base)) return [];
    const variant =
      Array.isArray(definition.value.variants) &&
      typeof element.variantId === "string"
        ? definition.value.variants.find((item) =>
            typeof item === "string"
              ? item === element.variantId
              : record(item).id === element.variantId,
          )
        : undefined;
    const resolved =
      variant && typeof variant === "object"
        ? resolveComponentVariant(base, record(variant).edits ?? []).children
        : base;
    const rules = Array.isArray(definition.value.interactions)
      ? definition.value.interactions.map(record)
      : [];
    const visit = (
      items: readonly unknown[],
      depth: number,
    ): ElementRow["destinations"] =>
      depth > 64
        ? []
        : items.flatMap((item) => {
            const child = record(item);
            const id = typeof child.id === "string" ? child.id : "";
            return [
              ...resolveInstanceActions(
                [
                  ...(child.action === undefined
                    ? []
                    : [{ event: "click", action: child.action }]),
                  ...rules.filter((rule) => rule.source === id),
                  ...(paths.get(JSON.stringify([...occurrencePath, id])) ?? []),
                ],
                bindings.get(JSON.stringify([...occurrencePath, id])) ?? [],
              ).flatMap((rule) => navigation(rule.action)),
              ...(actionsByPath.get(JSON.stringify([...occurrencePath, id])) ??
                []),
              ...collapsedInstanceActions(
                child,
                occurrencePath,
                nextAncestors,
                nesting + 1,
                paths,
                bindings,
              ),
              ...visit(
                Array.isArray(child.children) ? child.children : [],
                depth + 1,
              ),
            ];
          });
    return visit(resolved, 0);
  }
  function visitTemplate(
    value: unknown,
    owner: string,
    depth: number,
    path: string,
    kind: "template" | "instance" = "template",
    definitionActions: ReadonlyMap<string, readonly ActionRule[]> = new Map(),
    occurrencePath: readonly string[] = [owner],
    ancestors: ReadonlySet<string> = new Set(),
    scopedPaths: ReadonlyMap<string, readonly ActionRule[]> = new Map(),
    bindings: ReadonlyMap<string, readonly ActionRule[]> = new Map(),
  ): void {
    if (depth > 64 || rows.length >= 20_000) return;
    const item = record(value);
    const props = record(item.props);
    const component = record(item.component);
    const label =
      [
        item.name,
        props.label,
        props.text,
        props.title,
        names.get("component:" + String(component.id)),
        item.id,
      ].find(
        (candidate): candidate is string =>
          typeof candidate === "string" && !!candidate.trim(),
      ) ?? "Element";
    const children = Array.isArray(item.children) ? item.children : [];
    const localId = typeof item.id === "string" ? item.id : "";
    const destinationMap = new Map<
      string,
      ElementRow["destinations"][number]
    >();
    if (kind === "template" && localId) {
      for (const action of actionsOf(item)) {
        const key = `${action.kind}:${action.target}`;
        const previous = destinationMap.get(key);
        if (!previous || previous.conditional) destinationMap.set(key, action);
      }
    }
    if (kind === "instance" && localId) {
      for (const action of [
        ...resolveInstanceActions(
          [
            ...(item.action === undefined
              ? []
              : [{ event: "click", action: item.action }]),
            ...(definitionActions.get(localId) ?? []),
            ...(scopedPaths.get(JSON.stringify([...occurrencePath, localId])) ??
              []),
          ],
          bindings.get(JSON.stringify([...occurrencePath, localId])) ?? [],
        ).flatMap((rule) => navigation(rule.action)),
        ...(actionsByPath.get(JSON.stringify([...occurrencePath, localId])) ??
          []),
      ]) {
        const key = `${action.kind}:${action.target}`;
        const previous = destinationMap.get(key);
        if (!previous || previous.conditional) destinationMap.set(key, action);
      }
    }
    const nestedDefinition =
      component.kind === "component" && typeof component.id === "string"
        ? components.get(`component:${component.id}`)
        : undefined;
    const cyclic =
      !!nestedDefinition && ancestors.has(nestedDefinition.identity);
    rows.push({
      id:
        kind === "template"
          ? collectionPreviewRowId(owner, path)
          : JSON.stringify(["instance-preview", owner, path]),
      label,
      summary: cyclic ? `${label} · Component cycle` : label,
      kind: `${kind}-preview`,
      depth,
      childCount: children.length,
      expandable: false,
      expanded: false,
      ...(kind === "template"
        ? { templateOwner: owner }
        : {
            instanceOwner: owner,
            instancePath: [...occurrencePath, localId],
            interactive:
              !!localId &&
              ["button", "iconButton", "link", "menuItem"].includes(
                String(item.type),
              ),
          }),
      destinations: [...destinationMap.values()],
    });
    children.forEach((child, index) =>
      visitTemplate(
        child,
        owner,
        depth + 1,
        path + "." + index,
        kind,
        definitionActions,
        occurrencePath,
        ancestors,
        scopedPaths,
        bindings,
      ),
    );
    if (nestedDefinition && localId && !cyclic && ancestors.size < 32) {
      const base =
        nestedDefinition.value[
          compositionField("component", nestedDefinition.value)
        ];
      if (!isBlueprintCompositionTree(base)) return;
      const variant =
        Array.isArray(nestedDefinition.value.variants) &&
        typeof item.variantId === "string"
          ? nestedDefinition.value.variants.find((entry) =>
              typeof entry === "string"
                ? entry === item.variantId
                : record(entry).id === item.variantId,
            )
          : undefined;
      const outline =
        variant && typeof variant === "object"
          ? resolveComponentVariant(base, record(variant).edits ?? []).children
          : base;
      const nestedActions = new Map<string, readonly ActionRule[]>();
      if (Array.isArray(nestedDefinition.value.interactions))
        for (const entry of nestedDefinition.value.interactions) {
          const rule = record(entry);
          if (typeof rule.source !== "string") continue;
          const actions = nestedActions.get(rule.source) ?? [];
          nestedActions.set(rule.source, [...actions, rule]);
        }
      const nestedAncestors = new Set(ancestors).add(nestedDefinition.identity);
      const nestedOccurrence =
        kind === "template" ? [localId] : [...occurrencePath, localId];
      const nestedPaths = scopedActions(
        nestedDefinition,
        nestedOccurrence,
        kind === "template" ? new Map() : scopedPaths,
      );
      const nestedBindings = collectInstanceBindings(
        item.actionBindings,
        nestedOccurrence,
        kind === "template" ? new Map() : bindings,
      );
      outline.forEach((child, index) =>
        visitTemplate(
          child,
          kind === "template" ? localId : owner,
          depth + 1,
          `${path}.instance.${index}`,
          "instance",
          nestedActions,
          nestedOccurrence,
          nestedAncestors,
          nestedPaths,
          nestedBindings,
        ),
      );
    }
  }
  function visit(items: unknown, depth = 0): void {
    if (!Array.isArray(items)) return;
    for (const item of items) {
      const element = record(item);
      if (typeof element.id !== "string") continue;
      const props = record(element.props);
      const component = record(element.component);
      const definition =
        component.kind === "component" && typeof component.id === "string"
          ? components.get(`component:${component.id}`)
          : undefined;
      const base =
        definition?.value[compositionField("component", definition.value)];
      const baseChildren = isBlueprintCompositionTree(base) ? base : [];
      const variant =
        typeof element.variantId === "string" &&
        Array.isArray(definition?.value.variants)
          ? definition.value.variants.find((item) =>
              typeof item === "string"
                ? item === element.variantId
                : record(item).id === element.variantId,
            )
          : undefined;
      const variantRecord = record(variant);
      const resolved =
        variant && typeof variant === "object"
          ? resolveComponentVariant(baseChildren, variantRecord.edits ?? [])
          : { children: baseChildren, unresolved: [] };
      const definitionActions = new Map<string, readonly ActionRule[]>();
      if (Array.isArray(definition?.value.interactions))
        for (const entry of definition.value.interactions) {
          const rule = record(entry);
          if (typeof rule.source !== "string") continue;
          const actions = definitionActions.get(rule.source) ?? [];
          definitionActions.set(rule.source, [...actions, rule]);
        }
      const kind =
        typeof element.type === "string" ? element.type : "component";
      const label = [
        element.name,
        props.label,
        props.text,
        props.title,
        props.placeholder,
        names.get("component:" + String(component.id)),
        element.id,
      ].find(
        (value): value is string => typeof value === "string" && !!value.trim(),
      )!;
      const order =
        element.order === "newestFirst"
          ? "Newest first"
          : element.order === "oldestFirst"
            ? "Oldest first"
            : "As provided";
      let summary =
        kind === "collection" &&
        typeof element.sourceLabel === "string" &&
        element.sourceLabel.trim()
          ? `${label} · ${element.sourceLabel.trim()} · ${order}`
          : label;
      if (definition && typeof element.variantId === "string") {
        const variantName =
          typeof variant === "string"
            ? variant
            : typeof variantRecord.name === "string"
              ? variantRecord.name
              : element.variantId;
        summary = `${label} · ${variant ? variantName : `Missing variant: ${variantName}`}${resolved.unresolved.length ? " · Unresolved edits" : ""}`;
      }
      const destinations = new Map<
        string,
        ElementRow["destinations"][number]
      >();
      const children = childrenOf(element);
      const expandable =
        !!definition ||
        Array.isArray(element.children) ||
        [
          "div",
          "section",
          "group",
          "container",
          "stack",
          "row",
          "grid",
          "collection",
        ].includes(kind);
      const expanded =
        expandedRows === undefined ||
        expandedRows[JSON.stringify([page.identity, element.id])] === true;
      for (const action of [
        ...actionsOf(element),
        ...(!expanded ? descendantActions(element) : []),
        ...(!expanded && definition ? collapsedInstanceActions(element) : []),
      ]) {
        const key = `${action.kind}:${action.target}`;
        const existing = destinations.get(key);
        if (!existing || existing.conditional) destinations.set(key, action);
      }
      rows.push({
        id: element.id,
        label,
        summary,
        kind,
        depth,
        childCount:
          children.length + (definition ? resolved.children.length : 0),
        expandable,
        expanded,
        destinations: [...destinations.values()],
      });
      if (expanded) {
        if (definition)
          resolved.children.forEach((child, index) =>
            visitTemplate(
              child,
              element.id as string,
              depth + 1,
              String(index),
              "instance",
              definitionActions,
              [element.id as string],
              new Set([definition.identity]),
              scopedActions(definition, [element.id as string], new Map()),
              collectInstanceBindings(element.actionBindings, [
                element.id as string,
              ]),
            ),
          );
        if (
          kind === "collection" &&
          element.itemTemplate &&
          typeof element.itemTemplate === "object" &&
          !Array.isArray(element.itemTemplate)
        ) {
          visitTemplate(element.itemTemplate, element.id, depth + 1, "root");
        }
        visit(children, depth + 1);
      }
    }
  }
  visit(page.value.children);
  return rows;
}

export function projectPageFlow(
  resources: readonly BlueprintResource[],
  entry: string | undefined,
  positions: Readonly<Record<string, { x: number; y: number }>>,
  expandedRows?: Readonly<Record<string, boolean>>,
  mode: PageNodeDisplayMode = "structural",
) {
  const pages = resources.filter((resource) => resource.kind === "page");
  const identities = new Set(pages.map((page) => page.identity));
  const names = new Map(resources.map((item) => [item.identity, item.name]));
  const components = new Map(
    resources
      .filter((item) => item.kind === "component")
      .map((item) => [item.identity, item]),
  );
  const rows = new Map(
    pages.map((page) => [
      page.identity,
      pageRows(page, names, components, expandedRows),
    ]),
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
    const allContent = rows.get(page.identity) ?? [];
    const content = mode === "structural" ? allContent : [];
    const schematic =
      mode === "schematic"
        ? derivePageSchematicBlocks(page, components, PAGE_FLOW_WIDTH)
        : null;
    const height =
      mode === "compact"
        ? 104
        : mode === "schematic" && schematic
          ? schematic.height
          : HEADER + ROW * content.length + 44;
    offsets.set(level, y + height + 46);
    const derivedNav = derivePageNavigation(page.identity, resources);
    return {
      page,
      ...(positions[page.identity] ?? { x: 54 + level * 348, y }),
      rows: content.map((row, index) => ({
        ...row,
        y: HEADER + ROW * index + ROW / 2,
      })),
      schematicBlocks: schematic?.blocks ?? [],
      sectionCount: Array.isArray(page.value.children)
        ? page.value.children.length
        : 0,
      interactionCount: Array.isArray(page.value.interactions)
        ? page.value.interactions.length
        : 0,
      stateCount: Array.isArray(page.value.states)
        ? page.value.states.length
        : 0,
      derivedOutgoing: derivedNav.outgoing,
      height,
    };
  });
  const byIdentity = new Map(nodes.map((node) => [node.page.identity, node]));
  const incomingPages = new Map<string, string[]>();
  for (const node of nodes) {
    for (const link of node.derivedOutgoing) {
      const incoming = incomingPages.get(link.identity) ?? [];
      if (!incoming.includes(node.page.identity))
        incoming.push(node.page.identity);
      incomingPages.set(link.identity, incoming);
    }
  }
  const edges =
    mode === "structural"
      ? nodes.flatMap((node) =>
          node.rows.flatMap((row, index) =>
            row.destinations.flatMap(({ target, conditional, kind }) => {
              const targets =
                target === "__back__"
                  ? (incomingPages.get(node.page.identity) ?? [])
                  : [target];
              return targets.flatMap((resolvedTarget) => {
                const destination = byIdentity.get(resolvedTarget);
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
                    id: JSON.stringify([
                      node.page.identity,
                      index,
                      resolvedTarget,
                      kind,
                    ]),
                    source: node.page.identity,
                    target: resolvedTarget,
                    conditional,
                    kind,
                    x1,
                    y1,
                    x2,
                    y2,
                    path,
                    label: row.label + " → " + destination.page.name,
                  },
                ];
              });
            }),
          ),
        )
      : nodes.flatMap((node) =>
          node.derivedOutgoing.flatMap((link, index) => {
            const destination = byIdentity.get(link.identity);
            if (!destination) return [];
            const x1 = node.x + PAGE_FLOW_WIDTH - 1;
            const y1 = node.y + Math.min(node.height - 20, 44 + index * 14);
            const x2 = destination.x - 6;
            const y2 = destination.y + 37;
            const curve = Math.max(45, Math.abs(x2 - x1) * 0.43);
            const path =
              x2 > x1
                ? `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`
                : `M ${x1} ${y1} C ${x1 + 76} ${y1}, ${x1 + 76} ${node.y - 28}, ${x1} ${node.y - 28} H ${x2 - 24} Q ${x2 - 52} ${node.y - 28} ${x2 - 52} ${y2} H ${x2}`;
            return [
              {
                id: JSON.stringify([
                  node.page.identity,
                  "derived",
                  index,
                  link.identity,
                  link.kind,
                ]),
                source: node.page.identity,
                target: link.identity,
                conditional: link.conditional,
                kind: link.kind,
                x1,
                y1,
                x2,
                y2,
                path,
                label:
                  (link.viaComponent
                    ? `${link.sourceLabel} (${link.viaComponent})`
                    : link.sourceLabel) +
                  " → " +
                  destination.page.name,
              },
            ];
          }),
        );
  return { nodes, edges, entry: first };
}
