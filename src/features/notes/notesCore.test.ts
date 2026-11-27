import assert from "node:assert/strict";
import test from "node:test";

import type { StickyNoteRecord } from "../../lib/ipc/types.ts";
import {
  extractChecklistItems,
  filterStickyNotes,
  toggleChecklistLine,
} from "./notesCore.ts";

const sampleNotes: StickyNoteRecord[] = [
  {
    id: "n1",
    title: "Release",
    content: "- [ ] Check installer\n- [x] Run clippy",
    projectId: "prj_1",
    color: "amber",
    pinned: true,
    archived: false,
    isOpen: true,
    x: null,
    y: null,
    width: 320,
    height: 280,
    alwaysOnTop: true,
    createdAt: "2026-11-26T00:00:00Z",
    updatedAt: "2026-11-26T00:00:00Z",
  },
  {
    id: "n2",
    title: "Old",
    content: "Archived thought",
    projectId: null,
    color: "default",
    pinned: false,
    archived: true,
    isOpen: false,
    x: null,
    y: null,
    width: 320,
    height: 280,
    alwaysOnTop: true,
    createdAt: "2026-11-26T00:00:00Z",
    updatedAt: "2026-11-26T00:00:00Z",
  },
];

test("filterStickyNotes filters by archived, project, and query", () => {
  assert.deepEqual(
    filterStickyNotes(sampleNotes, { archived: false }).map((n) => n.id),
    ["n1"],
  );
  assert.deepEqual(
    filterStickyNotes(sampleNotes, { archived: true }).map((n) => n.id),
    ["n2"],
  );
  assert.deepEqual(
    filterStickyNotes(sampleNotes, { archived: false, projectId: "prj_2" }),
    [],
  );
  assert.deepEqual(
    filterStickyNotes(sampleNotes, { archived: false, query: "clippy" }).map(
      (n) => n.id,
    ),
    ["n1"],
  );
});

test("extractChecklistItems and toggleChecklistLine toggle task checkboxes", () => {
  const items = extractChecklistItems(sampleNotes[0]!.content);
  assert.equal(items.length, 2);
  assert.equal(items[0]?.checked, false);
  assert.equal(items[1]?.checked, true);

  const toggled = toggleChecklistLine(sampleNotes[0]!.content, 0);
  assert.ok(toggled.startsWith("- [x] Check installer"));
});
