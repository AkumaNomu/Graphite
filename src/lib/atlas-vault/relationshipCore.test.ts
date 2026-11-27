import assert from "node:assert/strict";
import test from "node:test";

import { buildBlueprintRelationshipPatch } from "./relationshipCore.ts";

test("builds typed relationship patches from stable resource identities", () => {
  assert.deepEqual(
    buildBlueprintRelationshipPatch(
      "page:landing",
      "page:search",
      "  navigatesTo  ",
    ),
    {
      from: { kind: "page", id: "landing" },
      to: { kind: "page", id: "search" },
      type: "navigatesTo",
    },
  );
});

test("rejects malformed endpoints and omits an empty optional type", () => {
  assert.equal(
    buildBlueprintRelationshipPatch("page", "page:search", "x"),
    null,
  );
  assert.equal(
    buildBlueprintRelationshipPatch("page:home", "asset:logo", " ")?.type,
    null,
  );
});
