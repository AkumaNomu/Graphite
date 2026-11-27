export const TRACE_SCHEMA_VERSION = 1 as const;
export const MAX_TRACE_EVENTS = 5_000;
export const MAX_ARRAY_LENGTH = 64;
export const MAX_GRAPH_NODES = 24;
export const MAX_GRAPH_EDGES = 96;
export const MAX_DP_CELLS = 400;

export type AlgorithmFamily =
  "sorting" | "search" | "graph" | "dynamic_programming" | "custom";

export type AlgorithmOrigin = "verified_algorithm" | "authored_demonstration";

export type TraceEventKind =
  | "init"
  | "compare"
  | "swap"
  | "read"
  | "write"
  | "visit"
  | "enqueue"
  | "dequeue"
  | "push"
  | "pop"
  | "relax"
  | "recurse"
  | "return"
  | "partition"
  | "merge"
  | "update_cell"
  | "highlight"
  | "complete";

export interface ArraySnapshot {
  readonly values: readonly (number | string)[];
  readonly activeIndices: readonly number[];
  readonly compareIndices: readonly number[];
  readonly swapIndices: readonly number[];
  readonly sortedIndices: readonly number[];
  readonly pivotIndex?: number;
  readonly range?: readonly [number, number];
  readonly pointers?: Readonly<Record<string, number>>;
}

export interface GraphTraceNode {
  readonly id: string;
  readonly label: string;
  readonly x: number;
  readonly y: number;
}

export interface GraphTraceEdge {
  readonly id: string;
  readonly from: string;
  readonly to: string;
  readonly weight?: number;
}

export interface GraphSnapshot {
  readonly directed: boolean;
  readonly weighted: boolean;
  readonly nodes: readonly GraphTraceNode[];
  readonly edges: readonly GraphTraceEdge[];
  readonly visitedIds: readonly string[];
  readonly frontierIds: readonly string[];
  readonly currentId?: string;
  readonly activeEdgeId?: string;
  readonly pathIds?: readonly string[];
  readonly distances?: Readonly<Record<string, number | string>>;
  readonly parents?: Readonly<Record<string, string | null>>;
}

export interface DpTableSnapshot {
  readonly rowLabels: readonly string[];
  readonly colLabels: readonly string[];
  readonly cells: readonly (readonly (number | string | null)[])[];
  readonly activeCell?: readonly [number, number];
  readonly dependencyCells?: readonly (readonly [number, number])[];
  readonly reconstructPath?: readonly (readonly [number, number])[];
}

export interface CallFrameSnapshot {
  readonly id: string;
  readonly label: string;
  readonly args: string;
  readonly depth: number;
  readonly state: "active" | "waiting" | "done";
}

export interface AuxContainerSnapshot {
  readonly kind: "stack" | "queue" | "priority_queue" | "set";
  readonly label: string;
  readonly items: readonly string[];
}

export interface OperationCounters {
  readonly comparisons: number;
  readonly swaps: number;
  readonly reads: number;
  readonly writes: number;
  readonly visits: number;
  readonly relaxations: number;
  readonly cellsUpdated: number;
  readonly stepCount: number;
}

export interface AlgorithmStateSnapshot {
  readonly array?: ArraySnapshot;
  readonly graph?: GraphSnapshot;
  readonly dpTable?: DpTableSnapshot;
  readonly callStack?: readonly CallFrameSnapshot[];
  readonly auxContainers?: readonly AuxContainerSnapshot[];
  readonly variables: Readonly<Record<string, string | number | boolean>>;
  readonly counters: OperationCounters;
}

export interface TraceStepEvent {
  readonly index: number;
  readonly kind: TraceEventKind;
  readonly lineId: string;
  readonly explanation: string;
  readonly invariants?: readonly string[];
  readonly snapshot: AlgorithmStateSnapshot;
}

export interface PseudocodeLine {
  readonly id: string;
  readonly text: string;
  readonly indent: number;
}

export interface AlgorithmExecutionTrace {
  readonly schemaVersion: 1;
  readonly origin: AlgorithmOrigin;
  readonly algorithmId: string;
  readonly title: string;
  readonly pseudocode: readonly PseudocodeLine[];
  readonly events: readonly TraceStepEvent[];
  readonly truncated: boolean;
  readonly warnings: readonly string[];
  readonly finalSummary: string;
}

export interface AlgorithmInputField {
  readonly key: string;
  readonly label: string;
  readonly type: "text" | "multiline" | "number" | "boolean" | "enum";
  readonly description?: string;
  readonly defaultValue: string | number | boolean;
  readonly min?: number;
  readonly max?: number;
  readonly options?: readonly {
    readonly value: string;
    readonly label: string;
  }[];
}

export interface AlgorithmExampleCase {
  readonly id: string;
  readonly label: string;
  readonly params: Readonly<Record<string, string | number | boolean>>;
}

export interface AlgorithmComplexity {
  readonly timeBest: string;
  readonly timeAvg: string;
  readonly timeWorst: string;
  readonly space: string;
}

export interface AlgorithmDefinition {
  readonly id: string;
  readonly revision: number;
  readonly family: Exclude<AlgorithmFamily, "custom">;
  readonly name: string;
  readonly summary: string;
  readonly complexity: AlgorithmComplexity;
  readonly prerequisites: readonly string[];
  readonly invariants: readonly string[];
  readonly inputKind:
    | "array"
    | "array_target"
    | "graph"
    | "weighted_graph"
    | "fib"
    | "knapsack"
    | "lcs";
  readonly inputs: readonly AlgorithmInputField[];
  readonly examples: readonly AlgorithmExampleCase[];
  readonly pseudocode: readonly PseudocodeLine[];
}

export interface PlaybackState {
  readonly currentIndex: number;
  readonly playing: boolean;
  readonly speed: number;
  readonly milestoneKinds: readonly TraceEventKind[];
}
