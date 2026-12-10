import type { BlueprintResource } from "../ipc/vault.ts";

export function formatDesignTokenDraft(resource: BlueprintResource): string {
  const { alias, value } = resource.value;
  if (typeof alias === "object" && alias !== null && "id" in alias) {
    return typeof alias.id === "string" ? alias.id : "";
  }
  const source = alias ?? value;
  return source === undefined || typeof source === "string"
    ? (source ?? "")
    : JSON.stringify(source);
}

export function parseDesignTokenValue(
  text: string,
  previous: unknown,
): unknown {
  if (text === previous) return text;
  if (previous !== undefined && typeof previous !== "string") {
    return JSON.parse(text) as unknown;
  }
  const trimmed = text.trim();
  if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
    try {
      return JSON.parse(trimmed) as unknown;
    } catch {
      return text;
    }
  }
  return text;
}

export function designGroup(token: BlueprintResource): string {
  const type = token.value?.type;
  const name = (token.id + " " + String(type ?? "")).toLowerCase();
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
  return typeof type === "string" && type.trim() ? type.trim() : "Other tokens";
}

interface DesignTokenGroup {
  readonly id: string;
  readonly name: string;
  readonly tokens: BlueprintResource[];
  readonly collection?: BlueprintResource;
}

export function groupDesignTokens(
  resources: readonly BlueprintResource[],
): DesignTokenGroup[] {
  const owners = new Map<string, BlueprintResource>();
  const groups = new Map<string, DesignTokenGroup>();
  for (const resource of resources) {
    if (resource.kind !== "tokenCollection") continue;
    groups.set(resource.identity, {
      id: resource.identity,
      name: resource.name,
      tokens: [],
      collection: resource,
    });
    const tokens = resource.value.tokens;
    if (typeof tokens !== "object" || !tokens || Array.isArray(tokens))
      continue;
    const path = resource.relativePath.replace(/(\.json)#[^#]+\[\d+\]$/, "$1");
    for (const id of Object.keys(tokens)) {
      owners.set(`${path}#tokens[${id}]`, resource);
    }
  }
  for (const token of resources) {
    if (token.kind !== "token") continue;
    const owner = owners.get(token.relativePath);
    const declared = token.value?.group;
    const name =
      typeof declared === "string" && declared.trim()
        ? declared.trim()
        : designGroup(token);
    const id = owner?.identity ?? `group:${name}`;
    const group = groups.get(id);
    if (group) group.tokens.push(token);
    else groups.set(id, { id, name, tokens: [token] });
  }
  return [...groups.values()];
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
    const value = current.value;
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return { value, alias };
    }
    const reference = value.alias;
    if (!reference) return { value: value.value ?? null, alias };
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
