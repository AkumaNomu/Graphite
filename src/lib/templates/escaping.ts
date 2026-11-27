import DOMPurify from "dompurify";

function stringifyValue(value: unknown): string {
  if (value === null || value === undefined) {
    return "";
  }
  if (typeof value === "string") {
    return value;
  }
  if (typeof value === "number" || typeof value === "boolean") {
    return String(value);
  }
  if (Array.isArray(value)) {
    return value.map((item) => stringifyValue(item)).join(", ");
  }
  return JSON.stringify(value);
}

/**
 * Escapes arbitrary text for Markdown prose paragraphs, headings, and list items.
 */
export function escapeMarkdownText(value: unknown): string {
  const raw = stringifyValue(value).replace(/\r\n?/g, "\n");
  return raw.replace(/([\\`*_{}[\]()#<>|])/g, "\\$1");
}

/**
 * Formats an inline code span safely, choosing a fence wider than contained backticks.
 */
export function escapeMarkdownInlineCode(value: unknown): string {
  const raw = stringifyValue(value).replace(/\r?\n/g, " ");
  const matches = raw.match(/`+/g);
  const maxRun = matches ? Math.max(...matches.map((m) => m.length)) : 0;
  const fence = "`".repeat(maxRun + 1);
  const needsPadding = raw.startsWith("`") || raw.endsWith("`");
  return needsPadding ? `${fence} ${raw} ${fence}` : `${fence}${raw}${fence}`;
}

/**
 * Escapes content placed inside a Markdown pipe table cell.
 */
export function escapeMarkdownTableCell(value: unknown): string {
  return escapeMarkdownText(value).replace(/\n+/g, " ");
}

/**
 * Escapes text rendered inside Mermaid quoted node/edge/participant labels (`"..."`).
 * Neutralizes quotes, HTML brackets, semicolons, and newlines so labels cannot alter syntax.
 */
const MERMAID_ESCAPE_MAP: Readonly<Record<string, string>> = {
  "&": "&amp;",
  '"': "#quot;",
  "<": "&lt;",
  ">": "&gt;",
  ";": "#59;",
  "`": "'",
};

export function escapeMermaidLabel(value: unknown): string {
  const compact = stringifyValue(value)
    .replace(/\r?\n+/g, " ")
    .replace(/\t+/g, " ")
    .trim();
  return compact.replace(/[&"<>;`]/g, (ch) => MERMAID_ESCAPE_MAP[ch] ?? ch);
}

/**
 * Produces a deterministic, syntax-safe Mermaid identifier (`[a-zA-Z_][a-zA-Z0-9_]*`).
 */
export function escapeMermaidIdentifier(
  value: unknown,
  fallbackPrefix = "node",
): string {
  const raw = stringifyValue(value).trim();
  const cleaned = raw.replace(/[^a-zA-Z0-9_]/g, "_");
  if (!cleaned || !/^[a-zA-Z_]/.test(cleaned)) {
    let hash = 2166136261;
    for (let i = 0; i < raw.length; i += 1) {
      hash ^= raw.charCodeAt(i);
      hash = Math.imul(hash, 16777619);
    }
    const suffix = (hash >>> 0).toString(36);
    return `${fallbackPrefix}_${cleaned || "id"}_${suffix}`;
  }
  return cleaned.slice(0, 64);
}

/**
 * Escapes text arguments used inside LaTeX `\text{...}` or labels.
 */
export function escapeLatexText(value: unknown): string {
  const raw = stringifyValue(value).replace(/\r\n?/g, " ");
  return raw
    .replace(/\\/g, "\\textbackslash{}")
    .replace(/([{}%$&_#])/g, "\\$1")
    .replace(/\^/g, "\\textasciicircum{}")
    .replace(/~/g, "\\textasciitilde{}");
}

const UNSAFE_LATEX_DIRECTIVE =
  /\\(?:write\d*|immediate|openout|openin|read|input|include|catcode|def|edef|gdef|xdef|csname|href\s*\{\s*javascript:|url\s*\{\s*javascript:)/i;

/**
 * Validates and cleans a mathematical LaTeX expression fragment while blocking file/macro escape directives.
 */
export function sanitizeLatexMathFragment(value: unknown): string {
  const raw = stringifyValue(value).replace(/\r\n?/g, "\n").trim();
  if (UNSAFE_LATEX_DIRECTIVE.test(raw)) {
    return "\\text{[blocked unsafe LaTeX directive]}";
  }
  return raw;
}

/**
 * Escapes XML attribute and text node characters for SVG serialization.
 */
export function escapeXmlText(value: unknown): string {
  return stringifyValue(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function stripUnsafeSvgFallback(svg: string): string {
  return svg
    .replace(/<script\b[\s\S]*?<\/script>/gi, "")
    .replace(/<foreignObject\b[\s\S]*?<\/foreignObject>/gi, "")
    .replace(/<iframe\b[\s\S]*?<\/iframe>/gi, "")
    .replace(/<style\b[\s\S]*?<\/style>/gi, "")
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "")
    .replace(
      /\s(?:xlink:)?href\s*=\s*(?:"\s*(?:javascript|vbscript|data):[^"]*"|'\s*(?:javascript|vbscript|data):[^']*')/gi,
      "",
    );
}

/**
 * Sanitizes SVG markup for trusted preview output, stripping executable scripts and handlers.
 */
export function sanitizeSvgMarkup(rawSvg: string): string {
  const stripped = stripUnsafeSvgFallback(rawSvg);
  const canUseDomPurify =
    typeof window !== "undefined" && typeof DOMPurify.sanitize === "function";
  if (!canUseDomPurify) {
    return stripped;
  }
  return DOMPurify.sanitize(stripped, {
    USE_PROFILES: { svg: true },
    FORBID_TAGS: [
      "script",
      "foreignObject",
      "iframe",
      "object",
      "embed",
      "style",
    ],
    FORBID_ATTR: ["onload", "onerror", "onclick", "onmouseover", "onfocus"],
  });
}

const POISONED_KEYS = new Set(["__proto__", "constructor", "prototype"]);

function sanitizeJsonNode(node: unknown): unknown {
  if (node === null || node === undefined) {
    return null;
  }
  if (typeof node === "number") {
    if (!Number.isFinite(node)) {
      throw new Error("Structured JSON output contains a non-finite number");
    }
    return node;
  }
  if (typeof node === "string" || typeof node === "boolean") {
    return node;
  }
  if (Array.isArray(node)) {
    return node.map((item) => sanitizeJsonNode(item));
  }
  if (typeof node === "object") {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(node as Record<string, unknown>)) {
      if (POISONED_KEYS.has(k)) {
        continue;
      }
      out[k] = sanitizeJsonNode(v);
    }
    return out;
  }
  throw new Error(`Unsupported value type '${typeof node}' in JSON output`);
}

export function serializeStructuredJson(value: unknown): {
  readonly data: unknown;
  readonly text: string;
} {
  const clean = sanitizeJsonNode(value);
  return {
    data: clean,
    text: JSON.stringify(clean, null, 2),
  };
}
