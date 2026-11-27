import type { FrontmatterResult } from "./types.ts";

function parseScalar(raw: string): unknown {
  const trimmed = raw.trim();
  if (trimmed === "true") return true;
  if (trimmed === "false") return false;
  if (trimmed === "null" || trimmed === "~") return null;
  if (/^-?\d+(\.\d+)?$/.test(trimmed)) return Number(trimmed);

  if (
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
  ) {
    return trimmed.slice(1, -1);
  }

  if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
    const inner = trimmed.slice(1, -1).trim();
    if (!inner) return [];
    return inner.split(",").map((item) => parseScalar(item));
  }

  return trimmed;
}

function formatValue(value: unknown): string {
  if (Array.isArray(value)) {
    return value.map((item) => formatValue(item)).join(", ");
  }
  if (value === null || value === undefined) {
    return "";
  }
  return String(value);
}

/**
 * Extracts a leading YAML frontmatter block (`--- ... ---`) without affecting later rules.
 */
export function extractFrontmatter(content: string): FrontmatterResult {
  const normalized = content.replace(/^\uFEFF/, "");
  const match = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(normalized);

  if (!match) {
    return {
      hasFrontmatter: false,
      data: {},
      entries: [],
      body: normalized,
    };
  }

  const rawBlock = match[1] ?? "";
  const body = normalized.slice(match[0].length);
  const data: Record<string, unknown> = {};
  let currentListKey: string | null = null;

  for (const line of rawBlock.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) {
      continue;
    }

    if (trimmed.startsWith("- ") && currentListKey) {
      const existing = Array.isArray(data[currentListKey])
        ? (data[currentListKey] as unknown[])
        : [];
      existing.push(parseScalar(trimmed.slice(2)));
      data[currentListKey] = existing;
      continue;
    }

    const colonIndex = line.indexOf(":");
    if (colonIndex > 0) {
      const key = line.slice(0, colonIndex).trim();
      const rest = line.slice(colonIndex + 1).trim();
      if (!key) {
        currentListKey = null;
        continue;
      }

      if (rest === "") {
        data[key] = [];
        currentListKey = key;
      } else {
        data[key] = parseScalar(rest);
        currentListKey = null;
      }
    } else {
      currentListKey = null;
    }
  }

  const entries = Object.entries(data).map(
    ([key, val]) => [key, formatValue(val)] as const,
  );

  return {
    hasFrontmatter: entries.length > 0,
    data,
    entries,
    body,
  };
}
