<script lang="ts">
  import type { Snippet } from "svelte";
  import Button from "../Button.svelte";
  import IconButton from "../IconButton.svelte";
  import {
    computeDiagramBounds,
    snapValueToGrid,
  } from "../../lib/diagrams/layout.ts";
  import type {
    CanvasViewportState,
    DiagramNode,
    DiagramSpec,
  } from "../../lib/diagrams/types.ts";

  interface Props {
    spec: DiagramSpec;
    selectedNodeIds: Set<string>;
    selectedEdgeId: string | null;
    fullscreen?: boolean;
    initialViewport?: CanvasViewportState;
    toolbarExtra?: Snippet;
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

  let {
    spec,
    selectedNodeIds,
    selectedEdgeId,
    fullscreen = false,
    initialViewport,
    toolbarExtra,
    onViewportChange,
    onAddAtPosition,
    onSelectNodes,
    onSelectEdge,
    onMoveNodesLive,
    onFinalizeDrag,
    onRenameNode,
    onConnectNodes,
    onDeleteSelection,
    onCopy,
    onPaste,
    onUndo,
    onRedo,
  }: Props = $props();

  let svgEl = $state<SVGSVGElement | undefined>();
  let renameInputEl = $state<HTMLInputElement | undefined>();
  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let viewportInitialized = false;
  let toolMode = $state<"select" | "pan">("select");
  let spacePanHeld = $state(false);

  $effect(() => {
    if (!viewportInitialized && initialViewport) {
      zoom = initialViewport.zoom;
      panX = initialViewport.panX;
      panY = initialViewport.panY;
      viewportInitialized = true;
    }
  });

  function notifyViewport(): void {
    onViewportChange?.({ panX, panY, zoom });
  }

  let dragStartSpec = $state<DiagramSpec | null>(null);
  let dragStartSvg = $state<{ readonly x: number; readonly y: number } | null>(
    null,
  );
  let dragInitialPositions = $state<
    Map<string, { readonly x: number; readonly y: number }>
  >(new Map());

  let panning = $state(false);
  let panAnchor = $state<{ readonly x: number; readonly y: number }>({
    x: 0,
    y: 0,
  });

  let marqueeStart = $state<{ readonly x: number; readonly y: number } | null>(
    null,
  );
  let marqueeCurr = $state<{ readonly x: number; readonly y: number } | null>(
    null,
  );

  let connectingFromId = $state<string | null>(null);
  let editingNodeId = $state<string | null>(null);
  let editingLabelDraft = $state("");

  $effect(() => {
    if (editingNodeId && renameInputEl) {
      renameInputEl.focus();
      renameInputEl.select();
    }
  });

  const nodeMap = $derived(new Map(spec.nodes.map((n) => [n.id, n])));

  function clientToCanvas(
    clientX: number,
    clientY: number,
  ): {
    readonly x: number;
    readonly y: number;
  } {
    if (!svgEl) return { x: 0, y: 0 };
    const rect = svgEl.getBoundingClientRect();
    return {
      x: (clientX - rect.left - panX) / zoom,
      y: (clientY - rect.top - panY) / zoom,
    };
  }

  function handleCanvasPointerDown(event: PointerEvent): void {
    if (
      event.button === 1 ||
      (event.button === 0 &&
        (event.altKey || spacePanHeld || toolMode === "pan"))
    ) {
      event.preventDefault();
      panning = true;
      panAnchor = { x: event.clientX - panX, y: event.clientY - panY };
      return;
    }
    if (
      event.target === svgEl ||
      (event.target as SVGElement | null)?.dataset?.canvasBg
    ) {
      connectingFromId = null;
      onSelectEdge(null);
      if (!event.shiftKey) {
        onSelectNodes(new Set());
      }
      const pt = clientToCanvas(event.clientX, event.clientY);
      marqueeStart = pt;
      marqueeCurr = pt;
    }
  }

  function handleCanvasDoubleClick(event: MouseEvent): void {
    if (!onAddAtPosition) return;
    if (
      event.target === svgEl ||
      (event.target as SVGElement | null)?.dataset?.canvasBg
    ) {
      const pt = clientToCanvas(event.clientX, event.clientY);
      const createdId = onAddAtPosition(pt.x, pt.y);
      if (createdId) {
        editingNodeId = createdId;
        editingLabelDraft =
          spec.nodes.find((n) => n.id === createdId)?.label ?? "Item";
      }
    }
  }

  function handleWheel(event: WheelEvent): void {
    event.preventDefault();
    if (!svgEl) return;
    if (!event.ctrlKey && (event.shiftKey || Math.abs(event.deltaX) > 2)) {
      const dx =
        event.shiftKey && Math.abs(event.deltaX) < 1
          ? event.deltaY
          : event.deltaX;
      const dy = event.shiftKey ? 0 : event.deltaY;
      panX -= dx;
      panY -= dy;
      notifyViewport();
      return;
    }
    const rect = svgEl.getBoundingClientRect();
    const pointerX = event.clientX - rect.left;
    const pointerY = event.clientY - rect.top;
    const worldX = (pointerX - panX) / zoom;
    const worldY = (pointerY - panY) / zoom;
    const factor = event.deltaY < 0 ? 1.1 : 0.9;
    const nextZoom = Math.max(0.25, Math.min(3, zoom * factor));
    panX = pointerX - worldX * nextZoom;
    panY = pointerY - worldY * nextZoom;
    zoom = nextZoom;
    notifyViewport();
  }

  function handleNodePointerDown(event: PointerEvent, node: DiagramNode): void {
    if (spacePanHeld || toolMode === "pan" || event.button === 1) {
      return;
    }
    event.stopPropagation();

    if (connectingFromId && connectingFromId !== node.id) {
      onConnectNodes(connectingFromId, node.id);
      connectingFromId = null;
      return;
    }

    let nextSel = new Set(selectedNodeIds);
    if (event.shiftKey) {
      if (nextSel.has(node.id)) nextSel.delete(node.id);
      else nextSel.add(node.id);
    } else if (!nextSel.has(node.id)) {
      nextSel = new Set([node.id]);
    }
    onSelectNodes(nextSel);
    onSelectEdge(null);

    dragStartSpec = spec;
    dragStartSvg = clientToCanvas(event.clientX, event.clientY);
    const init = new Map<string, { readonly x: number; readonly y: number }>();
    for (const n of spec.nodes) {
      if (nextSel.has(n.id)) {
        init.set(n.id, { x: n.x, y: n.y });
      }
    }
    dragInitialPositions = init;
  }

  function handlePointerMove(event: PointerEvent): void {
    if (panning) {
      panX = event.clientX - panAnchor.x;
      panY = event.clientY - panAnchor.y;
      return;
    }
    if (marqueeStart) {
      marqueeCurr = clientToCanvas(event.clientX, event.clientY);
      return;
    }
    if (dragStartSpec && dragStartSvg) {
      const pt = clientToCanvas(event.clientX, event.clientY);
      const dx = pt.x - dragStartSvg.x;
      const dy = pt.y - dragStartSvg.y;
      const updates = new Map<
        string,
        { readonly x: number; readonly y: number }
      >();
      for (const [id, orig] of dragInitialPositions.entries()) {
        updates.set(id, {
          x: snapValueToGrid(
            orig.x + dx,
            spec.layout.gridSize,
            spec.layout.snapToGrid,
          ),
          y: snapValueToGrid(
            orig.y + dy,
            spec.layout.gridSize,
            spec.layout.snapToGrid,
          ),
        });
      }
      onMoveNodesLive(updates);
    }
  }

  function handlePointerUp(): void {
    if (panning) {
      panning = false;
      notifyViewport();
    }
    if (marqueeStart && marqueeCurr) {
      const x1 = Math.min(marqueeStart.x, marqueeCurr.x);
      const y1 = Math.min(marqueeStart.y, marqueeCurr.y);
      const x2 = Math.max(marqueeStart.x, marqueeCurr.x);
      const y2 = Math.max(marqueeStart.y, marqueeCurr.y);
      if (x2 - x1 > 8 || y2 - y1 > 8) {
        const hit = new Set(selectedNodeIds);
        for (const n of spec.nodes) {
          if (
            n.x + n.width >= x1 &&
            n.x <= x2 &&
            n.y + n.height >= y1 &&
            n.y <= y2
          ) {
            hit.add(n.id);
          }
        }
        onSelectNodes(hit);
      }
      marqueeStart = null;
      marqueeCurr = null;
    }
    if (dragStartSpec) {
      onFinalizeDrag(dragStartSpec);
      dragStartSpec = null;
      dragStartSvg = null;
      dragInitialPositions = new Map();
    }
  }

  function zoomBy(delta: number): void {
    if (!svgEl) {
      zoom = Math.max(0.25, Math.min(3, zoom + delta));
      notifyViewport();
      return;
    }
    const rect = svgEl.getBoundingClientRect();
    const cx = rect.width / 2;
    const cy = rect.height / 2;
    const wx = (cx - panX) / zoom;
    const wy = (cy - panY) / zoom;
    const nextZoom = Math.max(0.25, Math.min(3, zoom + delta));
    panX = cx - wx * nextZoom;
    panY = cy - wy * nextZoom;
    zoom = nextZoom;
    notifyViewport();
  }

  function resetZoom(): void {
    zoom = 1;
    panX = 0;
    panY = 0;
    notifyViewport();
  }

  function fitToView(): void {
    const b = computeDiagramBounds(spec);
    if (!svgEl) return;
    const rect = svgEl.getBoundingClientRect();
    const scaleX = rect.width / b.width;
    const scaleY = rect.height / b.height;
    zoom = Math.max(0.25, Math.min(2, Math.min(scaleX, scaleY) * 0.88));
    panX = -b.minX * zoom + (rect.width - b.width * zoom) / 2;
    panY = -b.minY * zoom + (rect.height - b.height * zoom) / 2;
    notifyViewport();
  }

  function handleCanvasKeydown(event: KeyboardEvent): void {
    if (editingNodeId) return;
    if (event.code === "Space" && !event.repeat) {
      spacePanHeld = true;
      return;
    }
    if (event.key.toLowerCase() === "v" && !event.ctrlKey) {
      toolMode = "select";
      return;
    }
    if (event.key.toLowerCase() === "h" && !event.ctrlKey) {
      toolMode = "pan";
      return;
    }
    if (event.key === "Escape") {
      connectingFromId = null;
      onSelectEdge(null);
      onSelectNodes(new Set());
      return;
    }
    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      onDeleteSelection();
      return;
    }
    if (event.ctrlKey && !event.altKey) {
      const k = event.key.toLowerCase();
      if (k === "c") {
        event.preventDefault();
        onCopy();
      } else if (k === "v") {
        event.preventDefault();
        onPaste();
      } else if (k === "z") {
        event.preventDefault();
        onUndo();
      } else if (k === "y") {
        event.preventDefault();
        onRedo();
      }
      return;
    }
    if (selectedNodeIds.size > 0 && event.key.startsWith("Arrow")) {
      event.preventDefault();
      const step = event.shiftKey ? 20 : 5;
      const dx =
        event.key === "ArrowLeft"
          ? -step
          : event.key === "ArrowRight"
            ? step
            : 0;
      const dy =
        event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
      const start = spec;
      const updates = new Map<
        string,
        { readonly x: number; readonly y: number }
      >();
      for (const n of spec.nodes) {
        if (selectedNodeIds.has(n.id)) {
          updates.set(n.id, { x: n.x + dx, y: n.y + dy });
        }
      }
      onMoveNodesLive(updates);
      onFinalizeDrag(start);
    }
  }

  function startInlineEdit(node: DiagramNode): void {
    editingNodeId = node.id;
    editingLabelDraft = node.label;
  }

  function commitInlineEdit(): void {
    if (editingNodeId) {
      onRenameNode(editingNodeId, editingLabelDraft);
      editingNodeId = null;
    }
  }
</script>

<svelte:window
  onkeyup={(e) => {
    if (e.code === "Space") spacePanHeld = false;
  }}
/>

<div class="canvas-shell" class:is-fullscreen={fullscreen}>
  <div class="canvas-hud">
    {#if !fullscreen}
      <span class="hud-info">
        {Math.round(zoom * 100)}% ·
        {#if connectingFromId}
          Click target item to connect (Esc cancels)
        {:else}
          Double-click to add/edit · Wheel to zoom · Space+drag or middle-drag
          to pan
        {/if}
      </span>
    {:else if toolbarExtra}
      <div class="hud-actions">
        {@render toolbarExtra()}
      </div>
    {/if}

    <div class="hud-actions">
      <Button
        variant={toolMode === "select" ? "primary" : "ghost"}
        size="sm"
        title="Select & Move (V)"
        onclick={() => (toolMode = "select")}
      >
        Select
      </Button>
      <Button
        variant={toolMode === "pan" ? "primary" : "ghost"}
        size="sm"
        title="Pan Canvas (H or Space+Drag)"
        onclick={() => (toolMode = "pan")}
      >
        Pan
      </Button>
      <IconButton
        icon="zoom-out"
        label="Zoom out"
        size="sm"
        onclick={() => zoomBy(-0.15)}
      />
      <Button
        variant="ghost"
        size="sm"
        title="Reset to 100%"
        onclick={() => resetZoom()}
      >
        {Math.round(zoom * 100)}%
      </Button>
      <IconButton
        icon="zoom-in"
        label="Zoom in"
        size="sm"
        onclick={() => zoomBy(0.15)}
      />
      <Button variant="ghost" size="sm" onclick={() => fitToView()}>Fit</Button>
      {#if selectedNodeIds.size === 1}
        {@const onlyId = Array.from(selectedNodeIds)[0]!}
        <Button
          variant={connectingFromId === onlyId ? "primary" : "secondary"}
          size="sm"
          onclick={() =>
            (connectingFromId = connectingFromId === onlyId ? null : onlyId)}
        >
          {connectingFromId === onlyId ? "Pick Target…" : "Connect"}
        </Button>
      {/if}
    </div>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <svg
    bind:this={svgEl}
    class="diagram-svg"
    class:is-pan-cursor={panning || spacePanHeld || toolMode === "pan"}
    tabindex="0"
    role="application"
    aria-label="Interactive workspace canvas"
    onpointerdown={handleCanvasPointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerUp}
    ondblclick={handleCanvasDoubleClick}
    onwheel={handleWheel}
    onkeydown={handleCanvasKeydown}
  >
    <defs>
      <pattern
        id="diag-grid"
        width={spec.layout.gridSize}
        height={spec.layout.gridSize}
        patternUnits="userSpaceOnUse"
        patternTransform={`translate(${panX}, ${panY}) scale(${zoom})`}
      >
        <circle cx="1" cy="1" r="0.9" fill="#202020" />
      </pattern>
      <marker
        id="diag-arrow"
        viewBox="0 0 10 10"
        refX="9"
        refY="5"
        markerWidth="6"
        markerHeight="6"
        orient="auto-start-reverse"
      >
        <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--color-text-secondary)" />
      </marker>
    </defs>

    <rect
      data-canvas-bg="true"
      width="100%"
      height="100%"
      fill={spec.layout.showGrid ? "url(#diag-grid)" : "var(--color-bg-canvas)"}
    />

    <g transform={`translate(${panX}, ${panY}) scale(${zoom})`}>
      {#each spec.groups as grp (grp.id)}
        <rect
          x={grp.x}
          y={grp.y}
          width={grp.width}
          height={grp.height}
          rx="8"
          fill={grp.fill ?? "var(--color-bg-subtle)"}
          stroke="var(--color-border-strong-raw)"
          stroke-dasharray="5 4"
        />
        <text
          x={grp.x + 10}
          y={grp.y + 18}
          fill="var(--color-text-secondary)"
          font-size="12"
          font-weight="600"
        >
          {grp.label}
        </text>
      {/each}

      {#each spec.edges as edge (edge.id)}
        {@const src = nodeMap.get(edge.sourceId)}
        {@const dst = nodeMap.get(edge.targetId)}
        {#if src && dst}
          {@const x1 = src.x + src.width / 2}
          {@const y1 = src.y + src.height / 2}
          {@const x2 = dst.x + dst.width / 2}
          {@const y2 = dst.y + dst.height / 2}
          {@const edgeSelected = selectedEdgeId === edge.id}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <g
            class="edge-group"
            role="button"
            tabindex="-1"
            onclick={(e) => {
              e.stopPropagation();
              onSelectEdge(edge.id);
              onSelectNodes(new Set());
            }}
          >
            <line {x1} {y1} {x2} {y2} stroke="transparent" stroke-width="12" />
            <line
              {x1}
              {y1}
              {x2}
              {y2}
              stroke={edgeSelected
                ? "var(--color-accent-hover)"
                : (edge.stroke ?? "var(--color-text-secondary)")}
              stroke-width={edgeSelected ? "2.6" : "1.8"}
              stroke-dasharray={edge.dashed ? "6 4" : undefined}
              marker-end={edge.directed && edge.arrowType !== "none"
                ? "url(#diag-arrow)"
                : undefined}
              marker-start={edge.arrowType === "both"
                ? "url(#diag-arrow)"
                : undefined}
            />
            {#if edge.label || edge.weight !== undefined}
              <text
                x={(x1 + x2) / 2}
                y={(y1 + y2) / 2 - 6}
                text-anchor="middle"
                fill="var(--color-text-primary)"
                font-size="11"
              >
                {[
                  edge.label,
                  edge.weight !== undefined ? `(${edge.weight})` : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
              </text>
            {/if}
          </g>
        {/if}
      {/each}

      {#each spec.nodes as node (node.id)}
        {@const sel = selectedNodeIds.has(node.id)}
        {@const stroke = sel
          ? "var(--color-accent-hover)"
          : (node.stroke ?? "var(--color-border-strong-raw)")}
        {@const fill =
          node.fill ??
          (sel ? "var(--color-accent-subtle)" : "var(--color-bg-surface)")}
        {@const cx = node.x + node.width / 2}
        {@const cy = node.y + node.height / 2}

        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <g
          class="node-group"
          onpointerdown={(e) => handleNodePointerDown(e, node)}
          ondblclick={(e) => {
            e.stopPropagation();
            startInlineEdit(node);
          }}
        >
          {#if node.shape === "rectangle"}
            <rect
              x={node.x}
              y={node.y}
              width={node.width}
              height={node.height}
              rx="2"
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
          {:else if node.shape === "rounded"}
            <rect
              x={node.x}
              y={node.y}
              width={node.width}
              height={node.height}
              rx="10"
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
          {:else if node.shape === "terminal"}
            <rect
              x={node.x}
              y={node.y}
              width={node.width}
              height={node.height}
              rx={Math.round(node.height / 2)}
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
          {:else if node.shape === "circle"}
            <circle
              {cx}
              {cy}
              r={Math.max(20, Math.min(node.width, node.height) / 2)}
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
          {:else if node.shape === "diamond"}
            <polygon
              points={`${cx},${node.y} ${node.x + node.width},${cy} ${cx},${node.y + node.height} ${node.x},${cy}`}
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
          {:else if node.shape === "database"}
            <rect
              x={node.x}
              y={node.y + 6}
              width={node.width}
              height={Math.max(24, node.height - 12)}
              rx="8"
              {fill}
              {stroke}
              stroke-width={sel ? "2.2" : "1.4"}
            />
            <ellipse
              {cx}
              cy={node.y + 8}
              rx={node.width / 2}
              ry="7"
              {fill}
              {stroke}
              stroke-width="1.4"
            />
          {/if}

          <text
            x={cx}
            y={cy + 4}
            text-anchor="middle"
            fill="var(--color-text-primary)"
            font-size="13"
          >
            {node.label}
          </text>
        </g>
      {/each}

      {#if marqueeStart && marqueeCurr}
        <rect
          x={Math.min(marqueeStart.x, marqueeCurr.x)}
          y={Math.min(marqueeStart.y, marqueeCurr.y)}
          width={Math.abs(marqueeCurr.x - marqueeStart.x)}
          height={Math.abs(marqueeCurr.y - marqueeStart.y)}
          fill="rgb(180 35 53 / 0.14)"
          stroke="var(--color-accent-hover)"
          stroke-dasharray="4 3"
        />
      {/if}
    </g>
  </svg>

  {#if editingNodeId}
    <form
      class="inline-rename-bar"
      onsubmit={(e) => {
        e.preventDefault();
        commitInlineEdit();
      }}
    >
      <input
        bind:this={renameInputEl}
        type="text"
        class="rename-input"
        bind:value={editingLabelDraft}
        onkeydown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            editingNodeId = null;
          }
        }}
        aria-label="Edit selected node label"
      />
      <Button type="submit" variant="primary" size="sm">Apply</Button>
      <Button variant="ghost" size="sm" onclick={() => (editingNodeId = null)}>
        Cancel
      </Button>
    </form>
  {/if}
</div>

<style>
  .canvas-shell {
    position: relative;
    display: flex;
    flex-direction: column;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--color-bg-canvas);
    overflow: hidden;
  }

  .canvas-shell.is-fullscreen {
    width: 100%;
    height: 100%;
    border: none;
    border-radius: 0;
  }

  .canvas-hud {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--border-subtle);
    background: var(--color-bg-surface);
  }

  .is-fullscreen .canvas-hud {
    position: absolute;
    left: 50%;
    bottom: var(--space-4);
    transform: translateX(-50%);
    z-index: var(--z-elevated);
    width: max-content;
    max-width: calc(100vw - 2rem);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 5px 8px;
    box-shadow: var(--shadow-md);
  }

  .hud-info {
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .hud-actions {
    display: flex;
    gap: var(--space-1);
    align-items: center;
    flex-wrap: wrap;
  }

  .diagram-svg {
    width: 100%;
    height: 26rem;
    display: block;
    user-select: none;
    touch-action: none;
    outline: none;
  }

  .is-fullscreen .diagram-svg {
    flex: 1;
    height: 100%;
    min-height: 0;
  }

  .diagram-svg.is-pan-cursor {
    cursor: grab;
  }

  .node-group {
    cursor: grab;
  }

  .edge-group {
    cursor: pointer;
  }

  .inline-rename-bar {
    display: flex;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-top: var(--border-subtle);
    background: var(--color-bg-elevated);
  }

  .is-fullscreen .inline-rename-bar {
    position: absolute;
    top: var(--space-4);
    left: 50%;
    transform: translateX(-50%);
    z-index: var(--z-overlay);
    width: min(28rem, calc(100vw - 2rem));
    border: var(--border-strong);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-md);
  }

  .rename-input {
    flex: 1;
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-xs);
  }
</style>
