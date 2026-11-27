import assert from "node:assert/strict";
import test from "node:test";

import {
  blueprintResourceDraftKey,
  restoreBlueprintResourceDraft,
  retainBlueprintResourceDraft,
} from "./resourceDraftCore.ts";

test("editor draft identity is stable across revisions but isolated by vault root", () => {
  const home = blueprintResourceDraftKey("C:/vault-a", "page:home");

  assert.equal(blueprintResourceDraftKey("C:/vault-a", "page:home"), home);
  assert.notEqual(blueprintResourceDraftKey("C:/vault-b", "page:home"), home);
  assert.notEqual(blueprintResourceDraftKey("C:/vault-a", "page:other"), home);
});

test("draft restore keeps a resource's original fingerprint and value across switches", () => {
  const homeKey = blueprintResourceDraftKey("C:/vault-a", "page:home");
  const settingsKey = blueprintResourceDraftKey("C:/vault-a", "page:settings");
  const initial = {} as const;
  const home = {
    draft: { route: "/local" },
    fingerprint: "before-watcher",
    value: { route: "/" },
  };
  const settings = {
    draft: { route: "/preferences" },
    fingerprint: "settings-source",
    value: { route: "/settings" },
  };

  const withHome = retainBlueprintResourceDraft(initial, homeKey, home);
  const withBoth = retainBlueprintResourceDraft(
    withHome,
    settingsKey,
    settings,
  );

  assert.equal(
    restoreBlueprintResourceDraft(withBoth, homeKey)?.fingerprint,
    "before-watcher",
  );
  assert.deepEqual(restoreBlueprintResourceDraft(withBoth, homeKey)?.draft, {
    route: "/local",
  });
  assert.equal(
    restoreBlueprintResourceDraft(withBoth, settingsKey)?.fingerprint,
    "settings-source",
  );
  assert.deepEqual(initial, {});
  assert.equal(restoreBlueprintResourceDraft(withBoth, "missing"), null);
});
