import assert from "node:assert/strict";
import test from "node:test";
import {
  applyCollectionDraft,
  collectionHasState,
  collectionTemplateRows,
  readCollectionDraft,
} from "./collectionCore.ts";
import { updateBlueprintCompositionElement } from "./compositionCore.ts";

test("edits collection settings while preserving extensions and template contents", () => {
  const row = {
    id: "feed",
    type: "collection",
    custom: { keep: true },
    source: { kind: "model", id: "post", extra: 7 },
    itemTemplate: {
      id: "item",
      name: "Post",
      children: [{ id: "title", type: "heading" }],
      extra: true,
    },
    states: ["loading", { id: "error", name: "Error" }],
  };
  const draft = readCollectionDraft(row)!;
  const result = applyCollectionDraft(
    row,
    {
      ...draft,
      sourceLabel: "Posts",
      order: "newestFirst",
      filterState: "category",
      templateName: "Post card",
      addLoading: true,
      addEmpty: true,
    },
    "unused",
  );
  assert.deepEqual(result?.custom, { keep: true });
  assert.deepEqual(result?.source, row.source);
  assert.deepEqual(result?.itemTemplate, {
    ...row.itemTemplate,
    name: "Post card",
  });
  assert.deepEqual(result?.states, [
    "loading",
    { id: "error", name: "Error" },
    { id: "empty", name: "Empty" },
  ]);
  assert.equal(collectionHasState(row, "loading"), true);
  assert.deepEqual(row.itemTemplate.children, [
    { id: "title", type: "heading" },
  ]);
});

test("creates an empty named template and refuses unsupported existing data", () => {
  const row = { id: "feed", type: "collection" };
  assert.deepEqual(
    applyCollectionDraft(row, readCollectionDraft(row)!, "feed-item")
      ?.itemTemplate,
    { id: "feed-item", name: "Item", children: [] },
  );
  assert.equal(readCollectionDraft({ ...row, order: "custom" }), null);
  assert.equal(
    readCollectionDraft({ ...row, source: { kind: "endpoint", id: "x" } }),
    null,
  );
});

test("projects nested template elements in document order", () => {
  assert.deepEqual(
    collectionTemplateRows([
      {
        id: "card",
        type: "card",
        children: [{ id: "title", type: "heading", props: { text: "Title" } }],
      },
      {
        id: "button",
        name: "Open",
        component: { kind: "component", id: "button" },
      },
    ]),
    [
      { id: "card", depth: 0, label: "card", kind: "card" },
      { id: "title", depth: 1, label: "Title", kind: "heading" },
      { id: "button", depth: 0, label: "Open", kind: "component" },
    ],
  );
});

test("refuses templates with missing or duplicate local IDs", () => {
  const row = {
    type: "collection",
    itemTemplate: {
      id: "item",
      name: "Item",
      children: [{ id: "same" }, { id: "same" }],
    },
  };
  assert.equal(readCollectionDraft(row), null);
  assert.equal(
    readCollectionDraft({
      ...row,
      itemTemplate: { ...row.itemTemplate, children: [{ type: "heading" }] },
    }),
    null,
  );
});

test("nested collection changes can be applied to a parent draft without changing its source", () => {
  const nested = {
    id: "replies",
    type: "collection",
    custom: true,
    itemTemplate: { id: "reply-item", name: "Reply", children: [] },
  };
  const parent = {
    id: "posts",
    type: "collection",
    itemTemplate: { id: "post-item", name: "Post", children: [nested] },
  };
  const parentDraft = readCollectionDraft(parent)!;
  const nestedDraft = readCollectionDraft(nested)!;
  nestedDraft.sourceLabel = "Replies";
  nestedDraft.templateChildren = [{ id: "text", type: "text" }];
  const updatedNested = applyCollectionDraft(nested, nestedDraft, "unused")!;
  parentDraft.templateChildren = updateBlueprintCompositionElement(
    parentDraft.templateChildren,
    "replies",
    () => updatedNested,
  );
  const updatedParent = applyCollectionDraft(parent, parentDraft, "unused")!;
  assert.equal(
    (updatedParent.itemTemplate as { children: (typeof updatedNested)[] })
      .children[0]?.sourceLabel,
    "Replies",
  );
  assert.deepEqual(nested.itemTemplate.children, []);
  assert.equal(updatedNested.custom, true);
});
