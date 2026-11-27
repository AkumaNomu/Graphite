export type BlueprintCompositionOperation =
  "up" | "down" | "indent" | "outdent" | "remove";

export type BlueprintCompositionElement = Readonly<Record<string, unknown>>;

function isElement(value: unknown): value is BlueprintCompositionElement {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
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
