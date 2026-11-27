import assert from "node:assert/strict";
import test from "node:test";

import { mergeBlueprintResourceJson } from "./conflictMergeCore.ts";

test("three-way merge combines edits to separate resource fields", () => {
  const result = mergeBlueprintResourceJson(
    { kind: "page", id: "home", name: "Home", purpose: "Old", route: "/" },
    { kind: "page", id: "home", name: "Home", purpose: "External", route: "/" },
    { kind: "page", id: "home", name: "Home", purpose: "Old", route: "/start" },
  );

  assert.deepEqual(result.conflicts, []);
  assert.deepEqual(result.merged, {
    kind: "page",
    id: "home",
    name: "Home",
    purpose: "External",
    route: "/start",
  });
});

test("three-way merge reports overlapping field edits and honors an explicit choice", () => {
  const base = { name: "Home", children: [{ id: "title", text: "Hello" }] };
  const external = {
    name: "Welcome",
    children: [{ id: "title", text: "Hi" }],
  };
  const intended = {
    name: "Start",
    children: [{ id: "title", text: "Hello" }],
  };

  const unresolved = mergeBlueprintResourceJson(base, external, intended);
  assert.deepEqual(unresolved.conflicts, ["name"]);
  assert.equal(unresolved.merged.name, "Start");

  const resolved = mergeBlueprintResourceJson(base, external, intended, {
    name: "external",
  });
  assert.equal(resolved.merged.name, "Welcome");
  assert.deepEqual(resolved.merged.children, external.children);
});

test("array changes are reported as one conflict instead of guessed element merges", () => {
  const result = mergeBlueprintResourceJson(
    { states: ["default", "loading"] },
    { states: ["default", "empty"] },
    { states: ["default", "error"] },
  );

  assert.deepEqual(result.conflicts, ["states"]);
  assert.deepEqual(result.merged.states, ["default", "error"]);
});
