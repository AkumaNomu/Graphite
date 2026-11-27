export interface BlueprintRelationshipPatch {
  readonly from: { readonly kind: string; readonly id: string };
  readonly to: { readonly kind: string; readonly id: string };
  readonly type: string | null;
}

function parseResourceIdentity(
  identity: string,
): { readonly kind: string; readonly id: string } | null {
  const separator = identity.indexOf(":");
  if (separator < 1 || separator === identity.length - 1) return null;
  const kind = identity.slice(0, separator);
  const id = identity.slice(separator + 1);
  const validPart = /^[A-Za-z0-9][A-Za-z0-9._/-]{0,159}$/;
  if (!validPart.test(kind) || !validPart.test(id)) return null;
  return { kind, id };
}

export function buildBlueprintRelationshipPatch(
  fromIdentity: string,
  toIdentity: string,
  relationshipType: string,
): BlueprintRelationshipPatch | null {
  const from = parseResourceIdentity(fromIdentity);
  const to = parseResourceIdentity(toIdentity);
  if (!from || !to) return null;
  const type = relationshipType.trim();
  return { from, to, type: type || null };
}
