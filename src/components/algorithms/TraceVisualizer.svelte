<script lang="ts">
  import type { AlgorithmStateSnapshot } from "../../lib/algorithms/types.ts";

  interface Props {
    snapshot: AlgorithmStateSnapshot;
    compact?: boolean;
  }

  let { snapshot, compact = false }: Props = $props();

  let maxAbsArrayVal = $derived.by(() => {
    const vals = snapshot.array?.values ?? [];
    let maxV = 1;
    for (const v of vals) {
      const n = typeof v === "number" ? Math.abs(v) : 1;
      if (n > maxV) maxV = n;
    }
    return maxV;
  });

  function isCellInList(
    r: number,
    c: number,
    list?: readonly (readonly [number, number])[],
  ): boolean {
    if (!list) return false;
    return list.some(([rr, cc]) => rr === r && cc === c);
  }

  function arrayRoleClass(index: number): string {
    const arr = snapshot.array;
    if (!arr) return "";
    if (arr.swapIndices.includes(index)) return "cell-swap";
    if (arr.compareIndices.includes(index)) return "cell-compare";
    if (arr.pivotIndex === index) return "cell-pivot";
    if (arr.activeIndices.includes(index)) return "cell-active";
    if (arr.sortedIndices.includes(index)) return "cell-sorted";
    if (arr.range && (index < arr.range[0] || index > arr.range[1])) {
      return "cell-dim";
    }
    return "";
  }

  function pointerLabelsForIndex(index: number): string[] {
    const pointers = snapshot.array?.pointers;
    if (!pointers) return [];
    const labels: string[] = [];
    for (const [k, v] of Object.entries(pointers)) {
      if (v === index) labels.push(k);
    }
    return labels;
  }

  function graphNodeFill(id: string): string {
    const g = snapshot.graph;
    if (!g) return "var(--color-surface)";
    if (g.currentId === id) return "var(--color-accent)";
    if (g.pathIds?.includes(id)) return "#15803d";
    if (g.frontierIds.includes(id)) return "#d97706";
    if (g.visitedIds.includes(id)) return "#2563eb";
    return "var(--color-surface)";
  }

  function graphNodeText(id: string): string {
    const g = snapshot.graph;
    if (!g) return "var(--color-text)";
    if (
      g.currentId === id ||
      g.pathIds?.includes(id) ||
      g.frontierIds.includes(id) ||
      g.visitedIds.includes(id)
    ) {
      return "#ffffff";
    }
    return "var(--color-text)";
  }

  function isPathEdge(from: string, to: string): boolean {
    const path = snapshot.graph?.pathIds;
    if (!path || path.length < 2) return false;
    for (let i = 0; i < path.length - 1; i += 1) {
      if (path[i] === from && path[i + 1] === to) return true;
    }
    return false;
  }
</script>

<div class="trace-visualizer" class:compact>
  {#if snapshot.array}
    <section class="viz-panel" aria-label="Array state visualization">
      <div class="array-bars">
        {#each snapshot.array.values as val, idx (idx)}
          {@const role = arrayRoleClass(idx)}
          {@const ptrs = pointerLabelsForIndex(idx)}
          {@const numericVal = typeof val === "number" ? val : 1}
          {@const barPct = Math.max(
            12,
            Math.round((Math.abs(numericVal) / maxAbsArrayVal) * 100),
          )}
          <div class="bar-col {role}">
            <div class="bar-wrap">
              <div class="bar-fill" style:height="{barPct}%">
                <span class="bar-val">{val}</span>
              </div>
            </div>
            <div class="bar-idx">[{idx}]</div>
            {#if ptrs.length > 0}
              <div class="bar-ptrs">{ptrs.join(",")}</div>
            {/if}
          </div>
        {:else}
          <div class="empty-msg">Empty array</div>
        {/each}
      </div>
    </section>
  {/if}

  {#if snapshot.graph}
    {@const graph = snapshot.graph}
    {@const nodeById = new Map(graph.nodes.map((n) => [n.id, n]))}
    <section class="viz-panel" aria-label="Graph state visualization">
      <svg
        class="graph-svg"
        viewBox="0 0 520 310"
        role="img"
        aria-label="Algorithm graph state"
      >
        <defs>
          <marker
            id="alg-arrow"
            viewBox="0 0 10 10"
            refX="26"
            refY="5"
            markerWidth="6"
            markerHeight="6"
            orient="auto-start-reverse"
          >
            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--color-text-muted)" />
          </marker>
          <marker
            id="alg-arrow-active"
            viewBox="0 0 10 10"
            refX="26"
            refY="5"
            markerWidth="6"
            markerHeight="6"
            orient="auto-start-reverse"
          >
            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--color-accent)" />
          </marker>
        </defs>

        {#each graph.edges as edge (edge.id)}
          {@const fromNode = nodeById.get(edge.from)}
          {@const toNode = nodeById.get(edge.to)}
          {#if fromNode && toNode}
            {@const isActive = graph.activeEdgeId === edge.id}
            {@const onPath = isPathEdge(edge.from, edge.to)}
            <line
              x1={fromNode.x}
              y1={fromNode.y}
              x2={toNode.x}
              y2={toNode.y}
              stroke={isActive
                ? "var(--color-accent)"
                : onPath
                  ? "#15803d"
                  : "var(--color-border-strong)"}
              stroke-width={isActive || onPath ? 3 : 1.6}
              marker-end={graph.directed
                ? isActive
                  ? "url(#alg-arrow-active)"
                  : "url(#alg-arrow)"
                : undefined}
            />
            {#if graph.weighted && edge.weight !== undefined}
              <text
                x={(fromNode.x + toNode.x) / 2}
                y={(fromNode.y + toNode.y) / 2 - 6}
                text-anchor="middle"
                class="edge-weight-text"
              >
                {edge.weight}
              </text>
            {/if}
          {/if}
        {/each}

        {#each graph.nodes as node (node.id)}
          {@const dist = graph.distances?.[node.id]}
          <g transform={`translate(${node.x}, ${node.y})`}>
            <circle
              r="20"
              fill={graphNodeFill(node.id)}
              stroke={graph.currentId === node.id
                ? "var(--color-text)"
                : "var(--color-border-strong)"}
              stroke-width={graph.currentId === node.id ? 2.5 : 1.5}
            />
            <text
              y="4"
              text-anchor="middle"
              fill={graphNodeText(node.id)}
              font-size="13"
              font-weight="600"
            >
              {node.label}
            </text>
            {#if dist !== undefined}
              <text y="33" text-anchor="middle" class="dist-badge">
                d={dist}
              </text>
            {/if}
          </g>
        {/each}
      </svg>

      <div class="legend-row">
        <span class="legend-chip"><i class="dot cur"></i> Current</span>
        <span class="legend-chip"><i class="dot front"></i> Frontier</span>
        <span class="legend-chip"
          ><i class="dot vis"></i> Visited / Settled</span
        >
        {#if graph.pathIds && graph.pathIds.length > 0}
          <span class="legend-chip"><i class="dot path"></i> Shortest Path</span
          >
        {/if}
      </div>
    </section>
  {/if}

  {#if snapshot.dpTable}
    {@const table = snapshot.dpTable}
    <section class="viz-panel dp-scroll" aria-label="Dynamic programming table">
      <table class="dp-table">
        <thead>
          <tr>
            <th></th>
            {#each table.colLabels as col, cIdx (cIdx)}
              <th>{col}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each table.cells as row, rIdx (rIdx)}
            <tr>
              <th>{table.rowLabels[rIdx] ?? rIdx}</th>
              {#each row as cellVal, cIdx (cIdx)}
                {@const isActive =
                  table.activeCell !== undefined &&
                  table.activeCell[0] === rIdx &&
                  table.activeCell[1] === cIdx}
                {@const isDep = isCellInList(rIdx, cIdx, table.dependencyCells)}
                {@const isPath = isCellInList(
                  rIdx,
                  cIdx,
                  table.reconstructPath,
                )}
                <td
                  class:dp-active={isActive}
                  class:dp-dep={isDep}
                  class:dp-path={isPath}
                >
                  {cellVal ?? "·"}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if !compact && ((snapshot.auxContainers && snapshot.auxContainers.length > 0) || (snapshot.callStack && snapshot.callStack.length > 0))}
    <div class="aux-grid">
      {#if snapshot.auxContainers}
        {#each snapshot.auxContainers as cont (cont.label)}
          <div class="aux-card">
            <div class="aux-title">{cont.label}</div>
            <div class="aux-items">
              {#if cont.items.length === 0}
                <span class="muted">(empty)</span>
              {:else}
                {#each cont.items as item, idx (idx)}
                  <span class="aux-pill">{item}</span>
                {/each}
              {/if}
            </div>
          </div>
        {/each}
      {/if}

      {#if snapshot.callStack && snapshot.callStack.length > 0}
        <div class="aux-card">
          <div class="aux-title">Call Stack</div>
          <div class="stack-list">
            {#each snapshot.callStack as frame (frame.id)}
              <div class="stack-frame" class:active={frame.state === "active"}>
                <span>{frame.label}({frame.args})</span>
                <span class="muted">depth {frame.depth}</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <div class="telemetry-strip">
    <div class="vars-list">
      {#each Object.entries(snapshot.variables) as [k, v] (k)}
        <span class="var-chip"><strong>{k}:</strong> {String(v)}</span>
      {/each}
    </div>
    <div class="counters-list">
      <span>cmp: <strong>{snapshot.counters.comparisons}</strong></span>
      <span>swap: <strong>{snapshot.counters.swaps}</strong></span>
      <span
        >rw: <strong
          >{snapshot.counters.reads + snapshot.counters.writes}</strong
        ></span
      >
      {#if snapshot.counters.visits > 0}
        <span>visit: <strong>{snapshot.counters.visits}</strong></span>
      {/if}
      {#if snapshot.counters.relaxations > 0}
        <span>relax: <strong>{snapshot.counters.relaxations}</strong></span>
      {/if}
      {#if snapshot.counters.cellsUpdated > 0}
        <span>cells: <strong>{snapshot.counters.cellsUpdated}</strong></span>
      {/if}
    </div>
  </div>
</div>

<style>
  .trace-visualizer {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .viz-panel {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 12px;
  }

  .array-bars {
    display: flex;
    align-items: flex-end;
    gap: 6px;
    min-height: 170px;
    padding-top: 8px;
    overflow-x: auto;
  }

  .compact .array-bars {
    min-height: 120px;
  }

  .bar-col {
    flex: 1 1 32px;
    min-width: 28px;
    max-width: 56px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .bar-wrap {
    width: 100%;
    height: 130px;
    display: flex;
    align-items: flex-end;
  }

  .compact .bar-wrap {
    height: 92px;
  }

  .bar-fill {
    width: 100%;
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border-strong);
    border-radius: 4px 4px 2px 2px;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 3px;
    transition:
      height 140ms ease,
      background-color 140ms ease;
  }

  @media (prefers-reduced-motion: reduce) {
    .bar-fill {
      transition: none;
    }
  }

  .bar-val {
    font-size: 0.76rem;
    font-weight: 600;
    color: var(--color-text);
  }

  .bar-idx {
    font-size: 0.7rem;
    color: var(--color-text-muted);
    font-family: var(--font-mono);
  }

  .bar-ptrs {
    font-size: 0.68rem;
    font-weight: 600;
    color: var(--color-accent);
    font-family: var(--font-mono);
  }

  .cell-compare .bar-fill {
    background: #fef3c7;
    border-color: #d97706;
  }

  .cell-swap .bar-fill {
    background: #fee2e2;
    border-color: #dc2626;
  }

  .cell-active .bar-fill {
    background: color-mix(
      in srgb,
      var(--color-accent) 22%,
      var(--color-surface)
    );
    border-color: var(--color-accent);
  }

  .cell-pivot .bar-fill {
    background: var(--color-accent-subtle);
    border-color: var(--color-accent);
  }

  .cell-sorted .bar-fill {
    background: #dcfce7;
    border-color: #16a34a;
  }

  .cell-dim .bar-fill {
    opacity: 0.42;
  }

  .graph-svg {
    width: 100%;
    height: auto;
    max-height: 310px;
    display: block;
  }

  .edge-weight-text {
    font-size: 11px;
    font-weight: 600;
    fill: var(--color-text);
    paint-order: stroke;
    stroke: var(--color-surface);
    stroke-width: 3px;
  }

  .dist-badge {
    font-size: 10px;
    fill: var(--color-text-muted);
    font-family: var(--font-mono);
  }

  .legend-row {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    margin-top: 8px;
    font-size: 0.75rem;
    color: var(--color-text-muted);
  }

  .legend-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    display: inline-block;
  }

  .dot.cur {
    background: var(--color-accent);
  }
  .dot.front {
    background: #d97706;
  }
  .dot.vis {
    background: #2563eb;
  }
  .dot.path {
    background: #15803d;
  }

  .dp-scroll {
    overflow-x: auto;
  }

  .dp-table {
    border-collapse: collapse;
    font-family: var(--font-mono);
    font-size: 0.78rem;
  }

  .dp-table th,
  .dp-table td {
    border: 1px solid var(--color-border);
    padding: 5px 8px;
    text-align: center;
    min-width: 36px;
  }

  .dp-table th {
    background: var(--color-surface-raised);
    color: var(--color-text-muted);
    font-weight: 600;
    text-align: left;
  }

  .dp-active {
    background: color-mix(
      in srgb,
      var(--color-accent) 26%,
      var(--color-surface)
    );
    outline: 2px solid var(--color-accent);
    font-weight: 700;
  }

  .dp-dep {
    background: #fef3c7;
  }

  .dp-path {
    background: #dcfce7;
    font-weight: 700;
  }

  .aux-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 8px;
  }

  .aux-card {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 8px 10px;
  }

  .aux-title {
    font-size: 0.74rem;
    font-weight: 600;
    color: var(--color-text-muted);
    margin-bottom: 6px;
    text-transform: uppercase;
  }

  .aux-items,
  .stack-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .stack-list {
    flex-direction: column;
  }

  .aux-pill,
  .stack-frame {
    font-family: var(--font-mono);
    font-size: 0.75rem;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border);
    display: flex;
    justify-content: space-between;
  }

  .stack-frame.active {
    border-color: var(--color-accent);
  }

  .telemetry-strip {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border);
    font-size: 0.78rem;
  }

  .vars-list,
  .counters-list {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }

  .var-chip {
    font-family: var(--font-mono);
    font-size: 0.75rem;
  }

  .muted,
  .empty-msg {
    color: var(--color-text-muted);
    font-size: 0.8rem;
  }
</style>
