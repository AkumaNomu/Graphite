import type { Token } from "markdown-it";

export interface MarkdownTextRun {
  readonly text: string;
  readonly start: number;
  readonly end: number;
  readonly block: number;
  readonly child: number;
}

export function mapMarkdownTextRuns(
  tokens: readonly Token[],
  body: string,
  bodyOffset: number,
): ReadonlyMap<string, MarkdownTextRun> {
  const starts = [bodyOffset];
  for (const newline of body.matchAll(/\r\n?|\n/g)) {
    starts.push(bodyOffset + newline.index! + newline[0].length);
  }
  const runs = new Map<string, MarkdownTextRun>();
  const batch = crypto.randomUUID();
  let row: Token["map"] = null;
  tokens.forEach((token, block) => {
    if (token.type === "tr_open") row = token.map;
    if (token.type === "tr_close") row = null;
    const lines = token.map ?? row;
    if (token.type !== "inline" || !lines || !token.children) return;
    const start = starts[lines[0]];
    const end = starts[lines[1]] ?? bodyOffset + body.length;
    if (start === undefined || end <= start) return;
    token.children.forEach((child, index) => {
      if (child.type !== "text" || !child.content.trim()) return;
      const id = `${batch}-${runs.size}`;
      child.meta = { ...child.meta, graphiteTextRun: id };
      runs.set(id, { text: child.content, start, end, block, child: index });
    });
  });
  return runs;
}

// Escapes and entities can cover more source characters than the text they render.
function textRanges(
  raw: string,
  text: string,
  decode: (text: string) => string,
): Array<readonly [number, number]> {
  let decoded = "";
  let last = 0;
  const boundaries = new Map<number, number>([[0, 0]]);
  function appendLiteral(end: number) {
    for (; last < end; last++) {
      decoded += raw[last];
      boundaries.set(decoded.length, last + 1);
    }
  }
  for (const match of raw.matchAll(
    /\\[!-\/:-@[-`{-~]|&(?:#[xX][\da-fA-F]+|#\d+|[a-zA-Z][a-zA-Z\d]*);/g,
  )) {
    const from = match.index!;
    appendLiteral(from);
    decoded += decode(match[0]);
    last = from + match[0].length;
    boundaries.set(decoded.length, last);
  }
  appendLiteral(raw.length);
  const ranges: Array<readonly [number, number]> = [];
  for (
    let at = decoded.indexOf(text);
    at >= 0;
    at = decoded.indexOf(text, at + 1)
  ) {
    const start = boundaries.get(at);
    const end = boundaries.get(at + text.length);
    if (start !== undefined && end !== undefined) ranges.push([start, end]);
  }
  return ranges;
}

export function markdownStructure(
  tokens: readonly Token[],
  run?: MarkdownTextRun,
  replacement?: string,
): string {
  return JSON.stringify(
    tokens.map((token, block) => [
      token.type,
      token.tag,
      token.nesting,
      token.markup,
      token.info,
      token.hidden,
      token.type === "heading_open" ? null : token.attrs,
      token.type === "inline" ? null : token.content,
      token.meta?.calloutType ?? null,
      token.children?.map((child, index) => [
        child.type,
        child.tag,
        child.nesting,
        child.type === "text" ? null : child.markup,
        child.attrs,
        child.meta?.displayMode ?? null,
        child.meta?.graphiteHeadingAnchor
          ? null
          : block === run?.block && index === run.child
            ? replacement
            : child.content,
      ]),
    ]),
  );
}

export function rewriteMarkdownRun(
  source: string,
  run: MarkdownTextRun,
  replacement: string,
  expected: string,
  decode: (text: string) => string,
  parseStructure: (source: string) => string,
): string | null {
  if (!replacement.trim() || /[\r\n\0]/.test(replacement)) return null;
  if (replacement === run.text) return source;
  const raw = source.slice(run.start, run.end);
  const ranges = textRanges(raw, run.text, decode);
  // Keep reparsing work bounded when a line contains many identical runs.
  if (ranges.length > 16) return null;
  const literal = replacement.replace(/[!-/:-@[-`{-~\t]|^ +| +$/g, (part) =>
    Array.from(part, (character) => `&#${character.codePointAt(0)};`).join(""),
  );
  for (const [start, end] of ranges) {
    const next =
      source.slice(0, run.start + start) +
      literal +
      source.slice(run.start + end);
    if (parseStructure(next) === expected) return next;
  }
  return null;
}
