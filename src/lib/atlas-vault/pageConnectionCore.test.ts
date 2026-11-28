import assert from "node:assert/strict";
import test from "node:test";
import {
  buildPageConnectionPatch,
  buildInstanceConnectionPatch,
  resetInstanceConnectionPatch,
  pageConnectionTarget,
} from "./pageConnectionCore.ts";

test("reset removes only the targeted direct navigation binding", () => {
  const page = {
    children: [
      {
        id: "card",
        component: { kind: "component", id: "card" },
        extra: true,
        actionBindings: [
          {
            sourcePath: ["open"],
            event: "click",
            action: {
              type: "navigate",
              target: { kind: "page", id: "target" },
            },
          },
          {
            sourcePath: ["open"],
            event: "change",
            action: { type: "setState" },
          },
          {
            sourcePath: ["other"],
            event: "click",
            action: { type: "navigate", target: { kind: "page", id: "other" } },
          },
        ],
      },
    ],
  };
  const reset = resetInstanceConnectionPatch(page, ["card", "open"]);
  assert.equal(reset.status, "replace");
  if (reset.status !== "replace") return;
  assert.deepEqual(reset.patch.children, [
    {
      ...page.children[0],
      actionBindings: page.children[0]!.actionBindings.slice(1),
    },
  ]);
  assert.equal(
    resetInstanceConnectionPatch(page, ["card", "missing"]).status,
    "missing",
  );
  const complex = {
    children: [
      {
        ...page.children[0],
        actionBindings: [
          { sourcePath: ["open"], event: "click", action: { type: "branch" } },
        ],
      },
    ],
  };
  assert.equal(
    resetInstanceConnectionPatch(complex, ["card", "open"]).status,
    "unsupported",
  );
});

test("binds a component occurrence inside an item template without touching the envelope", () => {
  const page = {
    children: [
      {
        id: "feed",
        type: "collection",
        itemTemplate: {
          id: "item",
          name: "Post",
          custom: 1,
          children: [
            {
              id: "instance",
              component: { kind: "component", id: "post" },
              props: {},
            },
          ],
        },
      },
    ],
  };
  const result = buildInstanceConnectionPatch(page, ["instance", "open"], {
    id: "detail",
    overlay: false,
  });
  assert.equal(result.status, "new");
  if (result.status !== "new") return;
  const children = result.patch.children as typeof page.children;
  assert.equal(children[0]!.itemTemplate.custom, 1);
  assert.deepEqual(
    (children[0]!.itemTemplate.children[0] as Record<string, unknown>)
      .actionBindings,
    [
      {
        sourcePath: ["open"],
        event: "click",
        action: { type: "navigate", target: { kind: "page", id: "detail" } },
      },
    ],
  );
  const reset = resetInstanceConnectionPatch({ children }, [
    "instance",
    "open",
  ]);
  assert.equal(reset.status, "replace");
});

test("connects only the selected component occurrence and preserves unrelated bindings", () => {
  const page = {
    children: [
      {
        id: "one",
        component: { kind: "component", id: "card" },
        actionBindings: [
          {
            sourcePath: ["button"],
            event: "change",
            action: { type: "setState" },
            extra: true,
          },
        ],
      },
      { id: "two", component: { kind: "component", id: "card" } },
    ],
  };
  const result = buildInstanceConnectionPatch(
    page,
    ["one", "nested", "button"],
    { id: "target", overlay: true },
  );
  assert.equal(result.status, "new");
  if (result.status !== "new") return;
  assert.deepEqual(result.patch.children, [
    {
      ...page.children[0],
      actionBindings: [
        ...page.children[0]!.actionBindings!,
        {
          sourcePath: ["nested", "button"],
          event: "click",
          action: { type: "open", target: { kind: "page", id: "target" } },
        },
      ],
    },
    page.children[1],
  ]);
  const next = buildInstanceConnectionPatch(
    { children: result.patch.children },
    ["one", "nested", "button"],
    { id: "other", overlay: false },
  );
  assert.equal(next.status, "replace");
  assert.equal(
    buildInstanceConnectionPatch(
      {
        children: [
          {
            ...page.children[0],
            actionBindings: [
              {
                sourcePath: ["button"],
                event: "click",
                action: { type: "setState" },
              },
            ],
          },
        ],
      },
      ["one", "button"],
      { id: "other", overlay: false },
    ).status,
    "unsupported",
  );
  assert.equal(
    buildInstanceConnectionPatch({ children: [null] }, ["one", "button"], {
      id: "other",
      overlay: false,
    }).status,
    "unsupported",
  );
});

test("connects an unbound nested action without changing unrelated fields", () => {
  const page = {
    children: [
      {
        id: "group",
        extra: 1,
        children: [{ id: "button", props: { text: "Search" } }],
      },
    ],
  };
  const result = buildPageConnectionPatch(page, "button", {
    id: "search",
    overlay: false,
  });
  assert.equal(result.status, "new");
  if (result.status !== "new") return;
  assert.deepEqual(result.patch.children, [
    {
      id: "group",
      extra: 1,
      children: [
        {
          id: "button",
          props: { text: "Search" },
          action: { type: "navigate", target: { kind: "page", id: "search" } },
        },
      ],
    },
  ]);
  assert.equal("action" in page.children[0]!.children[0]!, false);
});

test("replaces one direct rule while preserving extensions and refuses complex behavior", () => {
  const page = {
    children: [{ id: "button" }],
    interactions: [
      {
        id: "rule",
        source: "button",
        event: "click",
        custom: 2,
        action: {
          type: "navigate",
          target: { kind: "page", id: "old" },
          note: "keep",
        },
      },
    ],
  };
  const result = buildPageConnectionPatch(page, "button", {
    id: "modal",
    overlay: true,
  });
  assert.equal(pageConnectionTarget(page, "button"), "page:old");
  assert.equal(result.status, "replace");
  if (result.status !== "replace") return;
  assert.deepEqual(result.patch.interactions, [
    {
      id: "rule",
      source: "button",
      event: "click",
      custom: 2,
      action: {
        type: "open",
        target: { kind: "page", id: "modal" },
        note: "keep",
      },
    },
  ]);
  assert.equal(
    buildPageConnectionPatch(
      { ...page, interactions: [...page.interactions, page.interactions[0]] },
      "button",
      { id: "x", overlay: false },
    ).status,
    "unsupported",
  );
  assert.equal(
    buildPageConnectionPatch(
      { children: [{ id: "button", action: { type: "toggle" } }] },
      "button",
      { id: "x", overlay: false },
    ).status,
    "unsupported",
  );
});
