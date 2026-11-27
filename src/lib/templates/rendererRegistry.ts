import { sanitizeSvgMarkup } from "./escaping.ts";
import { prepareDocumentForView } from "../renderer/specialized.ts";
import type { RenderedDocument } from "../renderer/types.ts";
import type { GeneratedOutputSuccess, TemplateOutputKind } from "./types.ts";
import { validateGeneratedOutput } from "./validation.ts";

export interface TemplateRenderViewModel {
  readonly kind: TemplateOutputKind | "unsupported";
  readonly title: string;
  readonly sourceContent: string;
  readonly document?: RenderedDocument;
  readonly mermaidSource?: string;
  readonly latexSource?: string;
  readonly structuredData?: unknown;
  readonly sanitizedSvg?: string;
  readonly fallbackMessage?: string;
}

export interface TemplateRendererRegistration {
  readonly kind: TemplateOutputKind;
  readonly label: string;
  readonly supportsInteractivePreview: boolean;
  readonly buildViewModel: (
    output: GeneratedOutputSuccess,
    title: string,
  ) => TemplateRenderViewModel;
}

const DEFAULT_REGISTRATIONS: readonly TemplateRendererRegistration[] = [
  {
    kind: "markdown",
    label: "Markdown Document",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "markdown",
      title,
      sourceContent: output.content,
      document: prepareDocumentForView({
        title,
        content: output.content,
        mimeType: "text/markdown",
        untrusted: true,
      }),
    }),
  },
  {
    kind: "mermaid",
    label: "Mermaid Diagram",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "mermaid",
      title,
      sourceContent: output.content,
      mermaidSource: output.content,
    }),
  },
  {
    kind: "latex",
    label: "LaTeX Math",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "latex",
      title,
      sourceContent: output.content,
      latexSource: output.content,
    }),
  },
  {
    kind: "diagram_json",
    label: "Structured Diagram Spec",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "diagram_json",
      title,
      sourceContent: output.content,
      structuredData: output.structuredData,
    }),
  },
  {
    kind: "chart_json",
    label: "Chart / Plot Spec",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "chart_json",
      title,
      sourceContent: output.content,
      structuredData: output.structuredData,
    }),
  },
  {
    kind: "algorithm_config",
    label: "Algorithm Configuration",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "algorithm_config",
      title,
      sourceContent: output.content,
      structuredData: output.structuredData,
    }),
  },
  {
    kind: "svg",
    label: "Sanitized SVG Diagram",
    supportsInteractivePreview: true,
    buildViewModel: (output, title) => ({
      kind: "svg",
      title,
      sourceContent: output.content,
      sanitizedSvg: sanitizeSvgMarkup(output.content),
    }),
  },
];

export interface StaticRendererRegistry {
  readonly listKinds: () => readonly TemplateOutputKind[];
  readonly has: (kind: string) => boolean;
  readonly get: (kind: string) => TemplateRendererRegistration | undefined;
  readonly render: (
    output: GeneratedOutputSuccess,
    title?: string,
  ) => TemplateRenderViewModel;
}

/**
 * Builds an explicit static renderer registry keyed by `TemplateOutputKind`.
 * Rejects duplicate kinds and returns safe fallback views for unknown renderer IDs.
 */
export function createRendererRegistry(
  registrations: readonly TemplateRendererRegistration[] = DEFAULT_REGISTRATIONS,
): StaticRendererRegistry {
  const byKind = new Map<string, TemplateRendererRegistration>();
  for (const reg of registrations) {
    if (byKind.has(reg.kind)) {
      throw new Error(
        `Duplicate template renderer registration for '${reg.kind}'`,
      );
    }
    byKind.set(reg.kind, reg);
  }

  return {
    listKinds: () => Array.from(byKind.keys()) as TemplateOutputKind[],
    has: (kind) => byKind.has(kind),
    get: (kind) => byKind.get(kind),
    render: (output, title = "Template Preview") => {
      const reg = byKind.get(output.kind);
      if (!reg) {
        return {
          kind: "unsupported",
          title,
          sourceContent: output.content,
          fallbackMessage: `Unsupported output renderer '${String(output.kind)}'; displaying plain source.`,
        };
      }
      const err = validateGeneratedOutput(
        output.kind,
        output.content,
        output.structuredData,
      );
      if (err) {
        return {
          kind: "unsupported",
          title,
          sourceContent: output.content,
          fallbackMessage: `Output failed validation before rendering: ${err}`,
        };
      }
      return reg.buildViewModel(output, title);
    },
  };
}

export const defaultRendererRegistry: StaticRendererRegistry =
  createRendererRegistry();
