import assert from "node:assert/strict";
import test from "node:test";

import { resolveAppearance } from "./themeCore.ts";

test("resolveAppearance respects explicit light/dark and system fallback", () => {
  assert.equal(resolveAppearance("light", true), "light");
  assert.equal(resolveAppearance("dark", false), "dark");
  assert.equal(resolveAppearance("system", true), "dark");
  assert.equal(resolveAppearance("system", false), "light");
});
