import assert from "node:assert/strict";
import test from "node:test";

import { filterPaletteCommands, type PaletteCommand } from "./paletteCore.ts";

const SAMPLE_COMMANDS: readonly PaletteCommand[] = [
  {
    id: "nav-projects",
    title: "Go to Projects",
    category: "Navigation",
    keywords: ["folders", "tasks"],
    action: { type: "navigate", featureId: "projects" },
  },
  {
    id: "theme-dark",
    title: "Switch Appearance: Dark",
    category: "Appearance",
    keywords: ["theme", "mode"],
    action: { type: "set_appearance", appearance: "dark" },
  },
  {
    id: "note-new",
    title: "New Quick Sticky Note",
    category: "Notes",
    keywords: ["capture", "sticky"],
    action: { type: "create_quick_note" },
  },
];

test("filters and ranks typed palette commands without shell actions", () => {
  assert.equal(filterPaletteCommands(SAMPLE_COMMANDS, "").length, 3);
  const darkMatches = filterPaletteCommands(SAMPLE_COMMANDS, "theme dark");
  assert.equal(darkMatches.length, 1);
  assert.equal(darkMatches[0]?.id, "theme-dark");

  const empty = filterPaletteCommands(SAMPLE_COMMANDS, "nonexistent xyz");
  assert.equal(empty.length, 0);
});
