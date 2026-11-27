<script lang="ts">
  import WorkspaceCanvas from "../../components/canvas/WorkspaceCanvas.svelte";
  import type {
    CanvasViewportState,
    DiagramSpec,
  } from "../../lib/diagrams/types.ts";

  interface Props {
    spec: DiagramSpec;
    selectedNodeIds: Set<string>;
    selectedEdgeId: string | null;
    fullscreen?: boolean;
    initialViewport?: CanvasViewportState;
    onViewportChange?: (vp: CanvasViewportState) => void;
    onAddAtPosition?: (x: number, y: number) => string | undefined;
    onSelectNodes: (ids: Set<string>) => void;
    onSelectEdge: (id: string | null) => void;
    onMoveNodesLive: (
      updates: ReadonlyMap<string, { readonly x: number; readonly y: number }>,
    ) => void;
    onFinalizeDrag: (startSpec: DiagramSpec) => void;
    onRenameNode: (id: string, label: string) => void;
    onConnectNodes: (sourceId: string, targetId: string) => void;
    onDeleteSelection: () => void;
    onCopy: () => void;
    onPaste: () => void;
    onUndo: () => void;
    onRedo: () => void;
  }

  let props: Props = $props();
</script>

<WorkspaceCanvas {...props} />
