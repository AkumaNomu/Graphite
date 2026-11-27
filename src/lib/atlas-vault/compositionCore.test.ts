import assert from "node:assert/strict";
import test from "node:test";

import {
  addBlueprintCompositionElement,
  moveBlueprintCompositionElement,
  updateBlueprintCompositionElement,
} from "./compositionCore.ts";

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
