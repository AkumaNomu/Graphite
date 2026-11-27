/** Three-way JSON-object merge; arrays are atomic to avoid guessing reorder intent. */
export type BlueprintMergeChoice = "external" | "intended";

export interface BlueprintMergeResult {
  readonly merged: Record<string, unknown>;
  readonly conflicts: readonly string[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isRecord(value)) {
    return `{${Object.keys(value)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`)
      .join(",")}}`;
  }
  return JSON.stringify(value) ?? "undefined";
}

function equal(left: unknown, right: unknown): boolean {
  return canonical(left) === canonical(right);
}

/** Automatically combines non-overlapping edits and reports paths needing a choice. */
export function mergeBlueprintResourceJson(
  base: Record<string, unknown>,
  external: Record<string, unknown>,
  intended: Record<string, unknown>,
  choices: Readonly<Record<string, BlueprintMergeChoice>> = {},
): BlueprintMergeResult {
  const conflicts: string[] = [];
  const omitted = Symbol("omitted");
  const merge = (
    before: unknown,
    current: unknown,
    proposed: unknown,
    path: string,
  ): unknown | typeof omitted => {
    if (equal(current, before)) return proposed;
    if (equal(proposed, before)) return current;
    if (equal(current, proposed)) return current;

    if (
      (isRecord(before) || before === undefined) &&
      (isRecord(current) || current === undefined) &&
      (isRecord(proposed) || proposed === undefined)
    ) {
      const beforeRecord = isRecord(before) ? before : {};
      const currentRecord = isRecord(current) ? current : {};
      const proposedRecord = isRecord(proposed) ? proposed : {};
      const keys = new Set([
        ...Object.keys(beforeRecord),
        ...Object.keys(currentRecord),
        ...Object.keys(proposedRecord),
      ]);
      const result: Record<string, unknown> = {};
      for (const key of keys) {
        const value = merge(
          beforeRecord[key],
          currentRecord[key],
          proposedRecord[key],
          path ? `${path}.${key}` : key,
        );
        if (value !== omitted) result[key] = value;
      }
      return result;
    }

    conflicts.push(path || "$resource");
    return choices[path] === "external" ? current : proposed;
  };

  const result = merge(base, external, intended, "");
  return {
    merged: isRecord(result) ? result : intended,
    conflicts,
  };
}
