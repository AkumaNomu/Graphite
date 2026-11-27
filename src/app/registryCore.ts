import { ApplicationError } from "../lib/errors/appError.ts";
import type { FeatureMetadata } from "./featureTypes.ts";

export interface BuiltRegistry<T extends FeatureMetadata> {
  readonly items: readonly T[];
  readonly navItems: readonly T[];
  readonly ids: readonly T["id"][];
  readonly getById: (id: string) => T | undefined;
  readonly has: (id: string) => id is T["id"];
}

/**
 * Validates and indexes statically registered features.
 */
export function buildFeatureRegistry<const T extends FeatureMetadata>(
  features: readonly T[],
): BuiltRegistry<T> {
  const map = new Map<string, T>();

  for (const feature of features) {
    const id = feature.id.trim();
    if (!id) {
      throw new ApplicationError(
        "INVALID_FEATURE_DEFINITION",
        "Registered feature id cannot be empty.",
        false,
      );
    }

    if (map.has(id)) {
      throw new ApplicationError(
        "DUPLICATE_FEATURE_ID",
        `Duplicate feature id '${id}' in registry.`,
        false,
      );
    }

    map.set(id, feature);
  }

  const navItems = features
    .filter((feature) => feature.nav !== undefined)
    .slice()
    .sort((a, b) => (a.nav?.order ?? 0) - (b.nav?.order ?? 0));

  const ids = features.map((feature) => feature.id) as readonly T["id"][];

  return {
    items: features,
    navItems,
    ids,
    getById: (id: string) => map.get(id),
    has: (id: string): id is T["id"] => map.has(id),
  };
}
