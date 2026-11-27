import type { BlueprintResource } from "../ipc/vault.ts";

export const DESIGN_GROUPS = [
  "Brand colors",
  "Neutral colors",
  "Semantic colors",
  "Typography",
  "Type scale",
  "Spacing",
  "Sizing",
  "Border radii",
  "Borders",
  "Elevation",
  "Breakpoints",
  "Motion",
  "Other tokens",
] as const;

export function designGroup(
  token: BlueprintResource,
): (typeof DESIGN_GROUPS)[number] {
  const name = (token.id + " " + String(token.value.type ?? "")).toLowerCase();
  if (/color|colour/.test(name)) {
    if (
      /brand|primary|accent/.test(name) &&
      !/semantic|action|text|surface/.test(name)
    )
      return "Brand colors";
    if (/neutral|gray|grey/.test(name)) return "Neutral colors";
    return "Semantic colors";
  }
  if (/fontfamily|font.family|font\.body|font\.heading/.test(name))
    return "Typography";
  if (/font|line.?height|letter.?spacing|typography/.test(name))
    return "Type scale";
  if (/spacing|space\./.test(name)) return "Spacing";
  if (/radius|radii/.test(name)) return "Border radii";
  if (/border|stroke/.test(name)) return "Borders";
  if (/shadow|elevation/.test(name)) return "Elevation";
  if (/breakpoint/.test(name)) return "Breakpoints";
  if (/duration|motion|easing/.test(name)) return "Motion";
  if (/size|width|height/.test(name)) return "Sizing";
  return "Other tokens";
}

export function resolveDesignToken(
  token: BlueprintResource,
  tokens: ReadonlyMap<string, BlueprintResource>,
): { value: unknown; error?: string; alias?: string | undefined } {
  const visited = new Set<string>();
  let current = token;
  let alias: string | undefined;
  while (true) {
    if (visited.has(current.identity))
      return { value: null, error: "Circular reference", alias };
    visited.add(current.identity);
    const reference = current.value.alias;
    if (!reference) return { value: current.value.value ?? null, alias };
    const id =
      typeof reference === "string"
        ? reference.replace(/^token:/, "")
        : typeof reference === "object" && !Array.isArray(reference)
          ? (reference as Record<string, unknown>).id
          : undefined;
    if (typeof id !== "string")
      return { value: null, error: "Invalid reference", alias };
    alias ??= id;
    const next = tokens.get("token:" + id);
    if (!next) return { value: null, error: "Missing token: " + id, alias };
    current = next;
  }
}
