import {
  escapeLatexText,
  escapeMarkdownInlineCode,
  escapeMarkdownTableCell,
  escapeMarkdownText,
  escapeMermaidIdentifier,
  escapeMermaidLabel,
  escapeXmlText,
  sanitizeLatexMathFragment,
  sanitizeSvgMarkup,
  serializeStructuredJson,
} from "./escaping.ts";
import {
  MAX_TEMPLATE_EACH_ITEMS,
  MAX_TEMPLATE_IF_DEPTH,
  TEMPLATE_INSTANCE_SCHEMA_VERSION,
  type DeclarativeSvgElementSpec,
  type DeclarativeSvgSpec,
  type GeneratedOutputResult,
  type TemplateDefinition,
  type TemplateInstance,
  type TemplateOutputKind,
} from "./types.ts";
import {
  validateAndNormalizeInputs,
  validateGeneratedOutput,
  validateTemplateDefinitionSchema,
} from "./validation.ts";

function computeDeterministicDigest(kind: string, content: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x9e3779b9;
  const input = `${kind}\n${content}`;
  for (let i = 0; i < input.length; i += 1) {
    const ch = input.charCodeAt(i);
    h1 ^= ch;
    h1 = Math.imul(h1, 0x01000193);
    h2 ^= ch + i;
    h2 = Math.imul(h2, 0x85ebca6b);
  }
  return `${(h1 >>> 0).toString(16).padStart(8, "0")}${(h2 >>> 0).toString(16).padStart(8, "0")}`;
}

function lookupPath(
  scope: Readonly<Record<string, unknown>>,
  path: string,
): unknown {
  const parts = path
    .split(".")
    .map((s) => s.trim())
    .filter(Boolean);
  let cursor: unknown = scope;
  for (const part of parts) {
    if (
      part === "__proto__" ||
      part === "constructor" ||
      part === "prototype"
    ) {
      return undefined;
    }
    if (cursor && typeof cursor === "object" && !Array.isArray(cursor)) {
      cursor = (cursor as Record<string, unknown>)[part];
    } else {
      return undefined;
    }
  }
  return cursor;
}

function isTruthyTemplateValue(value: unknown): boolean {
  if (value === null || value === undefined || value === false) {
    return false;
  }
  if (typeof value === "number") {
    return value !== 0 && Number.isFinite(value);
  }
  if (typeof value === "string") {
    return value.trim().length > 0;
  }
  if (Array.isArray(value)) {
    return value.length > 0;
  }
  return true;
}

function formatScopedValue(
  kind: TemplateOutputKind,
  value: unknown,
  modifier?: string,
): string {
  if (modifier === "raw") {
    throw new Error("Raw unescaped substitution is not permitted");
  }
  switch (kind) {
    case "markdown":
      if (modifier === "cell") return escapeMarkdownTableCell(value);
      if (modifier === "code") return escapeMarkdownInlineCode(value);
      if (modifier === "checkbox") return value === true ? "x" : " ";
      if (modifier && modifier !== "text") {
        throw new Error(`Unsupported Markdown modifier '${modifier}'`);
      }
      return escapeMarkdownText(value);
    case "mermaid":
      if (modifier === "id") return escapeMermaidIdentifier(value);
      if (modifier && modifier !== "label") {
        throw new Error(`Unsupported Mermaid modifier '${modifier}'`);
      }
      return escapeMermaidLabel(value);
    case "latex":
      if (modifier === "math") return sanitizeLatexMathFragment(value);
      if (modifier && modifier !== "text") {
        throw new Error(`Unsupported LaTeX modifier '${modifier}'`);
      }
      return escapeLatexText(value);
    default:
      throw new Error(
        `Text substitution is not supported for output kind '${kind}'`,
      );
  }
}

type TextAstNode =
  | { readonly type: "lit"; readonly text: string }
  | { readonly type: "var"; readonly path: string; readonly modifier?: string }
  | {
      readonly type: "if";
      readonly key: string;
      readonly thenNodes: readonly TextAstNode[];
      readonly elseNodes: readonly TextAstNode[];
    }
  | {
      readonly type: "each";
      readonly key: string;
      readonly bodyNodes: readonly TextAstNode[];
    };

function parseTextTemplate(source: string): readonly TextAstNode[] {
  interface Frame {
    readonly kind: "root" | "if_then" | "if_else" | "each";
    readonly key: string;
    readonly thenNodes: TextAstNode[];
    readonly elseNodes: TextAstNode[];
  }

  const stack: Frame[] = [
    { kind: "root", key: "", thenNodes: [], elseNodes: [] },
  ];

  const pushNode = (node: TextAstNode) => {
    const top = stack[stack.length - 1];
    if (!top) {
      throw new Error("Template parser stack underflow");
    }
    if (top.kind === "if_else") {
      top.elseNodes.push(node);
    } else {
      top.thenNodes.push(node);
    }
  };

  let cursor = 0;
  while (cursor < source.length) {
    const open = source.indexOf("{{", cursor);
    if (open === -1) {
      pushNode({ type: "lit", text: source.slice(cursor) });
      break;
    }
    if (open > cursor) {
      pushNode({ type: "lit", text: source.slice(cursor, open) });
    }
    const close = source.indexOf("}}", open + 2);
    if (close === -1) {
      throw new Error("Unclosed '{{' tag in declarative template");
    }

    const expr = source.slice(open + 2, close).trim();
    cursor = close + 2;

    if (expr.startsWith("#if ")) {
      if (stack.length > MAX_TEMPLATE_IF_DEPTH) {
        throw new Error(
          `Template block nesting exceeds limit of ${MAX_TEMPLATE_IF_DEPTH}`,
        );
      }
      const key = expr.slice(4).trim();
      if (!key) throw new Error("Empty condition in {{#if ...}}");
      stack.push({ kind: "if_then", key, thenNodes: [], elseNodes: [] });
    } else if (expr === "else") {
      const top = stack[stack.length - 1];
      if (!top || top.kind !== "if_then") {
        throw new Error("Unexpected {{else}} without matching {{#if}}");
      }
      stack[stack.length - 1] = {
        kind: "if_else",
        key: top.key,
        thenNodes: top.thenNodes,
        elseNodes: top.elseNodes,
      };
    } else if (expr === "/if") {
      const popped = stack.pop();
      if (!popped || (popped.kind !== "if_then" && popped.kind !== "if_else")) {
        throw new Error("Unexpected {{/if}} without matching {{#if}}");
      }
      pushNode({
        type: "if",
        key: popped.key,
        thenNodes: popped.thenNodes,
        elseNodes: popped.elseNodes,
      });
    } else if (expr.startsWith("#each ")) {
      if (stack.length > MAX_TEMPLATE_IF_DEPTH) {
        throw new Error(
          `Template block nesting exceeds limit of ${MAX_TEMPLATE_IF_DEPTH}`,
        );
      }
      const key = expr.slice(6).trim();
      if (!key) throw new Error("Empty collection key in {{#each ...}}");
      stack.push({ kind: "each", key, thenNodes: [], elseNodes: [] });
    } else if (expr === "/each") {
      const popped = stack.pop();
      if (!popped || popped.kind !== "each") {
        throw new Error("Unexpected {{/each}} without matching {{#each}}");
      }
      pushNode({
        type: "each",
        key: popped.key,
        bodyNodes: popped.thenNodes,
      });
    } else {
      const [rawPath, rawMod] = expr.split("|").map((p) => p.trim());
      if (!rawPath || /[();={}[\]]/.test(rawPath)) {
        throw new Error(`Invalid substitution expression '{{${expr}}}'`);
      }
      pushNode({
        type: "var",
        path: rawPath,
        ...(rawMod ? { modifier: rawMod } : {}),
      });
    }
  }

  const root = stack[0];
  if (stack.length !== 1 || !root) {
    throw new Error("Unclosed {{#if}} or {{#each}} block in template");
  }
  return root.thenNodes;
}

function renderAstNodes(
  nodes: readonly TextAstNode[],
  kind: TemplateOutputKind,
  scope: Readonly<Record<string, unknown>>,
): string {
  const parts: string[] = [];
  for (const node of nodes) {
    switch (node.type) {
      case "lit":
        parts.push(node.text);
        break;
      case "var": {
        const val = lookupPath(scope, node.path);
        parts.push(formatScopedValue(kind, val, node.modifier));
        break;
      }
      case "if": {
        const branch = isTruthyTemplateValue(lookupPath(scope, node.key))
          ? node.thenNodes
          : node.elseNodes;
        parts.push(renderAstNodes(branch, kind, scope));
        break;
      }
      case "each": {
        const listVal = lookupPath(scope, node.key);
        if (!Array.isArray(listVal)) {
          break;
        }
        if (listVal.length > MAX_TEMPLATE_EACH_ITEMS) {
          throw new Error(
            `Collection '${node.key}' exceeds maximum of ${MAX_TEMPLATE_EACH_ITEMS} items`,
          );
        }
        for (let idx = 0; idx < listVal.length; idx += 1) {
          const item = listVal[idx];
          const childScope: Record<string, unknown> = {
            ...scope,
            this: item,
            "@index": idx,
            "@index1": idx + 1,
            "@first": idx === 0,
            "@last": idx === listVal.length - 1,
            ...(item && typeof item === "object" && !Array.isArray(item)
              ? (item as Record<string, unknown>)
              : {}),
          };
          parts.push(renderAstNodes(node.bodyNodes, kind, childScope));
        }
        break;
      }
    }
  }
  return parts.join("");
}

function evaluateStructuredNode(
  node: unknown,
  scope: Readonly<Record<string, unknown>>,
  depth = 0,
): unknown {
  if (depth > 16) {
    throw new Error("Structured JSON template nesting exceeds limit");
  }
  if (node === null || typeof node !== "object") {
    return node;
  }
  if (Array.isArray(node)) {
    return node.map((item) => evaluateStructuredNode(item, scope, depth + 1));
  }

  const obj = node as Record<string, unknown>;
  if ("$var" in obj && typeof obj.$var === "string") {
    const val = lookupPath(scope, obj.$var);
    return val === undefined ? null : val;
  }
  if ("$each" in obj && typeof obj.$each === "string" && "$map" in obj) {
    const listVal = lookupPath(scope, obj.$each);
    if (!Array.isArray(listVal)) {
      return [];
    }
    if (listVal.length > MAX_TEMPLATE_EACH_ITEMS) {
      throw new Error(
        `Collection '${obj.$each}' exceeds ${MAX_TEMPLATE_EACH_ITEMS} items`,
      );
    }
    return listVal.map((item, idx) => {
      const childScope: Record<string, unknown> = {
        ...scope,
        this: item,
        "@index": idx,
        "@index1": idx + 1,
        ...(item && typeof item === "object" && !Array.isArray(item)
          ? (item as Record<string, unknown>)
          : {}),
      };
      return evaluateStructuredNode(obj.$map, childScope, depth + 1);
    });
  }
  if ("$if" in obj && typeof obj.$if === "string") {
    const cond = isTruthyTemplateValue(lookupPath(scope, obj.$if));
    return evaluateStructuredNode(
      cond ? obj.$then : (obj.$else ?? null),
      scope,
      depth + 1,
    );
  }

  const out: Record<string, unknown> = {};
  for (const [key, val] of Object.entries(obj)) {
    if (key === "__proto__" || key === "constructor" || key === "prototype") {
      continue;
    }
    out[key] = evaluateStructuredNode(val, scope, depth + 1);
  }
  return out;
}

function resolveSvgNumber(
  raw: number | { readonly $var: string } | undefined,
  scope: Readonly<Record<string, unknown>>,
  fallback: number,
): number {
  if (raw === undefined) return fallback;
  const resolved =
    typeof raw === "number" ? raw : Number(lookupPath(scope, raw.$var));
  if (!Number.isFinite(resolved)) {
    return fallback;
  }
  return Math.max(-4096, Math.min(4096, resolved));
}

function resolveSvgColor(
  raw: string | { readonly $var: string } | undefined,
  scope: Readonly<Record<string, unknown>>,
  fallback: string,
): string {
  if (!raw) return fallback;
  const val =
    typeof raw === "string" ? raw : String(lookupPath(scope, raw.$var) ?? "");
  const trimmed = val.trim();
  if (
    /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(trimmed) ||
    trimmed === "none"
  ) {
    return trimmed;
  }
  return fallback;
}

function interpolateSvgLabel(
  templateText: string,
  scope: Readonly<Record<string, unknown>>,
): string {
  return templateText.replace(/\{\{([^}]+)\}\}/g, (_match, rawKey: string) =>
    escapeXmlText(lookupPath(scope, rawKey.trim())),
  );
}

function renderSvgElement(
  el: DeclarativeSvgElementSpec,
  scope: Readonly<Record<string, unknown>>,
): string {
  switch (el.type) {
    case "rect": {
      const x = resolveSvgNumber(el.x, scope, 0);
      const y = resolveSvgNumber(el.y, scope, 0);
      const width = Math.max(0, resolveSvgNumber(el.width, scope, 40));
      const height = Math.max(0, resolveSvgNumber(el.height, scope, 24));
      const rx = Math.max(0, el.rx ?? 0);
      const fill = resolveSvgColor(el.fill, scope, "none");
      const stroke = resolveSvgColor(el.stroke, scope, "#334155");
      const sw = Math.max(0, el.strokeWidth ?? 1.5);
      return `<rect x="${x}" y="${y}" width="${width}" height="${height}" rx="${rx}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}" />`;
    }
    case "circle": {
      const cx = resolveSvgNumber(el.cx, scope, 0);
      const cy = resolveSvgNumber(el.cy, scope, 0);
      const r = Math.max(1, resolveSvgNumber(el.r, scope, 12));
      const fill = resolveSvgColor(el.fill, scope, "none");
      const stroke = resolveSvgColor(el.stroke, scope, "#334155");
      const sw = Math.max(0, el.strokeWidth ?? 1.5);
      return `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}" />`;
    }
    case "line": {
      const x1 = resolveSvgNumber(el.x1, scope, 0);
      const y1 = resolveSvgNumber(el.y1, scope, 0);
      const x2 = resolveSvgNumber(el.x2, scope, 40);
      const y2 = resolveSvgNumber(el.y2, scope, 0);
      const stroke = resolveSvgColor(el.stroke, scope, "#334155");
      const sw = Math.max(0, el.strokeWidth ?? 1.5);
      return `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${stroke}" stroke-width="${sw}" />`;
    }
    case "text": {
      const x = resolveSvgNumber(el.x, scope, 0);
      const y = resolveSvgNumber(el.y, scope, 16);
      const fill = resolveSvgColor(el.fill, scope, "#0f172a");
      const fontSize = Math.max(8, Math.min(72, el.fontSize ?? 14));
      const anchor = el.textAnchor ?? "start";
      const content = interpolateSvgLabel(el.text ?? "", scope);
      return `<text x="${x}" y="${y}" fill="${fill}" font-size="${fontSize}" text-anchor="${anchor}" font-family="system-ui, sans-serif">${content}</text>`;
    }
  }
}

function generateDeclarativeSvg(
  specRaw: unknown,
  scope: Readonly<Record<string, unknown>>,
): string {
  const spec = specRaw as DeclarativeSvgSpec;
  const width = Math.max(40, Math.min(2400, Math.round(spec.width || 320)));
  const height = Math.max(40, Math.min(2400, Math.round(spec.height || 160)));
  const bg = spec.background
    ? `<rect x="0" y="0" width="${width}" height="${height}" fill="${resolveSvgColor(spec.background, scope, "#ffffff")}" />`
    : "";
  const children = (spec.elements ?? [])
    .slice(0, 200)
    .map((el) => renderSvgElement(el, scope))
    .join("");
  const rawSvg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">${bg}${children}</svg>`;
  return sanitizeSvgMarkup(rawSvg);
}

/**
 * Generates deterministic validated output from a `TemplateDefinition` (pinned revision) and raw inputs.
 */
export function generateFromTemplate(
  definitionRaw: TemplateDefinition,
  rawInputs: Readonly<Record<string, unknown>>,
): GeneratedOutputResult {
  const schemaCheck = validateTemplateDefinitionSchema(definitionRaw);
  if (!schemaCheck.ok) {
    return {
      ok: false,
      templateId: definitionRaw?.id ?? "unknown",
      templateRevision: definitionRaw?.revision ?? 0,
      kind: definitionRaw?.output?.kind ?? "markdown",
      fieldErrors: {},
      generalErrors: [schemaCheck.error],
      fallbackContent: `Template schema validation failed: ${schemaCheck.error}`,
    };
  }
  const definition = schemaCheck.definition;

  const inputCheck = validateAndNormalizeInputs(definition, rawInputs);
  if (!inputCheck.ok) {
    return {
      ok: false,
      templateId: definition.id,
      templateRevision: definition.revision,
      kind: definition.output.kind,
      fieldErrors: inputCheck.fieldErrors,
      generalErrors: inputCheck.generalErrors,
      fallbackContent: `Invalid template inputs for '${definition.name}': ${Object.entries(
        inputCheck.fieldErrors,
      )
        .map(([k, v]) => `${k}: ${v}`)
        .join("; ")}`,
    };
  }

  try {
    let content = "";
    let structuredData: unknown = undefined;

    if (definition.output.mode === "declarative_text") {
      const ast = parseTextTemplate(definition.output.template ?? "");
      content = renderAstNodes(
        ast,
        definition.output.kind,
        inputCheck.normalized,
      );
    } else if (definition.output.mode === "structured_json") {
      const evaluated = evaluateStructuredNode(
        definition.output.spec,
        inputCheck.normalized,
      );
      const serialized = serializeStructuredJson(evaluated);
      structuredData = serialized.data;
      content = serialized.text;
    } else if (definition.output.mode === "declarative_svg") {
      content = generateDeclarativeSvg(
        definition.output.spec,
        inputCheck.normalized,
      );
    }

    const outputErr = validateGeneratedOutput(
      definition.output.kind,
      content,
      structuredData,
    );
    if (outputErr) {
      return {
        ok: false,
        templateId: definition.id,
        templateRevision: definition.revision,
        kind: definition.output.kind,
        fieldErrors: {},
        generalErrors: [outputErr],
        fallbackContent: `Generated output rejected (${outputErr})`,
      };
    }

    return {
      ok: true,
      templateId: definition.id,
      templateRevision: definition.revision,
      kind: definition.output.kind,
      content,
      ...(structuredData !== undefined ? { structuredData } : {}),
      warnings: [],
      digest: computeDeterministicDigest(definition.output.kind, content),
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return {
      ok: false,
      templateId: definition.id,
      templateRevision: definition.revision,
      kind: definition.output.kind,
      fieldErrors: {},
      generalErrors: [message],
      fallbackContent: `Template generation error: ${message}`,
    };
  }
}

/**
 * Creates a revision-pinned `TemplateInstance` bound to the definition's current `id` and `revision`.
 */
export function createTemplateInstance(
  definition: TemplateDefinition,
  instanceId: string,
  rawInputs: Readonly<Record<string, unknown>>,
  timestampIso: string,
): {
  readonly instance: TemplateInstance;
  readonly output: GeneratedOutputResult;
} {
  const inputCheck = validateAndNormalizeInputs(definition, rawInputs);
  const parameters = inputCheck.ok ? inputCheck.normalized : { ...rawInputs };
  const instance: TemplateInstance = {
    schemaVersion: TEMPLATE_INSTANCE_SCHEMA_VERSION,
    instanceId,
    templateId: definition.id,
    templateRevision: definition.revision,
    parameters,
    createdAt: timestampIso,
    updatedAt: timestampIso,
  };
  const output = generateFromTemplate(definition, parameters);
  return { instance, output };
}
