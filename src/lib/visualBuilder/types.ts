import type { PseudocodeLine, TraceEventKind } from "../algorithms/types.ts";

export type StoryboardMode = "array" | "graph" | "dp";

export interface ArrayStepDraft {
  readonly valuesText: string;
  readonly activeText: string;
  readonly compareText: string;
  readonly swapText: string;
  readonly sortedText: string;
  readonly pointersText: string;
}

export interface GraphStepDraft {
  readonly directed: boolean;
  readonly weighted: boolean;
  readonly edgesText: string;
  readonly visitedText: string;
  readonly frontierText: string;
  readonly currentId: string;
  readonly activeEdgeId: string;
  readonly distancesText: string;
}

export interface DpStepDraft {
  readonly rowLabelsText: string;
  readonly colLabelsText: string;
  readonly rowsText: string;
  readonly activeCellText: string;
  readonly dependencyCellsText: string;
}

export interface StoryboardStepDraft {
  readonly id: string;
  readonly kind: TraceEventKind;
  readonly lineId: string;
  readonly explanation: string;
  readonly varsText: string;
  readonly array?: ArrayStepDraft;
  readonly graph?: GraphStepDraft;
  readonly dp?: DpStepDraft;
}

export interface StoryboardDocument {
  readonly schemaVersion: 1;
  readonly title: string;
  readonly mode: StoryboardMode;
  readonly pseudocodeText: string;
  readonly steps: readonly StoryboardStepDraft[];
}

export interface CompiledStoryboardMeta {
  readonly pseudocode: readonly PseudocodeLine[];
}
