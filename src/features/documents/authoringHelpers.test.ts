import assert from "node:assert/strict";
import test from "node:test";

import { parseMarkdownDocument } from "../../lib/renderer/markdown.ts";
import {
  exportPortableMarkdown,
  parseWorkspaceVizPayload,
  validateSafeSidecarPath,
} from "../../lib/renderer/vizBlock.ts";
import { filterInsertItems } from "./authoringHelpers.ts";

test("workspace-viz blocks parse valid specs, reject traversal/schema errors, and export portable Markdown", () => {
  const docSource = [
    "# Lecture Notes",
    "",
    "```workspace-viz",
    JSON.stringify({
      schemaVersion: 1,
      kind: "plot",
      specId: "math.function-plotter",
      revision: 1,
      title: "Sine Wave",
      spec: { presetId: "math.function-plotter", params: { expr: "sin(x)" } },
    }),
    "```",
    "",
    "```workspace-viz",
    JSON.stringify({
      schemaVersion: 99,
      kind: "plot",
      specId: "bad",
      revision: 1,
    }),
    "```",
    "",
  ].join("\n");

  const rendered = parseMarkdownDocument({
    content: docSource,
    untrusted: true,
  });
  assert.equal(rendered.vizBlocks.size, 2);

  const valid = rendered.vizBlocks.get("viz-1");
  assert.ok(valid?.parsed);
  assert.equal(valid.parsed.kind, "plot");

  const invalid = rendered.vizBlocks.get("viz-2");
  assert.ok(invalid?.error?.includes("schemaVersion"));

  const exported = exportPortableMarkdown(docSource);
  assert.ok(exported.includes("**Sine Wave**"));
  assert.ok(exported.includes("Graphite Portable Spec"));
});

test("validateSafeSidecarPath blocks absolute, scheme, and parent traversal paths", () => {
  for (const extension of ["json", "mdx", "md", "markdown", "mmd"]) {
    assert.equal(validateSafeSidecarPath(`diagrams/arch.${extension}`), null);
  }
  assert.ok(validateSafeSidecarPath("../secret.json")?.includes("traversal"));
  assert.ok(
    validateSafeSidecarPath("C:\\temp\\bad.json")?.includes("relative"),
  );
  assert.ok(validateSafeSidecarPath("/etc/passwd.json")?.includes("relative"));
  assert.ok(
    validateSafeSidecarPath("file://local/a.json")?.includes("schemes"),
  );
  assert.ok(
    validateSafeSidecarPath("bad.exe")?.includes("Sidecar path must reference"),
  );

  const missingSpec = parseWorkspaceVizPayload(
    JSON.stringify({
      schemaVersion: 1,
      kind: "diagram",
      specId: "x",
      revision: 1,
    }),
  );
  assert.equal(missingSpec.ok, false);
});

test("filterInsertItems matches authoring helpers cleanly", () => {
  assert.ok(filterInsertItems("/frac").length === 1);
  assert.ok(filterInsertItems("math").length >= 5);
});
