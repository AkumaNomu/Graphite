import assert from "node:assert/strict";
import test from "node:test";

import {
  getBuiltinPreset,
  listBuiltinPresets,
} from "../../lib/templates/index.ts";
import {
  createBlankUserTemplate,
  createStudioHistory,
  extractSelectionToVariable,
  filterTemplateCatalog,
  mergeTemplateCatalog,
  pushStudioHistory,
  redoStudioHistory,
  reorderFieldAt,
  undoStudioHistory,
} from "./studioCore.ts";

test("filters and merges template catalog with favorites and archive state", () => {
  const builtins = listBuiltinPresets();
  const custom = createBlankUserTemplate("usr.custom.note", "Custom Note");
  const catalog = mergeTemplateCatalog(
    builtins,
    [custom],
    [
      {
        templateId: "usr.custom.note",
        favorite: true,
        archived: false,
        lastUsedAt: null,
      },
      {
        templateId: "builtin.doc.bug-report",
        favorite: false,
        archived: true,
        lastUsedAt: null,
      },
    ],
  );

  const favs = filterTemplateCatalog(catalog, "favorites", "all", "");
  assert.equal(favs.length, 1);
  assert.equal(favs[0]?.definition.id, "usr.custom.note");

  const activeAll = filterTemplateCatalog(catalog, "all", "all", "");
  assert.equal(
    activeAll.some((c) => c.definition.id === "builtin.doc.bug-report"),
    false,
  );

  const archived = filterTemplateCatalog(catalog, "archived", "all", "");
  assert.equal(archived.length, 1);
  assert.equal(archived[0]?.definition.id, "builtin.doc.bug-report");
});

test("extracts selected template source span into a typed variable cleanly", () => {
  const blank = createBlankUserTemplate("usr.test.extract", "Extract Test");
  const tpl = {
    ...blank,
    output: {
      kind: "markdown" as const,
      mode: "declarative_text" as const,
      template: "# {{title}}\nTarget audience: Engineers\n",
    },
  };
  const idx = tpl.output.template.indexOf("Engineers");
  const res = extractSelectionToVariable(
    tpl,
    idx,
    idx + "Engineers".length,
    "audience",
    "Target Audience",
  );
  assert.equal(res.ok, true);
  if (res.ok) {
    assert.equal(res.extractedValue, "Engineers");
    assert.equal(
      res.definition.output.template,
      "# {{title}}\nTarget audience: {{audience}}\n",
    );
    assert.equal(res.definition.preview.sampleInputs.audience, "Engineers");
  }

  // Rejects re-extracting existing {{...}} tag
  const existingIdx = tpl.output.template.indexOf("{{title}}");
  const blocked = extractSelectionToVariable(
    tpl,
    existingIdx,
    existingIdx + 9,
    "dup",
    "Dup",
  );
  assert.equal(blocked.ok, false);
});

test("reorders fields and maintains bounded undo/redo history", () => {
  const adr = getBuiltinPreset("builtin.doc.adr")!;
  const reordered = reorderFieldAt(adr.inputs, 0, 1);
  assert.equal(reordered[0]?.key, adr.inputs[1]?.key);
  assert.equal(reordered[1]?.key, adr.inputs[0]?.key);

  let hist = createStudioHistory('{"v":1}');
  hist = pushStudioHistory(hist, '{"v":2}');
  hist = pushStudioHistory(hist, '{"v":3}');
  hist = undoStudioHistory(hist);
  assert.equal(hist.present, '{"v":2}');
  hist = redoStudioHistory(hist);
  assert.equal(hist.present, '{"v":3}');
});
