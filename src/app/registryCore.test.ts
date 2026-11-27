import assert from "node:assert/strict";
import test from "node:test";

import { ApplicationError } from "../lib/errors/appError.ts";
import { buildFeatureRegistry } from "./registryCore.ts";

test("buildFeatureRegistry orders nav entries and indexes features by id", () => {
  const registry = buildFeatureRegistry([
    {
      id: "diagnostics",
      name: "Diagnostics",
      description: "Runtime checks",
      nav: { label: "Diagnostics", order: 20 },
    },
    {
      id: "home",
      name: "Home",
      description: "Entry view",
      nav: { label: "Home", order: 10 },
    },
    {
      id: "hidden",
      name: "Hidden",
      description: "Programmatic only",
    },
  ] as const);

  assert.deepEqual(registry.ids, ["diagnostics", "home", "hidden"]);
  assert.deepEqual(
    registry.navItems.map((f) => f.id),
    ["home", "diagnostics"],
  );
  assert.equal(registry.has("home"), true);
  assert.equal(registry.has("missing"), false);
  assert.equal(registry.getById("diagnostics")?.name, "Diagnostics");
});

test("buildFeatureRegistry rejects duplicate feature ids", () => {
  assert.throws(
    () =>
      buildFeatureRegistry([
        { id: "home", name: "Home", description: "One" },
        { id: "home", name: "Duplicate", description: "Two" },
      ]),
    (err: unknown) =>
      err instanceof ApplicationError && err.code === "DUPLICATE_FEATURE_ID",
  );
});
