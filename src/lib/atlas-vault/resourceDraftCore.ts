/** Draft keys deliberately omit the resource fingerprint so watcher updates keep a draft attached. */
export function blueprintResourceDraftKey(
  vaultRoot: string,
  identity: string,
): string {
  return `${vaultRoot}\u0000${identity}`;
}

export interface BlueprintStoredResourceDraft<Draft, Value> {
  readonly draft: Draft;
  readonly fingerprint: string;
  readonly value: Value;
}

export function retainBlueprintResourceDraft<Draft, Value>(
  drafts: Readonly<Record<string, BlueprintStoredResourceDraft<Draft, Value>>>,
  key: string,
  stored: BlueprintStoredResourceDraft<Draft, Value>,
): Record<string, BlueprintStoredResourceDraft<Draft, Value>> {
  return key ? { ...drafts, [key]: stored } : { ...drafts };
}

export function restoreBlueprintResourceDraft<Draft, Value>(
  drafts: Readonly<Record<string, BlueprintStoredResourceDraft<Draft, Value>>>,
  key: string,
): BlueprintStoredResourceDraft<Draft, Value> | null {
  return key ? (drafts[key] ?? null) : null;
}
