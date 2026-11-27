import type { TemplatePreferenceRecord } from "../../lib/ipc/templates.ts";
import {
  TEMPLATE_SCHEMA_VERSION,
  type TemplateCategory,
  type TemplateDefinition,
  type TemplateInputField,
  type TemplateInputType,
  type TemplateOutputKind,
} from "../../lib/templates/types.ts";

export type TemplateLibraryFilter =
  "all" | "favorites" | "builtin" | "personal" | "archived";

export interface CatalogItem {
  readonly definition: TemplateDefinition;
  readonly favorite: boolean;
  readonly archived: boolean;
  readonly lastUsedAt: string | null;
}

export function mergeTemplateCatalog(
  builtins: readonly TemplateDefinition[],
  userTemplates: readonly TemplateDefinition[],
  preferences: readonly TemplatePreferenceRecord[],
): readonly CatalogItem[] {
  const prefMap = new Map(preferences.map((p) => [p.templateId, p]));
  const combined = [...userTemplates, ...builtins];
  return combined.map((definition) => {
    const pref = prefMap.get(definition.id);
    return {
      definition,
      favorite: pref?.favorite ?? false,
      archived: pref?.archived ?? false,
      lastUsedAt: pref?.lastUsedAt ?? null,
    };
  });
}

export function filterTemplateCatalog(
  items: readonly CatalogItem[],
  filter: TemplateLibraryFilter,
  category: TemplateCategory | "all",
  rawQuery: string,
): readonly CatalogItem[] {
  const q = rawQuery.trim().toLowerCase();

  return items
    .filter((item) => {
      if (filter === "archived") {
        if (!item.archived) return false;
      } else if (item.archived) {
        return false;
      }

      if (filter === "favorites" && !item.favorite) return false;
      if (filter === "builtin" && item.definition.source !== "builtin")
        return false;
      if (filter === "personal" && item.definition.source === "builtin")
        return false;
      if (category !== "all" && item.definition.category !== category)
        return false;

      if (!q) return true;
      const hay =
        `${item.definition.name} ${item.definition.description} ${item.definition.id} ${item.definition.tags.join(" ")}`.toLowerCase();
      return hay.includes(q);
    })
    .sort((a, b) => {
      if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
      return a.definition.name.localeCompare(b.definition.name);
    });
}

export function createBlankUserTemplate(
  id: string,
  name = "Untitled Template",
  kind: TemplateOutputKind = "markdown",
): TemplateDefinition {
  const mode =
    kind === "svg"
      ? "declarative_svg"
      : kind === "diagram_json" ||
          kind === "chart_json" ||
          kind === "algorithm_config"
        ? "structured_json"
        : "declarative_text";

  const baseOutput =
    mode === "declarative_text"
      ? {
          kind,
          mode: "declarative_text" as const,
          template:
            kind === "mermaid"
              ? 'flowchart TD\n    Start["{{title}}"]\n'
              : kind === "latex"
                ? "{{title | math}}"
                : "# {{title}}\n",
        }
      : mode === "structured_json"
        ? {
            kind,
            mode: "structured_json" as const,
            spec: { schemaVersion: 1, title: { $var: "title" } },
          }
        : {
            kind: "svg" as const,
            mode: "declarative_svg" as const,
            spec: {
              width: 300,
              height: 100,
              elements: [
                {
                  type: "text",
                  x: 150,
                  y: 55,
                  textAnchor: "middle",
                  text: "{{title}}",
                },
              ],
            },
          };

  return {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id,
    revision: 1,
    name,
    description: "Custom reusable template.",
    category:
      kind === "mermaid" || kind === "diagram_json"
        ? "diagram"
        : kind === "latex"
          ? "math"
          : "custom",
    tags: ["custom"],
    author: "User",
    source: "user",
    readOnly: false,
    inputs: [
      {
        key: "title",
        label: "Title",
        type: "text",
        required: true,
        defaultValue: "Example",
        group: "General",
      },
    ],
    output: baseOutput,
    preview: {
      sampleInputs: { title: "Example" },
    },
  };
}

export function createDefaultField(
  existingKeys: ReadonlySet<string>,
  type: TemplateInputType = "text",
): TemplateInputField {
  let idx = existingKeys.size + 1;
  let key = `field${idx}`;
  while (existingKeys.has(key)) {
    idx += 1;
    key = `field${idx}`;
  }
  const base = {
    key,
    label: `Field ${idx}`,
    type,
    required: false,
    group: "General",
  };
  switch (type) {
    case "number":
      return { ...base, defaultValue: 0 };
    case "boolean":
      return { ...base, defaultValue: false };
    case "color":
      return { ...base, defaultValue: "#2563eb" };
    case "enum":
      return {
        ...base,
        defaultValue: "option_a",
        options: [
          { value: "option_a", label: "Option A" },
          { value: "option_b", label: "Option B" },
        ],
      };
    case "list":
      return { ...base, itemType: "text", defaultValue: ["Item 1"] };
    case "table":
      return {
        ...base,
        columns: [
          { key: "col1", label: "Column 1", type: "text", required: true },
        ],
        defaultValue: [{ col1: "Row 1" }],
      };
    case "record":
      return {
        ...base,
        fields: [
          { key: "sub", label: "Value", type: "text", defaultValue: "Text" },
        ],
        defaultValue: { sub: "Text" },
      };
    default:
      return { ...base, defaultValue: "" };
  }
}

export function reorderFieldAt(
  fields: readonly TemplateInputField[],
  index: number,
  direction: -1 | 1,
): readonly TemplateInputField[] {
  const target = index + direction;
  if (
    index < 0 ||
    index >= fields.length ||
    target < 0 ||
    target >= fields.length
  ) {
    return fields;
  }
  const copy = [...fields];
  const [moved] = copy.splice(index, 1);
  if (moved) {
    copy.splice(target, 0, moved);
  }
  return copy;
}

export function extractSelectionToVariable(
  definition: TemplateDefinition,
  selectionStart: number,
  selectionEnd: number,
  rawKey: string,
  label: string,
  fieldType: "text" | "multiline" | "number" = "text",
):
  | {
      readonly ok: true;
      readonly definition: TemplateDefinition;
      readonly extractedValue: string;
    }
  | { readonly ok: false; readonly error: string } {
  if (
    definition.output.mode !== "declarative_text" ||
    typeof definition.output.template !== "string"
  ) {
    return {
      ok: false,
      error:
        "Selection variable extraction applies to declarative text templates.",
    };
  }
  const source = definition.output.template;
  const start = Math.max(0, Math.min(selectionStart, selectionEnd));
  const end = Math.min(source.length, Math.max(selectionStart, selectionEnd));
  if (end <= start) {
    return {
      ok: false,
      error: "Select non-empty text in the template source first.",
    };
  }
  const selected = source.slice(start, end);
  if (selected.includes("{{") || selected.includes("}}")) {
    return {
      ok: false,
      error: "Selected span cannot already contain template {{...}} tags.",
    };
  }

  const key = rawKey.trim();
  if (!/^[a-zA-Z][a-zA-Z0-9_]{0,63}$/.test(key)) {
    return {
      ok: false,
      error: "Variable key must start with a letter and use [a-zA-Z0-9_].",
    };
  }
  if (definition.inputs.some((f) => f.key === key)) {
    return { ok: false, error: `Field key '${key}' already exists.` };
  }

  const token =
    definition.output.kind === "latex" ? `{{${key} | math}}` : `{{${key}}}`;
  const updatedSource = `${source.slice(0, start)}${token}${source.slice(end)}`;
  const defaultVal =
    fieldType === "number" && Number.isFinite(Number(selected))
      ? Number(selected)
      : selected;

  const newField: TemplateInputField = {
    key,
    label: label.trim() || key,
    type: fieldType,
    required: true,
    defaultValue: defaultVal,
    group: "Extracted",
  };

  return {
    ok: true,
    extractedValue: selected,
    definition: {
      ...definition,
      inputs: [...definition.inputs, newField],
      output: {
        ...definition.output,
        template: updatedSource,
      },
      preview: {
        ...definition.preview,
        sampleInputs: {
          ...definition.preview.sampleInputs,
          [key]: defaultVal,
        },
      },
    },
  };
}

export const MAX_STUDIO_HISTORY = 50;

export interface StudioHistoryState {
  readonly past: readonly string[];
  readonly present: string;
  readonly future: readonly string[];
}

export function createStudioHistory(
  initialSnapshot: string,
): StudioHistoryState {
  return { past: [], present: initialSnapshot, future: [] };
}

export function pushStudioHistory(
  state: StudioHistoryState,
  nextSnapshot: string,
): StudioHistoryState {
  if (nextSnapshot === state.present) {
    return state;
  }
  const nextPast = [...state.past, state.present].slice(-MAX_STUDIO_HISTORY);
  return { past: nextPast, present: nextSnapshot, future: [] };
}

export function undoStudioHistory(
  state: StudioHistoryState,
): StudioHistoryState {
  if (state.past.length === 0) return state;
  const previous = state.past[state.past.length - 1];
  if (previous === undefined) return state;
  return {
    past: state.past.slice(0, -1),
    present: previous,
    future: [state.present, ...state.future].slice(0, MAX_STUDIO_HISTORY),
  };
}

export function redoStudioHistory(
  state: StudioHistoryState,
): StudioHistoryState {
  if (state.future.length === 0) return state;
  const next = state.future[0];
  if (next === undefined) return state;
  return {
    past: [...state.past, state.present].slice(-MAX_STUDIO_HISTORY),
    present: next,
    future: state.future.slice(1),
  };
}

export function sanitizeUserSlug(raw: string): string {
  const cleaned = raw
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/\.{2,}/g, ".")
    .replace(/^[.-]+|[.-]+$/g, "");
  return `usr.${cleaned || "template"}`.slice(0, 72);
}
