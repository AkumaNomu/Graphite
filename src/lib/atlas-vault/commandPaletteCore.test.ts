import assert from "node:assert/strict";
import test from "node:test";

import type { BlueprintResource } from "../ipc/vault.ts";
import {
  blueprintPaletteCommandLens,
  buildBlueprintPaletteResults,
  boardSearchRows,
} from "./commandPaletteCore.ts";

const page: BlueprintResource = {
  identity: "page:home",
  kind: "page",
  id: "home",
  name: "Home",
  relativePath: "pages/home.json",
  value: {},
  references: [],
  fingerprint: "fingerprint",
  stale: false,
};

test("palette ranks matching resources before commands and filters case-insensitively", () => {
  const results = buildBlueprintPaletteResults([page], "HOME");
  assert.equal(results[0]?.id, "resource:page:home");
  assert.equal(
    results.some((item) => item.id === "lens:pages"),
    false,
  );
});

test("palette exposes commands when the query matches and caps the result count", () => {
  const resources = Array.from({ length: 20 }, (_, index) => ({
    ...page,
    identity: `page:${index}`,
    id: `${index}`,
  }));
  const results = buildBlueprintPaletteResults(resources, "");
  assert.equal(results.length, 16);
  assert.equal(
    buildBlueprintPaletteResults([], "tokens")[0]?.id,
    "lens:tokens",
  );
});

test("palette accepts only declared lens commands", () => {
  assert.equal(blueprintPaletteCommandLens("lens:pages"), "pages");
  assert.equal(blueprintPaletteCommandLens("lens:overview"), "overview");
  assert.equal(
    blueprintPaletteCommandLens("lens:documentation"),
    "documentation",
  );
  assert.equal(blueprintPaletteCommandLens("lens:unknown"), null);
  assert.equal(blueprintPaletteCommandLens("resource:page:home"), null);
});

test("palette finds nested composition rows and preserves their ancestor path", () => {
  const nested: BlueprintResource = {
    ...page,
    value: {
      children: [
        {
          id: "header",
          type: "section",
          children: [
            { id: "search", type: "button", props: { label: "Search action" } },
          ],
        },
      ],
    },
  };
  const result = buildBlueprintPaletteResults([nested], "search action");
  assert.equal(result[0]?.id, "row:page%3Ahome|search");
  assert.deepEqual(boardSearchRows(nested)[1]?.ancestors, ["header"]);
});

test("palette finds item-template rows and expands their owning collection", () => {
  const resource: BlueprintResource = {
    ...page,
    value: {
      children: [
        {
          id: "section",
          type: "section",
          children: [
            {
              id: "feed",
              type: "collection",
              itemTemplate: {
                id: "item",
                name: "Post card",
                children: [
                  {
                    id: "author",
                    type: "text",
                    props: { text: "Author name" },
                  },
                ],
              },
            },
          ],
        },
      ],
    },
  };
  const row = boardSearchRows(resource).find(
    (item) => item.label === "Author name",
  );
  assert.deepEqual(row?.ancestors, ["section", "feed"]);
  assert.equal(row?.id, JSON.stringify(["template-preview", "feed", "root.0"]));
  assert.equal(
    buildBlueprintPaletteResults([resource], "author name")[0]?.label,
    "Author name",
  );
});
