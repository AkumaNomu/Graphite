import assert from "node:assert/strict";
import test from "node:test";

import { validateTraceDocument } from "../algorithms/playbackCore.ts";
import { validateTemplateDefinitionSchema } from "../templates/index.ts";
import {
  MAX_TRACE_IMPORT_BYTES,
  buildStoryboardTemplateDefinition,
  buildTraceMarkdownBlock,
  compileStoryboardToTrace,
  createDefaultStoryboard,
  parseAndValidateTraceJson,
} from "./index.ts";

test("all storyboard modes (array, graph, dp) compile cleanly to authored_demonstration traces", () => {
  for (const mode of ["array", "graph", "dp"] as const) {
    const doc = createDefaultStoryboard(mode);
    const trace = compileStoryboardToTrace(doc);
    assert.equal(trace.origin, "authored_demonstration");
    assert.equal(trace.events.length, doc.steps.length);

    const validated = validateTraceDocument(trace);
    assert.equal(validated.ok, true, validated.errors.join("; "));
  }
});

test("parseAndValidateTraceJson accepts valid trace JSON and rejects oversized/malformed payloads", () => {
  const trace = compileStoryboardToTrace(createDefaultStoryboard("array"));
  const validJson = JSON.stringify(trace);
  const okRes = parseAndValidateTraceJson(validJson);
  assert.equal(okRes.ok, true);
  assert.equal(okRes.trace?.title, trace.title);

  const malformed = parseAndValidateTraceJson("{ bad json ");
  assert.equal(malformed.ok, false);
  assert.ok(malformed.errors[0]?.includes("Invalid JSON"));

  const unknownSchema = parseAndValidateTraceJson(
    JSON.stringify({ ...trace, schemaVersion: 77 }),
  );
  assert.equal(unknownSchema.ok, false);

  const oversized = parseAndValidateTraceJson(
    "x".repeat(MAX_TRACE_IMPORT_BYTES + 16),
  );
  assert.equal(oversized.ok, false);
  assert.ok(oversized.errors[0]?.includes("exceeds safety limit"));
});

test("buildStoryboardTemplateDefinition and buildTraceMarkdownBlock integrate with templates and workspace-viz", () => {
  const trace = compileStoryboardToTrace(createDefaultStoryboard("dp"));
  const tpl = buildStoryboardTemplateDefinition(trace, "DP Intro Demo");
  const check = validateTemplateDefinitionSchema(tpl);
  assert.equal(check.ok, true, check.ok ? "" : check.error);

  const md = buildTraceMarkdownBlock(trace);
  assert.ok(md.includes("Authored Demonstration"));
  assert.ok(md.includes("```workspace-viz"));
});
