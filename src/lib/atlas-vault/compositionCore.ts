export type BlueprintCompositionOperation =
  "up" | "down" | "indent" | "outdent" | "remove";

export type BlueprintCompositionElement = Readonly<Record<string, unknown>>;

/** Components may store their base outline in the legacy composition field. */
export function compositionField(
  kind: string,
  value: Readonly<Record<string, unknown>>,
): "children" | "composition" {
  return kind === "component" &&
    value.children === undefined &&
    value.composition !== undefined
    ? "composition"
    : "children";
}

/** Return the referenced component identity for a local occurrence. */
export function compositionComponentIdentity(
  element: BlueprintCompositionElement,
): string | null {
  const ref = element.component;
  if (!ref || typeof ref !== "object" || Array.isArray(ref)) return null;
  const value = ref as Record<string, unknown>;
  return value.kind === "component" &&
    typeof value.id === "string" &&
    value.id.trim()
    ? `component:${value.id}`
    : null;
}

/** Read legacy string variants and named variant records without rewriting either. */
export function componentVariantOptions(
  value: unknown,
): { id: string; name: string; description?: string }[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  return value.flatMap((item) => {
    const record =
      item && typeof item === "object" && !Array.isArray(item)
        ? (item as Record<string, unknown>)
        : null;
    const id =
      typeof item === "string"
        ? item
        : typeof record?.id === "string"
          ? record.id
          : "";
    if (!id || seen.has(id)) return [];
    seen.add(id);
    const description =
      typeof record?.description === "string" && record.description.trim()
        ? record.description.trim()
        : undefined;
    return [
      {
        id,
        name:
          typeof record?.name === "string" && record.name.trim()
            ? record.name
            : id,
        ...(description ? { description } : {}),
      },
    ];
  });
}

/** Replace one component variant in all local composition occurrences. */
export function replaceComponentVariantReferences(
  value: unknown,
  componentId: string,
  variantId: string,
  replacement: string,
): { value: unknown; count: number } {
  if (Array.isArray(value)) {
    let count = 0;
    const children = value.map((item) => {
      const next = replaceComponentVariantReferences(
        item,
        componentId,
        variantId,
        replacement,
      );
      count += next.count;
      return next.value;
    });
    return { value: children, count };
  }
  if (!value || typeof value !== "object") return { value, count: 0 };
  const element = value as Record<string, unknown>;
  let count = 0;
  let updated = { ...element };
  if (
    compositionComponentIdentity(element) === `component:${componentId}` &&
    element.variantId === variantId
  ) {
    updated = { ...setCompositionVariant(element, replacement) };
    count++;
  }
  for (const key of [
    "children",
    "composition",
    "itemTemplate",
    "variants",
    "edits",
    "row",
  ]) {
    if (element[key] !== undefined) {
      const next = replaceComponentVariantReferences(
        element[key],
        componentId,
        variantId,
        replacement,
      );
      if (next.count) updated[key] = next.value;
      count += next.count;
    }
  }
  return { value: count ? updated : value, count };
}

export function setCompositionVariant(
  element: BlueprintCompositionElement,
  variantId: string,
): BlueprintCompositionElement {
  const updated = { ...element };
  if (variantId) updated.variantId = variantId;
  else delete updated.variantId;
  return updated;
}

export function setCompositionVisibilityCondition(
  element: BlueprintCompositionElement,
  condition: string,
): BlueprintCompositionElement {
  const updated = { ...element };
  if (condition.trim()) updated.visibilityCondition = condition.trim();
  else delete updated.visibilityCondition;
  return updated;
}

/** Declared props and their inherited defaults, without mutating the contract. */
export function componentPropOptions(
  value: unknown,
): { name: string; type: string; inherited: unknown }[] {
  if (!value || typeof value !== "object" || Array.isArray(value)) return [];
  return Object.entries(value).flatMap(([name, item]) => {
    if (!item || typeof item !== "object" || Array.isArray(item)) return [];
    const spec = item as Record<string, unknown>;
    return [
      {
        name,
        type: typeof spec.type === "string" ? spec.type : "unknown",
        inherited: spec.default,
      },
    ];
  });
}

/** Replace one declared override; undefined resets it while unknown props survive. */
export function setComponentPropOverride(
  element: BlueprintCompositionElement,
  name: string,
  value: unknown,
): BlueprintCompositionElement | null {
  if (
    element.props !== undefined &&
    (!element.props ||
      typeof element.props !== "object" ||
      Array.isArray(element.props))
  )
    return null;
  const props: Record<string, unknown> = {
    ...(element.props as Record<string, unknown> | undefined),
  };
  if (value === undefined) delete props[name];
  else
    Object.defineProperty(props, name, {
      value,
      writable: true,
      enumerable: true,
      configurable: true,
    });
  return { ...element, props };
}

/** Preserve legacy slot declarations and expose only identifiable slots. */
export function componentSlotOptions(
  value: unknown,
): { name: string; type: string; inherited: unknown }[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  return value.flatMap((item) => {
    const record =
      item && typeof item === "object" && !Array.isArray(item)
        ? (item as Record<string, unknown>)
        : null;
    const name =
      typeof item === "string"
        ? item
        : typeof record?.id === "string"
          ? record.id
          : typeof record?.name === "string"
            ? record.name
            : "";
    if (!name || seen.has(name)) return [];
    seen.add(name);
    return [{ name, type: "slot", inherited: record?.default }];
  });
}

export function setComponentSlotOverride(
  element: BlueprintCompositionElement,
  name: string,
  value: unknown,
): BlueprintCompositionElement | null {
  const updated = setComponentPropOverride(
    { props: element.slots },
    name,
    value,
  );
  return updated ? { ...element, slots: updated.props } : null;
}

export function componentStateOptions(
  value: unknown,
): { name: string; type: string; inherited: unknown }[] {
  return componentVariantOptions(value).map((item) => ({
    name: item.id,
    type: "state",
    inherited: undefined,
  }));
}

export function setComponentStateBinding(
  element: BlueprintCompositionElement,
  name: string,
  value: unknown,
): BlueprintCompositionElement | null {
  if (value !== undefined && (typeof value !== "string" || !value)) return null;
  const updated = setComponentPropOverride(
    { props: element.stateBindings },
    name,
    value,
  );
  return updated ? { ...element, stateBindings: updated.props } : null;
}

export interface VisibleCompositionRow {
  readonly id: string;
  readonly depth: number;
  readonly expandable: boolean;
  readonly expanded: boolean;
}

export function compositionTreeKeyAction(
  rows: readonly VisibleCompositionRow[],
  id: string,
  key: string,
): { readonly type: "focus" | "toggle"; readonly id: string } | null {
  const index = rows.findIndex((row) => row.id === id);
  const row = rows[index];
  if (!row) return null;
  if (key === "ArrowDown" || key === "ArrowUp") {
    const next = rows[index + (key === "ArrowDown" ? 1 : -1)];
    return next ? { type: "focus", id: next.id } : null;
  }
  if (key === "ArrowRight") {
    if (row.expandable && !row.expanded) return { type: "toggle", id };
    const child = rows[index + 1];
    return child && child.depth > row.depth
      ? { type: "focus", id: child.id }
      : null;
  }
  if (key === "ArrowLeft") {
    if (row.expandable && row.expanded) return { type: "toggle", id };
    for (let previous = index - 1; previous >= 0; previous--) {
      if (rows[previous]!.depth < row.depth)
        return { type: "focus", id: rows[previous]!.id };
    }
  }
  return null;
}

export const BOARD_ELEMENT_KINDS = [
  ["div", "Div"],
  ["group", "Group"],
  ["h1", "Heading 1"],
  ["h2", "Heading 2"],
  ["h3", "Heading 3"],
  ["h4", "Heading 4"],
  ["h5", "Heading 5"],
  ["h6", "Heading 6"],
  ["heading", "Heading"],
  ["text", "Text"],
  ["image", "Image"],
  ["svg", "SVG image"],
  ["icon", "Icon"],
  ["button", "Action"],
  ["back", "BACK · Previous page"],
  ["collection", "Collection"],
  ["state", "State"],
  ["component", "Component instance"],
  ["stack", "Stack"],
  ["row", "Row"],
  ["grid", "Grid"],
  ["container", "Container"],
  ["split", "Split"],
  ["scrollArea", "Scroll area"],
  ["paragraph", "Paragraph"],
  ["caption", "Caption"],
  ["label", "Label"],
  ["richText", "Rich text"],
  ["iconButton", "Icon button"],
  ["link", "Link"],
  ["menuItem", "Menu item"],
  ["textInput", "Text input"],
  ["search", "Search"],
  ["textarea", "Textarea"],
  ["select", "Select"],
  ["checkbox", "Checkbox"],
  ["radio", "Radio"],
  ["switch", "Switch"],
  ["slider", "Slider"],
  ["form", "Form"],
  ["card", "Card"],
  ["list", "List"],
  ["table", "Table"],
  ["avatar", "Avatar"],
  ["badge", "Badge"],
  ["header", "Header"],
  ["navigation", "Navigation"],
  ["bottomNavigation", "Bottom navigation"],
  ["tabs", "Tabs"],
  ["breadcrumbs", "Breadcrumbs"],
  ["modal", "Modal"],
  ["drawer", "Drawer"],
  ["popover", "Popover"],
  ["tooltip", "Tooltip"],
  ["loading", "Loading"],
  ["empty", "Empty"],
  ["error", "Error"],
  ["notification", "Notification"],
  ["progress", "Progress"],
] as const;

export function filterBoardElementKinds(query: string) {
  const term = query.trim().toLowerCase();
  return BOARD_ELEMENT_KINDS.filter(([value, label]) =>
    `${value} ${label}`.toLowerCase().includes(term),
  );
}

function isElement(value: unknown): value is BlueprintCompositionElement {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

export function isBlueprintCompositionTree(
  value: unknown,
): value is BlueprintCompositionElement[] {
  return (
    Array.isArray(value) &&
    value.every(
      (item) =>
        isElement(item) &&
        (item.children === undefined ||
          isBlueprintCompositionTree(item.children)),
    )
  );
}

function childrenOf(
  element: BlueprintCompositionElement,
): BlueprintCompositionElement[] {
  return Array.isArray(element.children)
    ? element.children.filter(isElement)
    : [];
}

function findPath(
  items: readonly BlueprintCompositionElement[],
  id: string,
  prefix: readonly number[] = [],
): number[] | null {
  for (let index = 0; index < items.length; index += 1) {
    const item = items[index];
    if (!item) continue;
    const path = [...prefix, index];
    if (item.id === id) return path;
    const nestedPath = findPath(childrenOf(item), id, path);
    if (nestedPath) return nestedPath;
  }
  return null;
}

function listAtPath(
  items: readonly BlueprintCompositionElement[],
  path: readonly number[],
): readonly BlueprintCompositionElement[] | null {
  if (path.length === 0) return items;
  const [index, ...rest] = path;
  const parent = index === undefined ? undefined : items[index];
  return parent ? listAtPath(childrenOf(parent), rest) : null;
}

function replaceListAtPath(
  items: readonly BlueprintCompositionElement[],
  path: readonly number[],
  replacement: readonly BlueprintCompositionElement[],
): BlueprintCompositionElement[] {
  if (path.length === 0) return [...replacement];
  const [index, ...rest] = path;
  if (index === undefined || !items[index]) return [...items];
  return items.map((item, itemIndex) =>
    itemIndex === index
      ? {
          ...item,
          children: replaceListAtPath(childrenOf(item), rest, replacement),
        }
      : item,
  );
}

function insertAfter(
  items: readonly BlueprintCompositionElement[],
  index: number,
  element: BlueprintCompositionElement,
): BlueprintCompositionElement[] {
  const next = [...items];
  next.splice(index + 1, 0, element);
  return next;
}

/** Replace contiguous sibling rows with an instance and move their sourced rules through it. */
export function extractCompositionRange(
  children: readonly BlueprintCompositionElement[],
  interactions: readonly unknown[],
  rowIds: readonly string[],
  componentId: string,
  instanceId: string,
  instanceName: string,
): {
  children: BlueprintCompositionElement[];
  moved: BlueprintCompositionElement[];
  interactions: unknown[];
} | null {
  if (
    !rowIds.length ||
    !componentId ||
    !instanceId ||
    !instanceName.trim() ||
    !isBlueprintCompositionTree(children)
  )
    return null;
  const ids = new Set<string>();
  const collect = (
    nodes: readonly BlueprintCompositionElement[],
    target: Set<string>,
  ): boolean =>
    nodes.every((node) => {
      if (typeof node.id !== "string" || !node.id || target.has(node.id))
        return false;
      target.add(node.id);
      if (
        node.children !== undefined &&
        (!isBlueprintCompositionTree(node.children) ||
          !collect(node.children, target))
      )
        return false;
      if (
        node.itemTemplate !== undefined &&
        (!isElement(node.itemTemplate) || !collect([node.itemTemplate], target))
      )
        return false;
      return true;
    });
  if (
    !collect(children, ids) ||
    ids.has(instanceId) ||
    new Set(rowIds).size !== rowIds.length
  )
    return null;
  const paths = rowIds.map((id) => findPath(children, id));
  if (paths.some((path) => !path)) return null;
  const first = paths[0]!;
  const parentPath = first.slice(0, -1);
  const siblings = listAtPath(children, parentPath);
  if (
    !siblings ||
    paths.some(
      (path) =>
        JSON.stringify(path!.slice(0, -1)) !== JSON.stringify(parentPath),
    )
  )
    return null;
  const indexes = paths.map((path) => path!.at(-1)!).sort((a, b) => a - b);
  if (indexes.some((index, position) => index !== indexes[0]! + position))
    return null;
  const moved = siblings.slice(indexes[0]!, indexes[0]! + indexes.length);
  const movedIds = new Set<string>();
  if (!collect(moved, movedIds)) return null;
  if (
    interactions.some(
      (value) =>
        isElement(value) &&
        typeof value.source === "string" &&
        movedIds.has(value.source) &&
        value.sourcePath !== undefined,
    )
  )
    return null;
  const instance = {
    id: instanceId,
    name: instanceName.trim(),
    component: { kind: "component", id: componentId },
    props: {},
  };
  const replacement = [...siblings];
  replacement.splice(indexes[0]!, indexes.length, instance);
  const updatedInteractions = interactions.map((value) => {
    if (!isElement(value)) return value;
    if (typeof value.source === "string" && movedIds.has(value.source)) {
      const { source, ...rest } = value;
      return { ...rest, sourcePath: [instanceId, source] };
    }
    if (
      Array.isArray(value.sourcePath) &&
      typeof value.sourcePath[0] === "string" &&
      movedIds.has(value.sourcePath[0])
    )
      return { ...value, sourcePath: [instanceId, ...value.sourcePath] };
    return value;
  });
  return {
    children: replaceListAtPath(children, parentPath, replacement),
    moved: [...moved],
    interactions: updatedInteractions,
  };
}

/** Extract a collection's named template while preserving its envelope and local ID. */
export function extractCollectionTemplate(
  children: readonly BlueprintCompositionElement[],
  interactions: readonly unknown[],
  collectionId: string,
  componentId: string,
  instanceId: string,
  instanceName: string,
): {
  children: BlueprintCompositionElement[];
  moved: BlueprintCompositionElement[];
  interactions: unknown[];
} | null {
  if (!isBlueprintCompositionTree(children) || !instanceId) return null;
  let collision = false;
  const scan = (value: unknown): void => {
    if (Array.isArray(value)) {
      value.forEach(scan);
      return;
    }
    if (!isElement(value)) return;
    if (value.id === instanceId) collision = true;
    scan(value.children);
    scan(value.itemTemplate);
  };
  scan(children);
  if (collision) return null;
  const path = findPath(children, collectionId);
  const list = path && listAtPath(children, path.slice(0, -1));
  const collection = path && list?.[path.at(-1)!];
  const template =
    collection && isElement(collection.itemTemplate)
      ? collection.itemTemplate
      : null;
  if (
    !collection ||
    collection.type !== "collection" ||
    !template ||
    typeof template.id !== "string" ||
    typeof template.name !== "string" ||
    !isBlueprintCompositionTree(template.children)
  )
    return null;
  const extracted = extractCompositionRange(
    [template],
    interactions,
    [template.id],
    componentId,
    instanceId,
    instanceName,
  );
  if (!extracted) return null;
  const updated = updateBlueprintCompositionElement(
    children,
    collectionId,
    (row) => ({
      ...row,
      itemTemplate: { ...template, children: extracted.children },
    }),
  );
  const moved = extracted.moved.map((row) =>
    row.type === undefined ? { ...row, type: "group" } : row,
  );
  return { children: updated, moved, interactions: extracted.interactions };
}

/** Extract contiguous preview rows from a collection template. */
export function extractCollectionTemplateRange(
  children: readonly BlueprintCompositionElement[],
  interactions: readonly unknown[],
  collectionId: string,
  rowIds: readonly string[],
  componentId: string,
  instanceId: string,
  instanceName: string,
): {
  children: BlueprintCompositionElement[];
  moved: BlueprintCompositionElement[];
  interactions: unknown[];
} | null {
  if (!isBlueprintCompositionTree(children) || !rowIds.length) return null;
  const collectionPath = findPath(children, collectionId);
  const collectionList =
    collectionPath && listAtPath(children, collectionPath.slice(0, -1));
  const collection = collectionPath && collectionList?.[collectionPath.at(-1)!];
  const template =
    collection && isElement(collection.itemTemplate)
      ? collection.itemTemplate
      : null;
  if (
    !collection ||
    collection.type !== "collection" ||
    !template ||
    !isBlueprintCompositionTree(template.children)
  )
    return null;

  const parsed = rowIds.map((id) => {
    try {
      const value: unknown = JSON.parse(id);
      if (
        !Array.isArray(value) ||
        value.length !== 3 ||
        value[0] !== "template-preview" ||
        value[1] !== collectionId ||
        typeof value[2] !== "string" ||
        !value[2].startsWith("root.")
      )
        return null;
      const path = value[2].slice(5).split(".").map(Number);
      return path.length && path.every(Number.isInteger) ? path : null;
    } catch {
      return null;
    }
  });
  if (parsed.some((path) => !path)) return null;
  const indexes = parsed as number[][];
  const getAt = (
    path: readonly number[],
  ): BlueprintCompositionElement | null => {
    let list = template.children as BlueprintCompositionElement[];
    let item: BlueprintCompositionElement | undefined;
    for (let i = 0; i < path.length; i += 1) {
      item = list[path[i]!];
      if (!item) return null;
      if (i < path.length - 1) list = childrenOf(item);
    }
    return item ?? null;
  };
  const localIds = indexes.map((path) => {
    const id = getAt(path)?.id;
    return typeof id === "string" ? id : "";
  });
  if (localIds.some((id) => !id)) return null;
  const extracted = extractCompositionRange(
    template.children,
    [],
    localIds,
    componentId,
    instanceId,
    instanceName,
  );
  if (!extracted) return null;

  const movedIds = new Set<string>();
  const collectMoved = (rows: readonly BlueprintCompositionElement[]): void => {
    for (const row of rows) {
      if (typeof row.id === "string") movedIds.add(row.id);
      collectMoved(childrenOf(row));
    }
  };
  collectMoved(extracted.moved);
  const nextInteractions = interactions.map((value) => {
    if (!isElement(value)) return value;
    if (typeof value.source === "string" && movedIds.has(value.source)) {
      const { source, ...rest } = value;
      return { ...rest, sourcePath: [collectionId, instanceId, source] };
    }
    if (Array.isArray(value.sourcePath)) {
      const path = value.sourcePath;
      const at = path.findIndex(
        (part, index) =>
          part === collectionId &&
          typeof path[index + 1] === "string" &&
          movedIds.has(path[index + 1] as string),
      );
      if (at >= 0) {
        const next = [...path];
        next.splice(at + 1, 0, instanceId);
        return { ...value, sourcePath: next };
      }
    }
    return value;
  });
  const updated = updateBlueprintCompositionElement(
    children,
    collectionId,
    (row) => ({
      ...row,
      itemTemplate: { ...template, children: extracted.children },
    }),
  );
  return {
    children: updated,
    moved: extracted.moved,
    interactions: nextInteractions,
  };
}

/** Identify page-state references that extraction cannot yet migrate safely. */
export function hasPageStateDependencies(
  value: unknown,
  states: unknown,
): boolean {
  const names = new Set(
    Array.isArray(states)
      ? states.flatMap((state) =>
          typeof state === "string"
            ? [state]
            : isElement(state) && typeof state.id === "string"
              ? [state.id]
              : [],
        )
      : [],
  );
  const visit = (item: unknown): boolean => {
    if (Array.isArray(item)) return item.some(visit);
    if (!isElement(item)) return false;
    if (
      ["state", "setState", "toggle", "branch"].includes(String(item.type)) ||
      (item.kind === "state" && typeof item.id === "string") ||
      (typeof item.filterState === "string" && item.filterState.length > 0)
    )
      return true;
    return Object.entries(item).some(
      ([key, nested]) =>
        (["state", "stateId", "stateRef"].includes(key) &&
          typeof nested === "string" &&
          names.has(nested)) ||
        visit(nested),
    );
  };
  return visit(value);
}

/** Build occurrence bindings for known page-state references without rewriting moved data. */
export function extractionStateBindings(
  value: unknown,
  states: unknown,
): { states: string[]; bindings: Record<string, string> } | null {
  const declared = new Set(
    Array.isArray(states)
      ? states.flatMap((state) =>
          typeof state === "string"
            ? [state]
            : isElement(state) && typeof state.id === "string"
              ? [state.id]
              : [],
        )
      : [],
  );
  const used = new Set<string>();
  let valid = true;
  const hasStateRef = (item: unknown): boolean =>
    Array.isArray(item)
      ? item.some(hasStateRef)
      : isElement(item) &&
        Object.entries(item).some(
          ([key, nested]) =>
            (["state", "stateId", "stateRef"].includes(key) &&
              typeof nested === "string" &&
              !!nested) ||
            hasStateRef(nested),
        );
  const add = (id: unknown): void => {
    if (typeof id !== "string" || !id || !declared.has(id)) valid = false;
    else used.add(id);
  };
  const visit = (item: unknown): void => {
    if (Array.isArray(item)) {
      item.forEach(visit);
      return;
    }
    if (!isElement(item)) return;
    if (item.type === "state" || item.kind === "state") valid = false;
    if (
      ["setState", "toggle"].includes(String(item.type)) &&
      item.state === undefined &&
      item.stateId === undefined
    )
      valid = false;
    if (item.type === "branch" && !hasStateRef(item)) valid = false;
    for (const [key, nested] of Object.entries(item)) {
      if (
        ["state", "stateId", "stateRef", "filterState"].includes(key) &&
        nested !== null &&
        nested !== ""
      )
        add(nested);
      else if (key === "stateBindings") {
        if (!isElement(nested)) valid = false;
        else for (const binding of Object.values(nested)) add(binding);
      } else visit(nested);
    }
  };
  visit(value);
  if (!valid) return null;
  const list = [...used];
  return {
    states: list,
    bindings: Object.fromEntries(list.map((id) => [id, id])),
  };
}

/** Resolve ordered variant edits over the current base; malformed edits remain unresolved. */
export function resolveComponentVariant(
  base: readonly BlueprintCompositionElement[],
  edits: unknown,
): { children: BlueprintCompositionElement[]; unresolved: number[] } {
  let children = [...base];
  const unresolved: number[] = [];
  if (!Array.isArray(edits)) return { children, unresolved: [-1] };
  const ids = new Set<string>();
  const collect = (nodes: readonly BlueprintCompositionElement[]): boolean =>
    nodes.every((node) => {
      if (typeof node.id !== "string" || !node.id || ids.has(node.id))
        return false;
      ids.add(node.id);
      return (
        node.children === undefined ||
        (isBlueprintCompositionTree(node.children) && collect(node.children))
      );
    });
  if (!isBlueprintCompositionTree(children) || !collect(children))
    return { children, unresolved: [-1] };
  edits.forEach((raw, index) => {
    if (
      !isElement(raw) ||
      typeof raw.target !== "string" ||
      typeof raw.type !== "string"
    ) {
      unresolved.push(index);
      return;
    }
    const path = findPath(children, raw.target);
    if (!path) {
      unresolved.push(index);
      return;
    }
    const siblingPath = path.slice(0, -1);
    const siblings = listAtPath(children, siblingPath);
    const at = path.at(-1);
    if (!siblings || at === undefined) {
      unresolved.push(index);
      return;
    }
    if (raw.type === "hide") {
      children = replaceListAtPath(
        children,
        siblingPath,
        siblings.filter((_, i) => i !== at),
      );
    } else if (
      raw.type === "update" &&
      (typeof raw.label === "string" || isElement(raw.props)) &&
      (raw.props === undefined || isElement(raw.props))
    ) {
      children = updateBlueprintCompositionElement(
        children,
        raw.target,
        (row) => {
          const updated = {
            ...row,
            ...(typeof raw.label === "string" ? { name: raw.label } : {}),
            ...(isElement(raw.props)
              ? {
                  props: {
                    ...(isElement(row.props) ? row.props : {}),
                    ...raw.props,
                  },
                }
              : {}),
          };
          return updated;
        },
      );
    } else if (
      raw.type === "action" &&
      (raw.action === null || isElement(raw.action))
    ) {
      children = updateBlueprintCompositionElement(
        children,
        raw.target,
        (row) => {
          const updated = { ...row };
          if (raw.action === null) delete updated.action;
          else updated.action = raw.action;
          return updated;
        },
      );
    } else if (
      raw.type === "insertAfter" &&
      isElement(raw.row) &&
      isBlueprintCompositionTree([raw.row])
    ) {
      const before = new Set(ids);
      if (!collect([raw.row])) {
        ids.clear();
        before.forEach((id) => ids.add(id));
        unresolved.push(index);
        return;
      }
      children = replaceListAtPath(
        children,
        siblingPath,
        insertAfter(siblings, at, raw.row),
      );
    } else unresolved.push(index);
  });
  return { children, unresolved };
}

/** Duplicate a local subtree and its explicitly sourced rules without changing references. */
export function duplicateBlueprintCompositionElement(
  items: readonly BlueprintCompositionElement[],
  interactions: readonly unknown[],
  id: string,
): {
  children: BlueprintCompositionElement[];
  interactions: unknown[];
  newId: string;
} | null {
  const occupied = new Set<string>();
  const collect = (nodes: readonly BlueprintCompositionElement[]): boolean =>
    nodes.every((node) => {
      if (typeof node.id !== "string" || !node.id || occupied.has(node.id))
        return false;
      occupied.add(node.id);
      if (
        node.children !== undefined &&
        (!Array.isArray(node.children) ||
          !node.children.every(isElement) ||
          !collect(node.children))
      )
        return false;
      if (
        node.itemTemplate !== undefined &&
        (!isElement(node.itemTemplate) || !collect([node.itemTemplate]))
      )
        return false;
      return true;
    });
  if (!collect(items)) return null;
  for (const item of interactions)
    if (isElement(item) && typeof item.id === "string") occupied.add(item.id);
  const path = findPath(items, id);
  if (!path) return null;
  const index = path.at(-1);
  const list = listAtPath(items, path.slice(0, -1));
  const original = index === undefined ? undefined : list?.[index];
  if (!original || index === undefined || !list) return null;
  const fresh = (base: string) => {
    const stem = `${base.slice(0, 80)}-copy`;
    let result = stem;
    let suffix = 2;
    while (occupied.has(result)) result = `${stem}-${suffix++}`;
    occupied.add(result);
    return result;
  };
  const ids = new Map<string, string>();
  const clone = (
    element: BlueprintCompositionElement,
  ): BlueprintCompositionElement => {
    const oldId = element.id as string;
    const newId = fresh(oldId);
    ids.set(oldId, newId);
    return {
      ...element,
      id: newId,
      ...(Array.isArray(element.children)
        ? { children: childrenOf(element).map(clone) }
        : {}),
      ...(isElement(element.itemTemplate)
        ? { itemTemplate: clone(element.itemTemplate) }
        : {}),
    };
  };
  const copy = clone(original);
  const copiedRules = interactions.flatMap((item) => {
    if (!isElement(item)) return [];
    const source =
      typeof item.source === "string" ? ids.get(item.source) : undefined;
    const path = Array.isArray(item.sourcePath) ? item.sourcePath : null;
    const occurrence =
      path && typeof path[0] === "string" ? ids.get(path[0]) : undefined;
    if (!source && !occurrence) return [];
    return [
      {
        ...item,
        id: fresh(typeof item.id === "string" ? item.id : "interaction"),
        ...(source ? { source } : {}),
        ...(occurrence && path
          ? { sourcePath: [occurrence, ...path.slice(1)] }
          : {}),
      },
    ];
  });
  return {
    children: replaceListAtPath(
      items,
      path.slice(0, -1),
      insertAfter(list, index, copy),
    ),
    interactions: [...interactions, ...copiedRules],
    newId: copy.id as string,
  };
}

export function addBlueprintCompositionElement(
  items: readonly BlueprintCompositionElement[],
  parentId: string | null,
  element: BlueprintCompositionElement,
): BlueprintCompositionElement[] {
  if (parentId === null) return [...items, element];
  const path = findPath(items, parentId);
  if (!path) return [...items];

  const updateChildren = (
    current: readonly BlueprintCompositionElement[],
    depth: number,
  ): BlueprintCompositionElement[] =>
    current.map((item, index) => {
      if (index !== path[depth]) return item;
      const children = childrenOf(item);
      if (depth === path.length - 1) {
        return { ...item, children: [...children, element] };
      }
      return { ...item, children: updateChildren(children, depth + 1) };
    });

  return updateChildren(items, 0);
}

export function updateBlueprintCompositionElement(
  items: readonly BlueprintCompositionElement[],
  id: string,
  update: (element: BlueprintCompositionElement) => BlueprintCompositionElement,
): BlueprintCompositionElement[] {
  const path = findPath(items, id);
  if (!path) return [...items];

  const updateAtPath = (
    current: readonly BlueprintCompositionElement[],
    depth: number,
  ): BlueprintCompositionElement[] =>
    current.map((item, index) => {
      if (index !== path[depth]) return item;
      if (depth === path.length - 1) return update(item);
      return {
        ...item,
        children: updateAtPath(childrenOf(item), depth + 1),
      };
    });

  return updateAtPath(items, 0);
}

/** Update a page-local row, including rows owned by collection templates. */
export function updateCompositionIncludingTemplates(
  items: readonly BlueprintCompositionElement[],
  id: string,
  update: (element: BlueprintCompositionElement) => BlueprintCompositionElement,
): BlueprintCompositionElement[] {
  return items.map((item) => {
    if (item.id === id) return update(item);
    const children = isBlueprintCompositionTree(item.children)
      ? updateCompositionIncludingTemplates(item.children, id, update)
      : item.children;
    const template = isElement(item.itemTemplate)
      ? updateCompositionIncludingTemplates([item.itemTemplate], id, update)[0]
      : item.itemTemplate;
    return {
      ...item,
      ...(children === undefined ? {} : { children }),
      ...(template === undefined ? {} : { itemTemplate: template }),
    };
  });
}

export function findCompositionIncludingTemplates(
  items: readonly BlueprintCompositionElement[],
  id: string,
): BlueprintCompositionElement | null {
  const found: BlueprintCompositionElement[] = [];
  const visit = (nodes: readonly BlueprintCompositionElement[]): void => {
    for (const item of nodes) {
      if (item.id === id) found.push(item);
      if (isBlueprintCompositionTree(item.children)) visit(item.children);
      if (isElement(item.itemTemplate)) visit([item.itemTemplate]);
    }
  };
  visit(items);
  return found.length === 1 ? found[0]! : null;
}

export function moveBlueprintCompositionElement(
  items: readonly BlueprintCompositionElement[],
  id: string,
  operation: BlueprintCompositionOperation,
): BlueprintCompositionElement[] {
  const path = findPath(items, id);
  if (!path) return [...items];
  const itemIndex = path.at(-1);
  const listPath = path.slice(0, -1);
  const siblings = listAtPath(items, listPath);
  if (!siblings || itemIndex === undefined || !siblings[itemIndex]) {
    return [...items];
  }

  if (operation === "up" || operation === "down") {
    const nextIndex = itemIndex + (operation === "up" ? -1 : 1);
    if (nextIndex < 0 || nextIndex >= siblings.length) return [...items];
    const reordered = [...siblings];
    [reordered[itemIndex], reordered[nextIndex]] = [
      reordered[nextIndex]!,
      reordered[itemIndex]!,
    ];
    return replaceListAtPath(items, listPath, reordered);
  }

  if (operation === "remove") {
    const remaining = [...siblings];
    remaining.splice(itemIndex, 1);
    return replaceListAtPath(items, listPath, remaining);
  }

  if (operation === "indent") {
    if (itemIndex === 0) return [...items];
    const previous = siblings[itemIndex - 1];
    const current = siblings[itemIndex];
    if (!previous || !current) return [...items];
    const containers = new Set([
      "div",
      "section",
      "group",
      "container",
      "stack",
      "row",
      "grid",
      "split",
      "scrollArea",
      "form",
      "card",
      "list",
      "table",
      "header",
      "navigation",
      "bottomNavigation",
      "tabs",
      "breadcrumbs",
      "modal",
      "drawer",
      "popover",
      "tooltip",
      "collection",
    ]);
    if (
      previous.component !== undefined ||
      !(
        Array.isArray(previous.children) ||
        (typeof previous.type === "string" && containers.has(previous.type))
      )
    )
      return [...items];
    const nextSiblings = [...siblings];
    nextSiblings[itemIndex - 1] = {
      ...previous,
      children: [...childrenOf(previous), current],
    };
    nextSiblings.splice(itemIndex, 1);
    return replaceListAtPath(items, listPath, nextSiblings);
  }

  if (path.length < 2) return [...items];
  const parentIndex = path.at(-2);
  if (parentIndex === undefined) return [...items];
  const parentListPath = path.slice(0, -2);
  const parentSiblings = listAtPath(items, parentListPath);
  const parent = parentSiblings?.[parentIndex];
  const current = siblings[itemIndex];
  if (!parentSiblings || !parent || !current) return [...items];

  const remainingChildren = [...siblings];
  remainingChildren.splice(itemIndex, 1);
  const updatedSiblings = [...parentSiblings];
  updatedSiblings[parentIndex] = { ...parent, children: remainingChildren };
  const nextParentList = insertAfter(updatedSiblings, parentIndex, current);
  return replaceListAtPath(items, parentListPath, nextParentList);
}
