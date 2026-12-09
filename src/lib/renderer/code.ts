import type { HighlighterCore, LanguageRegistration } from "shiki/core";

export interface ParsedFenceMeta {
  readonly language: string;
  readonly filename?: string;
  readonly highlightLines: readonly number[];
}

const LANGUAGE_ALIASES: Record<string, string> = {
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  ts: "typescript",
  mts: "typescript",
  cts: "typescript",
  py: "python",
  rs: "rust",
  "c++": "cpp",
  cxx: "cpp",
  cc: "cpp",
  hpp: "cpp",
  h: "c",
  yml: "yaml",
  sh: "bash",
  shell: "bash",
  zsh: "bash",
  ps1: "powershell",
  pwsh: "powershell",
  md: "markdown",
  mdx: "markdown",
};

type LangImporter = () => Promise<{ default: LanguageRegistration[] }>;

const SUPPORTED_LANGUAGE_IMPORTERS: Record<string, LangImporter> = {
  javascript: () => import("shiki/langs/javascript.mjs"),
  typescript: () => import("shiki/langs/typescript.mjs"),
  python: () => import("shiki/langs/python.mjs"),
  rust: () => import("shiki/langs/rust.mjs"),
  c: () => import("shiki/langs/c.mjs"),
  cpp: () => import("shiki/langs/cpp.mjs"),
  html: () => import("shiki/langs/html.mjs"),
  css: () => import("shiki/langs/css.mjs"),
  json: () => import("shiki/langs/json.mjs"),
  yaml: () => import("shiki/langs/yaml.mjs"),
  sql: () => import("shiki/langs/sql.mjs"),
  bash: () => import("shiki/langs/bash.mjs"),
  powershell: () => import("shiki/langs/powershell.mjs"),
  markdown: () => import("shiki/langs/markdown.mjs"),
  toml: () => import("shiki/langs/toml.mjs"),
  diff: () => import("shiki/langs/diff.mjs"),
};

export function normalizeLanguage(rawLang: string): string {
  const clean = rawLang.trim().toLowerCase();
  if (!clean) return "text";
  return LANGUAGE_ALIASES[clean] ?? clean;
}

export function isSupportedHighlightLanguage(lang: string): boolean {
  return Object.hasOwn(SUPPORTED_LANGUAGE_IMPORTERS, normalizeLanguage(lang));
}

function parseLineRanges(raw: string): number[] {
  const result = new Set<number>();
  for (const part of raw.split(",")) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const rangeMatch = /^(\d+)-(\d+)$/.exec(trimmed);
    if (rangeMatch) {
      const start = Number.parseInt(rangeMatch[1] ?? "0", 10);
      const end = Number.parseInt(rangeMatch[2] ?? "0", 10);
      if (start > 0 && end >= start && end - start <= 500) {
        for (let i = start; i <= end; i++) {
          result.add(i);
        }
      }
      continue;
    }
    if (/^\d+$/.test(trimmed)) {
      const n = Number.parseInt(trimmed, 10);
      if (n > 0) result.add(n);
    }
  }
  return Array.from(result).sort((a, b) => a - b);
}

/**
 * Parses fenced code block info strings (e.g. `ts title="app.ts" {2,4-6}`).
 */
export function parseFenceMeta(rawInfo: string): ParsedFenceMeta {
  const info = rawInfo.trim();
  if (!info) {
    return { language: "text", highlightLines: [] };
  }

  const firstSpace = info.search(/\s/);
  const rawLang = firstSpace === -1 ? info : info.slice(0, firstSpace);
  const rest = firstSpace === -1 ? "" : info.slice(firstSpace + 1);

  const language = normalizeLanguage(rawLang.replace(/\{.*$/, ""));
  const fileMatch = /(?:title|filename)=["']([^"']+)["']/.exec(rest);
  const linesMatch = /\{([0-9,\s-]+)\}/.exec(info);

  const filename = fileMatch?.[1]?.trim();
  const highlightLines = linesMatch?.[1] ? parseLineRanges(linesMatch[1]) : [];

  return {
    language,
    ...(filename ? { filename } : {}),
    highlightLines,
  };
}

let highlighterPromise: Promise<HighlighterCore> | null = null;
const loadedLangs = new Set<string>();
const MAX_CACHE_ENTRIES = 100;
const highlightCache = new Map<string, readonly string[]>();

async function getHighlighter(): Promise<HighlighterCore> {
  if (!highlighterPromise) {
    highlighterPromise = (async () => {
      const [
        { createHighlighterCore },
        { createJavaScriptRegexEngine },
        lightTheme,
        darkTheme,
      ] = await Promise.all([
        import("shiki/core"),
        import("shiki/engine/javascript"),
        import("shiki/themes/github-light.mjs"),
        import("shiki/themes/github-dark.mjs"),
      ]);

      return createHighlighterCore({
        themes: [lightTheme.default, darkTheme.default],
        langs: [],
        engine: createJavaScriptRegexEngine({ forgiving: true }),
      });
    })();
  }
  return highlighterPromise;
}

/**
 * Lazily loads Shiki + the requested grammar and returns per-line HTML spans.
 * Falls back to `null` for unsupported languages or highlighting failures.
 */
export async function highlightCodeLines(
  code: string,
  language: string,
  themeMode: "light" | "dark",
): Promise<readonly string[] | null> {
  const canonical = normalizeLanguage(language);
  const importer = SUPPORTED_LANGUAGE_IMPORTERS[canonical];
  if (!importer) {
    return null;
  }

  const theme = themeMode === "dark" ? "github-dark" : "github-light";
  const cacheKey = `${theme}:${canonical}:${code}`;
  const cached = highlightCache.get(cacheKey);
  if (cached) {
    return cached;
  }

  try {
    const highlighter = await getHighlighter();
    if (!loadedLangs.has(canonical)) {
      const mod = await importer();
      await highlighter.loadLanguage(...mod.default);
      loadedLangs.add(canonical);
    }

    const tokenLines = highlighter.codeToTokensBase(code, {
      lang: canonical,
      theme,
    });

    const htmlLines = tokenLines.map((tokens) =>
      tokens
        .map((token) => {
          const escaped = escapeHtml(token.content);
          return token.color
            ? `<span style="color:${token.color}">${escaped}</span>`
            : escaped;
        })
        .join(""),
    );

    if (highlightCache.size >= MAX_CACHE_ENTRIES) {
      const firstKey = highlightCache.keys().next().value;
      if (firstKey !== undefined) {
        highlightCache.delete(firstKey);
      }
    }
    highlightCache.set(cacheKey, htmlLines);
    return htmlLines;
  } catch (err) {
    console.warn(
      `[renderer:code] Syntax highlighting fallback for '${canonical}':`,
      err,
    );
    return null;
  }
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}
