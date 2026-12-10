import assert from "node:assert/strict";
import test from "node:test";

import {
  detectShortcutConflicts,
  matchesShortcutEvent,
  normalizeShortcutCombo,
  resolveEffectiveShortcuts,
} from "./shortcutsCore.ts";

test("normalizes and matches keyboard shortcuts reliably", () => {
  assert.equal(normalizeShortcutCombo("shift + ctrl + f"), "Ctrl+Shift+F");
  assert.equal(normalizeShortcutCombo("f11"), "F11");

  assert.equal(
    matchesShortcutEvent(
      { key: "k", ctrlKey: true, altKey: false, shiftKey: false },
      "Ctrl+K",
    ),
    true,
  );
  assert.equal(
    matchesShortcutEvent(
      { key: "k", ctrlKey: true, altKey: false, shiftKey: true },
      "Ctrl+K",
    ),
    false,
  );
});

test("detects shortcut conflicts across workspace actions", () => {
  const resolved = resolveEffectiveShortcuts({
    command_palette: "Ctrl+B",
    toggle_sidebar: "Ctrl+B",
  });
  const conflicts = detectShortcutConflicts(resolved);
  assert.equal(conflicts.length, 1);
  assert.equal(conflicts[0]?.combo, "Ctrl+B");
  assert.deepEqual(conflicts[0]?.actionIds, [
    "command_palette",
    "toggle_sidebar",
  ]);
});

test("retains an explicitly cleared binding and defaults absent bindings", () => {
  const resolved = resolveEffectiveShortcuts({ open_settings: "" });
  assert.equal(resolved.open_settings, "");
  assert.equal(resolved.command_palette, "Ctrl+K");
});
