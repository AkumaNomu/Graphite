import type { WorkspaceVizBlockSpec } from "./vizBlock.ts";
import type { MarkdownTextRun } from "./markdownEditing.ts";

export interface DocumentSource {
  readonly content: string;
  readonly title?: string;
  readonly basePath?: string;
  readonly mimeType?: string;
  readonly allowRemoteImages?: boolean;
  readonly untrusted?: boolean;
}

export interface OutlineHeading {
  readonly level: number;
  readonly text: string;
  readonly id: string;
}

export interface MathBlockSpec {
  readonly id: string;
  readonly tex: string;
  readonly displayMode: boolean;
}

export interface CodeBlockSpec {
  readonly id: string;
  readonly language: string;
  readonly code: string;
  readonly filename?: string;
  readonly highlightLines: readonly number[];
  readonly lineCount: number;
  readonly collapsible: boolean;
}

export interface MermaidBlockSpec {
  readonly id: string;
  readonly source: string;
}

export interface ImageAssetSpec {
  readonly id: string;
  readonly rawSrc: string;
  readonly alt: string;
  readonly title?: string;
  readonly isRemote: boolean;
  readonly isSvg: boolean;
  readonly blockedReason?: string;
}

export interface FrontmatterResult {
  readonly hasFrontmatter: boolean;
  readonly data: Record<string, unknown>;
  readonly entries: ReadonlyArray<readonly [string, string]>;
  readonly body: string;
}

export type RenderedDocumentKind = "markdown" | "json" | "plain";

export interface RenderedMarkdownBlock {
  readonly lines: readonly [number, number];
  readonly html: string;
  readonly anchorId?: string;
  readonly frontmatter?: boolean;
}

export interface RenderedDocument {
  readonly kind: RenderedDocumentKind;
  readonly frontmatter: FrontmatterResult;
  readonly outline: readonly OutlineHeading[];
  readonly html: string;
  readonly blocks?: readonly RenderedMarkdownBlock[];
  readonly trailingHtml?: string;
  readonly markdownEdit?: {
    readonly runs: ReadonlyMap<string, MarkdownTextRun>;
    readonly rewrite: (id: string, replacement: string) => string | null;
  };
  readonly plainText?: string;
  readonly mathBlocks: ReadonlyMap<string, MathBlockSpec>;
  readonly codeBlocks: ReadonlyMap<string, CodeBlockSpec>;
  readonly mermaidBlocks: ReadonlyMap<string, MermaidBlockSpec>;
  readonly vizBlocks: ReadonlyMap<string, WorkspaceVizBlockSpec>;
  readonly images: ReadonlyMap<string, ImageAssetSpec>;
  readonly warnings: readonly string[];
  readonly isLargeDocument: boolean;
  readonly wordCount: number;
  readonly charCount: number;
}

export type AssetResolver = (
  relativePath: string,
  basePath?: string,
) => Promise<string | null> | string | null;

export type LinkClickKind = "anchor" | "local" | "external";

export type LinkClickHandler = (href: string, kind: LinkClickKind) => void;
