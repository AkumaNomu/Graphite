import assert from "node:assert/strict";
import test from "node:test";

import { createNavigationCore } from "./navigationCore.ts";

test("navigationCore initializes at default view and navigates between valid views", () => {
  const nav = createNavigationCore({
    defaultId: "home",
    validIds: ["home", "diagnostics"] as const,
  });

  assert.equal(nav.getSnapshot().activeId, "home");
  assert.deepEqual(nav.getSnapshot().history, []);

  assert.equal(nav.navigate("diagnostics"), true);
  assert.equal(nav.getSnapshot().activeId, "diagnostics");
  assert.deepEqual(nav.getSnapshot().history, ["home"]);

  assert.equal(nav.goBack(), true);
  assert.equal(nav.getSnapshot().activeId, "home");
  assert.deepEqual(nav.getSnapshot().history, []);
});

test("navigationCore rejects unknown destinations without corrupting active view", () => {
  const nav = createNavigationCore({
    defaultId: "home",
    validIds: ["home", "diagnostics"] as const,
  });

  const ok = nav.navigate("nonexistent");
  const snap = nav.getSnapshot();

  assert.equal(ok, false);
  assert.equal(snap.activeId, "home");
  assert.equal(snap.lastError?.category, "application");
  assert.equal(snap.lastError?.code, "INVALID_NAVIGATION_TARGET");
});

test("navigationCore enforces bounded history and clears errors on valid navigation", () => {
  const nav = createNavigationCore({
    defaultId: "home",
    validIds: ["home", "diagnostics"] as const,
    maxHistory: 2,
  });

  nav.navigate("invalid");
  assert.ok(nav.getSnapshot().lastError !== null);

  nav.navigate("diagnostics");
  assert.equal(nav.getSnapshot().lastError, null);
  nav.navigate("home");
  nav.navigate("diagnostics");

  assert.equal(nav.getSnapshot().history.length, 2);
});
