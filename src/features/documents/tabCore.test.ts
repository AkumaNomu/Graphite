import assert from "node:assert/strict";
import test from "node:test";

import {
  closeTabById,
  createUntitledTab,
  insertOrActivateTab,
  markTabSaved,
  reorderTabs,
  updateTabContent,
} from "./tabCore.ts";

test("tabCore manages opening, deduplicating by path, editing, and saving", () => {
  const t1 = createUntitledTab("tab-1", 1, "# One");
  let tabs = [t1];
  let activeId: string | null = t1.id;

  const docA = {
    ...createUntitledTab("tab-2", 2, "# Doc A"),
    path: "C:\\docs\\a.md",
    title: "a.md",
    fingerprint: "fp1",
  };
  ({ tabs, activeId } = insertOrActivateTab(tabs, docA));
  assert.equal(tabs.length, 2);
  assert.equal(activeId, "tab-2");

  // Re-opening same path focuses existing tab instead of duplicating.
  ({ tabs, activeId } = insertOrActivateTab(tabs, {
    ...docA,
    id: "tab-dup",
  }));
  assert.equal(tabs.length, 2);
  assert.equal(activeId, "tab-2");

  tabs = updateTabContent(tabs, "tab-2", "# Doc A edited");
  assert.equal(tabs[1]?.dirty, true);

  const writtenContent = tabs[1]!.content;
  const savedMeta = {
    path: "C:\\docs\\a.md",
    title: "a.md",
    fingerprint: "fp2",
    lineEnding: "lf" as const,
    hasBom: false,
  };
  tabs = markTabSaved(tabs, "tab-2", savedMeta, writtenContent);
  assert.equal(tabs[1]?.dirty, false);
  assert.equal(tabs[1]?.fingerprint, "fp2");

  tabs = updateTabContent(tabs, "tab-2", "Typed during save");
  tabs = markTabSaved(tabs, "tab-2", savedMeta, writtenContent);
  assert.equal(tabs[1]?.content, "Typed during save");
  assert.equal(tabs[1]?.savedContent, writtenContent);
  assert.equal(tabs[1]?.dirty, true);
});

test("tabCore guards dirty close and reorders tabs cleanly", () => {
  const t1 = createUntitledTab("tab-1", 1, "one");
  const t2 = createUntitledTab("tab-2", 2, "two");
  let tabs = updateTabContent([t1, t2], "tab-2", "changed");

  const blocked = closeTabById(tabs, "tab-2", "tab-2", false);
  assert.equal(blocked.blockedByDirty, true);
  assert.equal(blocked.tabs.length, 2);

  const forced = closeTabById(tabs, "tab-2", "tab-2", true);
  assert.equal(forced.blockedByDirty, false);
  assert.equal(forced.tabs.length, 1);
  assert.equal(forced.activeId, "tab-1");
  assert.equal(forced.closed?.title, "Untitled-2.mdx");

  tabs = reorderTabs([t1, t2], 0, 1);
  assert.deepEqual(
    tabs.map((t) => t.id),
    ["tab-2", "tab-1"],
  );
});
