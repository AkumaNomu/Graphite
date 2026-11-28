type Rule = Readonly<Record<string, unknown>>;

function record(value: unknown): Rule | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Rule)
    : null;
}

/** Map occurrence-local bindings to absolute page source paths. */
export function collectInstanceBindings(
  value: unknown,
  prefix: readonly string[],
  inherited: ReadonlyMap<string, readonly Rule[]> = new Map(),
): ReadonlyMap<string, readonly Rule[]> {
  const result = new Map(inherited);
  if (!Array.isArray(value)) return result;
  for (const entry of value) {
    const binding = record(entry);
    if (
      !binding ||
      !Array.isArray(binding.sourcePath) ||
      !binding.sourcePath.length ||
      !binding.sourcePath.every((part) => typeof part === "string" && part) ||
      !record(binding.action)
    )
      continue;
    const key = JSON.stringify([...prefix, ...binding.sourcePath]);
    result.set(key, [...(result.get(key) ?? []), binding]);
  }
  return result;
}

/** Bindings replace inherited actions only for the same trigger; page rules remain independent. */
export function resolveInstanceActions(
  inherited: readonly Rule[],
  bindings: readonly Rule[],
): Rule[] {
  const event = (rule: Rule): string =>
    typeof rule.event === "string" && rule.event ? rule.event : "click";
  const chosen = new Map<string, Rule>();
  for (const binding of bindings)
    if (!chosen.has(event(binding))) chosen.set(event(binding), binding);
  return [
    ...inherited.filter((rule) => !chosen.has(event(rule))),
    ...chosen.values(),
  ];
}
