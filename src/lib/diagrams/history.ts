import type { DiagramEdge, DiagramNode, DiagramSpec } from "./types.ts";

export interface DiagramClipboard {
  readonly nodes: readonly DiagramNode[];
  readonly edges: readonly DiagramEdge[];
}

export interface DiagramHistory {
  readonly past: readonly DiagramSpec[];
  readonly present: DiagramSpec;
  readonly future: readonly DiagramSpec[];
}

const MAX_DIAGRAM_HISTORY = 50;

export function createDiagramHistory(initial: DiagramSpec): DiagramHistory {
  return { past: [], present: initial, future: [] };
}

export function commitDiagramSnapshot(
  history: DiagramHistory,
  next: DiagramSpec,
): DiagramHistory {
  return {
    past: [...history.past, history.present].slice(-MAX_DIAGRAM_HISTORY),
    present: next,
    future: [],
  };
}

export function undoDiagram(history: DiagramHistory): DiagramHistory {
  const prev = history.past[history.past.length - 1];
  if (!prev) return history;
  return {
    past: history.past.slice(0, -1),
    present: prev,
    future: [history.present, ...history.future].slice(0, MAX_DIAGRAM_HISTORY),
  };
}

export function redoDiagram(history: DiagramHistory): DiagramHistory {
  const next = history.future[0];
  if (!next) return history;
  return {
    past: [...history.past, history.present].slice(-MAX_DIAGRAM_HISTORY),
    present: next,
    future: history.future.slice(1),
  };
}

export function copyDiagramSelection(
  spec: DiagramSpec,
  selectedNodeIds: ReadonlySet<string>,
): DiagramClipboard {
  const nodes = spec.nodes.filter((n) => selectedNodeIds.has(n.id));
  const edges = spec.edges.filter(
    (e) => selectedNodeIds.has(e.sourceId) && selectedNodeIds.has(e.targetId),
  );
  return { nodes, edges };
}

export function pasteDiagramClipboard(
  spec: DiagramSpec,
  clip: DiagramClipboard,
  idPrefix: string,
): { readonly spec: DiagramSpec; readonly pastedIds: readonly string[] } {
  if (clip.nodes.length === 0) {
    return { spec, pastedIds: [] };
  }
  const idMap = new Map<string, string>();
  const newNodes: DiagramNode[] = clip.nodes.map((n, idx) => {
    const newId = `${idPrefix}_n${idx + 1}`;
    idMap.set(n.id, newId);
    return {
      ...n,
      id: newId,
      x: n.x + 30,
      y: n.y + 30,
    };
  });
  const newEdges: DiagramEdge[] = clip.edges
    .map((e, idx) => {
      const s = idMap.get(e.sourceId);
      const t = idMap.get(e.targetId);
      if (!s || !t) return null;
      return {
        ...e,
        id: `${idPrefix}_e${idx + 1}`,
        sourceId: s,
        targetId: t,
      };
    })
    .filter((e): e is DiagramEdge => e !== null);

  return {
    spec: {
      ...spec,
      nodes: [...spec.nodes, ...newNodes],
      edges: [...spec.edges, ...newEdges],
    },
    pastedIds: newNodes.map((n) => n.id),
  };
}

export function deleteDiagramSelection(
  spec: DiagramSpec,
  selectedNodeIds: ReadonlySet<string>,
  selectedEdgeId: string | null,
): DiagramSpec {
  return {
    ...spec,
    nodes: spec.nodes.filter((n) => !selectedNodeIds.has(n.id)),
    edges: spec.edges.filter(
      (e) =>
        e.id !== selectedEdgeId &&
        !selectedNodeIds.has(e.sourceId) &&
        !selectedNodeIds.has(e.targetId),
    ),
  };
}
