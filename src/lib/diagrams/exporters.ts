import { escapeXmlText, sanitizeSvgMarkup } from "../templates/escaping.ts";
import {
  TEMPLATE_SCHEMA_VERSION,
  type TemplateDefinition,
} from "../templates/types.ts";
import { computeDiagramBounds } from "./layout.ts";
import { exportDiagramToMermaid } from "./mermaidCodec.ts";
import type { DiagramNode, DiagramSpec } from "./types.ts";

function renderNodeSvg(
  node: DiagramNode,
  nodeFill: string,
  nodeStroke: string,
  textColor: string,
): string {
  const fill = node.fill ?? nodeFill;
  const stroke = node.stroke ?? nodeStroke;
  const cx = node.x + node.width / 2;
  const cy = node.y + node.height / 2;
  const label = escapeXmlText(node.label);

  let shapeSvg = "";
  switch (node.shape) {
    case "rectangle":
      shapeSvg = `<rect x="${node.x}" y="${node.y}" width="${node.width}" height="${node.height}" rx="2" fill="${fill}" stroke="${stroke}" stroke-width="1.8" />`;
      break;
    case "rounded":
      shapeSvg = `<rect x="${node.x}" y="${node.y}" width="${node.width}" height="${node.height}" rx="10" fill="${fill}" stroke="${stroke}" stroke-width="1.8" />`;
      break;
    case "terminal":
      shapeSvg = `<rect x="${node.x}" y="${node.y}" width="${node.width}" height="${node.height}" rx="${Math.round(node.height / 2)}" fill="${fill}" stroke="${stroke}" stroke-width="1.8" />`;
      break;
    case "circle": {
      const r = Math.max(20, Math.min(node.width, node.height) / 2);
      shapeSvg = `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${fill}" stroke="${stroke}" stroke-width="1.8" />`;
      break;
    }
    case "diamond": {
      const top = `${cx},${node.y}`;
      const right = `${node.x + node.width},${cy}`;
      const bottom = `${cx},${node.y + node.height}`;
      const left = `${node.x},${cy}`;
      shapeSvg = `<polygon points="${top} ${right} ${bottom} ${left}" fill="${fill}" stroke="${stroke}" stroke-width="1.8" />`;
      break;
    }
    case "database":
      shapeSvg = `<rect x="${node.x}" y="${node.y + 6}" width="${node.width}" height="${Math.max(24, node.height - 12)}" rx="8" fill="${fill}" stroke="${stroke}" stroke-width="1.8" /><ellipse cx="${cx}" cy="${node.y + 8}" rx="${node.width / 2}" ry="7" fill="${fill}" stroke="${stroke}" stroke-width="1.6" />`;
      break;
    case "text":
      shapeSvg = "";
      break;
  }

  return `${shapeSvg}<text x="${cx}" y="${cy + 4}" text-anchor="middle" fill="${textColor}" font-size="13" font-family="system-ui, sans-serif">${label}</text>`;
}

/**
 * Generates a theme-aware sanitized SVG representation of visual node-edge diagrams.
 */
export function exportDiagramToSvg(
  spec: DiagramSpec,
  theme: "light" | "dark" = "light",
): string {
  const bounds = computeDiagramBounds(spec);
  const bg = theme === "dark" ? "#111318" : "#ffffff";
  const nodeFill = theme === "dark" ? "#1f232c" : "#f8fafc";
  const nodeStroke = theme === "dark" ? "#60a5fa" : "#2563eb";
  const edgeColor = theme === "dark" ? "#94a3b8" : "#475569";
  const textColor = theme === "dark" ? "#eef1f6" : "#0f172a";
  const groupFill = theme === "dark" ? "#181b22" : "#f1f5f9";
  const groupStroke = theme === "dark" ? "#3d4656" : "#cbd5e1";

  const nodeMap = new Map(spec.nodes.map((n) => [n.id, n]));

  const groupsSvg = spec.groups
    .map(
      (g) =>
        `<rect x="${g.x}" y="${g.y}" width="${g.width}" height="${g.height}" rx="8" fill="${g.fill ?? groupFill}" stroke="${groupStroke}" stroke-dasharray="4 3" /><text x="${g.x + 10}" y="${g.y + 18}" fill="${textColor}" font-size="12" font-weight="600" font-family="system-ui, sans-serif">${escapeXmlText(g.label)}</text>`,
    )
    .join("");

  const edgesSvg = spec.edges
    .map((e) => {
      const s = nodeMap.get(e.sourceId);
      const t = nodeMap.get(e.targetId);
      if (!s || !t) return "";
      const x1 = s.x + s.width / 2;
      const y1 = s.y + s.height / 2;
      const x2 = t.x + t.width / 2;
      const y2 = t.y + t.height / 2;
      const stroke = e.stroke ?? edgeColor;
      const dash = e.dashed ? ' stroke-dasharray="6 4"' : "";
      const markerEnd =
        e.directed && e.arrowType !== "none"
          ? ' marker-end="url(#g-arrow)"'
          : "";
      const markerStart =
        e.arrowType === "both" ? ' marker-start="url(#g-arrow)"' : "";
      const labelText = [e.label, e.weight !== undefined ? `(${e.weight})` : ""]
        .filter(Boolean)
        .join(" ");
      const labelSvg = labelText
        ? `<text x="${(x1 + x2) / 2}" y="${(y1 + y2) / 2 - 6}" text-anchor="middle" fill="${textColor}" font-size="11" font-family="system-ui, sans-serif">${escapeXmlText(labelText)}</text>`
        : "";
      return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${stroke}" stroke-width="1.6"${dash}${markerEnd}${markerStart} />${labelSvg}`;
    })
    .join("");

  const nodesSvg = spec.nodes
    .map((n) => renderNodeSvg(n, nodeFill, nodeStroke, textColor))
    .join("");

  const rawSvg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${bounds.minX} ${bounds.minY} ${bounds.width} ${bounds.height}" width="${bounds.width}" height="${bounds.height}"><defs><marker id="g-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="${edgeColor}" /></marker></defs><rect x="${bounds.minX}" y="${bounds.minY}" width="${bounds.width}" height="${bounds.height}" fill="${bg}" />${groupsSvg}${edgesSvg}${nodesSvg}</svg>`;

  return sanitizeSvgMarkup(rawSvg);
}

export function exportDiagramMarkdownBlock(spec: DiagramSpec): string {
  const { source } = exportDiagramToMermaid(spec);
  return `# ${spec.name}\n\n\`\`\`mermaid\n${source}\n\`\`\`\n`;
}

/**
 * Converts a diagram specification into a reusable Phase 11/12 user `TemplateDefinition` (`diagram_json`).
 */
export function diagramSpecToTemplateDefinition(
  spec: DiagramSpec,
  templateId: string,
): TemplateDefinition {
  return {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: templateId,
    revision: 1,
    name: `${spec.name} Template`,
    description: `Saved from Visual Diagram Builder (${spec.family}, ${spec.nodes.length} nodes).`,
    category: "diagram",
    tags: ["diagram", spec.family],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: [
      {
        key: "title",
        label: "Diagram Title",
        type: "text",
        required: true,
        defaultValue: spec.name,
      },
    ],
    output: {
      kind: "diagram_json",
      mode: "structured_json",
      spec: {
        schemaVersion: 1,
        kind: "diagram",
        family: spec.family,
        orientation: spec.orientation,
        title: { $var: "title" },
        nodes: spec.nodes,
        edges: spec.edges,
        groups: spec.groups,
      },
    },
    preview: {
      sampleInputs: { title: spec.name },
    },
  };
}
