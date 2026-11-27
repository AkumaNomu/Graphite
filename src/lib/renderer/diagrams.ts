import { sanitizeSvgMarkup } from "./security.ts";

let mermaidPromise: Promise<typeof import("mermaid")> | null = null;
let lastTheme: "default" | "dark" | null = null;
let renderSeq = 0;

export type MermaidRenderResult =
  | { readonly ok: true; readonly svg: string }
  | { readonly ok: false; readonly error: string; readonly source: string };

/**
 * Lazily loads Mermaid with `securityLevel: "strict"` and returns sanitized SVG markup.
 */
export async function renderMermaidDiagram(
  source: string,
  themeMode: "light" | "dark",
): Promise<MermaidRenderResult> {
  const mermaidTheme = themeMode === "dark" ? "dark" : "default";

  try {
    mermaidPromise ??= import("mermaid");
    const mod = await mermaidPromise;
    const mermaid = mod.default ?? mod;

    if (lastTheme !== mermaidTheme) {
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        theme: mermaidTheme,
        fontFamily: "var(--font-sans)",
      });
      lastTheme = mermaidTheme;
    }

    const id = `graphite-mermaid-${++renderSeq}`;
    const { svg } = await mermaid.render(id, source);
    return {
      ok: true,
      svg: sanitizeSvgMarkup(svg),
    };
  } catch (err) {
    const message =
      err instanceof Error ? err.message : "Failed to render Mermaid diagram";
    return {
      ok: false,
      error: message,
      source,
    };
  }
}
