/** Filesystem-first Graphite vault v1 contract and pure indexing helpers. */

export const VAULT_FORMAT = "graphite.blueprint" as const;
export const VAULT_VERSION = 1 as const;

export interface VaultManifest {
  readonly format: typeof VAULT_FORMAT;
  readonly version: typeof VAULT_VERSION;
  readonly id: string;
  readonly name: string;
  readonly description?: string;
  readonly platforms?: readonly string[];
  readonly entry?: string;
  readonly [key: string]: unknown;
}

export interface ResourceReference {
  readonly kind: string;
  readonly id: string;
  readonly role?: string;
  readonly [key: string]: unknown;
}

export interface ResourceEnvelope {
  readonly kind: string;
  readonly id: string;
  readonly name: string;
  readonly references?: readonly ResourceReference[];
  readonly [key: string]: unknown;
}

export interface ResourceLocation {
  readonly relativePath: string;
  readonly collectionId?: string;
  readonly collectionIndex?: number;
}

export interface IndexedResource {
  readonly identity: string;
  readonly resource: ResourceEnvelope;
  readonly location: ResourceLocation;
  readonly references: readonly ResourceReference[];
}

export interface ResourceDiagnostic {
  readonly code: string;
  readonly message: string;
  readonly relativePath: string;
  readonly resourceIdentity?: string;
}

export interface VaultIndex {
  readonly resources: ReadonlyMap<string, IndexedResource>;
  readonly references: ReadonlyMap<string, readonly string[]>;
  readonly reverseReferences: ReadonlyMap<string, readonly string[]>;
  readonly diagnostics: readonly ResourceDiagnostic[];
}

export interface ResourceKindDefinition {
  readonly kind: string;
  readonly references: (
    resource: ResourceEnvelope,
  ) => readonly ResourceReference[];
  readonly editable: boolean;
}

const validKey = /^[A-Za-z0-9][A-Za-z0-9._/-]{0,159}$/;

export function resourceIdentity(kind: string, id: string): string {
  return `${kind}:${id}`;
}

export function isResourceEnvelope(value: unknown): value is ResourceEnvelope {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate.kind === "string" &&
    validKey.test(candidate.kind) &&
    typeof candidate.id === "string" &&
    validKey.test(candidate.id) &&
    typeof candidate.name === "string" &&
    candidate.name.trim().length > 0
  );
}

const envelopeReferences = (
  resource: ResourceEnvelope,
): readonly ResourceReference[] => {
  const found: ResourceReference[] = [];
  const visit = (value: unknown): void => {
    if (Array.isArray(value)) {
      value.forEach(visit);
      return;
    }
    if (!value || typeof value !== "object") return;
    const candidate = value as Record<string, unknown>;
    // Resource envelopes include `name`; typed reference objects deliberately do not.
    if (isResourceReference(candidate) && !("name" in candidate))
      found.push(candidate);
    Object.values(candidate).forEach(visit);
  };
  visit(resource);
  const seen = new Set<string>();
  return found.filter((reference) => {
    const key = `${reference.kind}:${reference.id}:${reference.role ?? ""}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
};

function isResourceReference(value: unknown): value is ResourceReference {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate.kind === "string" &&
    validKey.test(candidate.kind) &&
    typeof candidate.id === "string" &&
    validKey.test(candidate.id)
  );
}

/** Registry is intentionally closed and small; unknown kinds remain indexable/read-only. */
export const RESOURCE_REGISTRY: ReadonlyMap<string, ResourceKindDefinition> =
  new Map(
    [
      "page",
      "module",
      "layout",
      "section",
      "component",
      "instance",
      "token",
      "tokenCollection",
      "theme",
      "asset",
      "model",
      "endpoint",
      "requirement",
      "flow",
      "relationship",
      "documentation",
      "data",
      "state",
    ].map((kind) => [
      kind,
      { kind, references: envelopeReferences, editable: true },
    ]),
  );

export function validateManifest(value: unknown): value is VaultManifest {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const candidate = value as Record<string, unknown>;
  return (
    candidate.format === VAULT_FORMAT &&
    candidate.version === VAULT_VERSION &&
    typeof candidate.id === "string" &&
    /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/.test(candidate.id) &&
    typeof candidate.name === "string" &&
    candidate.name.trim().length > 0 &&
    candidate.name.length <= 120
  );
}

export function referencesOf(
  resource: ResourceEnvelope,
): readonly ResourceReference[] {
  return (
    RESOURCE_REGISTRY.get(resource.kind)?.references(resource) ??
    envelopeReferences(resource)
  );
}

/** Collection envelopes contain resource envelopes in `resources`; members keep local IDs. */
export function indexVaultFiles(
  files: ReadonlyMap<string, unknown>,
): VaultIndex {
  const resources = new Map<string, IndexedResource>();
  const diagnostics: ResourceDiagnostic[] = [];

  for (const [relativePath, value] of files) {
    if (!isVaultRelativePath(relativePath)) {
      diagnostics.push({
        code: "INVALID_RESOURCE_PATH",
        message: "Resource path must be vault-relative POSIX form.",
        relativePath,
      });
      continue;
    }
    if (isCollection(value)) {
      if (!isResourceEnvelope(value)) {
        diagnostics.push({
          code: "INVALID_RESOURCE",
          message:
            "Collection must have kind, id, name, and a resources array.",
          relativePath,
        });
        continue;
      }
      for (const [collectionIndex, member] of value.resources.entries()) {
        addResource(member, {
          relativePath,
          collectionId: value.id,
          collectionIndex,
        });
      }
    } else if (isResourceEnvelope(value) && value.kind === "collection") {
      diagnostics.push({
        code: "INVALID_RESOURCE",
        message: "Collection must include a resources array.",
        relativePath,
        resourceIdentity: resourceIdentity(value.kind, value.id),
      });
    } else if (isResourceEnvelope(value)) {
      addResource(value, { relativePath });
      if (
        value.kind === "tokenCollection" &&
        value.tokens &&
        typeof value.tokens === "object"
      ) {
        for (const [tokenId, tokenValue] of Object.entries(
          value.tokens as Record<string, unknown>,
        )) {
          addResource(
            {
              ...asRecord(tokenValue),
              kind: "token",
              id: tokenId,
              name: tokenId,
            },
            { relativePath, collectionId: value.id },
          );
        }
      }
    } else if (asRecord(value).kind !== undefined) {
      const candidate = asRecord(value);
      const identity =
        typeof candidate.kind === "string" && typeof candidate.id === "string"
          ? resourceIdentity(candidate.kind, candidate.id)
          : undefined;
      diagnostics.push({
        code: "INVALID_RESOURCE",
        message:
          "Resource must have a valid kind, stable id, and non-empty name.",
        relativePath,
        ...(identity ? { resourceIdentity: identity } : {}),
      });
    }
  }

  const references = new Map<string, readonly string[]>();
  const reverse = new Map<string, string[]>();
  for (const [identity, indexed] of resources) {
    const targets = referencesOf(indexed.resource).map((ref) =>
      resourceIdentity(ref.kind, ref.id),
    );
    references.set(identity, targets);
    for (const target of targets) {
      const incoming = reverse.get(target) ?? [];
      incoming.push(identity);
      reverse.set(target, incoming);
      if (!resources.has(target)) {
        diagnostics.push({
          code: "MISSING_REFERENCE",
          message: `Reference target '${target}' was not discovered.`,
          relativePath: indexed.location.relativePath,
          resourceIdentity: identity,
        });
      }
    }
    if (!RESOURCE_REGISTRY.has(indexed.resource.kind)) {
      diagnostics.push({
        code: "UNSUPPORTED_RESOURCE_KIND",
        message: `Resource kind '${indexed.resource.kind}' is shown read-only.`,
        relativePath: indexed.location.relativePath,
        resourceIdentity: identity,
      });
    }
  }
  return { resources, references, reverseReferences: reverse, diagnostics };

  function addResource(candidate: unknown, location: ResourceLocation): void {
    if (!isResourceEnvelope(candidate)) {
      diagnostics.push({
        code: "INVALID_RESOURCE",
        message: "Collection member must have kind, id, and name.",
        relativePath: location.relativePath,
      });
      return;
    }
    const resource = candidate;
    const identity = resourceIdentity(resource.kind, resource.id);
    const previous = resources.get(identity);
    if (previous) {
      diagnostics.push({
        code: "DUPLICATE_RESOURCE_ID",
        message: `Duplicate resource identity '${identity}'.`,
        relativePath: location.relativePath,
        resourceIdentity: identity,
      });
      return;
    }
    resources.set(identity, {
      identity,
      resource,
      location,
      references: referencesOf(resource),
    });
  }
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function isCollection(value: unknown): value is ResourceEnvelope & {
  readonly kind: "collection";
  readonly resources: readonly unknown[];
} {
  return (
    !!value &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    (value as Record<string, unknown>).kind === "collection" &&
    Array.isArray((value as Record<string, unknown>).resources)
  );
}

/** Merge an edit into the source object, retaining unknown fields at every level. */
export function preserveUnknownFields<T extends Record<string, unknown>>(
  original: T,
  patch: DeepPartial<T>,
): T {
  return mergeObject(original, patch as Record<string, unknown>) as T;
}

type DeepPartial<T> = {
  [Key in keyof T]?: T[Key] extends readonly unknown[]
    ? T[Key]
    : T[Key] extends Record<string, unknown>
      ? DeepPartial<T[Key]>
      : T[Key];
};

function mergeObject(
  original: Record<string, unknown>,
  patch: Record<string, unknown>,
): Record<string, unknown> {
  const merged = { ...original };
  for (const [key, value] of Object.entries(patch)) {
    const previous = original[key];
    merged[key] =
      value &&
      previous &&
      typeof value === "object" &&
      typeof previous === "object" &&
      !Array.isArray(value) &&
      !Array.isArray(previous)
        ? mergeObject(
            previous as Record<string, unknown>,
            value as Record<string, unknown>,
          )
        : value;
  }
  return merged;
}

/** Reject absolute paths, traversal, and drive-qualified paths before filesystem access. */
export function isVaultRelativePath(path: string): boolean {
  if (
    !path ||
    path.includes("\\") ||
    path.startsWith("/") ||
    /^[A-Za-z]:/.test(path)
  )
    return false;
  return path
    .split("/")
    .every(
      (segment) => segment.length > 0 && segment !== "." && segment !== "..",
    );
}
