import type { AlgorithmExecutionTrace } from "../algorithms/types.ts";
import { validateTraceDocument } from "../algorithms/playbackCore.ts";
import { VISUALIZATION_PRESETS } from "../visualizations/presets.ts";

export const WORKSPACE_VIZ_SCHEMA_VERSION = 1 as const;
export const MAX_VIZ_BLOCK_CHARS = 128 * 1024;

export type WorkspaceVizKind =
  "diagram" | "mermaid" | "latex" | "plot" | "algorithm" | "trace";

export interface WorkspaceVizPayload {
  readonly schemaVersion: 1;
  readonly kind: WorkspaceVizKind;
  readonly specId: string;
  readonly revision: number;
  readonly title?: string;
  readonly sidecarPath?: string;
  readonly spec?: unknown;
}

export interface WorkspaceVizBlockSpec {
  readonly id: string;
  readonly rawJson: string;
  readonly parsed?: WorkspaceVizPayload;
  readonly error?: string;
}

export function parseChartPresetPayload(
  source: string,
):
  | { readonly ok: true; readonly payload: WorkspaceVizPayload }
  | { readonly ok: false; readonly error: string } {
  if (source.length > MAX_VIZ_BLOCK_CHARS) {
    return {
      ok: false,
      error: `Chart block exceeds ${MAX_VIZ_BLOCK_CHARS} characters.`,
    };
  }
  let presetId = "";
  let title = "";
  let params: Record<string, unknown> = {};
  let paramsDefined = false;
  for (const rawLine of source.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    const presetMatch = /^preset:\s*([a-z0-9._-]+)$/i.exec(line);
    if (presetMatch) {
      if (presetId)
        return {
          ok: false,
          error: "Chart block defines preset more than once.",
        };
      presetId = presetMatch[1] ?? "";
      continue;
    }
    const titleMatch = /^title:\s*(.*)$/i.exec(line);
    if (titleMatch) {
      title = (titleMatch[1] ?? "")
        .replace(/^(?:"([^"]*)"|'([^']*)')$/, "$1$2")
        .trim();
      continue;
    }
    const paramsMatch = /^params:\s*(.+)$/i.exec(line);
    if (paramsMatch) {
      if (paramsDefined)
        return {
          ok: false,
          error: "Chart block defines params more than once.",
        };
      paramsDefined = true;
      try {
        const parsed: unknown = JSON.parse(paramsMatch[1] ?? "");
        if (
          typeof parsed !== "object" ||
          parsed === null ||
          Array.isArray(parsed)
        ) {
          return { ok: false, error: "Chart params must be a JSON object." };
        }
        params = parsed as Record<string, unknown>;
      } catch (error) {
        return {
          ok: false,
          error:
            error instanceof Error
              ? `Invalid chart params: ${error.message}`
              : "Invalid chart params.",
        };
      }
      continue;
    }
    return {
      ok: false,
      error: `Unsupported chart option: ${line.split(":", 1)[0] ?? line}.`,
    };
  }
  const preset = VISUALIZATION_PRESETS.find((item) => item.id === presetId);
  if (!preset)
    return {
      ok: false,
      error: `Unknown chart preset "${presetId || "(missing)"}".`,
    };
  const validKeys = new Set(preset.controls.map((field) => field.key));
  for (const [key, value] of Object.entries(params)) {
    if (!validKeys.has(key))
      return {
        ok: false,
        error: `Unknown parameter "${key}" for preset "${presetId}".`,
      };
    if (typeof value === "number" && !Number.isFinite(value))
      return { ok: false, error: `Chart parameter "${key}" must be finite.` };
    if (typeof value === "object" || value === null)
      return {
        ok: false,
        error: `Chart parameter "${key}" must be a string, number, or boolean.`,
      };
  }
  return {
    ok: true,
    payload: {
      schemaVersion: 1,
      kind: "plot",
      specId: preset.id,
      revision: preset.revision,
      ...(title ? { title } : {}),
      spec: { presetId: preset.id, params },
    },
  };
}

const VALID_KINDS = new Set<WorkspaceVizKind>([
  "diagram",
  "mermaid",
  "latex",
  "plot",
  "algorithm",
  "trace",
]);

export function validateSafeSidecarPath(rawPath: string): string | null {
  const trimmed = rawPath.trim();
  if (!trimmed) return "Sidecar path must not be empty.";
  if (trimmed.includes("\u0000"))
    return "Sidecar path contains invalid null byte.";
  if (
    /^[a-zA-Z]:/.test(trimmed) ||
    trimmed.startsWith("/") ||
    trimmed.startsWith("\\")
  ) {
    return "Sidecar path must be document-relative (absolute paths are forbidden).";
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed)) {
    return "Sidecar path cannot contain URL schemes.";
  }
  const segments = trimmed.split(/[\\/]+/);
  if (segments.some((s) => s === "..")) {
    return "Sidecar path traversal ('..') is forbidden.";
  }
  if (!/\.(json|mdx?|markdown|mmd)$/i.test(trimmed)) {
    return "Sidecar path must reference a .json, .mdx, .md, .markdown, or .mmd file.";
  }
  return null;
}

export function parseWorkspaceVizPayload(
  rawJson: string,
):
  | { readonly ok: true; readonly payload: WorkspaceVizPayload }
  | { readonly ok: false; readonly error: string } {
  if (rawJson.length > MAX_VIZ_BLOCK_CHARS) {
    return {
      ok: false,
      error: `workspace-viz block exceeds ${MAX_VIZ_BLOCK_CHARS} characters.`,
    };
  }
  let raw: unknown;
  try {
    raw = JSON.parse(rawJson);
  } catch (err) {
    return {
      ok: false,
      error:
        err instanceof Error ? `Invalid JSON: ${err.message}` : "Invalid JSON.",
    };
  }
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return { ok: false, error: "workspace-viz block must be a JSON object." };
  }
  const obj = raw as Record<string, unknown>;
  if (obj.schemaVersion !== WORKSPACE_VIZ_SCHEMA_VERSION) {
    return {
      ok: false,
      error: `Unsupported schemaVersion "${String(obj.schemaVersion)}" (expected ${WORKSPACE_VIZ_SCHEMA_VERSION}).`,
    };
  }
  if (
    typeof obj.kind !== "string" ||
    !VALID_KINDS.has(obj.kind as WorkspaceVizKind)
  ) {
    return {
      ok: false,
      error: `Unsupported workspace-viz kind "${String(obj.kind)}".`,
    };
  }
  if (typeof obj.specId !== "string" || !obj.specId.trim()) {
    return { ok: false, error: "specId must be a non-empty string." };
  }
  const rev = Number(obj.revision ?? 1);
  if (!Number.isInteger(rev) || rev < 1) {
    return { ok: false, error: "revision must be a positive integer." };
  }

  let sidecarPath: string | undefined;
  if (obj.sidecarPath !== undefined) {
    if (typeof obj.sidecarPath !== "string") {
      return { ok: false, error: "sidecarPath must be a string." };
    }
    const pathErr = validateSafeSidecarPath(obj.sidecarPath);
    if (pathErr) {
      return { ok: false, error: pathErr };
    }
    sidecarPath = obj.sidecarPath.trim();
  }

  if (obj.spec === undefined && !sidecarPath) {
    return {
      ok: false,
      error:
        "Block must define either an inline 'spec' or a relative 'sidecarPath'.",
    };
  }

  if (obj.kind === "trace" && obj.spec !== undefined) {
    const traceCheck = validateTraceDocument(obj.spec);
    if (!traceCheck.ok) {
      return {
        ok: false,
        error: `Invalid embedded trace spec: ${traceCheck.errors[0] ?? "schema mismatch"}`,
      };
    }
  }

  return {
    ok: true,
    payload: {
      schemaVersion: 1,
      kind: obj.kind as WorkspaceVizKind,
      specId: obj.specId.trim(),
      revision: rev,
      ...(typeof obj.title === "string" && obj.title.trim()
        ? { title: obj.title.trim() }
        : {}),
      ...(sidecarPath ? { sidecarPath } : {}),
      ...(obj.spec !== undefined ? { spec: obj.spec } : {}),
    },
  };
}

export function formatWorkspaceVizStaticFallback(
  payload: WorkspaceVizPayload,
): string {
  const heading =
    payload.title ||
    `${payload.kind}: ${payload.specId} (rev ${payload.revision})`;
  if (
    payload.kind === "mermaid" &&
    typeof payload.spec === "object" &&
    payload.spec !== null
  ) {
    const src = (payload.spec as { source?: unknown }).source;
    if (typeof src === "string") {
      return `**${heading}**\n\n\`\`\`mermaid\n${src}\n\`\`\``;
    }
  }
  if (
    payload.kind === "latex" &&
    typeof payload.spec === "object" &&
    payload.spec !== null
  ) {
    const tex = (payload.spec as { tex?: unknown }).tex;
    if (typeof tex === "string") {
      return `**${heading}**\n\n$$\n${tex}\n$$`;
    }
  }
  if (
    payload.kind === "trace" &&
    typeof payload.spec === "object" &&
    payload.spec !== null
  ) {
    const t = payload.spec as Partial<AlgorithmExecutionTrace>;
    return [
      `**${heading}**`,
      "",
      `- Origin: \`${t.origin ?? "authored_demonstration"}\``,
      `- Steps: ${Array.isArray(t.events) ? t.events.length : 0}`,
      `- Summary: ${t.finalSummary ?? ""}`,
    ].join("\n");
  }
  return [
    `**${heading}** (\`${payload.kind}\`, \`${payload.specId}\` rev ${payload.revision})`,
    "",
    payload.sidecarPath
      ? `_Sidecar file:_ \`${payload.sidecarPath}\``
      : "_Embedded Graphite visualization block._",
  ].join("\n");
}

export function exportPortableMarkdown(markdownContent: string): string {
  return markdownContent.replace(
    /```workspace-viz\r?\n([\s\S]*?)```/g,
    (full, body: string) => {
      const parsed = parseWorkspaceVizPayload(body.trim());
      if (!parsed.ok) {
        return full;
      }
      return `${formatWorkspaceVizStaticFallback(parsed.payload)}\n\n<details>\n<summary>Graphite Portable Spec (${parsed.payload.specId})</summary>\n\n\`\`\`json\n${body.trim()}\n\`\`\`\n</details>`;
    },
  );
}
