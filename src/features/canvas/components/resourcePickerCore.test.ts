import assert from "node:assert/strict";
import test from "node:test";

import { filterResourcePickerOptions } from "./resourcePickerCore.ts";

const options = [
  { identity: "page:home", name: "Home", kind: "page" },
  { identity: "page:search-results", name: "Search results", kind: "page" },
  { identity: "flow:search", name: "Search", kind: "flow" },
];

test("filters resource options across names, types, and identities", () => {
  assert.deepEqual(filterResourcePickerOptions(options, "page search"), [
    options[1],
  ]);
  assert.deepEqual(filterResourcePickerOptions(options, "FLOW:SEARCH"), [
    options[2],
  ]);
  assert.deepEqual(filterResourcePickerOptions(options, "  "), options);
});
