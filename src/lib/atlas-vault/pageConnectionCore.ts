import {
  isBlueprintCompositionTree,
  findCompositionIncludingTemplates,
  updateCompositionIncludingTemplates,
  updateBlueprintCompositionElement,
} from "./compositionCore.ts";

type RecordValue = Readonly<Record<string, unknown>>;

function object(value: unknown): RecordValue | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as RecordValue)
    : null;
}

function findElement(
  items: readonly unknown[],
  id: string,
): RecordValue | null {
  for (const item of items) {
    const value = object(item);
    if (!value) continue;
    if (value.id === id) return value;
    if (Array.isArray(value.children)) {
      const found = findElement(value.children, id);
      if (found) return found;
    }
  }
  return null;
}

export type PageConnectionPatch =
  | { readonly status: "missing" | "unsupported" }
  | { readonly status: "new" | "replace"; readonly patch: RecordValue };

/** Bind a component descendant without modifying its shared definition. */
export function buildInstanceConnectionPatch(
  page: RecordValue,
  path: readonly string[],
  target: { readonly id: string; readonly overlay: boolean },
): PageConnectionPatch {
  if (
    path.length < 2 ||
    path.length > 32 ||
    path.some((part) => typeof part !== "string" || !part)
  )
    return { status: "unsupported" };
  const children = page.children;
  if (!isBlueprintCompositionTree(children)) return { status: "unsupported" };
  const owner = findCompositionIncludingTemplates(children, path[0]!);
  const ref = object(owner?.component);
  if (!owner || ref?.kind !== "component" || typeof ref.id !== "string")
    return { status: "missing" };
  if (
    owner.actionBindings !== undefined &&
    !Array.isArray(owner.actionBindings)
  )
    return { status: "unsupported" };
  const bindings = Array.isArray(owner.actionBindings)
    ? owner.actionBindings
    : [];
  const relativePath = path.slice(1);
  const matches = bindings.flatMap((item, index) => {
    const entry = object(item);
    return entry &&
      (entry.event === undefined || entry.event === "click") &&
      Array.isArray(entry.sourcePath) &&
      JSON.stringify(entry.sourcePath) === JSON.stringify(relativePath)
      ? [{ entry, index }]
      : [];
  });
  if (matches.length > 1) return { status: "unsupported" };
  const previous = matches[0];
  const previousAction = object(previous?.entry.action);
  if (
    previous &&
    (!previousAction ||
      !["navigate", "open"].includes(String(previousAction.type)))
  )
    return { status: "unsupported" };
  const action = {
    ...previousAction,
    type: target.overlay ? "open" : "navigate",
    target: { ...object(previousAction?.target), kind: "page", id: target.id },
  };
  const next = previous
    ? bindings.map((item, index) =>
        index === previous.index ? { ...previous.entry, action } : item,
      )
    : [...bindings, { sourcePath: relativePath, event: "click", action }];
  return {
    status: previous ? "replace" : "new",
    patch: {
      children: updateCompositionIncludingTemplates(
        children,
        path[0]!,
        (item) => ({ ...item, actionBindings: next }),
      ),
    },
  };
}

/** Remove one direct click binding and reveal the inherited action. */
export function resetInstanceConnectionPatch(
  page: RecordValue,
  path: readonly string[],
): PageConnectionPatch {
  const planned = buildInstanceConnectionPatch(page, path, {
    id: "placeholder",
    overlay: false,
  });
  if (planned.status !== "replace")
    return planned.status === "new" ? { status: "missing" } : planned;
  const children = page.children;
  if (!isBlueprintCompositionTree(children)) return { status: "unsupported" };
  const relativePath = path.slice(1);
  return {
    status: "replace",
    patch: {
      children: updateCompositionIncludingTemplates(
        children,
        path[0]!,
        (owner) => ({
          ...owner,
          actionBindings: (owner.actionBindings as unknown[]).filter((item) => {
            const binding = object(item);
            return !(
              binding &&
              (binding.event === undefined || binding.event === "click") &&
              Array.isArray(binding.sourcePath) &&
              JSON.stringify(binding.sourcePath) ===
                JSON.stringify(relativePath)
            );
          }),
        }),
      ),
    },
  };
}

export function pageConnectionTarget(
  page: RecordValue,
  elementId: string,
): string | null {
  const children = Array.isArray(page.children) ? page.children : [];
  const element = findElement(children, elementId);
  if (!element) return null;
  const interactions = Array.isArray(page.interactions)
    ? page.interactions
    : [];
  const sourced = interactions
    .map(object)
    .filter((item) => item?.source === elementId);
  const action =
    element.action === undefined && sourced.length === 1
      ? object(sourced[0]?.action)
      : sourced.length === 0
        ? object(element.action)
        : null;
  const target = object(action?.target);
  return (action?.type === "navigate" || action?.type === "open") &&
    target?.kind === "page" &&
    typeof target.id === "string"
    ? `page:${target.id}`
    : null;
}

/** Edit only one direct navigation rule; never replace unrelated behavior. */
export function buildPageConnectionPatch(
  page: RecordValue,
  elementId: string,
  target: { readonly id: string; readonly overlay: boolean },
): PageConnectionPatch {
  const children = Array.isArray(page.children) ? page.children : [];
  const safeTree = (items: readonly unknown[]): boolean =>
    items.every((item) => {
      const value = object(item);
      return (
        !!value && (!Array.isArray(value.children) || safeTree(value.children))
      );
    });
  if (!safeTree(children)) return { status: "unsupported" };
  const element = findElement(children, elementId);
  if (!element) return { status: "missing" };
  const interactions = Array.isArray(page.interactions)
    ? page.interactions
    : [];
  const sourced = interactions.flatMap((item, index) => {
    const interaction = object(item);
    return interaction?.source === elementId ? [{ interaction, index }] : [];
  });
  const inline = element.action === undefined ? null : object(element.action);
  const canReplace = (action: RecordValue | null): boolean =>
    action?.type === "navigate" || action?.type === "open";
  const action = (previous: RecordValue | null) => ({
    ...previous,
    type: target.overlay ? "open" : "navigate",
    target: { ...object(previous?.target), kind: "page", id: target.id },
  });
  if (element.action === undefined && sourced.length === 0) {
    return {
      status: "new",
      patch: {
        children: updateBlueprintCompositionElement(
          children.filter((item): item is RecordValue => object(item) !== null),
          elementId,
          (item) => ({ ...item, action: action(null) }),
        ),
      },
    };
  }
  if (
    element.action !== undefined &&
    sourced.length === 0 &&
    canReplace(inline)
  ) {
    return {
      status: "replace",
      patch: {
        children: updateBlueprintCompositionElement(
          children.filter((item): item is RecordValue => object(item) !== null),
          elementId,
          (item) => ({ ...item, action: action(inline) }),
        ),
      },
    };
  }
  if (element.action === undefined && sourced.length === 1) {
    const rule = sourced[0]!;
    const existing = object(rule.interaction.action);
    if (canReplace(existing)) {
      return {
        status: "replace",
        patch: {
          interactions: interactions.map((item, index) =>
            index === rule.index
              ? { ...rule.interaction, action: action(existing) }
              : item,
          ),
        },
      };
    }
  }
  return { status: "unsupported" };
}
