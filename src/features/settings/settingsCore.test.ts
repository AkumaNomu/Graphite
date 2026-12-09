import assert from "node:assert/strict";
import test from "node:test";
import { formatLocalTimestamp, parseUiScale } from "./settingsCore.ts";

test("parseUiScale always returns one of the supported values", () => {
  assert.equal(parseUiScale(null), 100);
  assert.equal(parseUiScale("110"), 110);
  assert.equal(parseUiScale("105"), 100);
  assert.equal(parseUiScale("invalid"), 100);
});

test("formatLocalTimestamp returns a readable local date and handles invalid values", () => {
  const formatted = formatLocalTimestamp("2026-01-02T03:04:00Z");
  assert.notEqual(formatted, "2026-01-02T03:04:00Z");
  assert.ok(formatted.includes("2026"));
  assert.equal(formatLocalTimestamp("not a timestamp"), "Unknown");
});
