import assert from "node:assert/strict";
import test from "node:test";

import {
  editableBlueprintResourceFields,
  parseBlueprintResourceFieldsDraft,
} from "./resourceFieldsCore.ts";

test("resource field editor excludes identity and preserves unknown fields", () => {
  assert.deepEqual(
    editableBlueprintResourceFields({
      kind: "model",
      id: "member",
      name: "Member",
      properties: { id: { type: "string" } },
      extension: { owner: "external-tool" },
    }),
    {
      properties: { id: { type: "string" } },
      extension: { owner: "external-tool" },
    },
  );
});

test("resource field parser rejects invalid JSON, nonobjects, and identity edits", () => {
  assert.equal(parseBlueprintResourceFieldsDraft("{"), null);
  assert.equal(parseBlueprintResourceFieldsDraft("[]"), null);
  assert.equal(
    parseBlueprintResourceFieldsDraft('{"id":"replacement","field":true}'),
    null,
  );
  assert.deepEqual(parseBlueprintResourceFieldsDraft('{"field":true}'), {
    field: true,
  });
});
