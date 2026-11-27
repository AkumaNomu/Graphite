export const TEMPLATE_SCHEMA_VERSION = 1 as const;
export const TEMPLATE_INSTANCE_SCHEMA_VERSION = 1 as const;
export const MAX_TEMPLATE_EACH_ITEMS = 200;
export const MAX_TEMPLATE_IF_DEPTH = 8;
export const MAX_GENERATED_OUTPUT_CHARS = 250_000;

export type TemplateCategory =
  | "document"
  | "plan"
  | "study"
  | "diagram"
  | "math"
  | "chart"
  | "algorithm"
  | "custom";

export type TemplateSourceKind = "builtin" | "user" | "imported";

export type TemplateOutputKind =
  | "markdown"
  | "mermaid"
  | "latex"
  | "diagram_json"
  | "chart_json"
  | "algorithm_config"
  | "svg";

export type TemplateOutputMode =
  "declarative_text" | "structured_json" | "declarative_svg";

export type TemplateInputType =
  | "text"
  | "multiline"
  | "number"
  | "boolean"
  | "enum"
  | "color"
  | "list"
  | "record"
  | "table"
  | "asset_ref";

export interface TemplateEnumOption {
  readonly value: string;
  readonly label: string;
}

export interface TemplateTableColumn {
  readonly key: string;
  readonly label: string;
  readonly type: "text" | "number" | "boolean";
  readonly required?: boolean;
}

export interface TemplateInputField {
  readonly key: string;
  readonly label: string;
  readonly type: TemplateInputType;
  readonly description?: string;
  readonly required?: boolean;
  readonly defaultValue?: unknown;
  readonly group?: string;
  readonly order?: number;

  // String constraints (text / multiline)
  readonly minLength?: number;
  readonly maxLength?: number;
  readonly maxLines?: number;

  // Numeric constraints (number)
  readonly min?: number;
  readonly max?: number;
  readonly integer?: boolean;
  readonly step?: number;

  // Enum constraints
  readonly options?: readonly TemplateEnumOption[];

  // List constraints
  readonly itemType?: "text" | "number";
  readonly minItems?: number;
  readonly maxItems?: number;
  readonly maxItemLength?: number;

  // Record constraints (single nesting level)
  readonly fields?: readonly TemplateInputField[];

  // Table constraints
  readonly columns?: readonly TemplateTableColumn[];
  readonly minRows?: number;
  readonly maxRows?: number;

  // Asset reference constraints
  readonly allowedExtensions?: readonly string[];
}

export interface DeclarativeSvgElementSpec {
  readonly type: "rect" | "circle" | "line" | "text";
  readonly x?: number | { readonly $var: string };
  readonly y?: number | { readonly $var: string };
  readonly x1?: number | { readonly $var: string };
  readonly y1?: number | { readonly $var: string };
  readonly x2?: number | { readonly $var: string };
  readonly y2?: number | { readonly $var: string };
  readonly cx?: number | { readonly $var: string };
  readonly cy?: number | { readonly $var: string };
  readonly r?: number | { readonly $var: string };
  readonly width?: number | { readonly $var: string };
  readonly height?: number | { readonly $var: string };
  readonly rx?: number;
  readonly fill?: string | { readonly $var: string };
  readonly stroke?: string | { readonly $var: string };
  readonly strokeWidth?: number;
  readonly fontSize?: number;
  readonly textAnchor?: "start" | "middle" | "end";
  readonly text?: string;
}

export interface DeclarativeSvgSpec {
  readonly width: number;
  readonly height: number;
  readonly background?: string | { readonly $var: string };
  readonly elements: readonly DeclarativeSvgElementSpec[];
}

export interface TemplateOutputDefinition {
  readonly kind: TemplateOutputKind;
  readonly mode: TemplateOutputMode;
  readonly template?: string;
  readonly spec?: unknown;
}

export interface TemplatePreviewConfig {
  readonly sampleInputs: Readonly<Record<string, unknown>>;
  readonly defaultMode?: string;
  readonly note?: string;
}

export interface TemplateDefinition {
  readonly schemaVersion: number;
  readonly id: string;
  readonly revision: number;
  readonly name: string;
  readonly description: string;
  readonly category: TemplateCategory;
  readonly tags: readonly string[];
  readonly author: string;
  readonly source: TemplateSourceKind;
  readonly readOnly: boolean;
  readonly inputs: readonly TemplateInputField[];
  readonly output: TemplateOutputDefinition;
  readonly preview: TemplatePreviewConfig;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export interface TemplateInstance {
  readonly schemaVersion: number;
  readonly instanceId: string;
  readonly templateId: string;
  readonly templateRevision: number;
  readonly parameters: Readonly<Record<string, unknown>>;
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface InputValidationSuccess {
  readonly ok: true;
  readonly normalized: Readonly<Record<string, unknown>>;
}

export interface InputValidationFailure {
  readonly ok: false;
  readonly fieldErrors: Readonly<Record<string, string>>;
  readonly generalErrors: readonly string[];
}

export type InputValidationResult =
  InputValidationSuccess | InputValidationFailure;

export interface GeneratedOutputSuccess {
  readonly ok: true;
  readonly templateId: string;
  readonly templateRevision: number;
  readonly kind: TemplateOutputKind;
  readonly content: string;
  readonly structuredData?: unknown;
  readonly warnings: readonly string[];
  readonly digest: string;
}

export interface GeneratedOutputFailure {
  readonly ok: false;
  readonly templateId: string;
  readonly templateRevision: number;
  readonly kind: TemplateOutputKind;
  readonly fieldErrors: Readonly<Record<string, string>>;
  readonly generalErrors: readonly string[];
  readonly fallbackContent: string;
}

export type GeneratedOutputResult =
  GeneratedOutputSuccess | GeneratedOutputFailure;
