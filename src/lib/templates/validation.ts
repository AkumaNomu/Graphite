import {
  MAX_GENERATED_OUTPUT_CHARS,
  TEMPLATE_SCHEMA_VERSION,
  type InputValidationResult,
  type TemplateDefinition,
  type TemplateInputField,
  type TemplateOutputKind,
} from "./types.ts";

const SAFE_ID_REGEX = /^[a-z0-9][a-z0-9._-]{1,78}[a-z0-9]$/;
const SAFE_KEY_REGEX = /^[a-zA-Z][a-zA-Z0-9_]{0,63}$/;
const HEX_COLOR_REGEX = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/;
const VALID_CATEGORIES = new Set([
  "document",
  "plan",
  "study",
  "diagram",
  "math",
  "chart",
  "algorithm",
  "custom",
]);
const VALID_SOURCES = new Set(["builtin", "user", "imported"]);
const VALID_OUTPUT_KINDS = new Set([
  "markdown",
  "mermaid",
  "latex",
  "diagram_json",
  "chart_json",
  "algorithm_config",
  "svg",
]);
const VALID_INPUT_TYPES = new Set([
  "text",
  "multiline",
  "number",
  "boolean",
  "enum",
  "color",
  "list",
  "record",
  "table",
  "asset_ref",
]);

function hasControlChars(s: string): boolean {
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if (code < 32 || code === 127) {
      return true;
    }
  }
  return false;
}

export function validateSafeAssetRef(
  rawPath: string,
  allowedExtensions?: readonly string[],
): string | null {
  const trimmed = rawPath.trim();
  if (!trimmed) {
    return "Asset reference cannot be empty";
  }
  if (trimmed.includes("\u0000") || hasControlChars(trimmed)) {
    return "Asset reference contains invalid control characters";
  }
  if (
    /^[a-zA-Z]:[\\/]/.test(trimmed) ||
    trimmed.startsWith("/") ||
    trimmed.startsWith("\\")
  ) {
    return "Asset reference must be a relative workspace asset path";
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed)) {
    return "Asset reference cannot use a URI scheme";
  }
  const segments = trimmed.split(/[\\/]+/);
  if (segments.some((seg) => seg === "..")) {
    return "Asset reference cannot contain parent directory traversal ('..')";
  }
  if (allowedExtensions && allowedExtensions.length > 0) {
    const lower = trimmed.toLowerCase();
    const matches = allowedExtensions.some((ext) =>
      lower.endsWith(
        ext.startsWith(".") ? ext.toLowerCase() : `.${ext.toLowerCase()}`,
      ),
    );
    if (!matches) {
      return `Asset must match allowed extensions: ${allowedExtensions.join(", ")}`;
    }
  }
  return null;
}

function validateInputSchemaList(
  fields: readonly TemplateInputField[],
  nestedInRecord: boolean,
): string | null {
  const seen = new Set<string>();
  for (const field of fields) {
    if (!SAFE_KEY_REGEX.test(field.key)) {
      return `Invalid field key '${field.key}'`;
    }
    if (seen.has(field.key)) {
      return `Duplicate field key '${field.key}'`;
    }
    seen.add(field.key);
    if (!VALID_INPUT_TYPES.has(field.type)) {
      return `Unsupported field type '${field.type}'`;
    }
    if (
      field.type === "enum" &&
      (!field.options || field.options.length === 0)
    ) {
      return `Enum field '${field.key}' requires at least one option`;
    }
    if (
      field.type === "table" &&
      (!field.columns || field.columns.length === 0)
    ) {
      return `Table field '${field.key}' requires at least one column`;
    }
    if (field.type === "record") {
      if (nestedInRecord) {
        return `Record field '${field.key}' cannot nest another record`;
      }
      if (!field.fields || field.fields.length === 0) {
        return `Record field '${field.key}' requires nested fields`;
      }
      const nestedErr = validateInputSchemaList(field.fields, true);
      if (nestedErr) return nestedErr;
    }
  }
  return null;
}

export function validateTemplateDefinitionSchema(
  raw: unknown,
):
  | { readonly ok: true; readonly definition: TemplateDefinition }
  | { readonly ok: false; readonly error: string } {
  if (!raw || typeof raw !== "object") {
    return { ok: false, error: "Template definition must be an object" };
  }
  const def = raw as TemplateDefinition;
  if (def.schemaVersion !== TEMPLATE_SCHEMA_VERSION) {
    return {
      ok: false,
      error: `Unsupported template schemaVersion ${String(def.schemaVersion)}; expected ${TEMPLATE_SCHEMA_VERSION}`,
    };
  }
  if (
    typeof def.id !== "string" ||
    !SAFE_ID_REGEX.test(def.id) ||
    def.id.includes("..")
  ) {
    return { ok: false, error: `Invalid template id '${String(def.id)}'` };
  }
  if (!Number.isInteger(def.revision) || def.revision < 1) {
    return { ok: false, error: "Template revision must be an integer >= 1" };
  }
  if (
    typeof def.name !== "string" ||
    !def.name.trim() ||
    def.name.trim().length > 120
  ) {
    return { ok: false, error: "Template name must be 1..120 characters" };
  }
  if (!VALID_CATEGORIES.has(def.category)) {
    return {
      ok: false,
      error: `Unsupported category '${String(def.category)}'`,
    };
  }
  if (!VALID_SOURCES.has(def.source)) {
    return { ok: false, error: `Unsupported source '${String(def.source)}'` };
  }
  if (!Array.isArray(def.inputs) || def.inputs.length > 64) {
    return {
      ok: false,
      error: "Template inputs must be an array of at most 64 fields",
    };
  }
  const inputErr = validateInputSchemaList(def.inputs, false);
  if (inputErr) {
    return { ok: false, error: inputErr };
  }
  if (!def.output || !VALID_OUTPUT_KINDS.has(def.output.kind)) {
    return {
      ok: false,
      error: `Unsupported output kind '${String(def.output?.kind)}'`,
    };
  }

  const textKinds = new Set(["markdown", "mermaid", "latex"]);
  const jsonKinds = new Set(["diagram_json", "chart_json", "algorithm_config"]);
  if (
    textKinds.has(def.output.kind) &&
    (def.output.mode !== "declarative_text" ||
      typeof def.output.template !== "string" ||
      def.output.template.length === 0)
  ) {
    return {
      ok: false,
      error: `Output kind '${def.output.kind}' requires declarative_text mode and a template string`,
    };
  }
  if (
    jsonKinds.has(def.output.kind) &&
    (def.output.mode !== "structured_json" || def.output.spec === undefined)
  ) {
    return {
      ok: false,
      error: `Output kind '${def.output.kind}' requires structured_json mode and a spec object`,
    };
  }
  if (
    def.output.kind === "svg" &&
    (def.output.mode !== "declarative_svg" || def.output.spec === undefined)
  ) {
    return {
      ok: false,
      error:
        "Output kind 'svg' requires declarative_svg mode and a spec object",
    };
  }

  return { ok: true, definition: def };
}

function validateFieldValue(
  field: TemplateInputField,
  rawValue: unknown,
  pathPrefix: string,
  fieldErrors: Record<string, string>,
): unknown {
  const errKey = pathPrefix ? `${pathPrefix}.${field.key}` : field.key;
  const effective = rawValue === undefined ? field.defaultValue : rawValue;

  if (effective === undefined || effective === null || effective === "") {
    if (field.required) {
      fieldErrors[errKey] = `${field.label} is required`;
      return undefined;
    }
    switch (field.type) {
      case "boolean":
        return false;
      case "list":
      case "table":
        return [];
      case "record":
        return {};
      case "number":
        return undefined;
      default:
        return "";
    }
  }

  switch (field.type) {
    case "text": {
      if (typeof effective !== "string") {
        fieldErrors[errKey] = `${field.label} must be text`;
        return undefined;
      }
      const trimmed = effective.trim();
      if (field.required && !trimmed) {
        fieldErrors[errKey] = `${field.label} is required`;
        return undefined;
      }
      if (field.minLength !== undefined && trimmed.length < field.minLength) {
        fieldErrors[errKey] =
          `${field.label} must be at least ${field.minLength} characters`;
        return undefined;
      }
      const maxLen = field.maxLength ?? 500;
      if (trimmed.length > maxLen) {
        fieldErrors[errKey] =
          `${field.label} exceeds maximum length of ${maxLen}`;
        return undefined;
      }
      return trimmed;
    }
    case "multiline": {
      if (typeof effective !== "string") {
        fieldErrors[errKey] = `${field.label} must be multiline text`;
        return undefined;
      }
      const normalized = effective.replace(/\r\n?/g, "\n");
      if (field.required && !normalized.trim()) {
        fieldErrors[errKey] = `${field.label} is required`;
        return undefined;
      }
      if (
        field.minLength !== undefined &&
        normalized.length < field.minLength
      ) {
        fieldErrors[errKey] =
          `${field.label} must be at least ${field.minLength} characters`;
        return undefined;
      }
      const maxLen = field.maxLength ?? 20_000;
      if (normalized.length > maxLen) {
        fieldErrors[errKey] =
          `${field.label} exceeds maximum length of ${maxLen}`;
        return undefined;
      }
      if (
        field.maxLines !== undefined &&
        normalized.split("\n").length > field.maxLines
      ) {
        fieldErrors[errKey] = `${field.label} exceeds ${field.maxLines} lines`;
        return undefined;
      }
      return normalized;
    }
    case "number": {
      const num = typeof effective === "number" ? effective : Number(effective);
      if (typeof effective === "boolean" || !Number.isFinite(num)) {
        fieldErrors[errKey] = `${field.label} must be a finite number`;
        return undefined;
      }
      if (field.integer && !Number.isInteger(num)) {
        fieldErrors[errKey] = `${field.label} must be an integer`;
        return undefined;
      }
      if (field.min !== undefined && num < field.min) {
        fieldErrors[errKey] = `${field.label} must be >= ${field.min}`;
        return undefined;
      }
      if (field.max !== undefined && num > field.max) {
        fieldErrors[errKey] = `${field.label} must be <= ${field.max}`;
        return undefined;
      }
      return num;
    }
    case "boolean": {
      if (typeof effective !== "boolean") {
        fieldErrors[errKey] = `${field.label} must be true or false`;
        return undefined;
      }
      return effective;
    }
    case "enum": {
      if (typeof effective !== "string") {
        fieldErrors[errKey] = `${field.label} must be a valid option`;
        return undefined;
      }
      const allowed = new Set((field.options ?? []).map((o) => o.value));
      if (!allowed.has(effective)) {
        fieldErrors[errKey] =
          `${field.label} has unsupported option '${effective}'`;
        return undefined;
      }
      return effective;
    }
    case "color": {
      if (
        typeof effective !== "string" ||
        !HEX_COLOR_REGEX.test(effective.trim())
      ) {
        fieldErrors[errKey] =
          `${field.label} must be a valid hex color (#RGB or #RRGGBB)`;
        return undefined;
      }
      return effective.trim();
    }
    case "list": {
      if (!Array.isArray(effective)) {
        fieldErrors[errKey] = `${field.label} must be a list`;
        return undefined;
      }
      const maxItems = field.maxItems ?? 100;
      if (field.minItems !== undefined && effective.length < field.minItems) {
        fieldErrors[errKey] =
          `${field.label} requires at least ${field.minItems} items`;
        return undefined;
      }
      if (effective.length > maxItems) {
        fieldErrors[errKey] = `${field.label} exceeds ${maxItems} items`;
        return undefined;
      }
      const out: Array<string | number> = [];
      for (let i = 0; i < effective.length; i += 1) {
        const item = effective[i];
        if (field.itemType === "number") {
          const n = typeof item === "number" ? item : Number(item);
          if (typeof item === "boolean" || !Number.isFinite(n)) {
            fieldErrors[errKey] =
              `${field.label}[${i}] must be a finite number`;
            return undefined;
          }
          out.push(n);
        } else {
          if (typeof item !== "string") {
            fieldErrors[errKey] = `${field.label}[${i}] must be text`;
            return undefined;
          }
          const s = item.trim();
          const maxItemLen = field.maxItemLength ?? 500;
          if (s.length > maxItemLen) {
            fieldErrors[errKey] =
              `${field.label}[${i}] exceeds ${maxItemLen} characters`;
            return undefined;
          }
          out.push(s);
        }
      }
      return out;
    }
    case "record": {
      if (
        !effective ||
        typeof effective !== "object" ||
        Array.isArray(effective)
      ) {
        fieldErrors[errKey] = `${field.label} must be an object`;
        return undefined;
      }
      const src = effective as Record<string, unknown>;
      const out: Record<string, unknown> = {};
      for (const subField of field.fields ?? []) {
        out[subField.key] = validateFieldValue(
          subField,
          src[subField.key],
          errKey,
          fieldErrors,
        );
      }
      return out;
    }
    case "table": {
      if (!Array.isArray(effective)) {
        fieldErrors[errKey] = `${field.label} must be an array of rows`;
        return undefined;
      }
      const maxRows = field.maxRows ?? 100;
      if (field.minRows !== undefined && effective.length < field.minRows) {
        fieldErrors[errKey] =
          `${field.label} requires at least ${field.minRows} rows`;
        return undefined;
      }
      if (effective.length > maxRows) {
        fieldErrors[errKey] = `${field.label} exceeds ${maxRows} rows`;
        return undefined;
      }
      const cols = field.columns ?? [];
      const rowsOut: Array<Record<string, unknown>> = [];
      for (let r = 0; r < effective.length; r += 1) {
        const row = effective[r];
        if (!row || typeof row !== "object" || Array.isArray(row)) {
          fieldErrors[errKey] = `${field.label} row ${r + 1} must be an object`;
          return undefined;
        }
        const rowSrc = row as Record<string, unknown>;
        const cleanRow: Record<string, unknown> = {};
        for (const col of cols) {
          const val = rowSrc[col.key];
          if (val === undefined || val === null || val === "") {
            if (col.required) {
              fieldErrors[errKey] =
                `${field.label} row ${r + 1} missing '${col.label}'`;
              return undefined;
            }
            cleanRow[col.key] =
              col.type === "boolean" ? false : col.type === "number" ? 0 : "";
            continue;
          }
          if (col.type === "number") {
            const n = typeof val === "number" ? val : Number(val);
            if (!Number.isFinite(n)) {
              fieldErrors[errKey] =
                `${field.label} row ${r + 1} '${col.label}' must be numeric`;
              return undefined;
            }
            cleanRow[col.key] = n;
          } else if (col.type === "boolean") {
            if (typeof val !== "boolean") {
              fieldErrors[errKey] =
                `${field.label} row ${r + 1} '${col.label}' must be boolean`;
              return undefined;
            }
            cleanRow[col.key] = val;
          } else {
            cleanRow[col.key] = String(val).trim();
          }
        }
        rowsOut.push(cleanRow);
      }
      return rowsOut;
    }
    case "asset_ref": {
      if (typeof effective !== "string") {
        fieldErrors[errKey] = `${field.label} must be a relative path string`;
        return undefined;
      }
      const assetErr = validateSafeAssetRef(effective, field.allowedExtensions);
      if (assetErr) {
        fieldErrors[errKey] = assetErr;
        return undefined;
      }
      return effective.trim();
    }
  }
}

export function validateAndNormalizeInputs(
  definition: TemplateDefinition,
  rawInputs: Readonly<Record<string, unknown>>,
): InputValidationResult {
  const fieldErrors: Record<string, string> = {};
  const normalized: Record<string, unknown> = {};

  for (const field of definition.inputs) {
    normalized[field.key] = validateFieldValue(
      field,
      rawInputs[field.key],
      "",
      fieldErrors,
    );
  }

  if (Object.keys(fieldErrors).length > 0) {
    return { ok: false, fieldErrors, generalErrors: [] };
  }
  return { ok: true, normalized };
}

export function validateGeneratedOutput(
  kind: TemplateOutputKind,
  content: string,
  structuredData?: unknown,
): string | null {
  if (!content.trim()) {
    return "Generated template output is empty";
  }
  if (content.length > MAX_GENERATED_OUTPUT_CHARS) {
    return `Generated output exceeds ${MAX_GENERATED_OUTPUT_CHARS} characters`;
  }

  switch (kind) {
    case "markdown":
    case "latex":
      return null;
    case "mermaid": {
      const firstLine =
        content
          .split(/\r?\n/)
          .map((l) => l.trim())
          .find((l) => l.length > 0 && !l.startsWith("%%")) ?? "";
      if (
        !/^(?:flowchart|graph|sequenceDiagram|classDiagram|stateDiagram|erDiagram|gantt|pie|mindmap|timeline)\b/.test(
          firstLine,
        )
      ) {
        return "Generated Mermaid output must begin with a supported Mermaid diagram header";
      }
      return null;
    }
    case "diagram_json":
    case "chart_json":
    case "algorithm_config": {
      if (!structuredData || typeof structuredData !== "object") {
        return `Generated ${kind} output must be a JSON object`;
      }
      const obj = structuredData as Record<string, unknown>;
      if (obj.schemaVersion !== 1) {
        return `Generated ${kind} spec must include schemaVersion: 1`;
      }
      return null;
    }
    case "svg": {
      if (
        !content.trim().startsWith("<svg") ||
        !content.trim().endsWith("</svg>")
      ) {
        return "Generated SVG output must be wrapped in an <svg> element";
      }
      if (
        /<script\b|<foreignObject\b|\son[a-z]+\s*=|javascript:/i.test(content)
      ) {
        return "Generated SVG contains unsafe markup";
      }
      return null;
    }
  }
}
