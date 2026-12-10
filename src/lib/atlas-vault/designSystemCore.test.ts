import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import {
  designGroup,
  formatDesignTokenDraft,
  groupDesignTokens,
  parseDesignTokenValue,
  resolveDesignToken,
} from "./designSystemCore.ts";

test("round-trips non-string design values without treating object IDs as aliases", () => {
  const config = { id: "source-a", layers: [{ opacity: 0.3 }], enabled: false };
  assert.equal(
    formatDesignTokenDraft(token("effects", { value: config })),
    JSON.stringify(config),
  );
  assert.deepEqual(
    parseDesignTokenValue(JSON.stringify(config), config),
    config,
  );
  assert.equal(parseDesignTokenValue("0.6", 0.3), 0.6);
  assert.equal(parseDesignTokenValue("true", false), true);
  assert.equal(formatDesignTokenDraft(token("reset", { value: null })), "null");
  assert.equal(parseDesignTokenValue("null", null), null);
  assert.throws(() => parseDesignTokenValue("unfinished", config));
});

function token(id: string, value: Record<string, unknown>): BlueprintResource {
  return {
    identity: "token:" + id,
    kind: "token",
    id,
    name: id,
    relativePath: "tokens.json",
    value,
    fingerprint: "",
    references: [],
    stale: false,
  };
}

test("resolves aliases and reports missing and circular token references", () => {
  const base = token("color.brand.500", { value: "#aabbcc" });
  const alias = token("color.action", {
    alias: { kind: "token", id: base.id },
  });
  const tokens = new Map([base, alias].map((item) => [item.identity, item]));
  assert.equal(resolveDesignToken(alias, tokens).value, "#aabbcc");
  assert.equal(designGroup(base), "Brand colors");
  assert.equal(designGroup(alias), "Semantic colors");
  assert.match(resolveDesignToken(alias, new Map()).error ?? "", /Missing/);
  const cycle = token(base.id, { alias: { kind: "token", id: alias.id } });
  assert.equal(
    resolveDesignToken(
      alias,
      new Map([
        [cycle.identity, cycle],
        [alias.identity, alias],
      ]),
    ).error,
    "Circular reference",
  );
});

test("design groups follow vault collections, custom groups, and unfamiliar token types", () => {
  const track = token("sequence", { type: "track", value: ["lead", "follow"] });
  const collection: BlueprintResource = {
    ...track,
    identity: "tokenCollection:audio",
    id: "audio",
    kind: "tokenCollection",
    name: "Audio cues",
    relativePath: "design/collections.json#resources[2]",
    value: { tokens: { sequence: track.value } },
  };
  const grouped = {
    ...track,
    relativePath: "design/collections.json#tokens[sequence]",
  };
  const custom = token("safety", {
    group: "Review states",
    type: "flag",
    value: false,
  });
  const fallback = token("mixture", { type: "ratio", value: [1, 3] });
  const groups = groupDesignTokens([custom, grouped, collection, fallback]);
  assert.deepEqual(
    groups.map(({ name, tokens }) => [name, tokens.map(({ id }) => id)]),
    [
      ["Audio cues", ["sequence"]],
      ["Review states", ["safety"]],
      ["ratio", ["mixture"]],
    ],
  );
  assert.equal(groups[0]?.collection, collection);
});
