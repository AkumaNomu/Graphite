export const DIAGRAM_SCHEMA_VERSION = 1 as const;
export const MAX_DIAGRAM_NODES = 1000;
export const MAX_DIAGRAM_EDGES = 2500;

export interface CanvasViewportState {
  readonly panX: number;
  readonly panY: number;
  readonly zoom: number;
}

export type DiagramShape =
  | "rectangle"
  | "rounded"
  | "circle"
  | "diamond"
  | "terminal"
  | "database"
  | "text";

export type DiagramOrientation = "TD" | "LR" | "RL" | "BT";

export type DiagramFamily =
  | "flowchart"
  | "architecture"
  | "tree"
  | "mindmap"
  | "dependency"
  | "weighted_graph"
  | "state_machine"
  | "neural_network"
  | "sequence"
  | "er"
  | "class";

export type EdgeArrowType = "arrow" | "none" | "both";

export interface DiagramNode {
  readonly id: string;
  readonly label: string;
  readonly shape: DiagramShape;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly fill?: string;
  readonly stroke?: string;
  readonly groupId?: string;
  readonly role?: string;
}

export interface DiagramEdge {
  readonly id: string;
  readonly sourceId: string;
  readonly targetId: string;
  readonly label?: string;
  readonly directed: boolean;
  readonly dashed?: boolean;
  readonly arrowType?: EdgeArrowType;
  readonly weight?: number;
  readonly stroke?: string;
}

export interface DiagramGroup {
  readonly id: string;
  readonly label: string;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly fill?: string;
}

export interface DiagramLayoutOptions {
  readonly snapToGrid: boolean;
  readonly gridSize: number;
  readonly showGrid?: boolean;
}

export interface SequenceStepItem {
  readonly id: string;
  readonly sender: string;
  readonly receiver: string;
  readonly message: string;
  readonly dashed?: boolean;
}

export interface ErRelationItem {
  readonly id: string;
  readonly leftEntity: string;
  readonly cardinality: "||--o{" | "||--||" | "}o--o{" | "||--|{";
  readonly rightEntity: string;
  readonly label: string;
}

export interface ClassMemberItem {
  readonly id: string;
  readonly name: string;
  readonly attributes: readonly string[];
  readonly methods: readonly string[];
  readonly relatedTo?: string;
  readonly relationLabel?: string;
}

export interface GuidedDiagramData {
  readonly sequenceSteps?: readonly SequenceStepItem[];
  readonly erRelations?: readonly ErRelationItem[];
  readonly classes?: readonly ClassMemberItem[];
}

export interface DiagramSpec {
  readonly schemaVersion: number;
  readonly id: string;
  readonly revision: number;
  readonly name: string;
  readonly family: DiagramFamily;
  readonly orientation: DiagramOrientation;
  readonly nodes: readonly DiagramNode[];
  readonly edges: readonly DiagramEdge[];
  readonly groups: readonly DiagramGroup[];
  readonly layout: DiagramLayoutOptions;
  readonly mermaidSource?: string;
  readonly guidedData?: GuidedDiagramData;
  readonly updatedAt?: string;
}

export function isGuidedFamily(family: DiagramFamily): boolean {
  return family === "sequence" || family === "er" || family === "class";
}
