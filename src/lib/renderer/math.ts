import type { MarkdownIt, StateBlock, StateInline, Token } from "markdown-it";

import type { MathBlockSpec } from "./types.ts";

let katexLoader: Promise<typeof import("katex")> | null = null;
let katexCssLoaded = false;

export type MathRenderResult =
  | { readonly ok: true; readonly html: string }
  | { readonly ok: false; readonly error: string; readonly tex: string };

async function getKatex() {
  if (!katexCssLoaded && typeof document !== "undefined") {
    katexCssLoaded = true;
    await import("katex/dist/katex.min.css");
  }
  katexLoader ??= import("katex");
  return katexLoader;
}

/**
 * Lazily loads KaTeX on first math formula and renders safely with `trust: false`.
 */
export async function renderMathLatex(
  tex: string,
  displayMode: boolean,
): Promise<MathRenderResult> {
  try {
    const katexModule = await getKatex();
    const katex = katexModule.default ?? katexModule;
    const html = katex.renderToString(tex, {
      displayMode,
      throwOnError: true,
      strict: false,
      trust: false,
      output: "htmlAndMathml",
    });
    return { ok: true, html };
  } catch (err) {
    const message =
      err instanceof Error ? err.message : "Invalid mathematical expression";
    return { ok: false, error: message, tex };
  }
}

function isValidInlineDollarOpen(src: string, pos: number): boolean {
  const next = src.charCodeAt(pos + 1);
  if (Number.isNaN(next)) return false;
  // Disallow whitespace right after opening `$`, or `$$` (handled separately).
  return next !== 0x20 && next !== 0x09 && next !== 0x0a && next !== 0x24;
}

function isValidInlineDollarClose(src: string, pos: number): boolean {
  const prev = src.charCodeAt(pos - 1);
  if (prev === 0x20 || prev === 0x09 || prev === 0x0a || prev === 0x5c) {
    return false;
  }
  const after = src.charCodeAt(pos + 1);
  // Prevent currency expressions like `$5 and $10` from closing before a digit.
  if (!Number.isNaN(after) && after >= 0x30 && after <= 0x39) {
    return false;
  }
  return true;
}

/**
 * Registers inline and block math rules (`$...$`, `$$...$$`, `\(...\)`, `\[...\]`)
 * on a markdown-it instance, recording expressions in `mathBlocks`.
 */
export function registerMathPlugin(
  md: MarkdownIt,
  mathBlocks: Map<string, MathBlockSpec>,
): void {
  let seq = 0;
  const nextId = () => `math-${++seq}`;

  md.inline.ruler.before(
    "escape",
    "graphite_math_inline",
    (state: StateInline, silent: boolean) => {
      const src = state.src;
      const pos = state.pos;

      // 1. `\(...\)`
      if (src.startsWith("\\(", pos)) {
        const end = src.indexOf("\\)", pos + 2);
        if (end === -1) return false;
        const tex = src.slice(pos + 2, end).trim();
        if (!tex) return false;

        if (!silent) {
          const token = state.push("graphite_math_inline", "", 0);
          token.content = tex;
          token.meta = { displayMode: false };
        }
        state.pos = end + 2;
        return true;
      }

      // 2. Inline `$$...$$` or `$...$`
      if (src.charCodeAt(pos) !== 0x24) return false;
      if (pos > 0 && src.charCodeAt(pos - 1) === 0x5c) return false;

      const isDouble = src.charCodeAt(pos + 1) === 0x24;
      if (isDouble) {
        const end = src.indexOf("$$", pos + 2);
        if (end === -1) return false;
        const tex = src.slice(pos + 2, end).trim();
        if (!tex) return false;

        if (!silent) {
          const token = state.push("graphite_math_inline", "", 0);
          token.content = tex;
          token.meta = { displayMode: true };
        }
        state.pos = end + 2;
        return true;
      }

      if (!isValidInlineDollarOpen(src, pos)) return false;

      let searchPos = pos + 1;
      while (searchPos < state.posMax) {
        const idx = src.indexOf("$", searchPos);
        if (idx === -1 || idx >= state.posMax) return false;
        if (src.charCodeAt(idx - 1) === 0x5c) {
          searchPos = idx + 1;
          continue;
        }
        if (isValidInlineDollarClose(src, idx)) {
          const tex = src.slice(pos + 1, idx).trim();
          if (!tex || tex.includes("\n")) return false;
          if (!silent) {
            const token = state.push("graphite_math_inline", "", 0);
            token.content = tex;
            token.meta = { displayMode: false };
          }
          state.pos = idx + 1;
          return true;
        }
        searchPos = idx + 1;
      }

      return false;
    },
  );

  md.block.ruler.after(
    "blockquote",
    "graphite_math_block",
    (
      state: StateBlock,
      startLine: number,
      endLine: number,
      silent: boolean,
    ) => {
      const startPos =
        (state.bMarks[startLine] ?? 0) + (state.tShift[startLine] ?? 0);
      const maxPos = state.eMarks[startLine] ?? 0;
      const firstLine = state.src.slice(startPos, maxPos);

      let openDelim = "";
      let closeDelim = "";
      if (firstLine.startsWith("$$")) {
        openDelim = "$$";
        closeDelim = "$$";
      } else if (firstLine.startsWith("\\[")) {
        openDelim = "\\[";
        closeDelim = "\\]";
      } else {
        return false;
      }

      if (silent) return true;

      let content = "";
      let nextLine = startLine;
      const afterOpen = firstLine.slice(openDelim.length);
      const sameLineClose = afterOpen.indexOf(closeDelim);

      if (
        sameLineClose !== -1 &&
        afterOpen.slice(sameLineClose + closeDelim.length).trim() === ""
      ) {
        content = afterOpen.slice(0, sameLineClose).trim();
        nextLine = startLine + 1;
      } else {
        const lines: string[] = [];
        if (afterOpen.trim().length > 0) {
          lines.push(afterOpen);
        }
        let closed = false;
        for (let line = startLine + 1; line < endLine; line++) {
          const lineStart =
            (state.bMarks[line] ?? 0) + (state.tShift[line] ?? 0);
          const lineEnd = state.eMarks[line] ?? 0;
          const text = state.src.slice(lineStart, lineEnd);
          const closeIdx = text.indexOf(closeDelim);
          if (
            closeIdx !== -1 &&
            text.slice(closeIdx + closeDelim.length).trim() === ""
          ) {
            const before = text.slice(0, closeIdx);
            if (before.trim().length > 0) {
              lines.push(before);
            }
            nextLine = line + 1;
            closed = true;
            break;
          }
          lines.push(text);
        }
        if (!closed) return false;
        content = lines.join("\n").trim();
      }

      const token = state.push("graphite_math_block", "", 0);
      token.block = true;
      token.content = content;
      token.map = [startLine, nextLine];
      state.line = nextLine;
      return true;
    },
  );

  md.renderer.rules.graphite_math_inline = (tokens: Token[], idx: number) => {
    const token = tokens[idx];
    if (!token) return "";
    const id = nextId();
    const displayMode = Boolean(token.meta?.displayMode);
    mathBlocks.set(id, { id, tex: token.content, displayMode });
    return `<span class="graphite-math-slot" data-graphite-math="${id}"></span>`;
  };

  md.renderer.rules.graphite_math_block = (tokens: Token[], idx: number) => {
    const token = tokens[idx];
    if (!token) return "";
    const id = nextId();
    mathBlocks.set(id, { id, tex: token.content, displayMode: true });
    return `<div class="graphite-math-slot graphite-math-display" data-graphite-math="${id}"></div>\n`;
  };
}
