export type BlueprintResourceFields = Readonly<Record<string, unknown>>;

const IDENTITY_FIELDS = new Set(["kind", "id", "name"]);

export function editableBlueprintResourceFields(
  resource: BlueprintResourceFields,
): Record<string, unknown> {
  return Object.fromEntries(
    Object.entries(resource).filter(([key]) => !IDENTITY_FIELDS.has(key)),
  );
}

export function parseBlueprintResourceFieldsDraft(
  source: string,
): Record<string, unknown> | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(source);
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed))
    return null;
  const fields = parsed as Record<string, unknown>;
  if (Object.keys(fields).some((key) => IDENTITY_FIELDS.has(key))) return null;
  return fields;
}
