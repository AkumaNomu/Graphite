<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import { DIAGRAM_PRESETS } from "../../lib/diagrams/presets.ts";
  import type {
    DiagramOrientation,
    DiagramShape,
  } from "../../lib/diagrams/types.ts";
  import MermaidBlock from "../../lib/renderer/MermaidBlock.svelte";
  import DiagramCanvas from "./DiagramCanvas.svelte";
  import { createDiagramsController } from "./diagrams.svelte.ts";

  let { onNavigate: _onNavigate }: FeatureViewProps = $props();
  const studio = createDiagramsController();

  let newShape = $state<DiagramShape>("rounded");
  let activeRightTab = $state<"properties" | "mermaid">("properties");
  let mermaidInputDraft = $state("");

  $effect(() => {
    mermaidInputDraft = studio.mermaidSourceDraft;
  });

  onMount(() => {
    void studio.initialize().then(() => {
      const handoff = workspaceIntent.consumeStudioArtifact();
      if (!handoff) return;
      if (handoff.kind === "mermaid") {
        studio.applyMermaidImport(handoff.rawText);
        activeRightTab = "mermaid";
      } else if (handoff.kind === "diagram_spec") {
        try {
          const parsed = JSON.parse(handoff.rawText);
          studio.loadSpec(parsed);
        } catch {
          // Ignore malformed handoff cleanly
        }
      }
    });
  });

  function currentResolvedTheme(): "light" | "dark" {
    return document.documentElement.dataset.resolvedTheme === "dark"
      ? "dark"
      : "light";
  }

  function addGuidedSequenceStep(): void {
    const prev = studio.activeSpec.guidedData?.sequenceSteps ?? [];
    studio.commitSpec({
      ...studio.activeSpec,
      guidedData: {
        ...studio.activeSpec.guidedData,
        sequenceSteps: [
          ...prev,
          {
            id: `s_${Date.now().toString(36)}`,
            sender: "ServiceA",
            receiver: "ServiceB",
            message: "Request",
            dashed: false,
          },
        ],
      },
    });
  }

  function addGuidedErRelation(): void {
    const prev = studio.activeSpec.guidedData?.erRelations ?? [];
    studio.commitSpec({
      ...studio.activeSpec,
      guidedData: {
        ...studio.activeSpec.guidedData,
        erRelations: [
          ...prev,
          {
            id: `r_${Date.now().toString(36)}`,
            leftEntity: "ENTITY_A",
            cardinality: "||--o{",
            rightEntity: "ENTITY_B",
            label: "relates",
          },
        ],
      },
    });
  }

  function addGuidedClass(): void {
    const prev = studio.activeSpec.guidedData?.classes ?? [];
    studio.commitSpec({
      ...studio.activeSpec,
      guidedData: {
        ...studio.activeSpec.guidedData,
        classes: [
          ...prev,
          {
            id: `c_${Date.now().toString(36)}`,
            name: `Class${prev.length + 1}`,
            attributes: ["+id: string"],
            methods: ["+run(): void"],
          },
        ],
      },
    });
  }
</script>

<div class="diagrams-view">
  <header class="view-header">
    <div>
      <h2>Visual Diagram Builder</h2>
      <p class="subtitle">
        Author visual node-edge diagrams and guided Mermaid specs with manual
        placement preservation and SVG/PNG/Mermaid export.
      </p>
    </div>

    <div class="toolbar-row">
      <Button
        variant="secondary"
        size="sm"
        onclick={() => studio.createBlank()}
      >
        + Blank Canvas
      </Button>
      <Button
        variant="primary"
        size="sm"
        disabled={studio.saving}
        onclick={() => void studio.saveCurrent()}
      >
        {studio.saving ? "Saving…" : "Save Diagram"}
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => void studio.saveAsReusableTemplate()}
      >
        Save as Template
      </Button>
    </div>
  </header>

  {#if studio.error}
    <ErrorState
      error={studio.error}
      title="Diagram studio error"
      primaryLabel="Dismiss"
      onPrimary={() => studio.clearError()}
    />
  {/if}

  {#if studio.warnings.length > 0}
    <div class="notice warn" role="status">
      Recovered invalid diagram file(s):
      {studio.warnings.map((w) => `${w.code} (${w.message})`).join("; ")}
    </div>
  {/if}

  {#if studio.statusNotice}
    <div class="notice" role="status">{studio.statusNotice}</div>
  {/if}

  {#if studio.loading}
    <LoadingState label="Loading saved diagrams…" />
  {:else}
    <section class="card top-controls" aria-label="Diagram presets and actions">
      <div class="toolbar-row">
        <label class="field-inline">
          <span>Preset</span>
          <select
            class="ctrl"
            aria-label="Load built-in diagram preset"
            onchange={(e) => {
              const id = (e.target as HTMLSelectElement).value;
              const found = DIAGRAM_PRESETS.find((p) => p.id === id);
              if (found) studio.loadPreset(found);
            }}
          >
            <option value="">Choose built-in preset…</option>
            {#each DIAGRAM_PRESETS as preset (preset.id)}
              <option value={preset.id}>{preset.name}</option>
            {/each}
          </select>
        </label>

        {#if studio.savedDiagrams.length > 0}
          <label class="field-inline">
            <span>Saved</span>
            <select
              class="ctrl"
              aria-label="Open saved diagram"
              onchange={(e) => {
                const id = (e.target as HTMLSelectElement).value;
                const found = studio.savedDiagrams.find((d) => d.id === id);
                if (found) studio.loadSpec(found);
              }}
            >
              {#each studio.savedDiagrams as diag (diag.id)}
                <option
                  value={diag.id}
                  selected={diag.id === studio.activeSpec.id}
                >
                  {diag.name} (rev {diag.revision})
                </option>
              {/each}
            </select>
          </label>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => void studio.removeSaved(studio.activeSpec.id)}
          >
            Delete Saved
          </Button>
        {/if}

        <input
          type="text"
          class="ctrl"
          aria-label="Diagram name"
          value={studio.activeSpec.name}
          oninput={(e) =>
            studio.commitSpec({
              ...studio.activeSpec,
              name: (e.target as HTMLInputElement).value,
            })}
        />
      </div>

      <div class="toolbar-row">
        <Button
          variant="ghost"
          size="sm"
          disabled={!studio.canUndo}
          onclick={() => studio.undo()}
        >
          Undo
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={!studio.canRedo}
          onclick={() => studio.redo()}
        >
          Redo
        </Button>

        {#if !studio.isGuided}
          <select class="ctrl" bind:value={newShape} aria-label="Node shape">
            <option value="rectangle">Rectangle</option>
            <option value="rounded">Rounded</option>
            <option value="circle">Circle</option>
            <option value="diamond">Diamond</option>
            <option value="terminal">Terminal</option>
            <option value="database">Database</option>
            <option value="text">Text</option>
          </select>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => studio.addNode(newShape)}
          >
            + Add Node
          </Button>
          <Button variant="ghost" size="sm" onclick={() => studio.addGroup()}>
            + Group
          </Button>
          <select
            class="ctrl"
            aria-label="Layout orientation"
            value={studio.activeSpec.orientation}
            onchange={(e) =>
              studio.runAutoLayout(
                (e.target as HTMLSelectElement).value as DiagramOrientation,
              )}
          >
            <option value="TD">Layout: TD</option>
            <option value="LR">Layout: LR</option>
            <option value="BT">Layout: BT</option>
            <option value="RL">Layout: RL</option>
          </select>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => studio.runAutoLayout()}
          >
            Auto Layout
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={studio.selectedNodeIds.size < 2}
            onclick={() => studio.alignSelection("left")}
          >
            Align Left
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={studio.selectedNodeIds.size < 3}
            onclick={() => studio.distributeSelection("horizontal")}
          >
            Distribute H
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={studio.selectedNodeIds.size === 0 &&
              !studio.selectedEdgeId}
            onclick={() => studio.deleteSelection()}
          >
            Delete Sel
          </Button>
          <label class="check-inline">
            <input
              type="checkbox"
              checked={studio.activeSpec.layout.snapToGrid}
              onchange={(e) =>
                studio.commitSpec({
                  ...studio.activeSpec,
                  layout: {
                    ...studio.activeSpec.layout,
                    snapToGrid: (e.target as HTMLInputElement).checked,
                  },
                })}
            />
            Snap Grid
          </label>
        {/if}

        <Button
          variant="ghost"
          size="sm"
          onclick={() =>
            void studio.exportFormat("mermaid", currentResolvedTheme())}
        >
          Export Mermaid
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() =>
            void studio.exportFormat("json", currentResolvedTheme())}
        >
          Export JSON
        </Button>
        {#if !studio.isGuided}
          <Button
            variant="ghost"
            size="sm"
            onclick={() =>
              void studio.exportFormat("svg", currentResolvedTheme())}
          >
            Export SVG
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={() =>
              void studio.exportFormat("png", currentResolvedTheme())}
          >
            Export PNG
          </Button>
        {/if}
      </div>
    </section>

    <div class="editor-grid">
      <div class="canvas-col">
        {#if studio.isGuided}
          <section class="card" aria-label="Guided diagram editor">
            <div class="toolbar-row">
              <strong>
                Guided {studio.activeSpec.family.toUpperCase()} Editor
              </strong>
              {#if studio.activeSpec.family === "sequence"}
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => addGuidedSequenceStep()}
                >
                  + Add Step
                </Button>
              {:else if studio.activeSpec.family === "er"}
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => addGuidedErRelation()}
                >
                  + Add Relation
                </Button>
              {:else}
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => addGuidedClass()}
                >
                  + Add Class
                </Button>
              {/if}
            </div>

            {#if studio.activeSpec.family === "sequence"}
              {#each studio.activeSpec.guidedData?.sequenceSteps ?? [] as step, idx (step.id)}
                <div class="guided-row">
                  <input
                    class="ctrl"
                    placeholder="Sender"
                    value={step.sender}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.sequenceSteps ?? []),
                      ];
                      list[idx] = {
                        ...step,
                        sender: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          sequenceSteps: list,
                        },
                      });
                    }}
                  />
                  <input
                    class="ctrl"
                    placeholder="Receiver"
                    value={step.receiver}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.sequenceSteps ?? []),
                      ];
                      list[idx] = {
                        ...step,
                        receiver: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          sequenceSteps: list,
                        },
                      });
                    }}
                  />
                  <input
                    class="ctrl"
                    placeholder="Message"
                    value={step.message}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.sequenceSteps ?? []),
                      ];
                      list[idx] = {
                        ...step,
                        message: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          sequenceSteps: list,
                        },
                      });
                    }}
                  />
                </div>
              {/each}
            {:else if studio.activeSpec.family === "er"}
              {#each studio.activeSpec.guidedData?.erRelations ?? [] as rel, idx (rel.id)}
                <div class="guided-row">
                  <input
                    class="ctrl"
                    value={rel.leftEntity}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.erRelations ?? []),
                      ];
                      list[idx] = {
                        ...rel,
                        leftEntity: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          erRelations: list,
                        },
                      });
                    }}
                  />
                  <select
                    class="ctrl"
                    value={rel.cardinality}
                    onchange={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.erRelations ?? []),
                      ];
                      list[idx] = {
                        ...rel,
                        cardinality: (e.target as HTMLSelectElement).value as
                          "||--o{" | "||--||" | "}o--o{" | "||--|{",
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          erRelations: list,
                        },
                      });
                    }}
                  >
                    <option value={"||--o{"}>One to Many</option>
                    <option value="||--||">One to One</option>
                    <option value={"}o--o{"}>Many to Many</option>
                    <option value={"||--|{"}>One to Many (Required)</option>
                  </select>
                  <input
                    class="ctrl"
                    value={rel.rightEntity}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.erRelations ?? []),
                      ];
                      list[idx] = {
                        ...rel,
                        rightEntity: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          erRelations: list,
                        },
                      });
                    }}
                  />
                  <input
                    class="ctrl"
                    value={rel.label}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.erRelations ?? []),
                      ];
                      list[idx] = {
                        ...rel,
                        label: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          erRelations: list,
                        },
                      });
                    }}
                  />
                </div>
              {/each}
            {:else}
              {#each studio.activeSpec.guidedData?.classes ?? [] as cls, idx (cls.id)}
                <div class="guided-card">
                  <input
                    class="ctrl"
                    value={cls.name}
                    placeholder="Class Name"
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.classes ?? []),
                      ];
                      list[idx] = {
                        ...cls,
                        name: (e.target as HTMLInputElement).value,
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          classes: list,
                        },
                      });
                    }}
                  />
                  <input
                    class="ctrl"
                    placeholder="Attributes comma-separated"
                    value={cls.attributes.join(", ")}
                    oninput={(e) => {
                      const list = [
                        ...(studio.activeSpec.guidedData?.classes ?? []),
                      ];
                      list[idx] = {
                        ...cls,
                        attributes: (e.target as HTMLInputElement).value
                          .split(",")
                          .map((s) => s.trim())
                          .filter(Boolean),
                      };
                      studio.commitSpec({
                        ...studio.activeSpec,
                        guidedData: {
                          ...studio.activeSpec.guidedData,
                          classes: list,
                        },
                      });
                    }}
                  />
                </div>
              {/each}
            {/if}

            <MermaidBlock
              spec={{
                id: `guided-preview-${studio.activeSpec.id}`,
                source: studio.mermaidSourceDraft,
              }}
            />
          </section>
        {:else}
          <DiagramCanvas
            spec={studio.activeSpec}
            selectedNodeIds={studio.selectedNodeIds}
            selectedEdgeId={studio.selectedEdgeId}
            onSelectNodes={(ids) => (studio.selectedNodeIds = ids)}
            onSelectEdge={(id) => (studio.selectedEdgeId = id)}
            onMoveNodesLive={(u) => studio.moveNodesLive(u)}
            onFinalizeDrag={(start) => studio.finalizeNodeDrag(start)}
            onRenameNode={(id, label) => studio.updateNode(id, { label })}
            onConnectNodes={(s, t) => studio.connectNodes(s, t)}
            onDeleteSelection={() => studio.deleteSelection()}
            onCopy={() => studio.copySelection()}
            onPaste={() => studio.pasteSelection()}
            onUndo={() => studio.undo()}
            onRedo={() => studio.redo()}
          />
        {/if}
      </div>

      <aside
        class="card inspector-col"
        aria-label="Properties and Mermaid source"
      >
        <div class="toolbar-row">
          <Button
            variant={activeRightTab === "properties" ? "secondary" : "ghost"}
            size="sm"
            onclick={() => (activeRightTab = "properties")}
          >
            Properties
          </Button>
          <Button
            variant={activeRightTab === "mermaid" ? "secondary" : "ghost"}
            size="sm"
            onclick={() => (activeRightTab = "mermaid")}
          >
            Mermaid &amp; Import
          </Button>
        </div>

        {#if activeRightTab === "properties"}
          {#if studio.selectedNodes.length === 1}
            {@const node = studio.selectedNodes[0]!}
            <div class="prop-stack">
              <strong>Node: {node.id}</strong>
              <label class="prop-field">
                <span>Label</span>
                <input
                  class="ctrl"
                  value={node.label}
                  oninput={(e) =>
                    studio.updateNode(node.id, {
                      label: (e.target as HTMLInputElement).value,
                    })}
                />
              </label>
              <label class="prop-field">
                <span>Shape</span>
                <select
                  class="ctrl"
                  value={node.shape}
                  onchange={(e) =>
                    studio.updateNode(node.id, {
                      shape: (e.target as HTMLSelectElement)
                        .value as DiagramShape,
                    })}
                >
                  <option value="rectangle">Rectangle</option>
                  <option value="rounded">Rounded</option>
                  <option value="circle">Circle</option>
                  <option value="diamond">Diamond</option>
                  <option value="terminal">Terminal</option>
                  <option value="database">Database</option>
                  <option value="text">Text</option>
                </select>
              </label>
              <label class="prop-field">
                <span>Fill Color (optional)</span>
                <input
                  class="ctrl"
                  placeholder="Theme default"
                  value={node.fill ?? ""}
                  oninput={(e) => {
                    const val = (e.target as HTMLInputElement).value.trim();
                    studio.updateNode(node.id, val ? { fill: val } : {});
                  }}
                />
              </label>
            </div>
          {:else if studio.selectedEdge}
            {@const edge = studio.selectedEdge}
            <div class="prop-stack">
              <strong>Edge: {edge.sourceId} → {edge.targetId}</strong>
              <label class="prop-field">
                <span>Label</span>
                <input
                  class="ctrl"
                  value={edge.label ?? ""}
                  oninput={(e) =>
                    studio.updateEdge(edge.id, {
                      label: (e.target as HTMLInputElement).value,
                    })}
                />
              </label>
              <label class="check-inline">
                <input
                  type="checkbox"
                  checked={edge.directed}
                  onchange={(e) =>
                    studio.updateEdge(edge.id, {
                      directed: (e.target as HTMLInputElement).checked,
                    })}
                />
                Directed Arrow
              </label>
              <label class="check-inline">
                <input
                  type="checkbox"
                  checked={Boolean(edge.dashed)}
                  onchange={(e) =>
                    studio.updateEdge(edge.id, {
                      dashed: (e.target as HTMLInputElement).checked,
                    })}
                />
                Dashed Line
              </label>
            </div>
          {:else}
            <p class="subtitle">
              Select a node or edge on the canvas to edit its properties.
            </p>
          {/if}
        {:else}
          <textarea
            class="source-area"
            rows="10"
            bind:value={mermaidInputDraft}
            aria-label="Mermaid source editor"
          ></textarea>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => studio.applyMermaidImport(mermaidInputDraft)}
          >
            Import Flowchart to Canvas
          </Button>
          {#if studio.mermaidImportError}
            <p class="err-msg" role="alert">{studio.mermaidImportError}</p>
          {/if}
          {#if studio.mermaidWarnings.length > 0}
            <ul class="warn-list">
              {#each studio.mermaidWarnings as w, idx (idx)}
                <li>{w}</li>
              {/each}
            </ul>
          {/if}
          {#if !studio.isGuided}
            <MermaidBlock
              spec={{
                id: `mermaid-side-${studio.activeSpec.id}`,
                source: mermaidInputDraft,
              }}
            />
          {/if}
        {/if}
      </aside>
    </div>
  {/if}
</div>

<style>
  .diagrams-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  h2 {
    margin: 0;
  }

  .subtitle {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .toolbar-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .card {
    background: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    padding: var(--space-3);
    box-shadow: var(--shadow-sm);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .notice {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .notice.warn {
    background: var(--color-status-warning-bg);
    color: var(--color-status-warning);
  }

  .editor-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 18rem;
    gap: var(--space-3);
    align-items: start;
  }

  .ctrl,
  .source-area {
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-xs);
  }

  .source-area {
    width: 100%;
    font-family: var(--font-mono);
    resize: vertical;
  }

  .field-inline,
  .check-inline {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--text-xs);
  }

  .prop-stack,
  .prop-field,
  .guided-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    font-size: var(--text-xs);
  }

  .guided-row {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
    gap: var(--space-1);
  }

  .err-msg {
    margin: 0;
    color: var(--color-status-error);
    font-size: var(--text-xs);
  }

  .warn-list {
    margin: 0;
    padding-left: var(--space-4);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  @media (max-width: 900px) {
    .editor-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
