import { escapeXmlText, sanitizeSvgMarkup } from "../templates/escaping.ts";
import {
  TEMPLATE_SCHEMA_VERSION,
  type TemplateDefinition,
} from "../templates/types.ts";
import type { ComputedPlotResult, VisualizationPreset } from "./types.ts";

export function renderPlotToSvg(
  plot: ComputedPlotResult,
  theme: "light" | "dark" = "light",
  width = 640,
  height = 380,
): string {
  const padL = 54;
  const padR = 24;
  const padT = 28;
  const padB = 46;
  const plotW = Math.max(80, width - padL - padR);
  const plotH = Math.max(80, height - padT - padB);

  const bg = theme === "dark" ? "#111318" : "#ffffff";
  const grid = theme === "dark" ? "#262b36" : "#e2e8f0";
  const axisColor = theme === "dark" ? "#64748b" : "#94a3b8";
  const textColor = theme === "dark" ? "#eef1f6" : "#0f172a";
  const subText = theme === "dark" ? "#94a3b8" : "#475569";

  const xSpan = Math.max(1e-6, plot.xMax - plot.xMin);
  const ySpan = Math.max(1e-6, plot.yMax - plot.yMin);
  const mapX = (x: number) => padL + ((x - plot.xMin) / xSpan) * plotW;
  const mapY = (y: number) => padT + plotH - ((y - plot.yMin) / ySpan) * plotH;

  const elements: string[] = [
    `<rect x="0" y="0" width="${width}" height="${height}" fill="${bg}" />`,
  ];

  if (plot.heatmap) {
    const hm = plot.heatmap;
    const rows = hm.values.length;
    const cols = hm.values[0]?.length ?? 0;
    const flat = hm.values.flat();
    const maxVal = Math.max(1, ...flat);
    const cellW = plotW / Math.max(1, cols);
    const cellH = plotH / Math.max(1, rows);

    for (let r = 0; r < rows; r += 1) {
      for (let c = 0; c < cols; c += 1) {
        const val = hm.values[r]?.[c] ?? 0;
        const alpha = (0.15 + 0.7 * (val / maxVal)).toFixed(2);
        const cx = padL + c * cellW;
        const cy = padT + r * cellH;
        elements.push(
          `<rect x="${cx}" y="${cy}" width="${cellW}" height="${cellH}" fill="rgba(37, 99, 235, ${alpha})" stroke="${grid}" />`,
        );
        elements.push(
          `<text x="${cx + cellW / 2}" y="${cy + cellH / 2 + 5}" text-anchor="middle" fill="${textColor}" font-size="15" font-weight="600" font-family="system-ui, sans-serif">${val}</text>`,
        );
      }
      elements.push(
        `<text x="${padL - 8}" y="${padT + r * cellH + cellH / 2 + 4}" text-anchor="end" fill="${subText}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(hm.rowLabels[r] ?? "")}</text>`,
      );
    }
    for (let c = 0; c < cols; c += 1) {
      elements.push(
        `<text x="${padL + c * cellW + cellW / 2}" y="${height - 14}" text-anchor="middle" fill="${subText}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(hm.colLabels[c] ?? "")}</text>`,
      );
    }
  } else {
    // Grid & ticks
    for (let i = 0; i <= 4; i += 1) {
      const gx = padL + (plotW * i) / 4;
      const gy = padT + (plotH * i) / 4;
      const xv = plot.xMin + (xSpan * i) / 4;
      const yv = plot.yMax - (ySpan * i) / 4;
      elements.push(
        `<line x1="${gx}" y1="${padT}" x2="${gx}" y2="${padT + plotH}" stroke="${grid}" stroke-width="1" />`,
        `<line x1="${padL}" y1="${gy}" x2="${padL + plotW}" y2="${gy}" stroke="${grid}" stroke-width="1" />`,
        `<text x="${gx}" y="${padT + plotH + 16}" text-anchor="middle" fill="${subText}" font-size="10" font-family="system-ui, sans-serif">${xv.toFixed(1)}</text>`,
        `<text x="${padL - 6}" y="${gy + 3}" text-anchor="end" fill="${subText}" font-size="10" font-family="system-ui, sans-serif">${yv.toFixed(1)}</text>`,
      );
    }

    // Zero axes if in range
    if (plot.xMin <= 0 && plot.xMax >= 0) {
      const x0 = mapX(0);
      elements.push(
        `<line x1="${x0}" y1="${padT}" x2="${x0}" y2="${padT + plotH}" stroke="${axisColor}" stroke-width="1.4" />`,
      );
    }
    if (plot.yMin <= 0 && plot.yMax >= 0) {
      const y0 = mapY(0);
      elements.push(
        `<line x1="${padL}" y1="${y0}" x2="${padL + plotW}" y2="${y0}" stroke="${axisColor}" stroke-width="1.4" />`,
      );
    }

    // Bars / Riemann rectangles
    for (const bar of plot.bars ?? []) {
      const bx = mapX(bar.x);
      const bx2 = mapX(bar.x + bar.width);
      const byTop = mapY(bar.y + bar.height);
      const byBot = mapY(bar.y);
      elements.push(
        `<rect x="${Math.min(bx, bx2)}" y="${Math.min(byTop, byBot)}" width="${Math.max(1, Math.abs(bx2 - bx))}" height="${Math.max(1, Math.abs(byBot - byTop))}" fill="${escapeXmlText(bar.color)}" stroke="#2563eb" stroke-width="0.8" />`,
      );
    }

    // Curves (breaking path cleanly on null discontinuity gaps)
    for (const curve of plot.curves) {
      let d = "";
      let penDown = false;
      for (const pt of curve.points) {
        if (pt === null) {
          penDown = false;
          continue;
        }
        const sx = mapX(pt[0]).toFixed(2);
        const sy = mapY(pt[1]).toFixed(2);
        d += penDown ? ` L ${sx} ${sy}` : ` M ${sx} ${sy}`;
        penDown = true;
      }
      if (d) {
        const dash = curve.dashed ? ' stroke-dasharray="6 4"' : "";
        elements.push(
          `<path d="${d.trim()}" fill="none" stroke="${escapeXmlText(curve.color)}" stroke-width="2"${dash} />`,
        );
      }
    }

    // Vectors
    for (const vec of plot.vectors ?? []) {
      const sx1 = mapX(vec.x1);
      const sy1 = mapY(vec.y1);
      const sx2 = mapX(vec.x2);
      const sy2 = mapY(vec.y2);
      elements.push(
        `<line x1="${sx1}" y1="${sy1}" x2="${sx2}" y2="${sy2}" stroke="${escapeXmlText(vec.color)}" stroke-width="2.2" marker-end="url(#viz-arrow)" />`,
        `<text x="${sx2 + 6}" y="${sy2 - 4}" fill="${escapeXmlText(vec.color)}" font-size="11" font-weight="600" font-family="system-ui, sans-serif">${escapeXmlText(vec.label)}</text>`,
      );
    }

    // Scatter / highlight points
    for (const pt of plot.points ?? []) {
      const sx = mapX(pt.x);
      const sy = mapY(pt.y);
      elements.push(
        `<circle cx="${sx}" cy="${sy}" r="4.2" fill="${escapeXmlText(pt.color)}" stroke="${bg}" stroke-width="1" />`,
      );
      if (pt.label) {
        elements.push(
          `<text x="${sx + 6}" y="${sy - 6}" fill="${textColor}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(pt.label)}</text>`,
        );
      }
    }

    // Axis labels
    elements.push(
      `<text x="${padL + plotW / 2}" y="${height - 8}" text-anchor="middle" fill="${subText}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(plot.xLabel)}</text>`,
      `<text x="14" y="${padT + plotH / 2}" text-anchor="middle" transform="rotate(-90 14 ${padT + plotH / 2})" fill="${subText}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(plot.yLabel)}</text>`,
    );
  }

  const rawSvg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}"><defs><marker id="viz-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="${textColor}" /></marker></defs>${elements.join("")}</svg>`;

  return sanitizeSvgMarkup(rawSvg);
}

export function visualizationToTemplateDefinition(
  preset: VisualizationPreset,
  params: Readonly<Record<string, unknown>>,
  templateId: string,
): TemplateDefinition {
  return {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: templateId,
    revision: 1,
    name: `${preset.name} Preset`,
    description: preset.description,
    category: preset.category === "Data Visualization" ? "chart" : "math",
    tags: ["visualization", preset.kind],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: preset.controls,
    output: {
      kind: "chart_json",
      mode: "structured_json",
      spec: {
        schemaVersion: 1,
        presetId: preset.id,
        kind: preset.kind,
        parameters: params,
      },
    },
    preview: {
      sampleInputs: params,
    },
  };
}
