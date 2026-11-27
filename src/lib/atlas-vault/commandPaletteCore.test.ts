import assert from "node:assert/strict";
import test from "node:test";

import type { BlueprintResource } from "../ipc/vault.ts";
import {
  blueprintPaletteCommandLens,
  buildBlueprintPaletteResults,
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
