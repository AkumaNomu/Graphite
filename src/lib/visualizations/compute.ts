import { compileSafeMathExpression, evaluateMathAst } from "./exprParser.ts";
import {
  MAX_CSV_ROWS,
  type ComputedPlotResult,
  type VisualizationPreset,
} from "./types.ts";

function numParam(
  params: Readonly<Record<string, unknown>>,
  key: string,
  fallback: number,
): number {
  const v = Number(params[key]);
  return Number.isFinite(v) ? v : fallback;
}

function strParam(
  params: Readonly<Record<string, unknown>>,
  key: string,
  fallback: string,
): string {
  const v = params[key];
  return typeof v === "string" ? v : fallback;
}

function sampleFunctionCurve(
  exprRaw: string,
  xMin: number,
  xMax: number,
  extraVars: Readonly<Record<string, number>> = {},
  samples = 220,
): {
  readonly points: Array<readonly [number, number] | null>;
  readonly yMin: number;
  readonly yMax: number;
  readonly discontinuityCount: number;
} {
  const ast = compileSafeMathExpression(exprRaw);
  const rawPts: Array<readonly [number, number] | null> = [];
  const finiteYs: number[] = [];

  for (let i = 0; i <= samples; i += 1) {
    const x = xMin + ((xMax - xMin) * i) / samples;
    const y = evaluateMathAst(ast, { x, t: x, ...extraVars });
    if (y === null) {
      rawPts.push(null);
    } else {
      rawPts.push([x, y]);
      finiteYs.push(y);
    }
  }

  let yMin = finiteYs.length > 0 ? Math.min(...finiteYs) : -5;
  let yMax = finiteYs.length > 0 ? Math.max(...finiteYs) : 5;
  if (Math.abs(yMax - yMin) < 1e-6) {
    yMin -= 1;
    yMax += 1;
  }
  // Cap extreme asymptote spikes while preserving discontinuity splits
  yMin = Math.max(-25, yMin);
  yMax = Math.min(25, yMax);
  const jumpThreshold = Math.max(8, (yMax - yMin) * 0.65);

  const splitPts: Array<readonly [number, number] | null> = [];
  let discontinuityCount = 0;
  for (let i = 0; i < rawPts.length; i += 1) {
    const cur = rawPts[i]!;
    if (cur === null) {
      if (splitPts[splitPts.length - 1] !== null) {
        splitPts.push(null);
        discontinuityCount += 1;
      }
      continue;
    }
    const prev = i > 0 ? rawPts[i - 1] : null;
    if (prev && Math.abs(cur[1] - prev[1]) > jumpThreshold) {
      splitPts.push(null);
      discontinuityCount += 1;
    }
    if (cur[1] >= yMin - 2 && cur[1] <= yMax + 2) {
      splitPts.push(cur);
    } else if (splitPts[splitPts.length - 1] !== null) {
      splitPts.push(null);
      discontinuityCount += 1;
    }
  }

  return { points: splitPts, yMin, yMax, discontinuityCount };
}

function normalPdf(x: number, mu: number, sigma: number): number {
  const z = (x - mu) / sigma;
  return Math.exp(-0.5 * z * z) / (sigma * Math.sqrt(2 * Math.PI));
}

function erfApprox(x: number): number {
  const sign = x < 0 ? -1 : 1;
  const ax = Math.abs(x);
  const t = 1 / (1 + 0.3275911 * ax);
  const y =
    1 -
    ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) *
      t +
      0.254829592) *
      t *
      Math.exp(-ax * ax);
  return sign * y;
}

function logFactorial(n: number): number {
  let acc = 0;
  for (let i = 2; i <= n; i += 1) acc += Math.log(i);
  return acc;
}

function binomialPmf(k: number, n: number, p: number): number {
  if (p === 0) return k === 0 ? 1 : 0;
  if (p === 1) return k === n ? 1 : 0;
  const logComb = logFactorial(n) - logFactorial(k) - logFactorial(n - k);
  return Math.exp(logComb + k * Math.log(p) + (n - k) * Math.log(1 - p));
}

export function parseCsvSeries(rawCsv: string): {
  readonly rows: Array<readonly [number, number]>;
  readonly warnings: string[];
} {
  const lines = rawCsv
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length > MAX_CSV_ROWS) {
    return {
      rows: [],
      warnings: [`CSV exceeds ${MAX_CSV_ROWS} row safety bound`],
    };
  }
  const rows: Array<readonly [number, number]> = [];
  const warnings: string[] = [];
  for (let i = 0; i < lines.length; i += 1) {
    const parts = lines[i]!.split(/[,\t;]/).map((s) => s.trim());
    if (parts.length < 2) continue;
    const x = Number(parts[0]);
    const y = Number(parts[1]);
    if (i === 0 && (!Number.isFinite(x) || !Number.isFinite(y))) {
      continue; // header row
    }
    if (Number.isFinite(x) && Number.isFinite(y)) {
      rows.push([x, y]);
    } else {
      warnings.push(`Skipped non-numeric row ${i + 1}`);
    }
  }
  return { rows, warnings };
}

export function computeVisualization(
  preset: VisualizationPreset,
  params: Readonly<Record<string, unknown>>,
): ComputedPlotResult {
  const warnings: string[] = [];

  try {
    switch (preset.kind) {
      case "function_plot": {
        const expr = strParam(params, "expression", "x^2 - 2");
        const xMin = numParam(params, "xMin", -6);
        const xMax = Math.max(xMin + 0.5, numParam(params, "xMax", 6));
        const a = numParam(params, "a", 1);
        const sampled = sampleFunctionCurve(expr, xMin, xMax, { a });
        if (sampled.discontinuityCount > 0) {
          warnings.push(
            `Detected ${sampled.discontinuityCount} domain gap(s) or asymptote jump(s); line segments split cleanly.`,
          );
        }
        return {
          kind: preset.kind,
          title: preset.name,
          xMin,
          xMax,
          yMin: sampled.yMin,
          yMax: sampled.yMax,
          xLabel: "x",
          yLabel: "f(x)",
          curves: [
            {
              label: `f(x) = ${expr}`,
              color: "#2563eb",
              points: sampled.points,
            },
          ],
          metrics: [
            { label: "Expression", value: expr },
            { label: "Parameter a", value: a.toFixed(2) },
          ],
          warnings,
        };
      }

      case "derivative_tangent": {
        const expr = strParam(params, "expression", "x^3 - 3*x");
        const x0 = numParam(params, "x0", 1);
        const h = Math.max(0.001, numParam(params, "secantH", 1.2));
        const ast = compileSafeMathExpression(expr);
        const sampled = sampleFunctionCurve(expr, -4, 4);
        const fx0 = evaluateMathAst(ast, { x: x0 });
        const fxh = evaluateMathAst(ast, { x: x0 + h });
        const fMinus = evaluateMathAst(ast, { x: x0 - 1e-4 });
        const fPlus = evaluateMathAst(ast, { x: x0 + 1e-4 });

        const metrics = [];
        const curves: Array<{
          readonly label: string;
          readonly color: string;
          readonly dashed?: boolean;
          readonly points: ReadonlyArray<readonly [number, number] | null>;
        }> = [
          { label: `f(x) = ${expr}`, color: "#2563eb", points: sampled.points },
        ];
        const pts: Array<{
          readonly x: number;
          readonly y: number;
          readonly color: string;
          readonly label?: string;
        }> = [];

        if (fx0 !== null) {
          pts.push({
            x: x0,
            y: fx0,
            color: "#dc2626",
            label: `(${x0.toFixed(2)}, ${fx0.toFixed(2)})`,
          });
          if (fMinus !== null && fPlus !== null) {
            const slopeTan = (fPlus - fMinus) / 2e-4;
            curves.push({
              label: "Tangent (approx)",
              color: "#dc2626",
              points: [
                [-4, fx0 + slopeTan * (-4 - x0)],
                [4, fx0 + slopeTan * (4 - x0)],
              ],
            });
            metrics.push({
              label: "f'(x0) numeric",
              value: slopeTan.toFixed(4),
            });
          }
          if (fxh !== null) {
            const slopeSec = (fxh - fx0) / h;
            pts.push({ x: x0 + h, y: fxh, color: "#16a34a" });
            curves.push({
              label: `Secant (h=${h.toFixed(2)})`,
              color: "#16a34a",
              dashed: true,
              points: [
                [-4, fx0 + slopeSec * (-4 - x0)],
                [4, fx0 + slopeSec * (4 - x0)],
              ],
            });
            metrics.push({ label: "Secant slope", value: slopeSec.toFixed(4) });
          }
        } else {
          warnings.push("Function undefined at x0.");
        }
        return {
          kind: preset.kind,
          title: preset.name,
          xMin: -4,
          xMax: 4,
          yMin: sampled.yMin,
          yMax: sampled.yMax,
          xLabel: "x",
          yLabel: "y",
          curves,
          points: pts,
          metrics,
          warnings,
        };
      }

      case "riemann_integral": {
        const expr = strParam(params, "expression", "x^2");
        const a = numParam(params, "a", 0);
        const b = Math.max(a + 0.2, numParam(params, "b", 3));
        const n = Math.min(
          80,
          Math.max(1, Math.round(numParam(params, "n", 6))),
        );
        const method = strParam(params, "method", "midpoint");
        const ast = compileSafeMathExpression(expr);
        const sampled = sampleFunctionCurve(
          expr,
          Math.min(-0.5, a - 0.5),
          b + 0.5,
        );

        const dx = (b - a) / n;
        const bars = [];
        let sum = 0;
        for (let i = 0; i < n; i += 1) {
          const xLeft = a + i * dx;
          const xSample =
            method === "left"
              ? xLeft
              : method === "right"
                ? xLeft + dx
                : xLeft + dx * 0.5;
          const val = evaluateMathAst(ast, { x: xSample }) ?? 0;
          sum += val * dx;
          bars.push({
            x: xLeft,
            y: Math.min(0, val),
            width: dx,
            height: Math.abs(val),
            color: "rgb(37 99 235 / 0.25)",
          });
        }
        return {
          kind: preset.kind,
          title: preset.name,
          xMin: Math.min(-0.5, a - 0.5),
          xMax: b + 0.5,
          yMin: Math.min(0, sampled.yMin),
          yMax: Math.max(1, sampled.yMax),
          xLabel: "x",
          yLabel: "f(x)",
          curves: [
            {
              label: `f(x) = ${expr}`,
              color: "#2563eb",
              points: sampled.points,
            },
          ],
          bars,
          metrics: [
            { label: `Riemann Sum (${method}, n=${n})`, value: sum.toFixed(5) },
            { label: "Interval", value: `[${a}, ${b}]` },
          ],
          warnings,
        };
      }

      case "matrix_transform_2d": {
        const a = numParam(params, "a", 1.5);
        const b = numParam(params, "b", 0.5);
        const c = numParam(params, "c", 0);
        const d = numParam(params, "d", 1);
        const det = a * d - b * c;
        const cornerX = a + b;
        const cornerY = c + d;
        const bound = Math.max(
          3,
          Math.ceil(
            Math.max(
              Math.abs(a),
              Math.abs(b),
              Math.abs(c),
              Math.abs(d),
              Math.abs(cornerX),
              Math.abs(cornerY),
            ) + 1,
          ),
        );

        return {
          kind: preset.kind,
          title: preset.name,
          xMin: -bound,
          xMax: bound,
          yMin: -bound,
          yMax: bound,
          xLabel: "x",
          yLabel: "y",
          curves: [
            {
              label: "Unit Square",
              color: "#94a3b8",
              dashed: true,
              points: [
                [0, 0],
                [1, 0],
                [1, 1],
                [0, 1],
                [0, 0],
              ],
            },
            {
              label: "Transformed A(square)",
              color: "#2563eb",
              points: [
                [0, 0],
                [a, c],
                [cornerX, cornerY],
                [b, d],
                [0, 0],
              ],
            },
          ],
          vectors: [
            { x1: 0, y1: 0, x2: a, y2: c, color: "#dc2626", label: "Ae1" },
            { x1: 0, y1: 0, x2: b, y2: d, color: "#16a34a", label: "Ae2" },
          ],
          metrics: [
            { label: "Determinant (area scale)", value: det.toFixed(4) },
            { label: "Trace", value: (a + d).toFixed(4) },
            {
              label: "Invertible",
              value: Math.abs(det) > 1e-6 ? "Yes" : "Singular (det = 0)",
            },
          ],
          warnings,
        };
      }

      case "vector_projection": {
        const ux = numParam(params, "ux", 3);
        const uy = numParam(params, "uy", 2);
        const vx = numParam(params, "vx", 4);
        const vy = numParam(params, "vy", 0.5);
        const dot = ux * vx + uy * vy;
        const magVSq = vx * vx + vy * vy;
        const scale = magVSq > 1e-9 ? dot / magVSq : 0;
        const px = scale * vx;
        const py = scale * vy;
        const bound = Math.max(
          4,
          Math.ceil(
            Math.max(
              Math.abs(ux),
              Math.abs(uy),
              Math.abs(vx),
              Math.abs(vy),
              Math.abs(ux + vx),
              Math.abs(uy + vy),
            ) + 1,
          ),
        );

        return {
          kind: preset.kind,
          title: preset.name,
          xMin: -1,
          xMax: bound,
          yMin: -1,
          yMax: bound,
          xLabel: "x",
          yLabel: "y",
          curves: [
            {
              label: "Orthogonal residual",
              color: "#94a3b8",
              dashed: true,
              points: [
                [ux, uy],
                [px, py],
              ],
            },
          ],
          vectors: [
            { x1: 0, y1: 0, x2: ux, y2: uy, color: "#2563eb", label: "u" },
            { x1: 0, y1: 0, x2: vx, y2: vy, color: "#16a34a", label: "v" },
            {
              x1: 0,
              y1: 0,
              x2: px,
              y2: py,
              color: "#dc2626",
              label: "proj_v(u)",
            },
          ],
          metrics: [
            { label: "Dot product (u · v)", value: dot.toFixed(4) },
            {
              label: "Projection",
              value: `(${px.toFixed(3)}, ${py.toFixed(3)})`,
            },
          ],
          warnings,
        };
      }

      case "probability_distribution": {
        const mode = strParam(params, "mode", "normal");
        if (mode === "binomial") {
          const n = Math.min(
            40,
            Math.max(1, Math.round(numParam(params, "n", 12))),
          );
          const p = Math.min(1, Math.max(0, numParam(params, "p", 0.5)));
          const bars = [];
          let maxP = 0.05;
          for (let k = 0; k <= n; k += 1) {
            const pmf = binomialPmf(k, n, p);
            maxP = Math.max(maxP, pmf);
            bars.push({
              x: k - 0.35,
              y: 0,
              width: 0.7,
              height: pmf,
              color: "#2563eb",
            });
          }
          return {
            kind: preset.kind,
            title: "Binomial PMF B(n, p)",
            xMin: -1,
            xMax: n + 1,
            yMin: 0,
            yMax: maxP * 1.15,
            xLabel: "k (successes)",
            yLabel: "P(X = k) [PMF]",
            curves: [],
            bars,
            metrics: [
              { label: "Mean (np)", value: (n * p).toFixed(3) },
              {
                label: "Variance np(1-p)",
                value: (n * p * (1 - p)).toFixed(3),
              },
            ],
            warnings,
          };
        }

        const mu = numParam(params, "mu", 0);
        const sigma = Math.max(0.15, numParam(params, "sigma", 1));
        const xMin = mu - 4 * sigma;
        const xMax = mu + 4 * sigma;
        const pdfPts: Array<[number, number]> = [];
        const cdfPts: Array<[number, number]> = [];
        let maxPdf = 0.2;
        for (let i = 0; i <= 160; i += 1) {
          const x = xMin + ((xMax - xMin) * i) / 160;
          const y = normalPdf(x, mu, sigma);
          const cdf = 0.5 * (1 + erfApprox((x - mu) / (sigma * Math.SQRT2)));
          maxPdf = Math.max(maxPdf, y);
          pdfPts.push([x, y]);
          cdfPts.push([x, cdf]);
        }
        return {
          kind: preset.kind,
          title: "Normal Distribution (PDF & CDF)",
          xMin,
          xMax,
          yMin: 0,
          yMax: Math.max(1.05, maxPdf * 1.15),
          xLabel: "x",
          yLabel: "Density / Cumulative Prob.",
          curves: [
            { label: "PDF f(x)", color: "#2563eb", points: pdfPts },
            {
              label: "CDF F(x)",
              color: "#16a34a",
              dashed: true,
              points: cdfPts,
            },
          ],
          metrics: [
            { label: "Mean μ", value: mu.toFixed(2) },
            { label: "Std Dev σ", value: sigma.toFixed(2) },
            { label: "Peak PDF", value: normalPdf(mu, mu, sigma).toFixed(4) },
          ],
          warnings,
        };
      }

      case "truth_table": {
        const op = strParam(params, "gate", "implies");
        const combos: Array<[boolean, boolean]> = [
          [false, false],
          [false, true],
          [true, false],
          [true, true],
        ];
        const rows = combos.map(([p, q]) => {
          const out =
            op === "and"
              ? p && q
              : op === "or"
                ? p || q
                : op === "xor"
                  ? p !== q
                  : op === "nand"
                    ? !(p && q)
                    : !p || q; // implies
          return [p ? "T" : "F", q ? "T" : "F", out ? "T" : "F"];
        });
        const trueCount = rows.filter((r) => r[2] === "T").length;
        return {
          kind: preset.kind,
          title: `Truth Table (${op.toUpperCase()})`,
          xMin: 0,
          xMax: 1,
          yMin: 0,
          yMax: 1,
          xLabel: "P",
          yLabel: "Q",
          curves: [],
          tableData: { headers: ["P", "Q", `P ${op.toUpperCase()} Q`], rows },
          metrics: [
            { label: "Gate", value: op.toUpperCase() },
            { label: "True assignments", value: `${trueCount} / 4` },
          ],
          warnings,
        };
      }

      case "projectile_motion": {
        const v0 = Math.max(1, numParam(params, "v0", 22));
        const angleDeg = Math.min(
          89,
          Math.max(1, numParam(params, "angleDeg", 45)),
        );
        const g = Math.max(0.5, numParam(params, "g", 9.81));
        const rad = (angleDeg * Math.PI) / 180;
        const vx = v0 * Math.cos(rad);
        const vy = v0 * Math.sin(rad);
        const tFlight = (2 * vy) / g;
        const range = vx * tFlight;
        const maxH = (vy * vy) / (2 * g);
        const pts: Array<[number, number]> = [];
        for (let i = 0; i <= 120; i += 1) {
          const t = (tFlight * i) / 120;
          pts.push([vx * t, Math.max(0, vy * t - 0.5 * g * t * t)]);
        }
        return {
          kind: preset.kind,
          title: preset.name,
          xMin: 0,
          xMax: Math.max(5, range * 1.08),
          yMin: 0,
          yMax: Math.max(5, maxH * 1.2),
          xLabel: "Horizontal Distance x (m)",
          yLabel: "Height y (m)",
          curves: [{ label: "Trajectory y(x)", color: "#2563eb", points: pts }],
          metrics: [
            { label: "Range", value: `${range.toFixed(2)} m` },
            { label: "Max Height", value: `${maxH.toFixed(2)} m` },
            { label: "Flight Time", value: `${tFlight.toFixed(2)} s` },
          ],
          warnings,
        };
      }

      case "data_chart": {
        const rawCsv = strParam(
          params,
          "csvData",
          "x,y\n1,2\n2,3.5\n3,5\n4,7.2",
        );
        const mode = strParam(params, "chartMode", "line");
        const parsed = parseCsvSeries(rawCsv);
        warnings.push(...parsed.warnings);
        const pts = parsed.rows;
        if (pts.length === 0) {
          return {
            kind: preset.kind,
            title: preset.name,
            xMin: 0,
            xMax: 10,
            yMin: 0,
            yMax: 10,
            xLabel: "x",
            yLabel: "y",
            curves: [],
            metrics: [{ label: "Rows", value: "0" }],
            warnings: [...warnings, "No valid numeric x,y pairs parsed."],
          };
        }
        const xs = pts.map((p) => p[0]);
        const ys = pts.map((p) => p[1]);
        const xMin = Math.min(...xs);
        const xMax = Math.max(xMin + 1, ...xs);
        const yMin = Math.min(0, ...ys);
        const yMax = Math.max(1, ...ys) * 1.1;

        const meanY = ys.reduce((a, b) => a + b, 0) / ys.length;
        const span = Math.max(
          0.5,
          (xMax - xMin) / Math.max(2, pts.length * 1.5),
        );

        return {
          kind: preset.kind,
          title: preset.name,
          xMin: xMin - 0.5,
          xMax: xMax + 0.5,
          yMin,
          yMax,
          xLabel: "x",
          yLabel: "y",
          curves:
            mode === "line"
              ? [{ label: "Series", color: "#2563eb", points: pts }]
              : [],
          ...(mode === "bar"
            ? {
                bars: pts.map(([x, y]) => ({
                  x: x - span / 2,
                  y: Math.min(0, y),
                  width: span,
                  height: Math.abs(y),
                  color: "#2563eb",
                })),
              }
            : {}),
          ...(mode === "scatter"
            ? {
                points: pts.map(([x, y]) => ({ x, y, color: "#2563eb" })),
              }
            : {}),
          metrics: [
            { label: "Data Points", value: String(pts.length) },
            { label: "Mean Y", value: meanY.toFixed(4) },
          ],
          warnings,
        };
      }

      case "confusion_matrix": {
        const tp = Math.max(0, Math.round(numParam(params, "tp", 42)));
        const fp = Math.max(0, Math.round(numParam(params, "fp", 6)));
        const fn = Math.max(0, Math.round(numParam(params, "fn", 8)));
        const tn = Math.max(0, Math.round(numParam(params, "tn", 44)));
        const total = Math.max(1, tp + fp + fn + tn);
        const acc = (tp + tn) / total;
        const precision = tp + fp > 0 ? tp / (tp + fp) : 0;
        const recall = tp + fn > 0 ? tp / (tp + fn) : 0;

        return {
          kind: preset.kind,
          title: preset.name,
          xMin: 0,
          xMax: 2,
          yMin: 0,
          yMax: 2,
          xLabel: "Predicted",
          yLabel: "Actual",
          curves: [],
          heatmap: {
            rowLabels: ["Actual +", "Actual -"],
            colLabels: ["Pred +", "Pred -"],
            values: [
              [tp, fn],
              [fp, tn],
            ],
          },
          metrics: [
            { label: "Accuracy", value: `${(acc * 100).toFixed(1)}%` },
            { label: "Precision", value: `${(precision * 100).toFixed(1)}%` },
            { label: "Recall", value: `${(recall * 100).toFixed(1)}%` },
          ],
          warnings,
        };
      }

      case "gradient_descent": {
        const a = Math.max(0.1, numParam(params, "a", 1));
        const lr = Math.min(
          1.5,
          Math.max(0.01, numParam(params, "learningRate", 0.2)),
        );
        const steps = Math.min(
          40,
          Math.max(1, Math.round(numParam(params, "steps", 10))),
        );
        let xCur = numParam(params, "startX", 4);
        const sampled = sampleFunctionCurve(`${a}*x^2`, -5, 5);
        const pathPts: Array<{
          readonly x: number;
          readonly y: number;
          readonly color: string;
          readonly label?: string;
        }> = [];
        const traj: Array<[number, number]> = [];

        for (let i = 0; i <= steps; i += 1) {
          const loss = a * xCur * xCur;
          traj.push([xCur, loss]);
          pathPts.push({
            x: xCur,
            y: loss,
            color: i === steps ? "#dc2626" : "#16a34a",
            ...(i === steps ? { label: `x=${xCur.toFixed(2)}` } : {}),
          });
          const grad = 2 * a * xCur;
          xCur -= lr * grad;
          if (!Number.isFinite(xCur) || Math.abs(xCur) > 1e4) {
            warnings.push(
              "Gradient descent diverged (learning rate too high).",
            );
            break;
          }
        }
        return {
          kind: preset.kind,
          title: preset.name,
          xMin: -5,
          xMax: 5,
          yMin: 0,
          yMax: Math.max(10, Math.min(40, sampled.yMax)),
          xLabel: "Parameter w",
          yLabel: "Loss L(w) = a w²",
          curves: [
            {
              label: `L(w) = ${a}w²`,
              color: "#2563eb",
              points: sampled.points,
            },
            {
              label: "Descent Path",
              color: "#16a34a",
              dashed: true,
              points: traj,
            },
          ],
          points: pathPts,
          metrics: [
            { label: "Final w", value: xCur.toFixed(4) },
            { label: "Final Loss", value: (a * xCur * xCur).toFixed(5) },
          ],
          warnings,
        };
      }
    }
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    return {
      kind: preset.kind,
      title: preset.name,
      xMin: -5,
      xMax: 5,
      yMin: -5,
      yMax: 5,
      xLabel: "x",
      yLabel: "y",
      curves: [],
      metrics: [{ label: "Status", value: "Error" }],
      warnings: [msg],
    };
  }
}
