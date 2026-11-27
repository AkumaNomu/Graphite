import { parseGraphInput, parseNumberArray } from "../algorithms/engine.ts";
import { validateTraceDocument } from "../algorithms/playbackCore.ts";
import {
  TRACE_SCHEMA_VERSION,
  type AlgorithmExecutionTrace,
  type AlgorithmStateSnapshot,
  type PseudocodeLine,
  type TraceStepEvent,
} from "../algorithms/types.ts";
import {
  TEMPLATE_SCHEMA_VERSION,
  type TemplateDefinition,
} from "../templates/types.ts";
import type {
  StoryboardDocument,
  StoryboardMode,
  StoryboardStepDraft,
} from "./types.ts";

export const MAX_TRACE_IMPORT_BYTES = 512 * 1024;

function parseIndexList(raw: string, length: number): number[] {
  const tokens = raw
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const out: number[] = [];
  for (const tok of tokens) {
    const idx = Number(tok);
    if (Number.isInteger(idx) && idx >= 0 && idx < length) {
      out.push(idx);
    }
  }
  return out;
}

function parsePointers(raw: string): Record<string, number> {
  const out: Record<string, number> = {};
  for (const part of raw
    .split(/[,;\n]+/)
    .map((s) => s.trim())
    .filter(Boolean)) {
    const [k, v] = part.split("=").map((s) => s.trim());
    const idx = Number(v);
    if (k && Number.isInteger(idx) && idx >= 0) {
      out[k] = idx;
    }
  }
  return out;
}

function parseKeyValues(
  raw: string,
): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {};
  for (const part of raw
    .split(/[,;\n]+/)
    .map((s) => s.trim())
    .filter(Boolean)) {
    const eq = part.indexOf("=");
    if (eq <= 0) continue;
    const k = part.slice(0, eq).trim();
    const vRaw = part.slice(eq + 1).trim();
    if (!k) continue;
    if (vRaw === "true") out[k] = true;
    else if (vRaw === "false") out[k] = false;
    else if (/^-?\d+(\.\d+)?$/.test(vRaw)) out[k] = Number(vRaw);
    else out[k] = vRaw;
  }
  return out;
}

function parseCellCoord(raw: string): [number, number] | undefined {
  const parts = raw
    .split(/[,:\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (parts.length !== 2) return undefined;
  const r = Number(parts[0]);
  const c = Number(parts[1]);
  if (Number.isInteger(r) && Number.isInteger(c) && r >= 0 && c >= 0) {
    return [r, c];
  }
  return undefined;
}

function parseCellCoordList(raw: string): [number, number][] {
  const out: [number, number][] = [];
  for (const chunk of raw
    .split(";")
    .map((s) => s.trim())
    .filter(Boolean)) {
    const coord = parseCellCoord(chunk);
    if (coord) out.push(coord);
  }
  return out;
}

export function parsePseudocodeText(raw: string): PseudocodeLine[] {
  const lines = raw.split(/\r?\n/);
  const out: PseudocodeLine[] = [];
  lines.forEach((line, i) => {
    if (!line.trim()) return;
    const leadingSpaces = line.length - line.trimStart().length;
    out.push({
      id: `line-${i + 1}`,
      text: line.trim(),
      indent: Math.min(6, Math.floor(leadingSpaces / 2)),
    });
  });
  if (out.length === 0) {
    out.push({ id: "line-1", text: "// custom step walkthrough", indent: 0 });
  }
  return out;
}

export function compileStoryboardToTrace(
  doc: StoryboardDocument,
): AlgorithmExecutionTrace {
  const pseudocode = parsePseudocodeText(doc.pseudocodeText);
  const validLineIds = new Set(pseudocode.map((l) => l.id));
  const fallbackLineId = pseudocode[0]!.id;

  const events: TraceStepEvent[] = doc.steps.map((step, index) => {
    const lineId = validLineIds.has(step.lineId) ? step.lineId : fallbackLineId;
    const variables = parseKeyValues(step.varsText);

    const snapshot: AlgorithmStateSnapshot = {
      ...(doc.mode === "array" && step.array
        ? (() => {
            const values = parseNumberArray(step.array.valuesText);
            return {
              array: {
                values,
                activeIndices: parseIndexList(
                  step.array.activeText,
                  values.length,
                ),
                compareIndices: parseIndexList(
                  step.array.compareText,
                  values.length,
                ),
                swapIndices: parseIndexList(step.array.swapText, values.length),
                sortedIndices: parseIndexList(
                  step.array.sortedText,
                  values.length,
                ),
                pointers: parsePointers(step.array.pointersText),
              },
            };
          })()
        : {}),
      ...(doc.mode === "graph" && step.graph
        ? (() => {
            const parsed = parseGraphInput(
              step.graph.edgesText,
              step.graph.directed,
              step.graph.weighted,
              step.graph.currentId || "A",
            );
            const distances: Record<string, string | number> = {};
            for (const [k, v] of Object.entries(
              parseKeyValues(step.graph.distancesText),
            )) {
              if (typeof v === "string" || typeof v === "number") {
                distances[k] = v;
              }
            }
            const curId = step.graph.currentId.trim();
            const actEdge = step.graph.activeEdgeId.trim();
            return {
              graph: {
                directed: parsed.directed,
                weighted: parsed.weighted,
                nodes: parsed.nodes,
                edges: parsed.edges,
                visitedIds: step.graph.visitedText
                  .split(/[\s,]+/)
                  .map((s) => s.trim())
                  .filter(Boolean),
                frontierIds: step.graph.frontierText
                  .split(/[\s,]+/)
                  .map((s) => s.trim())
                  .filter(Boolean),
                ...(curId ? { currentId: curId } : {}),
                ...(actEdge ? { activeEdgeId: actEdge } : {}),
                ...(Object.keys(distances).length > 0 ? { distances } : {}),
              },
            };
          })()
        : {}),
      ...(doc.mode === "dp" && step.dp
        ? (() => {
            const rowLabels = step.dp.rowLabelsText
              .split(",")
              .map((s) => s.trim())
              .filter(Boolean);
            const colLabels = step.dp.colLabelsText
              .split(",")
              .map((s) => s.trim())
              .filter(Boolean);
            const cells = step.dp.rowsText
              .split(/\r?\n/)
              .map((line) => line.trim())
              .filter(Boolean)
              .map((row) =>
                row.split(",").map((cell) => {
                  const trimmed = cell.trim();
                  if (trimmed === "" || trimmed === "." || trimmed === "null") {
                    return null;
                  }
                  const n = Number(trimmed);
                  return Number.isFinite(n) && /^-?\d+(\.\d+)?$/.test(trimmed)
                    ? n
                    : trimmed;
                }),
              );
            const activeCell = parseCellCoord(step.dp.activeCellText);
            const deps = parseCellCoordList(step.dp.dependencyCellsText);
            return {
              dpTable: {
                rowLabels:
                  rowLabels.length > 0
                    ? rowLabels
                    : cells.map((_, r) => `r${r}`),
                colLabels:
                  colLabels.length > 0
                    ? colLabels
                    : (cells[0] ?? []).map((_, c) => `c${c}`),
                cells,
                ...(activeCell !== undefined ? { activeCell } : {}),
                ...(deps.length > 0 ? { dependencyCells: deps } : {}),
              },
            };
          })()
        : {}),
      variables,
      counters: {
        comparisons: doc.steps
          .slice(0, index + 1)
          .filter((s) => s.kind === "compare").length,
        swaps: doc.steps.slice(0, index + 1).filter((s) => s.kind === "swap")
          .length,
        reads: 0,
        writes: doc.steps
          .slice(0, index + 1)
          .filter((s) => s.kind === "write" || s.kind === "update_cell").length,
        visits: doc.steps.slice(0, index + 1).filter((s) => s.kind === "visit")
          .length,
        relaxations: doc.steps
          .slice(0, index + 1)
          .filter((s) => s.kind === "relax").length,
        cellsUpdated: doc.steps
          .slice(0, index + 1)
          .filter((s) => s.kind === "update_cell").length,
        stepCount: index + 1,
      },
    };

    return {
      index,
      kind: step.kind,
      lineId,
      explanation: step.explanation.trim() || `Step ${index + 1}`,
      snapshot,
    };
  });

  const cleanTitle = doc.title.trim() || "Custom Walkthrough";
  return {
    schemaVersion: TRACE_SCHEMA_VERSION,
    origin: "authored_demonstration",
    algorithmId: `custom.${doc.mode}`,
    title: cleanTitle,
    pseudocode,
    events,
    truncated: false,
    warnings: [],
    finalSummary: `${cleanTitle} (${events.length} authored steps)`,
  };
}

export function createDefaultStoryboard(
  mode: StoryboardMode,
): StoryboardDocument {
  if (mode === "graph") {
    const steps: StoryboardStepDraft[] = [
      {
        id: "st-1",
        kind: "init",
        lineId: "line-1",
        explanation: "Start custom traversal at vertex A.",
        varsText: "current=A",
        graph: {
          directed: true,
          weighted: true,
          edgesText: "A->B:3, A->C:5, B->D:2, C->D:1",
          visitedText: "",
          frontierText: "A",
          currentId: "A",
          activeEdgeId: "",
          distancesText: "A=0, B=inf, C=inf, D=inf",
        },
      },
      {
        id: "st-2",
        kind: "relax",
        lineId: "line-2",
        explanation: "Explore B from A (distance 3).",
        varsText: "current=A, next=B",
        graph: {
          directed: true,
          weighted: true,
          edgesText: "A->B:3, A->C:5, B->D:2, C->D:1",
          visitedText: "A",
          frontierText: "B, C",
          currentId: "B",
          activeEdgeId: "e-0-A-B",
          distancesText: "A=0, B=3, C=5, D=inf",
        },
      },
    ];
    return {
      schemaVersion: 1,
      title: "Two-Hop Graph Walkthrough",
      mode: "graph",
      pseudocodeText:
        "start at source A\n  relax neighbors B and C\n  settle destination D",
      steps,
    };
  }

  if (mode === "dp") {
    const steps: StoryboardStepDraft[] = [
      {
        id: "st-1",
        kind: "init",
        lineId: "line-1",
        explanation: "Seed base cases in DP row 0.",
        varsText: "base=true",
        dp: {
          rowLabelsText: "dp[0..4]",
          colLabelsText: "0, 1, 2, 3, 4",
          rowsText: "1, 1, ., ., .",
          activeCellText: "0,1",
          dependencyCellsText: "",
        },
      },
      {
        id: "st-2",
        kind: "update_cell",
        lineId: "line-2",
        explanation: "Fill cell [0,2] from previous two entries.",
        varsText: "i=2, val=2",
        dp: {
          rowLabelsText: "dp[0..4]",
          colLabelsText: "0, 1, 2, 3, 4",
          rowsText: "1, 1, 2, ., .",
          activeCellText: "0,2",
          dependencyCellsText: "0,0; 0,1",
        },
      },
    ];
    return {
      schemaVersion: 1,
      title: "1D DP Recurrence Walkthrough",
      mode: "dp",
      pseudocodeText:
        "initialize base cells [0], [1]\n  for i >= 2: dp[i] = dp[i-1] + dp[i-2]",
      steps,
    };
  }

  // Default array walkthrough
  return {
    schemaVersion: 1,
    title: "Two-Pointer Partition Walkthrough",
    mode: "array",
    pseudocodeText:
      "left = 0; right = n - 1\n  compare arr[left] and arr[right]\n  swap out-of-order pair",
    steps: [
      {
        id: "st-1",
        kind: "init",
        lineId: "line-1",
        explanation: "Initialize left and right pointers on unsorted array.",
        varsText: "left=0, right=4",
        array: {
          valuesText: "18, 5, 12, 24, 9",
          activeText: "0, 4",
          compareText: "",
          swapText: "",
          sortedText: "",
          pointersText: "L=0, R=4",
        },
      },
      {
        id: "st-2",
        kind: "compare",
        lineId: "line-2",
        explanation: "Compare values at L (18) and R (9): 18 > 9.",
        varsText: "left=0, right=4, outOfOrder=true",
        array: {
          valuesText: "18, 5, 12, 24, 9",
          activeText: "",
          compareText: "0, 4",
          swapText: "",
          sortedText: "",
          pointersText: "L=0, R=4",
        },
      },
      {
        id: "st-3",
        kind: "swap",
        lineId: "line-3",
        explanation: "Swap indices 0 and 4 so 9 moves left and 18 moves right.",
        varsText: "left=1, right=3",
        array: {
          valuesText: "9, 5, 12, 24, 18",
          activeText: "",
          compareText: "",
          swapText: "0, 4",
          sortedText: "0, 4",
          pointersText: "L=1, R=3",
        },
      },
    ],
  };
}

export function parseAndValidateTraceJson(rawJson: string): {
  readonly ok: boolean;
  readonly errors: readonly string[];
  readonly trace?: AlgorithmExecutionTrace;
} {
  if (rawJson.length > MAX_TRACE_IMPORT_BYTES) {
    return {
      ok: false,
      errors: [
        `Trace JSON exceeds safety limit of ${MAX_TRACE_IMPORT_BYTES} bytes.`,
      ],
    };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch (err) {
    return {
      ok: false,
      errors: [
        err instanceof Error ? `Invalid JSON: ${err.message}` : "Invalid JSON.",
      ],
    };
  }
  return validateTraceDocument(parsed);
}

export function buildStoryboardTemplateDefinition(
  trace: AlgorithmExecutionTrace,
  customName: string,
): TemplateDefinition {
  const cleanName = customName.trim() || trace.title || "Custom Trace Preset";
  const slug = cleanName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)/g, "")
    .slice(0, 48);

  return {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: `user.trace.${slug || "walkthrough"}`,
    revision: 1,
    name: cleanName,
    description: `Custom authored visualization trace (${trace.events.length} steps).`,
    category: "algorithm",
    tags: ["custom-trace", trace.origin],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: [
      {
        key: "title",
        label: "Trace Title",
        type: "text",
        required: true,
        defaultValue: cleanName,
        order: 0,
      },
    ],
    output: {
      kind: "algorithm_config",
      mode: "structured_json",
      spec: {
        title: { $var: "title" },
        origin: "authored_demonstration",
        trace,
      },
    },
    preview: {
      sampleInputs: { title: cleanName },
    },
  };
}

export function buildTraceMarkdownBlock(
  trace: AlgorithmExecutionTrace,
): string {
  return [
    `# ${trace.title}`,
    "",
    `> Origin: **${trace.origin === "authored_demonstration" ? "Authored Demonstration" : "Verified Algorithm"}** (${trace.events.length} steps)`,
    "",
    "```workspace-viz",
    JSON.stringify(
      {
        schemaVersion: 1,
        kind: "trace",
        specId: trace.algorithmId,
        revision: 1,
        title: trace.title,
        spec: trace,
      },
      null,
      2,
    ),
    "```",
    "",
  ].join("\n");
}
