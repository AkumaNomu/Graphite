import assert from "node:assert/strict";
import test from "node:test";

import {
  compileSafeMathExpression,
  computeVisualization,
  evaluateMathAst,
  parseCsvSeries,
  renderPlotToSvg,
  VISUALIZATION_PRESETS,
  visualizationToTemplateDefinition,
} from "./index.ts";

test("all visualization presets compute cleanly and produce sanitized SVGs", () => {
  assert.equal(VISUALIZATION_PRESETS.length, 11);
  for (const preset of VISUALIZATION_PRESETS) {
    const plot = computeVisualization(preset, preset.defaultParams);
    assert.ok(plot.metrics.length > 0, `Preset ${preset.id} missing metrics`);
    const svg = renderPlotToSvg(plot, "light");
    assert.equal(svg.startsWith("<svg"), true);
    assert.equal(svg.includes("<script"), false);
  }
});

test("mathematical computations match analytical values and split discontinuities", () => {
  // Known Riemann midpoint sum for x^2 on [0, 3] approaches 9
  const riemann = VISUALIZATION_PRESETS.find(
    (p) => p.kind === "riemann_integral",
  )!;
  const res = computeVisualization(riemann, {
    expression: "x^2",
    a: 0,
    b: 3,
    n: 80,
    method: "midpoint",
  });
  const sumVal = Number(res.metrics[0]?.value);
  assert.ok(Math.abs(sumVal - 9) < 0.01);

  // Known 2x2 determinant
  const mat = VISUALIZATION_PRESETS.find(
    (p) => p.kind === "matrix_transform_2d",
  )!;
  const matRes = computeVisualization(mat, { a: 2, b: 1, c: 1, d: 3 });
  assert.equal(matRes.metrics[0]?.value, "5.0000");

  // 1/x splits cleanly across zero without drawing a bridge line or throwing
  const fnPlot = VISUALIZATION_PRESETS.find((p) => p.kind === "function_plot")!;
  const rational = computeVisualization(fnPlot, {
    expression: "1/x",
    xMin: -3,
    xMax: 3,
  });
  assert.equal(rational.curves[0]?.points.includes(null), true);

  // Domain errors (sqrt(-1), ln(0)) return null cleanly
  const sqrtAst = compileSafeMathExpression("sqrt(x)");
  assert.equal(evaluateMathAst(sqrtAst, { x: -1 }), null);
  assert.equal(evaluateMathAst(sqrtAst, { x: 9 }), 3);

  const lnAst = compileSafeMathExpression("ln(x)");
  assert.equal(evaluateMathAst(lnAst, { x: 0 }), null);
});

test("rejects unsafe expressions and handles CSV & gradient descent divergence cleanly", () => {
  assert.throws(() => compileSafeMathExpression("process.exit(1)"));
  assert.throws(() => compileSafeMathExpression("eval('1+1')"));
  assert.throws(() => compileSafeMathExpression("unknownFn(x)"));

  const csv = parseCsvSeries("x,y\n1,2\nbad,row\n3,4");
  assert.equal(csv.rows.length, 2);
  assert.equal(csv.warnings.length, 1);

  const gd = VISUALIZATION_PRESETS.find((p) => p.kind === "gradient_descent")!;
  const div = computeVisualization(gd, {
    a: 2,
    learningRate: 1.2,
    startX: 3,
    steps: 25,
  });
  assert.ok(div.warnings.some((w) => w.includes("diverged")));

  const tpl = visualizationToTemplateDefinition(
    gd,
    gd.defaultParams,
    "usr.viz.gd",
  );
  assert.equal(tpl.output.kind, "chart_json");
});
