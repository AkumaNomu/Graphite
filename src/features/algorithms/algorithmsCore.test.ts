import assert from "node:assert/strict";
import test from "node:test";

import {
  getAlgorithmDefinition,
  runAlgorithmTrace,
} from "../../lib/algorithms/index.ts";
import { validateTemplateDefinitionSchema } from "../../lib/templates/index.ts";
import {
  buildAlgorithmMarkdownSummary,
  buildAlgorithmTemplateDefinition,
  defaultParamsForAlgorithm,
  filterAlgorithms,
} from "./algorithmsCore.ts";

test("filterAlgorithms filters cleanly by family and search query", () => {
  assert.equal(filterAlgorithms("sorting", "").length, 5);
  assert.equal(filterAlgorithms("graph", "").length, 3);
  assert.equal(filterAlgorithms("dynamic_programming", "").length, 3);
  const matched = filterAlgorithms("all", "dijkstra");
  assert.equal(matched.length, 1);
  assert.equal(matched[0]?.id, "dijkstra");
});

test("buildAlgorithmTemplateDefinition produces schema-valid algorithm_config presets", () => {
  const def = getAlgorithmDefinition("quicksort");
  assert.ok(def);
  const params = defaultParamsForAlgorithm(def);
  const tpl = buildAlgorithmTemplateDefinition(
    def,
    params,
    "My Quicksort Study",
  );
  assert.equal(tpl.category, "algorithm");
  assert.equal(tpl.output.kind, "algorithm_config");

  const validation = validateTemplateDefinitionSchema(tpl);
  assert.equal(validation.ok, true, validation.ok ? "" : validation.error);
});

test("buildAlgorithmMarkdownSummary embeds structured workspace-viz block and metrics", () => {
  const def = getAlgorithmDefinition("lcs");
  assert.ok(def);
  const params = defaultParamsForAlgorithm(def);
  const trace = runAlgorithmTrace("lcs", params);
  const md = buildAlgorithmMarkdownSummary(def, trace, params);
  assert.ok(md.includes("# Longest Common Subsequence (LCS)"));
  assert.ok(md.includes("```workspace-viz"));
  assert.ok(md.includes('"algorithmId": "lcs"'));
});
