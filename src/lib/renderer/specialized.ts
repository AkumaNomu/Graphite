import { escapeHtml } from "./code.ts";
import { parseMarkdownDocument } from "./markdown.ts";
import type { DocumentSource, RenderedDocument } from "./types.ts";

export interface ContentRenderer {
  readonly id: "markdown" | "json" | "plain";
  readonly matches: (source: DocumentSource) => boolean;
  readonly render: (source: DocumentSource) => RenderedDocument;
}

function emptyFrontmatter(body: string) {
  return {
    hasFrontmatter: false,
    data: {},
    entries: [],
    body,
  };
}

function renderJsonDocument(source: DocumentSource): RenderedDocument {
  const raw = source.content ?? "";
  let formatted = raw;
  const warnings: string[] = [];

  try {
    formatted = JSON.stringify(JSON.parse(raw), null, 2);
  } catch (err) {
    warnings.push(
      `Invalid JSON (${err instanceof Error ? err.message : "parse error"}); showing raw text.`,
    );
  }

  return {
    kind: "json",
    frontmatter: emptyFrontmatter(raw),
    outline: [],
    html: `<pre class="md-plain-pre"><code>${escapeHtml(formatted)}</code></pre>`,
    plainText: formatted,
    mathBlocks: new Map(),
    codeBlocks: new Map(),
    mermaidBlocks: new Map(),
    vizBlocks: new Map(),
    images: new Map(),
    warnings,
    isLargeDocument: false,
    wordCount: formatted.trim() ? formatted.trim().split(/\s+/).length : 0,
    charCount: raw.length,
  };
}

function renderPlainDocument(source: DocumentSource): RenderedDocument {
  const raw = source.content ?? "";
  return {
    kind: "plain",
    frontmatter: emptyFrontmatter(raw),
    outline: [],
    html: `<pre class="md-plain-pre"><code>${escapeHtml(raw)}</code></pre>`,
    plainText: raw,
    mathBlocks: new Map(),
    codeBlocks: new Map(),
    mermaidBlocks: new Map(),
    vizBlocks: new Map(),
    images: new Map(),
    warnings: [],
    isLargeDocument: false,
    wordCount: raw.trim() ? raw.trim().split(/\s+/).length : 0,
    charCount: raw.length,
  };
}

const SPECIALIZED_RENDERERS: readonly ContentRenderer[] = [
  {
    id: "json",
    matches: (source) =>
      source.mimeType === "application/json" ||
      Boolean(source.title?.toLowerCase().endsWith(".json")),
    render: renderJsonDocument,
  },
  {
    id: "plain",
    matches: (source) => source.mimeType === "text/plain",
    render: renderPlainDocument,
  },
  {
    id: "markdown",
    matches: () => true,
    render: parseMarkdownDocument,
  },
];

/**
 * Selects the matching internal renderer (JSON, plain text, or Markdown) without runtime plugins.
 */
export function prepareDocumentForView(
  source: DocumentSource,
  editable = false,
): RenderedDocument {
  const renderer =
    SPECIALIZED_RENDERERS.find((entry) => entry.matches(source)) ??
    SPECIALIZED_RENDERERS[SPECIALIZED_RENDERERS.length - 1]!;
  return editable && renderer.id === "markdown"
    ? parseMarkdownDocument(source, false, true)
    : renderer.render(source);
}
