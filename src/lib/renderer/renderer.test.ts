import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

import { parseFenceMeta } from "./code.ts";
import { parseMarkdownDocument } from "./markdown.ts";
import { renderMathLatex } from "./math.ts";
import { sanitizeSvgMarkup } from "./security.ts";
import { prepareDocumentForView } from "./specialized.ts";

const FIXTURES_DIR = path.resolve("tests/fixtures/markdown");

function readFixture(name: string): string {
  return fs.readFileSync(path.join(FIXTURES_DIR, name), "utf8");
}

test("edits the selected rendered run while preserving Markdown source and link attributes", () => {
  const content =
    '\uFEFF---\r\ntitle: Edit\r\n---\r\n# Guide\r\n\r\n| Name | Value |\r\n| --- | --- |\r\n| **same** | [**same**](guide.md "Guide") |\r\n';
  const edit = (
    source: string,
    text: string,
    position: number,
    replacement: string,
  ) => {
    const doc = parseMarkdownDocument({ content: source }, false, true);
    const runs = [...doc.markdownEdit!.runs].filter(
      ([, run]) => run.text === text,
    );
    return doc.markdownEdit!.rewrite(runs[position]![0], replacement);
  };
  const renamed = edit(content, "Guide", 0, "Overview")!;
  assert.equal(renamed, content.replace("# Guide", "# Overview"));
  const linked = edit(renamed, "same", 1, "résumé [draft]")!;
  assert.equal(
    linked,
    renamed.replace("[**same**](", "[**résumé &#91;draft&#93;**]("),
  );
  assert.equal(
    edit(linked, "résumé [draft]", 0, "another"),
    linked.replace("résumé &#91;draft&#93;", "another"),
  );
});

test("keeps reference labels, task markers, line breaks and inline math intact", () => {
  const content = "- [x] First\n  next &amp; more $x$\n\n[ref]: guide.md\n";
  const doc = parseMarkdownDocument({ content }, false, true);
  const runs = [...doc.markdownEdit!.runs];
  const [task] = runs.find(([, run]) => run.text === "First")!;
  const [continuation] = runs.find(([, run]) => run.text === "next & more ")!;
  assert.equal(
    doc.markdownEdit!.rewrite(task, "Review [ref]"),
    "- [x] Review &#91;ref&#93;\n  next &amp; more $x$\n\n[ref]: guide.md\n",
  );
  assert.equal(
    doc.markdownEdit!.rewrite(continuation, "new & text "),
    "- [x] First\n  new &#38; text&#32;$x$\n\n[ref]: guide.md\n",
  );
  assert.equal(doc.markdownEdit!.rewrite(task, "Unsafe\nnew heading"), null);
});

test("maps rich example blocks to the original Markdown and retains cross-block references", () => {
  const content = fs.readFileSync(path.resolve("examples/example.mdx"), "utf8");
  const doc = parseMarkdownDocument({ content }, true);
  assert.ok(doc.blocks);
  const lines = content.split(/\r?\n/);
  const heading = doc.blocks.find(
    (block) => block.anchorId === "charts-and-plots",
  );
  assert.ok(heading);
  assert.equal(lines[heading.lines[0]], "## Charts and plots");
  assert.equal(lines[doc.blocks[0]!.lines[1] - 1], "---");
  assert.match(doc.html, /<table>/);
  assert.match(doc.html, /href="#fn1"/);
  assert.match(doc.trailingHtml ?? "", /id="fn1"/);
  assert.equal(doc.mathBlocks.size, 2);
  assert.equal(doc.codeBlocks.size, 1);
  assert.equal(doc.mermaidBlocks.size, 1);
  assert.equal(doc.images.size, 1);
  assert.deepEqual(
    [...doc.vizBlocks.values()].map((block) => block.parsed?.kind),
    ["plot", "plot", "algorithm"],
  );
});

test("parses frontmatter, callouts, tables, and links without breaking horizontal rules", () => {
  const doc = parseMarkdownDocument({
    content: readFixture("api-doc.md"),
  });

  assert.equal(doc.frontmatter.hasFrontmatter, true);
  assert.equal(doc.frontmatter.data.title, "Local IPC Reference");
  assert.equal(doc.frontmatter.data.version, 2);
  assert.equal(doc.frontmatter.data.deprecated, false);
  assert.deepEqual(doc.frontmatter.data.tags, ["ipc", "rust", "tauri"]);

  assert.ok(doc.html.includes('class="md-callout md-callout--note"'));
  assert.ok(doc.html.includes('class="md-table-wrap"'));
  assert.ok(doc.html.includes("<hr>"));
  assert.equal(doc.outline[0]?.id, "local-ipc-reference");
  assert.equal(doc.outline[1]?.id, "endpoints");
});

test("extracts inline/display math while ignoring escaped dollars and code spans", async () => {
  const doc = parseMarkdownDocument({
    content: readFixture("math-lecture.md"),
  });

  assert.equal(doc.mathBlocks.size, 5);
  const mathList = Array.from(doc.mathBlocks.values());
  assert.equal(mathList[0]?.tex, "E = mc^2");
  assert.equal(mathList[0]?.displayMode, false);
  assert.equal(mathList[2]?.displayMode, false);
  assert.equal(mathList[3]?.displayMode, true);
  assert.equal(mathList[4]?.displayMode, true);
  assert.ok(!doc.html.includes("$not_math$</span>"));

  const valid = await renderMathLatex("\\frac{a}{b}", false);
  assert.equal(valid.ok, true);

  const invalid = await renderMathLatex("\\frac{unclosed", true);
  assert.equal(invalid.ok, false);
});

test("parses code fence metadata, unknown languages, and mermaid diagrams", () => {
  const meta = parseFenceMeta('ts title="app.ts" {2,4-6}');
  assert.equal(meta.language, "typescript");
  assert.equal(meta.filename, "app.ts");
  assert.deepEqual(meta.highlightLines, [2, 4, 5, 6]);

  const doc = parseMarkdownDocument({
    content: readFixture("tutorial-diagrams.md"),
  });

  assert.equal(doc.codeBlocks.size, 2);
  const codeSpecs = Array.from(doc.codeBlocks.values());
  assert.equal(codeSpecs[0]?.language, "rust");
  assert.equal(codeSpecs[0]?.filename, "src/main.rs");
  assert.deepEqual(codeSpecs[0]?.highlightLines, [2, 4, 5]);
  assert.equal(codeSpecs[1]?.language, "unknownlang");

  assert.equal(doc.mermaidBlocks.size, 1);
  assert.ok(
    Array.from(doc.mermaidBlocks.values())[0]?.source.includes("flowchart LR"),
  );
});

test("handles agent reports with task lists, footnotes, details, and remote image gating", () => {
  const doc = parseMarkdownDocument({
    content: readFixture("agent-report.md"),
    allowRemoteImages: false,
  });

  assert.ok(doc.html.includes('class="md-callout md-callout--warning"'));
  assert.ok(doc.html.includes('class="md-task-checkbox"'));
  assert.ok(doc.html.includes("<details>"));
  assert.ok(doc.html.includes('class="footnotes"'));

  const imgs = Array.from(doc.images.values());
  assert.equal(imgs.length, 2);
  assert.equal(imgs[0]?.isRemote, false);
  assert.equal(imgs[0]?.blockedReason, undefined);
  assert.equal(imgs[1]?.isRemote, true);
  assert.ok(imgs[1]?.blockedReason?.includes("Remote images are disabled"));
});

test("strips malicious HTML, event handlers, unsafe links, and unsafe SVG elements", () => {
  const doc = parseMarkdownDocument({
    content: readFixture("security-malicious.md"),
  });

  assert.ok(!doc.html.includes("<script"));
  assert.ok(!doc.html.includes("<iframe"));
  assert.ok(!doc.html.includes("onerror="));
  assert.ok(!/href\s*=\s*["']\s*javascript:/i.test(doc.html));
  assert.ok(!/href\s*=\s*["']\s*vbscript:/i.test(doc.html));
  assert.ok(doc.html.includes('rel="noopener noreferrer"'));

  const imgs = Array.from(doc.images.values());
  assert.ok(imgs.every((img) => img.blockedReason !== undefined));

  const cleanSvg = sanitizeSvgMarkup(
    '<svg onload="alert(1)"><script>evil()</script><foreignObject>bad</foreignObject><circle cx="5" cy="5" r="4"/></svg>',
  );
  assert.ok(!cleanSvg.includes("<script"));
  assert.ok(!cleanSvg.includes("<foreignObject"));
  assert.ok(!cleanSvg.includes("onload="));
  assert.ok(cleanSvg.includes("<circle"));
});

test("supports multilingual headings, deduplicated anchors, large docs, and specialized formats", () => {
  const multi = parseMarkdownDocument({
    content: readFixture("multilingual.md"),
  });
  assert.deepEqual(
    multi.outline.map((h) => h.id),
    ["cafe-overview", "日本語セクション", "cafe-overview-1", "العربية"],
  );

  const huge = parseMarkdownDocument({
    content: "# Huge\n\n" + "word ".repeat(120_000),
  });
  assert.equal(huge.isLargeDocument, true);
  assert.ok(huge.warnings.length > 0);
  assert.ok(huge.plainText !== undefined);

  const jsonDoc = prepareDocumentForView({
    title: "result.json",
    content: '{"ok":true,"count":2}',
  });
  assert.equal(jsonDoc.kind, "json");
  assert.ok(jsonDoc.plainText?.includes('  "ok": true'));
});
