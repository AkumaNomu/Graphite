import { ALGORITHM_DEFINITIONS } from "../../lib/algorithms/presets.ts";
import type {
  AlgorithmDefinition,
  AlgorithmExecutionTrace,
  AlgorithmFamily,
} from "../../lib/algorithms/types.ts";
import {
  TEMPLATE_SCHEMA_VERSION,
  type TemplateDefinition,
  type TemplateInputField,
} from "../../lib/templates/types.ts";

export function filterAlgorithms(
  family: "all" | Exclude<AlgorithmFamily, "custom">,
  query: string,
): readonly AlgorithmDefinition[] {
  const q = query.trim().toLowerCase();
  return ALGORITHM_DEFINITIONS.filter((def) => {
    if (family !== "all" && def.family !== family) {
      return false;
    }
    if (!q) return true;
    return (
      def.name.toLowerCase().includes(q) ||
      def.summary.toLowerCase().includes(q) ||
      def.family.toLowerCase().includes(q)
    );
  });
}

export function defaultParamsForAlgorithm(
  def: AlgorithmDefinition,
): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {};
  for (const field of def.inputs) {
    out[field.key] = field.defaultValue;
  }
  return out;
}

export function buildAlgorithmTemplateDefinition(
  def: AlgorithmDefinition,
  params: Readonly<Record<string, string | number | boolean>>,
  customName?: string,
): TemplateDefinition {
  const cleanTitle =
    (customName ?? `${def.name} Preset`).trim() || `${def.name} Preset`;
  const slug = cleanTitle
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)/g, "")
    .slice(0, 48);
  const id = `user.algorithm.${slug || def.id}`;

  const fields: TemplateInputField[] = def.inputs.map((field, index) => ({
    key: field.key,
    label: field.label,
    type:
      field.type === "multiline"
        ? "multiline"
        : field.type === "number"
          ? "number"
          : field.type === "boolean"
            ? "boolean"
            : "text",
    required: true,
    defaultValue: params[field.key] ?? field.defaultValue,
    order: index,
    ...(field.min !== undefined ? { min: field.min } : {}),
    ...(field.max !== undefined ? { max: field.max } : {}),
  }));

  const specEntries: Record<string, unknown> = {
    algorithmId: def.id,
    algorithmRevision: def.revision,
    family: def.family,
    params: Object.fromEntries(def.inputs.map((f) => [f.key, { $var: f.key }])),
  };

  return {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id,
    revision: 1,
    name: cleanTitle,
    description: `Saved algorithm setup for ${def.name}: ${def.summary}`,
    category: "algorithm",
    tags: ["algorithm", def.family, def.id],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: fields,
    output: {
      kind: "algorithm_config",
      mode: "structured_json",
      spec: specEntries,
    },
    preview: {
      sampleInputs: { ...params },
    },
  };
}

export function buildAlgorithmMarkdownSummary(
  def: AlgorithmDefinition,
  trace: AlgorithmExecutionTrace,
  params: Readonly<Record<string, string | number | boolean>>,
): string {
  const lastEvent = trace.events[trace.events.length - 1];
  const counters = lastEvent?.snapshot.counters;

  return [
    `# ${def.name}`,
    "",
    def.summary,
    "",
    "## Complexity & Prerequisites",
    "",
    `| Metric | Value |`,
    `| --- | --- |`,
    `| Best Time | ${def.complexity.timeBest} |`,
    `| Average Time | ${def.complexity.timeAvg} |`,
    `| Worst Time | ${def.complexity.timeWorst} |`,
    `| Space | ${def.complexity.space} |`,
    "",
    `**Prerequisites:** ${def.prerequisites.join("; ")}`,
    "",
    "## Key Invariants",
    "",
    ...def.invariants.map((inv) => `- ${inv}`),
    "",
    "## Run Summary",
    "",
    `- **Outcome:** ${trace.finalSummary}`,
    `- **Steps Executed:** ${trace.events.length}`,
    ...(counters
      ? [
          `- **Comparisons:** ${counters.comparisons}, **Swaps:** ${counters.swaps}, **Reads/Writes:** ${counters.reads + counters.writes}`,
        ]
      : []),
    "",
    "## Embedded Interactive Block",
    "",
    "```workspace-viz",
    JSON.stringify(
      {
        schemaVersion: 1,
        kind: "algorithm",
        specId: def.id,
        revision: def.revision,
        title: def.name,
        spec: {
          algorithmId: def.id,
          params,
        },
      },
      null,
      2,
    ),
    "```",
    "",
  ].join("\n");
}
