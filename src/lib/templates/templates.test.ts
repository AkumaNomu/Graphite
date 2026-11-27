import assert from "node:assert/strict";
import test from "node:test";

import {
  BUILTIN_PRESETS,
  createRendererRegistry,
  createTemplateInstance,
  defaultRendererRegistry,
  duplicatePresetForUser,
  escapeLatexText,
  escapeMarkdownTableCell,
  escapeMarkdownText,
  escapeMermaidIdentifier,
  escapeMermaidLabel,
  generateFromTemplate,
  getBuiltinPreset,
  sanitizeLatexMathFragment,
  sanitizeSvgMarkup,
  validateSafeAssetRef,
  validateTemplateDefinitionSchema,
  type TemplateDefinition,
  type TemplateOutputKind,
} from "./index.ts";

test("all built-in presets pass schema validation and generate deterministically", () => {
  const seenIds = new Set<string>();
  const coveredKinds = new Set<TemplateOutputKind>();

  for (const preset of BUILTIN_PRESETS) {
    assert.equal(preset.readOnly, true);
    assert.equal(preset.source, "builtin");
    assert.equal(seenIds.has(preset.id), false, `Duplicate ID: ${preset.id}`);
    seenIds.add(preset.id);

    const schema = validateTemplateDefinitionSchema(preset);
    assert.equal(schema.ok, true, `Preset ${preset.id} schema failed`);

    const out1 = generateFromTemplate(preset, preset.preview.sampleInputs);
    const out2 = generateFromTemplate(preset, preset.preview.sampleInputs);
    assert.equal(out1.ok, true, `Preset ${preset.id} failed generation`);
    assert.equal(out2.ok, true);
    if (out1.ok && out2.ok) {
      assert.equal(out1.content, out2.content);
      assert.equal(out1.digest, out2.digest);
      coveredKinds.add(out1.kind);

      const renderModel = defaultRendererRegistry.render(out1, preset.name);
      assert.notEqual(
        renderModel.kind,
        "unsupported",
        `Renderer missing for ${out1.kind}`,
      );
    }
  }

  // Ensure every supported output family has a working preset
  for (const kind of [
    "markdown",
    "mermaid",
    "latex",
    "diagram_json",
    "chart_json",
    "algorithm_config",
    "svg",
  ] as const) {
    assert.equal(coveredKinds.has(kind), true, `Missing output kind: ${kind}`);
  }
});

test("context-specific escaping isolates Markdown, Mermaid, LaTeX, and SVG", () => {
  const md = escapeMarkdownText("Hello *world* | [link](javascript:alert(1))");
  assert.equal(md.includes("\\*world\\*"), true);
  assert.equal(md.includes("\\|"), true);
  assert.equal(escapeMarkdownTableCell("a|b\nc"), "a\\|b c");

  const mermaidLabel = escapeMermaidLabel(
    'Step "1"; <script>alert(1)</script>\nnext',
  );
  assert.equal(
    mermaidLabel,
    "Step #quot;1#quot;#59; &lt;script&gt;alert(1)&lt;/script&gt; next",
  );
  assert.equal(mermaidLabel.includes('"'), false);
  assert.equal(mermaidLabel.includes("<script>"), false);

  const mId1 = escapeMermaidIdentifier("123 bad-id!");
  const mId2 = escapeMermaidIdentifier("123 bad-id?");
  assert.match(mId1, /^[a-zA-Z_][a-zA-Z0-9_]*$/);
  assert.notEqual(mId1, mId2);

  const latex = escapeLatexText("50% of $x_1$ & {a}");
  assert.equal(latex, "50\\% of \\$x\\_1\\$ \\& \\{a\\}");
  assert.match(
    sanitizeLatexMathFragment("\\immediate\\write18{rm -rf}"),
    /blocked unsafe LaTeX directive/,
  );

  const cleanedSvg = sanitizeSvgMarkup(
    '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect onload="x()" x="0" y="0" width="10" height="10"/></svg>',
  );
  assert.equal(cleanedSvg.includes("<script"), false);
  assert.equal(cleanedSvg.includes("onload="), false);
});

test("rejects malformed inputs, unsafe asset refs, unsupported schemas, and raw modifiers", () => {
  assert.ok(validateSafeAssetRef("../secret.png"));
  assert.ok(validateSafeAssetRef("C:\\Windows\\system32\\cmd.exe"));
  assert.ok(validateSafeAssetRef("javascript:alert(1)"));
  assert.ok(validateSafeAssetRef("image.exe", [".png"]));
  assert.equal(validateSafeAssetRef("assets/diagram.png", [".png"]), null);

  const badSchema = validateTemplateDefinitionSchema({
    schemaVersion: 99,
    id: "usr.bad",
    revision: 1,
    name: "Bad",
    category: "document",
    source: "user",
    inputs: [],
    output: { kind: "markdown", mode: "declarative_text", template: "hi" },
  });
  assert.equal(badSchema.ok, false);

  const algo = getBuiltinPreset("builtin.algorithm.sorting-config")!;
  const badInputs = generateFromTemplate(algo, {
    algorithmId: "invalid_algo",
    seed: -5,
    inputArray: ["not-a-number"],
  });
  assert.equal(badInputs.ok, false);
  if (!badInputs.ok) {
    assert.ok(badInputs.fieldErrors.algorithmId);
    assert.ok(badInputs.fieldErrors.seed);
    assert.ok(badInputs.fieldErrors.inputArray);
    assert.ok(badInputs.fallbackContent.includes("Invalid template inputs"));
  }

  // Raw unescaped substitution must fail cleanly
  const maliciousTpl: TemplateDefinition = {
    schemaVersion: 1,
    id: "usr.raw.attempt",
    revision: 1,
    name: "Raw Check",
    description: "",
    category: "document",
    tags: [],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: [{ key: "text", label: "Text", type: "text", defaultValue: "x" }],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template: "{{text | raw}}",
    },
    preview: { sampleInputs: { text: "x" } },
  };
  const rawBlocked = generateFromTemplate(maliciousTpl, { text: "<b>hi</b>" });
  assert.equal(rawBlocked.ok, false);
});

test("instances pin specific template revisions and duplication unlocks read-only built-ins", () => {
  const builtin = getBuiltinPreset("builtin.doc.project-overview")!;
  const copied = duplicatePresetForUser(
    builtin,
    "usr.doc.my-overview",
    "My Project Overview",
  );
  assert.equal(copied.readOnly, false);
  assert.equal(copied.source, "user");
  assert.equal(copied.revision, 1);

  const { instance, output } = createTemplateInstance(
    copied,
    "inst-1",
    {
      projectName: "Graphite",
      status: "active",
      summary: "V0.2 Template test",
      objectives: ["Deterministic output"],
      repoAsset: "docs/arch.png",
    },
    "2026-11-26T20:00:00Z",
  );
  assert.equal(instance.templateId, "usr.doc.my-overview");
  assert.equal(instance.templateRevision, 1);
  assert.equal(output.ok, true);
  if (output.ok) {
    assert.equal(output.content.includes("`docs/arch.png`"), true);
  }
});

test("renderer registry rejects duplicates and safely handles unknown renderer kinds", () => {
  const emptyRegistry = createRendererRegistry([]);
  const preset = getBuiltinPreset("builtin.math.latex-equation")!;
  const out = generateFromTemplate(preset, preset.preview.sampleInputs);
  assert.equal(out.ok, true);
  if (out.ok) {
    const view = emptyRegistry.render(out, "Equation");
    assert.equal(view.kind, "unsupported");
    assert.match(view.fallbackMessage ?? "", /Unsupported output renderer/);
  }

  const regItem = defaultRendererRegistry.get("latex")!;
  assert.throws(
    () => createRendererRegistry([regItem, regItem]),
    /Duplicate template renderer registration/,
  );
});
