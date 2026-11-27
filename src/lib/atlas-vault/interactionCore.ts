/** Pure helpers for editing declarative page interactions. */

export type BlueprintInteraction = Record<string, unknown>;

export function updateBlueprintInteraction(
  interactions: readonly BlueprintInteraction[],
  index: number,
  update: (interaction: BlueprintInteraction) => BlueprintInteraction,
): BlueprintInteraction[] {
  if (index < 0 || index >= interactions.length) return [...interactions];
  return interactions.map((interaction, current) =>
    current === index ? update(interaction) : interaction,
  );
}

export function removeBlueprintInteraction(
  interactions: readonly BlueprintInteraction[],
  index: number,
): BlueprintInteraction[] {
  return interactions.filter((_, current) => current !== index);
}

export function blueprintInteractionAction(
  interaction: BlueprintInteraction,
): Record<string, unknown> {
  const action = interaction.action;
  return action && typeof action === "object" && !Array.isArray(action)
    ? (action as Record<string, unknown>)
    : {};
}

export function blueprintInteractionTargetId(
  interaction: BlueprintInteraction,
): string {
  const target = blueprintInteractionAction(interaction).target;
  return target && typeof target === "object" && !Array.isArray(target)
    ? String((target as Record<string, unknown>).id ?? "")
    : "";
}

export function blueprintInteractionOperationId(
  interaction: BlueprintInteraction,
): string {
  const operation = blueprintInteractionAction(interaction).operation;
  return operation && typeof operation === "object" && !Array.isArray(operation)
    ? String((operation as Record<string, unknown>).id ?? "")
    : "";
}

export function updateBlueprintInteractionAction(
  interaction: BlueprintInteraction,
  update: (action: Record<string, unknown>) => Record<string, unknown>,
): BlueprintInteraction {
  return {
    ...interaction,
    action: update(blueprintInteractionAction(interaction)),
  };
}
