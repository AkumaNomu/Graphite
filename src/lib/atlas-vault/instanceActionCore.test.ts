import assert from "node:assert/strict";
import test from "node:test";
import {
  collectInstanceBindings,
  resolveInstanceActions,
} from "./instanceActionCore.ts";

test("occurrence bindings replace only the matching trigger and outer occurrence wins", () => {
  const inner = {
    sourcePath: ["action"],
    event: "click",
    action: { type: "navigate", target: { kind: "page", id: "inner" } },
  };
  const outer = {
    sourcePath: ["nested", "action"],
    event: "click",
    action: { type: "navigate", target: { kind: "page", id: "outer" } },
  };
  const bindings = collectInstanceBindings(
    [inner],
    ["page-instance", "nested"],
    collectInstanceBindings([outer], ["page-instance"]),
  );
  const resolved = resolveInstanceActions(
    [
      { event: "click", action: { type: "navigate" } },
      { event: "change", action: { type: "setState" } },
    ],
    bindings.get(JSON.stringify(["page-instance", "nested", "action"]))!,
  );
  assert.deepEqual(resolved, [
    { event: "change", action: { type: "setState" } },
    outer,
  ]);
});
