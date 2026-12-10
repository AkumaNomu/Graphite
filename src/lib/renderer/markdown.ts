import MarkdownIt from "markdown-it";
import footnotePlugin from "markdown-it-footnote";

import { escapeHtml, parseFenceMeta } from "./code.ts";
import { extractFrontmatter } from "./frontmatter.ts";
import {
  mapMarkdownTextRuns,
  markdownStructure,
  rewriteMarkdownRun,
} from "./markdownEditing.ts";
import { registerMathPlugin } from "./math.ts";
import {
  classifyAndValidateLink,
  classifyImageSource,
  sanitizeMarkdownHtml,
} from "./security.ts";
import { createSlugger } from "./slug.ts";
import type {
  CodeBlockSpec,
  DocumentSource,
  ImageAssetSpec,
  MathBlockSpec,
  MermaidBlockSpec,
  OutlineHeading,
  RenderedDocument,
  RenderedMarkdownBlock,
} from "./types.ts";
import {
  parseChartPresetPayload,
  parseWorkspaceVizPayload,
  type WorkspaceVizBlockSpec,
} from "./vizBlock.ts";

export const LARGE_DOCUMENT_CHAR_LIMIT = 500_000;
const COLLAPSE_CODE_LINE_THRESHOLD = 32;

const CALLOUT_LABELS: Record<string, string> = {
  note: "Note",
  tip: "Tip",
  important: "Important",
  warning: "Warning",
  caution: "Caution",
};

function extractPlainInlineText(
  children: ReadonlyArray<{ type: string; content: string }> | null | undefined,
): string {
  if (!children) return "";
  return children
    .filter(
      (t) =>
        t.type === "text" ||
        t.type === "code_inline" ||
        t.type === "softbreak" ||
        t.type === "hardbreak",
    )
    .map((t) =>
      t.type === "softbreak" || t.type === "hardbreak" ? " " : t.content,
    )
    .join("")
    .trim();
}

function countWords(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  return trimmed.split(/\s+/).length;
}

/**
 * Parses and sanitizes a Markdown document into structured HTML, outline,
 * frontmatter, and lazy-enhancement block descriptors.
 */
export function parseMarkdownDocument(
  source: DocumentSource,
  includeBlocks = false,
  editable = false,
): RenderedDocument {
  const rawContent = source.content ?? "";
  const charCount = rawContent.length;
  const isLargeDocument = charCount > LARGE_DOCUMENT_CHAR_LIMIT;
  const warnings: string[] = [];

  const effectiveContent = isLargeDocument
    ? rawContent.slice(0, LARGE_DOCUMENT_CHAR_LIMIT)
    : rawContent;

  if (isLargeDocument) {
    warnings.push(
      `Document exceeds ${(LARGE_DOCUMENT_CHAR_LIMIT / 1000).toFixed(0)} KB; displaying truncated preview for responsiveness.`,
    );
  }

  const frontmatter = extractFrontmatter(effectiveContent);
  const body = frontmatter.body;
  const allowRemoteImages = source.allowRemoteImages === true;

  const mathBlocks = new Map<string, MathBlockSpec>();
  const codeBlocks = new Map<string, CodeBlockSpec>();
  const mermaidBlocks = new Map<string, MermaidBlockSpec>();
  const vizBlocks = new Map<string, WorkspaceVizBlockSpec>();
  const images = new Map<string, ImageAssetSpec>();
  const outline: OutlineHeading[] = [];

  let codeSeq = 0;
  let mermaidSeq = 0;
  let vizSeq = 0;
  let imageSeq = 0;

  const md = new MarkdownIt({
    html: true,
    linkify: true,
    typographer: false,
    breaks: false,
  });

  md.use(footnotePlugin);
  registerMathPlugin(md, mathBlocks);

  // Core transformation pass: headings/anchors, task lists, GitHub callouts.
  md.core.ruler.after("inline", "graphite_enhancements", (state) => {
    const tokens = state.tokens;
    const slugify = createSlugger();
    const { outline: parseOutline } = state.env as {
      outline?: OutlineHeading[];
    };

    for (let i = 0; i < tokens.length; i++) {
      const token = tokens[i];
      if (!token) continue;

      // 1. Heading IDs & outline extraction
      if (token.type === "heading_open") {
        const inlineToken = tokens[i + 1];
        const level = Number.parseInt(token.tag.slice(1), 10) || 1;
        const text = extractPlainInlineText(inlineToken?.children);
        const id = slugify(text);

        token.attrSet("id", id);
        parseOutline?.push({ level, text: text || id, id });

        if (inlineToken?.children) {
          const anchorToken = new state.Token("html_inline", "", 0);
          anchorToken.content = ` <a class="md-anchor" href="#${escapeHtml(id)}" data-anchor-id="${escapeHtml(id)}" data-link-kind="anchor" aria-label="Link to ${escapeHtml(text || id)}">#</a>`;
          anchorToken.meta = { graphiteHeadingAnchor: true };
          inlineToken.children.push(anchorToken);
        }
      }

      // 2. GitHub-style callouts: `> [!NOTE]`
      if (token.type === "blockquote_open") {
        const maybeParagraph = tokens[i + 1];
        const maybeInline = tokens[i + 2];
        if (
          maybeParagraph?.type === "paragraph_open" &&
          maybeInline?.type === "inline" &&
          maybeInline.children &&
          maybeInline.children.length > 0
        ) {
          const firstChild = maybeInline.children[0];
          if (firstChild?.type === "text") {
            const match = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*/i.exec(
              firstChild.content,
            );
            if (match?.[1]) {
              const calloutType = match[1].toLowerCase();
              token.meta = { calloutType };
              firstChild.content = firstChild.content.slice(match[0].length);
              if (
                firstChild.content === "" &&
                maybeInline.children[1]?.type === "softbreak"
              ) {
                maybeInline.children.splice(0, 2);
              }
            }
          }
        }
      }

      // 3. Task lists: `- [ ]` / `- [x]`
      if (token.type === "list_item_open") {
        const pOpen = tokens[i + 1];
        const inlineToken = tokens[i + 2];
        if (
          pOpen?.type === "paragraph_open" &&
          inlineToken?.type === "inline" &&
          inlineToken.children &&
          inlineToken.children.length > 0
        ) {
          const first = inlineToken.children[0];
          if (first?.type === "text") {
            const taskMatch = /^\[( |x|X)\]\s+/.exec(first.content);
            if (taskMatch?.[1] !== undefined) {
              const checked = taskMatch[1].toLowerCase() === "x";
              token.attrJoin("class", "md-task-item");
              first.content = first.content.slice(taskMatch[0].length);
              const checkbox = new state.Token("html_inline", "", 0);
              checkbox.content = `<input type="checkbox" class="md-task-checkbox" disabled${checked ? " checked" : ""} /> `;
              inlineToken.children.unshift(checkbox);
            }
          }
        }
      }
    }
  });

  // Blockquotes / callouts
  const defaultBlockquoteOpen =
    md.renderer.rules.blockquote_open ??
    ((tokens, idx, options, _env, self) =>
      self.renderToken(tokens, idx, options));
  const defaultBlockquoteClose =
    md.renderer.rules.blockquote_close ??
    ((tokens, idx, options, _env, self) =>
      self.renderToken(tokens, idx, options));

  md.renderer.rules.blockquote_open = (tokens, idx, options, env, self) => {
    const calloutType = tokens[idx]?.meta?.calloutType as string | undefined;
    if (calloutType && CALLOUT_LABELS[calloutType]) {
      return `<aside class="md-callout md-callout--${calloutType}" data-callout="${calloutType}"><div class="md-callout-title"><span class="md-callout-icon" aria-hidden="true">✦</span>${CALLOUT_LABELS[calloutType]}</div>`;
    }
    return defaultBlockquoteOpen(tokens, idx, options, env, self);
  };

  md.renderer.rules.blockquote_close = (tokens, idx, options, env, self) => {
    // Find matching open token level
    const closeLevel = tokens[idx]?.level ?? 0;
    for (let j = idx - 1; j >= 0; j--) {
      const candidate = tokens[j];
      if (
        candidate?.type === "blockquote_open" &&
        candidate.level === closeLevel
      ) {
        if (candidate.meta?.calloutType) {
          return "</aside>\n";
        }
        break;
      }
    }
    return defaultBlockquoteClose(tokens, idx, options, env, self);
  };

  // Wide table wrapper
  md.renderer.rules.table_open = () => '<div class="md-table-wrap"><table>\n';
  md.renderer.rules.table_close = () => "</table></div>\n";

  // Fenced code & Mermaid diagram placeholders
  md.renderer.rules.fence = (tokens, idx) => {
    const token = tokens[idx];
    if (!token) return "";
    const meta = parseFenceMeta(token.info);
    const code = token.content.replace(/\n$/, "");

    if (meta.language === "mermaid") {
      const id = `mermaid-${++mermaidSeq}`;
      mermaidBlocks.set(id, { id, source: code });
      return `<div class="md-mermaid-slot" data-graphite-mermaid="${id}"></div>\n`;
    }

    if (meta.language === "workspace-viz") {
      const id = `viz-${++vizSeq}`;
      const parsed = parseWorkspaceVizPayload(code);
      vizBlocks.set(
        id,
        parsed.ok
          ? { id, rawJson: code, parsed: parsed.payload }
          : { id, rawJson: code, error: parsed.error },
      );
      return `<div class="md-viz-slot" data-graphite-viz="${id}"></div>\n`;
    }

    if (meta.language === "chart") {
      const id = `chart-${++vizSeq}`;
      const parsed = parseChartPresetPayload(code);
      vizBlocks.set(
        id,
        parsed.ok
          ? { id, rawJson: code, parsed: parsed.payload }
          : { id, rawJson: code, error: parsed.error },
      );
      return `<div class="md-viz-slot" data-graphite-viz="${id}"></div>\n`;
    }

    const id = `code-${++codeSeq}`;
    const lineCount = code === "" ? 1 : code.split("\n").length;
    codeBlocks.set(id, {
      id,
      language: meta.language,
      code,
      ...(meta.filename ? { filename: meta.filename } : {}),
      highlightLines: meta.highlightLines,
      lineCount,
      collapsible: lineCount > COLLAPSE_CODE_LINE_THRESHOLD,
    });
    return `<div class="md-code-slot" data-graphite-code="${id}"></div>\n`;
  };

  // Indented code blocks
  md.renderer.rules.code_block = (tokens, idx) => {
    const token = tokens[idx];
    if (!token) return "";
    const code = token.content.replace(/\n$/, "");
    const id = `code-${++codeSeq}`;
    const lineCount = code === "" ? 1 : code.split("\n").length;
    codeBlocks.set(id, {
      id,
      language: "text",
      code,
      highlightLines: [],
      lineCount,
      collapsible: lineCount > COLLAPSE_CODE_LINE_THRESHOLD,
    });
    return `<div class="md-code-slot" data-graphite-code="${id}"></div>\n`;
  };

  // Links with protocol validation
  const defaultLinkOpen =
    md.renderer.rules.link_open ??
    ((tokens, idx, options, _env, self) =>
      self.renderToken(tokens, idx, options));

  md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
    const token = tokens[idx];
    if (!token) return "";
    const rawHref = String(token.attrGet("href") ?? "");
    const check = classifyAndValidateLink(rawHref);

    if (check.kind === "blocked") {
      token.attrSet("href", "#blocked");
      token.attrSet("data-link-kind", "blocked");
      token.attrSet("data-blocked-reason", check.reason ?? "Blocked link");
      token.attrJoin("class", "md-blocked-link");
      return defaultLinkOpen(tokens, idx, options, env, self);
    }

    token.attrSet("href", check.href);
    token.attrSet("data-link-kind", check.kind);
    if (check.kind === "external") {
      token.attrSet("rel", "noopener noreferrer");
    }
    return defaultLinkOpen(tokens, idx, options, env, self);
  };

  // Images as typed slots with remote-image gating
  md.renderer.rules.image = (tokens, idx) => {
    const token = tokens[idx];
    if (!token) return "";
    const rawSrc = String(token.attrGet("src") ?? "");
    const rawTitle = token.attrGet("title");
    const title = rawTitle === null ? undefined : String(rawTitle);
    const alt = extractPlainInlineText(token.children) || token.content || "";
    const check = classifyImageSource(rawSrc, allowRemoteImages);

    const id = `img-${++imageSeq}`;
    images.set(id, {
      id,
      rawSrc: check.normalizedSrc || rawSrc,
      alt,
      ...(title ? { title } : {}),
      isRemote: check.isRemote,
      isSvg: check.isSvg,
      ...(check.blockedReason ? { blockedReason: check.blockedReason } : {}),
    });

    return `<div class="md-image-slot" data-graphite-image="${id}"></div>`;
  };

  const blocks: RenderedMarkdownBlock[] = [];
  const env = { outline };
  const tokens = md.parse(body, env);
  const runs =
    editable && !isLargeDocument
      ? mapMarkdownTextRuns(tokens, body, effectiveContent.length - body.length)
      : null;
  if (runs) {
    md.renderer.rules.text = (inline, index) => {
      const token = inline[index]!;
      const text = escapeHtml(token.content);
      const run = token.meta?.graphiteTextRun as string | undefined;
      return run ? `<span data-graphite-prose="${run}">${text}</span>` : text;
    };
  }
  let trailingHtml = "";
  let html = "";
  if (includeBlocks && !isLargeDocument) {
    const prefix = effectiveContent.slice(
      0,
      effectiveContent.length - body.length,
    );
    const lineOffset =
      prefix.split("\n").length - (body || prefix.endsWith("\n") ? 1 : 0);
    if (frontmatter.hasFrontmatter && lineOffset > 0) {
      blocks.push({ lines: [0, lineOffset], html: "", frontmatter: true });
    }
    for (let index = 0; index < tokens.length;) {
      const token = tokens[index]!;
      let end = index + 1;
      if (token.nesting === 1) {
        while (end < tokens.length) {
          const next = tokens[end++]!;
          if (next.level === token.level && next.nesting === -1) break;
        }
      }
      const blockHtml = sanitizeMarkdownHtml(
        md.renderer.render(tokens.slice(index, end), md.options, env),
      );
      const anchorId =
        token.type === "heading_open" ? token.attrGet("id") : null;
      if (token.map) {
        blocks.push({
          lines: [lineOffset + token.map[0], lineOffset + token.map[1]],
          html: blockHtml,
          ...(typeof anchorId === "string" ? { anchorId } : {}),
        });
      } else {
        trailingHtml += blockHtml;
      }
      index = end;
    }
    html = blocks.map((block) => block.html).join("") + trailingHtml;
  } else {
    html = sanitizeMarkdownHtml(md.renderer.render(tokens, md.options, env));
  }

  return {
    kind: "markdown",
    frontmatter,
    outline,
    html,
    ...(runs
      ? {
          markdownEdit: {
            runs,
            rewrite(id: string, replacement: string) {
              const run = runs.get(id);
              if (!run) return null;
              const original = md.parse(body, {});
              return rewriteMarkdownRun(
                effectiveContent,
                run,
                replacement,
                markdownStructure(original, run, replacement),
                md.utils.unescapeAll,
                (next) =>
                  markdownStructure(
                    md.parse(extractFrontmatter(next).body, {}),
                  ),
              );
            },
          },
        }
      : {}),
    ...(includeBlocks ? { blocks, trailingHtml } : {}),
    ...(isLargeDocument ? { plainText: rawContent } : {}),
    mathBlocks,
    codeBlocks,
    mermaidBlocks,
    vizBlocks,
    images,
    warnings,
    isLargeDocument,
    wordCount: countWords(body),
    charCount,
  };
}
