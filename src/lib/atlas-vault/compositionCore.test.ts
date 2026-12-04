import assert from "node:assert/strict";
import test from "node:test";

import {
  addBlueprintCompositionElement,
  compositionTreeKeyAction,
  compositionComponentIdentity,
  compositionField,
  componentVariantOptions,
  replaceComponentVariantReferences,
  resolveComponentVariant,
  extractCompositionRange,
  extractCollectionTemplate,
  extractCollectionTemplateRange,
  hasPageStateDependencies,
  extractionStateBindings,
  componentPropOptions,
  componentSlotOptions,
  componentStateOptions,
  setComponentPropOverride,
  setComponentSlotOverride,
  setComponentStateBinding,
  setCompositionVariant,
  duplicateBlueprintCompositionElement,
  moveBlueprintCompositionElement,
  updateBlueprintCompositionElement,
  filterBoardElementKinds,
} from "./compositionCore.ts";

test("binds component state to a page state without changing other bindings", () => {
  assert.deepEqual(
    componentStateOptions(["selected", { id: "busy", name: "Busy" }]),
    [
      { name: "selected", type: "state", inherited: undefined },
      { name: "busy", type: "state", inherited: undefined },
    ],
  );
  const row = {
    id: "tabs",
    stateBindings: { selected: "category", busy: "loading" },
    custom: true,
  };
  assert.deepEqual(setComponentStateBinding(row, "selected", "filter"), {
    ...row,
    stateBindings: { selected: "filter", busy: "loading" },
  });
  assert.deepEqual(setComponentStateBinding(row, "selected", undefined), {
    ...row,
    stateBindings: { busy: "loading" },
  });
  assert.equal(setComponentStateBinding(row, "selected", 42), null);
});

test("extracts a named collection template while preserving its envelope and interaction sources", () => {
  const template = {
    id: "item",
    name: "Post",
    custom: 7,
    children: [{ id: "author", type: "text" }],
  };
  const page = [{ id: "feed", type: "collection", itemTemplate: template }];
  const result = extractCollectionTemplate(
    page,
    [{ id: "rule", source: "author", action: { type: "close" } }],
    "feed",
    "post-card",
    "post-instance",
    "Post card",
  )!;
  assert.deepEqual(result.moved, [{ ...template, type: "group" }]);
  assert.deepEqual(result.children, [
    {
      ...page[0],
      itemTemplate: {
        ...template,
        children: [
          {
            id: "post-instance",
            name: "Post card",
            component: { kind: "component", id: "post-card" },
            props: {},
          },
        ],
      },
    },
  ]);
  assert.deepEqual(result.interactions, [
    {
      id: "rule",
      sourcePath: ["post-instance", "author"],
      action: { type: "close" },
    },
  ]);
  assert.equal(
    extractCollectionTemplate(page, [], "feed", "card", "author", "Card"),
    null,
  );
});

test("extraction binds known page-state references and rejects unknown shapes", () => {
  const row = {
    type: "group",
    children: [
      { type: "collection", filterState: "category" },
      {
        type: "button",
        action: {
          type: "branch",
          state: "attending",
          then: [{ type: "setState", state: "attending", value: true }],
        },
      },
      {
        component: { kind: "component", id: "tabs" },
        stateBindings: { selection: "category" },
      },
    ],
  };
  assert.deepEqual(
    extractionStateBindings(row, [{ id: "category" }, "attending"]),
    {
      states: ["category", "attending"],
      bindings: { category: "category", attending: "attending" },
    },
  );
  assert.equal(extractionStateBindings(row, ["category"]), null);
  assert.equal(
    extractionStateBindings({ action: { type: "setState" } }, ["category"]),
    null,
  );
  assert.equal(
    extractionStateBindings({ type: "state", name: "Own state" }, ["category"]),
    null,
  );
});

test("detects page state usage before extraction", () => {
  assert.equal(
    hasPageStateDependencies(
      { children: [{ type: "collection", filterState: "selected" }] },
      ["selected"],
    ),
    true,
  );
  assert.equal(
    hasPageStateDependencies(
      { action: { type: "setState", state: "selected" } },
      ["selected"],
    ),
    true,
  );
  assert.equal(
    hasPageStateDependencies(
      { children: [{ type: "text", props: { text: "selected" } }] },
      ["selected"],
    ),
    false,
  );
});

test("extraction replaces contiguous siblings and remaps local interaction paths", () => {
  const rows = [
    {
      id: "section",
      type: "section",
      children: [
        { id: "title", type: "text", custom: true },
        {
          id: "link",
          type: "button",
          action: { type: "navigate", target: { kind: "page", id: "search" } },
        },
        { id: "tail", type: "text" },
      ],
    },
  ];
  const rules = [
    {
      id: "one",
      source: "link",
      event: "click",
      action: { type: "navigate", target: { kind: "page", id: "search" } },
      extra: true,
    },
    { id: "two", sourcePath: ["link", "inner"], action: { type: "close" } },
    { id: "other", source: "tail", action: { type: "close" } },
  ];
  const plan = extractCompositionRange(
    rows,
    rules,
    ["title", "link"],
    "header",
    "header-instance",
    "Header",
  )!;
  assert.deepEqual(plan.moved, rows[0]!.children.slice(0, 2));
  assert.deepEqual(plan.children, [
    {
      ...rows[0],
      children: [
        {
          id: "header-instance",
          name: "Header",
          component: { kind: "component", id: "header" },
          props: {},
        },
        rows[0]!.children[2],
      ],
    },
  ]);
  assert.deepEqual(plan.interactions, [
    {
      id: "one",
      event: "click",
      action: rules[0]!.action,
      extra: true,
      sourcePath: ["header-instance", "link"],
    },
    { ...rules[1], sourcePath: ["header-instance", "link", "inner"] },
    rules[2],
  ]);
  assert.equal(
    extractCompositionRange(
      rows,
      rules,
      ["title", "tail"],
      "header",
      "fresh",
      "Header",
    ),
    null,
  );
  assert.equal(
    extractCompositionRange(rows, rules, ["title"], "header", "tail", "Header"),
    null,
  );
});

test("extracts contiguous collection template rows and keeps scoped interactions", () => {
  const rows = [
    {
      id: "feed",
      type: "collection",
      itemTemplate: {
        id: "feed-template",
        name: "Feed item",
        children: [
          { id: "title", type: "text" },
          { id: "open", type: "button" },
          { id: "tail", type: "text" },
        ],
      },
    },
  ];
  const interaction = {
    id: "open-feed-item",
    sourcePath: ["feed", "open"],
    event: "click",
    action: { type: "navigate", target: { kind: "page", id: "detail" } },
  };
  const plan = extractCollectionTemplateRange(
    rows,
    [interaction],
    "feed",
    [
      JSON.stringify(["template-preview", "feed", "root.0"]),
      JSON.stringify(["template-preview", "feed", "root.1"]),
    ],
    "feed-header",
    "feed-instance",
    "Feed header",
  )!;
  assert.deepEqual(plan.moved, [
    { id: "title", type: "text" },
    { id: "open", type: "button" },
  ]);
  assert.deepEqual(
    (plan.children[0]!.itemTemplate as { children: unknown[] }).children,
    [
      {
        id: "feed-instance",
        name: "Feed header",
        component: { kind: "component", id: "feed-header" },
        props: {},
      },
      { id: "tail", type: "text" },
    ],
  );
  assert.deepEqual(plan.interactions, [
    { ...interaction, sourcePath: ["feed", "feed-instance", "open"] },
  ]);
  assert.equal(
    extractCollectionTemplateRange(
      rows,
      [],
      "feed",
      [
        JSON.stringify(["template-preview", "feed", "root.0"]),
        JSON.stringify(["template-preview", "feed", "root.2"]),
      ],
      "feed-header",
      "bad-instance",
      "Feed header",
    ),
    null,
  );
});

test("variant edits inherit new base content and report missing or colliding edits", () => {
  const base = [
    {
      id: "card",
      type: "group",
      children: [
        { id: "title", name: "Title", props: { color: "red", weight: "bold" } },
        { id: "body", name: "Body" },
      ],
    },
    { id: "new-base", name: "New base row" },
  ];
  const edits = [
    {
      type: "update",
      target: "title",
      label: "Headline",
      props: { color: "blue" },
    },
    {
      type: "insertAfter",
      target: "title",
      row: { id: "badge", name: "Badge" },
    },
    { type: "hide", target: "body" },
    { type: "hide", target: "missing" },
    { type: "insertAfter", target: "title", row: { id: "badge" } },
  ];
  const result = resolveComponentVariant(base, edits);
  assert.deepEqual(result.unresolved, [3, 4]);
  assert.deepEqual(result.children, [
    {
      id: "card",
      type: "group",
      children: [
        {
          id: "title",
          name: "Headline",
          props: { color: "blue", weight: "bold" },
        },
        { id: "badge", name: "Badge" },
      ],
    },
    { id: "new-base", name: "New base row" },
  ]);
  assert.equal(base[0]!.children![0]!.name, "Title");
});

test("variant action edits override or remove a base route", () => {
  const base = [
    {
      id: "nav",
      type: "button",
      action: { type: "navigate", target: { kind: "page", id: "home" } },
    },
  ];
  const route = {
    type: "navigate",
    target: { kind: "page", id: "info" },
  };

  assert.deepEqual(
    resolveComponentVariant(base, [
      { type: "action", target: "nav", action: route },
    ]).children[0]!.action,
    route,
  );
  assert.equal(
    "action" in
      resolveComponentVariant(base, [
        { type: "action", target: "nav", action: null },
      ]).children[0]!,
    false,
  );
  assert.deepEqual(base[0]!.action, {
    type: "navigate",
    target: { kind: "page", id: "home" },
  });
});

test("component composition edits retain the established storage field", () => {
  assert.equal(
    compositionField("component", { composition: [{ id: "title" }] }),
    "composition",
  );
  assert.equal(
    compositionField("component", { children: [], composition: [] }),
    "children",
  );
  assert.equal(compositionField("component", {}), "children");
  assert.equal(compositionField("page", { composition: [] }), "children");
  assert.equal(
    compositionField("component", { children: null, composition: [] }),
    "children",
  );
});

test("replaces variant references in nested compositions and template edits without touching other instances", () => {
  const source = {
    children: [
      {
        id: "one",
        component: { kind: "component", id: "card" },
        variantId: "event",
        extra: true,
      },
      {
        id: "feed",
        type: "collection",
        itemTemplate: {
          id: "item",
          children: [
            {
              id: "two",
              component: { kind: "component", id: "card" },
              variantId: "event",
            },
          ],
        },
      },
      {
        id: "other",
        component: { kind: "component", id: "button" },
        variantId: "event",
      },
    ],
    variants: [
      {
        id: "expanded",
        edits: [
          {
            type: "insertAfter",
            row: {
              id: "three",
              component: { kind: "component", id: "card" },
              variantId: "event",
            },
          },
        ],
      },
    ],
  };
  const replaced = replaceComponentVariantReferences(
    source,
    "card",
    "event",
    "news",
  );
  assert.equal(replaced.count, 3);
  const value = replaced.value as typeof source;
  assert.equal(value.children[0]!.variantId, "news");
  assert.equal(value.children[2]!.variantId, "event");
  assert.equal(value.variants[0]!.edits[0]!.row.variantId, "news");
  assert.equal(source.children[0]!.variantId, "event");
  const reset = replaceComponentVariantReferences(source, "card", "event", "");
  assert.equal(
    "variantId" in (reset.value as typeof source).children[0]!,
    false,
  );
});

test("edits declared slot overrides while preserving other slots and occurrence fields", () => {
  assert.deepEqual(
    componentSlotOptions([
      "body",
      { id: "footer", default: "Fallback" },
      "body",
    ]),
    [
      { name: "body", type: "slot", inherited: undefined },
      { name: "footer", type: "slot", inherited: "Fallback" },
    ],
  );
  const row = {
    id: "card",
    slots: { footer: "Old", extension: true },
    props: { title: "Title" },
  };
  const changed = setComponentSlotOverride(row, "footer", ["New"])!;
  assert.deepEqual(changed, {
    ...row,
    slots: { footer: ["New"], extension: true },
  });
  assert.deepEqual(setComponentSlotOverride(changed, "footer", undefined), {
    ...row,
    slots: { extension: true },
  });
  assert.equal(setComponentSlotOverride({ slots: [] }, "footer", "x"), null);
});

test("edits and resets a declared prop without changing other occurrence data", () => {
  const source = {
    id: "card",
    props: { title: "Old", extension: 9 },
    extra: true,
  };
  assert.deepEqual(
    componentPropOptions({ title: { type: "string", default: "Inherited" } }),
    [{ name: "title", type: "string", inherited: "Inherited" }],
  );
  const changed = setComponentPropOverride(source, "title", "New")!;
  assert.deepEqual(changed, {
    ...source,
    props: { title: "New", extension: 9 },
  });
  assert.deepEqual(setComponentPropOverride(changed, "title", undefined), {
    ...source,
    props: { extension: 9 },
  });
  assert.equal(setComponentPropOverride({ props: [] }, "title", "New"), null);
  const special = setComponentPropOverride({}, "__proto__", { safe: true })!;
  assert.equal(Object.hasOwn(special.props as object, "__proto__"), true);
});

test("lists legacy and named variants and preserves occurrence fields when selecting or resetting", () => {
  assert.deepEqual(
    componentVariantOptions([
      "compact",
      { id: "event", name: "Event" },
      { id: "event", name: "Duplicate" },
      null,
    ]),
    [
      { id: "compact", name: "compact" },
      { id: "event", name: "Event" },
    ],
  );
  const source = {
    id: "post",
    component: { kind: "component", id: "card" },
    props: { title: "Hello" },
    extra: true,
  };
  const selected = setCompositionVariant(source, "event");
  assert.deepEqual(selected, { ...source, variantId: "event" });
  assert.deepEqual(setCompositionVariant(selected, ""), source);
});

test("resolves only typed component references", () => {
  assert.equal(
    compositionComponentIdentity({
      component: { kind: "component", id: "header" },
    }),
    "component:header",
  );
  assert.equal(
    compositionComponentIdentity({ component: { kind: "page", id: "header" } }),
    null,
  );
  assert.equal(
    compositionComponentIdentity({ component: { kind: "component", id: "" } }),
    null,
  );
  assert.equal(compositionComponentIdentity({ component: "header" }), null);
});

test("navigates visible rows and expands or collapses their containers", () => {
  const rows = [
    { id: "parent", depth: 0, expandable: true, expanded: true },
    { id: "child", depth: 1, expandable: false, expanded: false },
    { id: "sibling", depth: 0, expandable: true, expanded: false },
  ];
  assert.deepEqual(compositionTreeKeyAction(rows, "parent", "ArrowRight"), {
    type: "focus",
    id: "child",
  });
  assert.deepEqual(compositionTreeKeyAction(rows, "child", "ArrowLeft"), {
    type: "focus",
    id: "parent",
  });
  assert.deepEqual(compositionTreeKeyAction(rows, "child", "ArrowDown"), {
    type: "focus",
    id: "sibling",
  });
  assert.deepEqual(compositionTreeKeyAction(rows, "sibling", "ArrowRight"), {
    type: "toggle",
    id: "sibling",
  });
  assert.deepEqual(compositionTreeKeyAction(rows, "parent", "ArrowLeft"), {
    type: "toggle",
    id: "parent",
  });
  assert.equal(compositionTreeKeyAction(rows, "parent", "ArrowUp"), null);
});

test("duplicates a subtree and remaps only its locally sourced interactions", () => {
  const children = [
    {
      id: "group",
      type: "section",
      custom: { keep: true },
      children: [
        {
          id: "go",
          type: "button",
          action: { type: "navigate", target: { kind: "page", id: "home" } },
        },
        { id: "instance", component: { kind: "component", id: "card" } },
      ],
    },
    { id: "group-copy", type: "text" },
  ];
  const rules = [
    {
      id: "rule",
      source: "go",
      event: "click",
      action: { type: "toggle", state: "open" },
    },
    {
      id: "nested",
      sourcePath: ["instance", "go"],
      action: { type: "navigate", target: { kind: "page", id: "home" } },
    },
    { id: "outside", source: "other" },
  ];
  const result = duplicateBlueprintCompositionElement(children, rules, "group");
  assert.ok(result);
  assert.equal(result.newId, "group-copy-2");
  const copy = result.children[1]!;
  assert.deepEqual(copy.custom, { keep: true });
  assert.equal((copy.children as Array<{ id: string }>)[0]?.id, "go-copy");
  assert.deepEqual(result.interactions[3], {
    ...rules[0],
    id: "rule-copy",
    source: "go-copy",
  });
  assert.deepEqual(result.interactions[4], {
    ...rules[1],
    id: "nested-copy",
    sourcePath: ["instance-copy", "go"],
  });
  assert.equal(result.interactions.length, 5);
  assert.equal(
    duplicateBlueprintCompositionElement(
      [{ id: "a", children: [null] }],
      [],
      "a",
    ),
    null,
  );
});

test("duplicates a collection template with fresh IDs and its local rules", () => {
  const children = [
    {
      id: "feed",
      type: "collection",
      itemTemplate: {
        id: "item",
        name: "Item",
        children: [{ id: "open", type: "button" }],
      },
    },
  ];
  const result = duplicateBlueprintCompositionElement(
    children,
    [{ id: "rule", source: "open", event: "click" }],
    "feed",
  );
  assert.ok(result);
  assert.deepEqual(result.children[1]?.itemTemplate, {
    id: "item-copy",
    name: "Item",
    children: [{ id: "open-copy", type: "button" }],
  });
  assert.deepEqual(result.interactions[1], {
    id: "rule-copy",
    source: "open-copy",
    event: "click",
  });
});

test("element picker searches labels and internal names", () => {
  assert.deepEqual(
    filterBoardElementKinds("component instance").map(([kind]) => kind),
    ["component"],
  );
  assert.deepEqual(
    filterBoardElementKinds("scrollarea").map(([kind]) => kind),
    ["scrollArea"],
  );
  assert.deepEqual(
    ["h1", "h2", "h3", "h4", "h5", "h6", "text", "image", "svg"].map((kind) =>
      filterBoardElementKinds(kind).some(([value]) => value === kind),
    ),
    [true, true, true, true, true, true, true, true, true],
  );
  assert.deepEqual(filterBoardElementKinds("not a primitive"), []);
});

const fixture = [
  { id: "title", type: "heading", props: { text: "Welcome" } },
  {
    id: "group",
    type: "section",
    metadata: { preserved: true },
    children: [{ id: "first", type: "paragraph", props: { text: "One" } }],
  },
  { id: "footer", type: "paragraph", props: { text: "Footer" } },
] as const;

test("adds an element to a selected nested parent without replacing other fields", () => {
  const next = addBlueprintCompositionElement(fixture, "group", {
    id: "second",
    type: "button",
    action: { type: "navigate", target: { kind: "page", id: "home" } },
  });

  assert.deepEqual(next[1]?.metadata, { preserved: true });
  assert.deepEqual(
    (next[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["first", "second"],
  );
  assert.deepEqual(
    fixture[1]?.children?.map((child) => child.id),
    ["first"],
  );
});

test("reorders and removes nested siblings by stable local id", () => {
  const reordered = moveBlueprintCompositionElement(fixture, "first", "down");
  assert.deepEqual(
    reordered.map((item) => item.id),
    ["title", "group", "footer"],
  );
  assert.deepEqual(
    (reordered[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["first"],
  );

  const withSibling = addBlueprintCompositionElement(fixture, "group", {
    id: "second",
    type: "button",
  });
  const moved = moveBlueprintCompositionElement(withSibling, "second", "up");
  assert.deepEqual(
    (moved[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["second", "first"],
  );
  const removed = moveBlueprintCompositionElement(moved, "first", "remove");
  assert.deepEqual(
    (removed[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["second"],
  );
});

test("indents under the previous sibling and outdents after its former parent", () => {
  const indented = moveBlueprintCompositionElement(fixture, "footer", "indent");
  assert.deepEqual(
    indented.map((item) => item.id),
    ["title", "group"],
  );
  assert.deepEqual(
    (indented[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["first", "footer"],
  );

  const outdented = moveBlueprintCompositionElement(
    indented,
    "footer",
    "outdent",
  );
  assert.deepEqual(
    outdented.map((item) => item.id),
    ["title", "group", "footer"],
  );
  assert.deepEqual(
    (outdented[1]?.children as readonly Record<string, unknown>[]).map(
      (child) => child.id,
    ),
    ["first"],
  );
  assert.deepEqual(outdented[1]?.metadata, { preserved: true });
});

test("updates nested element props while retaining its action and custom fields", () => {
  const withButton = addBlueprintCompositionElement(fixture, "group", {
    id: "nested-button",
    type: "button",
    props: { label: "Continue" },
    action: { type: "navigate", target: { kind: "page", id: "home" } },
    custom: { extension: true },
  });
  const updated = updateBlueprintCompositionElement(
    withButton,
    "nested-button",
    (element) => ({
      ...element,
      props: { ...(element.props as Record<string, unknown>), label: "Next" },
    }),
  );
  const nested = (
    updated[1]?.children as readonly Record<string, unknown>[]
  )[1];
  assert.deepEqual(nested?.props, { label: "Next" });
  assert.deepEqual(nested?.action, {
    type: "navigate",
    target: { kind: "page", id: "home" },
  });
  assert.deepEqual(nested?.custom, { extension: true });
  assert.deepEqual(
    (withButton[1]?.children as readonly Record<string, unknown>[])[1]?.props,
    { label: "Continue" },
  );
});

test("ignores unknown ids and operations that cannot be applied", () => {
  assert.deepEqual(
    moveBlueprintCompositionElement(fixture, "group", "indent"),
    fixture,
  );
  assert.deepEqual(
    moveBlueprintCompositionElement(fixture, "missing", "remove"),
    fixture,
  );
  assert.deepEqual(
    moveBlueprintCompositionElement(fixture, "title", "up"),
    fixture,
  );
  assert.deepEqual(
    moveBlueprintCompositionElement(fixture, "title", "outdent"),
    fixture,
  );
  assert.deepEqual(
    addBlueprintCompositionElement(fixture, "missing", { id: "new" }),
    fixture,
  );
});
