import {
  escapeMermaidIdentifier,
  escapeMermaidLabel,
} from "../templates/escaping.ts";
import {
  DIAGRAM_SCHEMA_VERSION,
  isGuidedFamily,
  type DiagramEdge,
  type DiagramNode,
  type DiagramOrientation,
  type DiagramShape,
  type DiagramSpec,
} from "./types.ts";

export interface MermaidExportResult {
  readonly source: string;
  readonly warnings: readonly string[];
}

export interface MermaidImportResult {
  readonly ok: boolean;
  readonly spec?: DiagramSpec;
  readonly warnings: readonly string[];
  readonly error?: string;
}

function formatMermaidNode(safeId: string, node: DiagramNode): string {
  const safeLabel = escapeMermaidLabel(node.label || node.id);
  switch (node.shape) {
    case "rectangle":
      return `${safeId}["${safeLabel}"]`;
    case "rounded":
      return `${safeId}("${safeLabel}")`;
    case "circle":
      return `${safeId}(("${safeLabel}"))`;
    case "diamond":
      return `${safeId}{"${safeLabel}"}`;
    case "terminal":
      return `${safeId}(["${safeLabel}"])`;
    case "database":
      return `${safeId}[("${safeLabel}")]`;
    case "text":
      return `${safeId}["${safeLabel}"]`;
  }
}

function formatMermaidConnector(edge: DiagramEdge): string {
  const arrow = edge.arrowType ?? (edge.directed ? "arrow" : "none");
  if (arrow === "both") {
    return edge.dashed ? "-.->" : "<-->";
  }
  if (!edge.directed || arrow === "none") {
    return edge.dashed ? "-.-" : "---";
  }
  return edge.dashed ? "-.->" : "-->";
}

function formatEdgeLabel(edge: DiagramEdge): string {
  const parts: string[] = [];
  if (edge.label?.trim()) {
    parts.push(edge.label.trim());
  }
  if (edge.weight !== undefined && Number.isFinite(edge.weight)) {
    parts.push(`w=${edge.weight}`);
  }
  if (parts.length === 0) return "";
  return `|"${escapeMermaidLabel(parts.join(" "))}"|`;
}

function exportGuidedMermaid(spec: DiagramSpec): MermaidExportResult {
  const warnings: string[] = [];
  if (spec.family === "sequence") {
    const steps = spec.guidedData?.sequenceSteps ?? [];
    if (steps.length === 0) {
      warnings.push("Sequence diagram has no steps; emitted empty header.");
    }
    const lines = ["sequenceDiagram"];
    for (const step of steps) {
      const arrow = step.dashed ? "-->>" : "->>";
      const s = escapeMermaidIdentifier(step.sender, "actor");
      const r = escapeMermaidIdentifier(step.receiver, "actor");
      lines.push(`    ${s}${arrow}${r}: ${escapeMermaidLabel(step.message)}`);
    }
    return { source: lines.join("\n"), warnings };
  }

  if (spec.family === "er") {
    const rels = spec.guidedData?.erRelations ?? [];
    const lines = ["erDiagram"];
    for (const rel of rels) {
      const left = escapeMermaidIdentifier(rel.leftEntity, "entity");
      const right = escapeMermaidIdentifier(rel.rightEntity, "entity");
      lines.push(
        `    ${left} ${rel.cardinality} ${right} : "${escapeMermaidLabel(rel.label)}"`,
      );
    }
    return { source: lines.join("\n"), warnings };
  }

  // class diagram
  const classes = spec.guidedData?.classes ?? [];
  const lines = ["classDiagram"];
  for (const cls of classes) {
    const cid = escapeMermaidIdentifier(cls.name, "Class");
    lines.push(`    class ${cid} {`);
    for (const attr of cls.attributes) {
      lines.push(`        ${escapeMermaidLabel(attr)}`);
    }
    for (const method of cls.methods) {
      lines.push(`        ${escapeMermaidLabel(method)}`);
    }
    lines.push("    }");
    if (cls.relatedTo?.trim()) {
      const target = escapeMermaidIdentifier(cls.relatedTo, "Class");
      const relLabel = cls.relationLabel?.trim()
        ? ` : ${escapeMermaidLabel(cls.relationLabel)}`
        : "";
      lines.push(`    ${cid} --> ${target}${relLabel}`);
    }
  }
  return { source: lines.join("\n"), warnings };
}

/**
 * Exports a canonical `DiagramSpec` into valid Mermaid syntax for supported diagram families.
 * Documents properties not preserved cleanly in Mermaid (such as manual coordinates or colors).
 */
export function exportDiagramToMermaid(spec: DiagramSpec): MermaidExportResult {
  if (isGuidedFamily(spec.family)) {
    return exportGuidedMermaid(spec);
  }

  const warnings: string[] = [];
  if (spec.nodes.some((n) => n.x !== 0 || n.y !== 0)) {
    warnings.push(
      "Manual x/y canvas coordinates and custom colors are not preserved in Mermaid export.",
    );
  }
  if (spec.nodes.some((n) => n.shape === "text")) {
    warnings.push(
      "Text annotation nodes are exported as rectangular nodes in Mermaid flowchart.",
    );
  }

  const idMap = new Map<string, string>();
  const usedIds = new Set<string>();
  for (const node of spec.nodes) {
    let candidate = escapeMermaidIdentifier(node.id, "n");
    let suffix = 2;
    while (usedIds.has(candidate)) {
      candidate = `${escapeMermaidIdentifier(node.id, "n")}_${suffix++}`;
    }
    usedIds.add(candidate);
    idMap.set(node.id, candidate);
  }

  const lines: string[] = [`flowchart ${spec.orientation}`];

  // Emit grouped nodes inside subgraphs first
  const emittedNodes = new Set<string>();
  for (const group of spec.groups) {
    const safeGroupId = escapeMermaidIdentifier(group.id, "grp");
    lines.push(
      `    subgraph ${safeGroupId}["${escapeMermaidLabel(group.label)}"]`,
    );
    for (const node of spec.nodes) {
      if (node.groupId === group.id) {
        const sid = idMap.get(node.id)!;
        lines.push(`        ${formatMermaidNode(sid, node)}`);
        emittedNodes.add(node.id);
      }
    }
    lines.push("    end");
  }

  for (const node of spec.nodes) {
    if (!emittedNodes.has(node.id)) {
      lines.push(`    ${formatMermaidNode(idMap.get(node.id)!, node)}`);
    }
  }

  for (const edge of spec.edges) {
    const src = idMap.get(edge.sourceId);
    const dst = idMap.get(edge.targetId);
    if (!src || !dst) {
      warnings.push(
        `Skipped dangling edge '${edge.id}' with missing endpoint.`,
      );
      continue;
    }
    const conn = formatMermaidConnector(edge);
    const labelPart = formatEdgeLabel(edge);
    lines.push(`    ${src} ${conn}${labelPart} ${dst}`);
  }

  return { source: lines.join("\n"), warnings };
}

function parseNodeToken(rawToken: string): {
  readonly id: string;
  readonly label?: string;
  readonly shape?: DiagramShape;
} | null {
  const token = rawToken.trim();
  if (!token) return null;

  const patterns: ReadonlyArray<{
    readonly regex: RegExp;
    readonly shape: DiagramShape;
  }> = [
    {
      regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\(\["?([^"\]]*)"?\]\)$/,
      shape: "terminal",
    },
    {
      regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\[\("?([^")]*)"?\)\]$/,
      shape: "database",
    },
    {
      regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\(\("?([^")]*)"?\)\)$/,
      shape: "circle",
    },
    {
      regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\["?([^"\]]*)"?\]$/,
      shape: "rectangle",
    },
    { regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\("?([^")]*)"?\)$/, shape: "rounded" },
    { regex: /^([a-zA-Z_][a-zA-Z0-9_]*)\{"?([^"}]*)"?\}$/, shape: "diamond" },
  ];

  for (const p of patterns) {
    const match = token.match(p.regex);
    if (match && match[1]) {
      return {
        id: match[1],
        label: (match[2] ?? match[1]).replace(/#quot;/g, '"'),
        shape: p.shape,
      };
    }
  }

  const bare = token.match(/^([a-zA-Z_][a-zA-Z0-9_]*)$/);
  if (bare && bare[1]) {
    return { id: bare[1] };
  }
  return null;
}

/**
 * Parses a tested subset of Mermaid `flowchart`/`graph` source into a structured `DiagramSpec`.
 * Preserves the original source string and warns on unsupported syntax instead of guessing.
 */
export function importMermaidSubset(
  rawSource: string,
  name = "Imported Mermaid Diagram",
): MermaidImportResult {
  const trimmed = rawSource.trim();
  if (!trimmed) {
    return { ok: false, warnings: [], error: "Mermaid source is empty." };
  }
  if (trimmed.length > 200_000) {
    return {
      ok: false,
      warnings: [],
      error: "Mermaid source exceeds 200 KiB limit.",
    };
  }
  if (/<script\b|javascript:/i.test(trimmed)) {
    return {
      ok: false,
      warnings: [],
      error: "Blocked unsafe script content inside Mermaid input.",
    };
  }

  const lines = trimmed
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("%%"));

  const header = lines[0] ?? "";
  const headerMatch = header.match(
    /^(?:flowchart|graph)\s+(TD|TB|LR|RL|BT)\b/i,
  );
  if (!headerMatch) {
    return {
      ok: false,
      warnings: [
        "Visual import currently supports `flowchart` / `graph` headers only; use Source mode for sequence/ER/class syntax.",
      ],
      error: `Unsupported Mermaid header for visual canvas import: '${header}'`,
    };
  }

  const rawDir = headerMatch[1]!.toUpperCase();
  const orientation: DiagramOrientation =
    rawDir === "TB" ? "TD" : (rawDir as DiagramOrientation);

  const nodesMap = new Map<string, DiagramNode>();
  const edges: DiagramEdge[] = [];
  const warnings: string[] = [];

  const ensureNode = (parsed: {
    readonly id: string;
    readonly label?: string;
    readonly shape?: DiagramShape;
  }) => {
    const existing = nodesMap.get(parsed.id);
    if (existing) {
      if (parsed.label || parsed.shape) {
        nodesMap.set(parsed.id, {
          ...existing,
          label: parsed.label ?? existing.label,
          shape: parsed.shape ?? existing.shape,
        });
      }
      return;
    }
    const idx = nodesMap.size;
    nodesMap.set(parsed.id, {
      id: parsed.id,
      label: parsed.label ?? parsed.id,
      shape: parsed.shape ?? "rounded",
      x: 60 + (idx % 4) * 200,
      y: 60 + Math.floor(idx / 4) * 115,
      width: 150,
      height: 54,
    });
  };

  for (let i = 1; i < lines.length; i += 1) {
    const line = lines[i]!;
    if (line.startsWith("subgraph ") || line === "end") {
      warnings.push(`Subgraph line '${line}' preserved in source only.`);
      continue;
    }

    const edgeMatch = line.match(
      /^(.+?)\s*(<-->|-\.->|-\.-|-->|---)\s*(?:\|"([^"]*)"\|)?\s*(.+)$/,
    );
    if (edgeMatch) {
      const leftTok = parseNodeToken(edgeMatch[1]!);
      const op = edgeMatch[2]!;
      const edgeLabel = edgeMatch[3]?.replace(/#quot;/g, '"');
      const rightTok = parseNodeToken(edgeMatch[4]!);

      if (!leftTok || !rightTok) {
        warnings.push(
          `Skipped complex edge expression on line ${i + 1}: '${line}'`,
        );
        continue;
      }
      ensureNode(leftTok);
      ensureNode(rightTok);
      edges.push({
        id: `e_${edges.length + 1}`,
        sourceId: leftTok.id,
        targetId: rightTok.id,
        directed: op !== "---" && op !== "-.-",
        dashed: op.startsWith("-."),
        arrowType:
          op === "<-->"
            ? "both"
            : op === "---" || op === "-.-"
              ? "none"
              : "arrow",
        ...(edgeLabel ? { label: edgeLabel } : {}),
      });
      continue;
    }

    const singleTok = parseNodeToken(line);
    if (singleTok) {
      ensureNode(singleTok);
    } else {
      warnings.push(
        `Unparsed Mermaid line ${i + 1} preserved in source: '${line}'`,
      );
    }
  }

  return {
    ok: true,
    warnings,
    spec: {
      schemaVersion: DIAGRAM_SCHEMA_VERSION,
      id: `diag.imported-${Date.now().toString(36).slice(-5)}`,
      revision: 1,
      name,
      family: "flowchart",
      orientation,
      nodes: Array.from(nodesMap.values()),
      edges,
      groups: [],
      layout: { snapToGrid: true, gridSize: 20, showGrid: true },
      mermaidSource: rawSource,
    },
  };
}
