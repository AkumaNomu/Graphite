import assert from "node:assert/strict";
import test from "node:test";

import {
  blueprintInteractionAction,
  blueprintInteractionOperationId,
  blueprintInteractionTargetId,
  removeBlueprintInteraction,
  updateBlueprintInteraction,
  updateBlueprintInteractionAction,
} from "./interactionCore.ts";

const interactions = [
  {
    id: "submit-login",
    source: "login-button",
    event: "activate",
    metadata: { keep: true },
    action: {
      type: "request",
      operation: { kind: "endpoint", id: "auth.login" },
      onSuccess: { type: "navigate", target: { kind: "page", id: "home" } },
    },
  },
  {
    id: "dismiss",
    source: "dialog",
    event: "close",
    action: { type: "close" },
  },
] as const;

test("interaction edits preserve unrelated and unknown action fields", () => {
  const next = updateBlueprintInteraction(interactions, 0, (item) =>
    updateBlueprintInteractionAction(item, (action) => ({
      ...action,
      type: "notify",
    })),
  );

  assert.deepEqual(next[0]?.metadata, { keep: true });
  assert.deepEqual(blueprintInteractionAction(next[0]!), {
    ...interactions[0].action,
    type: "notify",
  });
  assert.equal(interactions[0].action.type, "request");
});

test("interaction helpers read navigation targets and remove one row", () => {
  assert.equal(blueprintInteractionTargetId(interactions[0]!), "");
  const withTarget = updateBlueprintInteractionAction(
    interactions[0]!,
    (action) => ({
      ...action,
      target: { kind: "page", id: "settings" },
    }),
  );
  assert.equal(blueprintInteractionTargetId(withTarget), "settings");
  assert.equal(blueprintInteractionOperationId(interactions[0]!), "auth.login");
  assert.deepEqual(removeBlueprintInteraction(interactions, 0), [
    interactions[1],
  ]);
  assert.equal(
    updateBlueprintInteraction(interactions, 4, (item) => item).length,
    2,
  );
});
