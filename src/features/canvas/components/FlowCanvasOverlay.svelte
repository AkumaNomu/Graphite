<script lang="ts">
  import type { BlueprintResource } from "../../../lib/ipc/vault.ts";
  import { projectSelectedFlow } from "../../../lib/atlas-vault/behaviorCore.ts";

  interface Props {
    flowResource: BlueprintResource;
    resources: readonly BlueprintResource[];
    onNavigate: (identity: string) => void;
    onClose: () => void;
  }

  let { flowResource, resources, onNavigate, onClose }: Props = $props();

  const graph = $derived(projectSelectedFlow(flowResource));
  let selectedStepId = $state("");

  const activeStep = $derived(
    graph.nodes.find((n) => n.id === selectedStepId)?.step ??
      graph.nodes.find((n) => n.isEntry)?.step ??
      graph.nodes[0]?.step ??
      null,
  );
  const resourceNames = $derived(
    new Map(resources.map((r) => [r.identity, r.name])),
  );
</script>

<section
  class="flow-canvas-overlay"
  aria-label={`Flow graph: ${graph.flowName}`}
>
  <header class="flow-canvas-header">
    <div>
      <span class="spec-label">SELECTED FLOW</span>
      <h3>{graph.flowName}</h3>
    </div>
    <button type="button" class="quiet-button" onclick={onClose}>
      Back to board
    </button>
  </header>

  <div class="flow-canvas-scroll">
    <svg
      class="flow-canvas-svg"
      width={graph.width}
      height={graph.height}
      viewBox={`0 0 ${graph.width} ${graph.height}`}
    >
      <defs>
        <marker
          id="flow-step-arrow"
          markerWidth="8"
          markerHeight="8"
          refX="7"
          refY="4"
          orient="auto"
        >
          <path d="M 0 0 L 8 4 L 0 8 z" fill="currentColor" />
        </marker>
      </defs>

      {#each graph.edges as edge (edge.id)}
        <path
          class="flow-edge"
          class:loop={edge.isLoop}
          class:conditional={Boolean(edge.condition)}
          d={edge.path}
          marker-end="url(#flow-step-arrow)"
        />
        {#if edge.label || edge.condition}
          <text
            class="flow-edge-label"
            x={edge.labelX}
            y={edge.labelY}
            text-anchor="middle"
          >
            {[edge.label, edge.condition ? `[${edge.condition}]` : ""]
              .filter(Boolean)
              .join(" ")}
          </text>
        {/if}
      {/each}

      {#each graph.nodes as node (node.id)}
        <g
          class="flow-step-node"
          class:selected={activeStep?.id === node.id}
          class:entry={node.isEntry}
          class:outcome-success={node.step.outcome === "success"}
          class:outcome-failure={node.step.outcome === "failure"}
          class:outcome-cancelled={node.step.outcome === "cancelled"}
          transform={`translate(${node.x}, ${node.y})`}
          role="button"
          tabindex="0"
          aria-label={`Flow step ${node.step.label}`}
          onclick={() => (selectedStepId = node.id)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              selectedStepId = node.id;
            }
          }}
        >
          <rect width={node.width} height={node.height} rx="8" />
          <text class="flow-step-title" x="12" y="24">
            {node.step.label.slice(0, 26)}
          </text>
          <text class="flow-step-meta" x="12" y="44">
            {node.isEntry ? "ENTRY · " : ""}{node.step.id}
          </text>
          {#if node.step.outcome}
            <text class="flow-step-outcome" x="12" y="66">
              OUTCOME: {node.step.outcome.toUpperCase()}
            </text>
          {:else if node.step.page || node.step.endpoint}
            <text class="flow-step-meta" x="12" y="66">
              {node.step.endpoint
                ? `endpoint:${node.step.endpoint.id}`
                : `page:${node.step.page?.id ?? ""}`}
            </text>
          {/if}
        </g>
      {/each}
    </svg>
  </div>

  {#if activeStep}
    <footer class="flow-step-detail">
      <div>
        <strong>{activeStep.label}</strong>
        <code>{activeStep.id}</code>
        {#if activeStep.outcome}
          <span class="spec-badge">{activeStep.outcome}</span>
        {/if}
      </div>
      <div class="flow-step-refs">
        {#if activeStep.page}
          <button
            type="button"
            class="link-button"
            onclick={() =>
              onNavigate(`${activeStep.page!.kind}:${activeStep.page!.id}`)}
          >
            Page: {resourceNames.get(
              `${activeStep.page.kind}:${activeStep.page.id}`,
            ) ?? activeStep.page.id}
          </button>
        {/if}
        {#if activeStep.rowId}
          <span class="spec-badge">Control: {activeStep.rowId}</span>
        {/if}
        {#if activeStep.endpoint}
          <button
            type="button"
            class="link-button"
            onclick={() =>
              onNavigate(
                `${activeStep.endpoint!.kind}:${activeStep.endpoint!.id}`,
              )}
          >
            Endpoint: {resourceNames.get(
              `${activeStep.endpoint.kind}:${activeStep.endpoint.id}`,
            ) ?? activeStep.endpoint.id}
          </button>
        {/if}
        {#each activeStep.data ?? [] as dRef (`${dRef.kind}:${dRef.id}`)}
          <button
            type="button"
            class="link-button"
            onclick={() => onNavigate(`${dRef.kind}:${dRef.id}`)}
          >
            {dRef.role ?? "reads"}: {resourceNames.get(
              `${dRef.kind}:${dRef.id}`,
            ) ?? dRef.id}
          </button>
        {/each}
      </div>
    </footer>
  {/if}
</section>

<style>
  .flow-canvas-overlay {
    position: absolute;
    inset: 16px;
    z-index: 12;
    background: var(--bg-surface, #0d0d0d);
    border: 1px solid var(--border-subtle, #262626);
    border-radius: 10px;
    display: grid;
    grid-template-rows: auto 1fr auto;
    overflow: hidden;
  }
  .flow-canvas-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border-subtle, #262626);
  }
  .flow-canvas-header h3 {
    margin: 2px 0 0;
    font-size: 14px;
  }
  .flow-canvas-scroll {
    overflow: auto;
    background: #000000;
  }
  .flow-edge {
    fill: none;
    stroke: #737373;
    stroke-width: 1.5;
    color: #737373;
  }
  .flow-edge.conditional {
    stroke-dasharray: 5 4;
  }
  .flow-edge.loop {
    stroke: #e04455;
    color: #e04455;
  }
  .flow-edge-label {
    fill: #a1a1a1;
    font-size: 11px;
  }
  .flow-step-node {
    cursor: pointer;
  }
  .flow-step-node rect {
    fill: #151515;
    stroke: #383838;
    stroke-width: 1.25;
  }
  .flow-step-node.entry rect {
    stroke: #f2f2f2;
  }
  .flow-step-node.selected rect {
    stroke: #e04455;
    stroke-width: 2;
  }
  .flow-step-node.outcome-success rect {
    stroke: #2f855a;
  }
  .flow-step-node.outcome-failure rect {
    stroke: #b42335;
  }
  .flow-step-node.outcome-cancelled rect {
    stroke: #975a16;
  }
  .flow-step-title {
    fill: #f2f2f2;
    font-size: 13px;
    font-weight: 600;
  }
  .flow-step-meta {
    fill: #a1a1a1;
    font-size: 11px;
  }
  .flow-step-outcome {
    fill: #e04455;
    font-size: 10px;
    font-weight: 600;
  }
  .flow-step-detail {
    padding: 10px 14px;
    border-top: 1px solid var(--border-subtle, #262626);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
  }
  .flow-step-refs {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
</style>
