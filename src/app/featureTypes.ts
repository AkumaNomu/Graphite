import type { Component, Snippet } from "svelte";

export interface FeatureViewProps {
  readonly onNavigate: (targetId: string) => void;
  readonly onBack?: () => void;
  readonly active?: boolean;
  readonly setTopBarActions?: (actions: Snippet | null) => void;
}

export interface FeatureNavEntry {
  readonly label: string;
  readonly order: number;
  readonly shortcutHint?: string;
}

export interface FeatureMetadata<TId extends string = string> {
  readonly id: TId;
  readonly name: string;
  readonly description: string;
  readonly nav?: FeatureNavEntry;
}

export interface FeatureDefinition<
  TId extends string = string,
> extends FeatureMetadata<TId> {
  readonly view: Component<FeatureViewProps>;
}
