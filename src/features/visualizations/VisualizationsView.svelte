<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import {
    classifyError,
    type StructuredError,
  } from "../../lib/errors/appError.ts";
  import { exportDiagramFileWithDialog } from "../../lib/ipc/diagrams.ts";
  import { saveUserTemplate } from "../../lib/ipc/templates.ts";
  import MathBlock from "../../lib/renderer/MathBlock.svelte";
  import {
    computeVisualization,
    renderPlotToSvg,
    VISUALIZATION_PRESETS,
    visualizationToTemplateDefinition,
  } from "../../lib/visualizations/index.ts";
  import type { VisualizationPreset } from "../../lib/visualizations/types.ts";

  let { onNavigate: _onNavigate }: FeatureViewProps = $props();

  let selectedId = $state(VISUALIZATION_PRESETS[0]!.id);
  let paramsByPreset = $state<Record<string, Record<string, unknown>>>(
    Object.fromEntries(
      VISUALIZATION_PRESETS.map((p) => [p.id, { ...p.defaultParams }]),
    ),
  );
  let statusNotice = $state<string | null>(null);
  let error = $state<StructuredError | null>(null);
  let zoomPct = $state(100);

  const activePreset = $derived<VisualizationPreset>(
    VISUALIZATION_PRESETS.find((p) => p.id === selectedId) ??
      VISUALIZATION_PRESETS[0]!,
  );
  const activeParams = $derived(
    paramsByPreset[activePreset.id] ?? activePreset.defaultParams,
  );
  const computed = $derived(computeVisualization(activePreset, activeParams));
  const resolvedTheme = $derived<"light" | "dark">(
    typeof document !== "undefined" &&
      document.documentElement.dataset.resolvedTheme === "light"
      ? "light"
      : "dark",
  );
  const svgMarkup = $derived(renderPlotToSvg(computed, resolvedTheme));

  function updateParam(key: string, value: unknown): void {
    paramsByPreset = {
      ...paramsByPreset,
      [activePreset.id]: {
        ...activeParams,
        [key]: value,
      },
    };
  }

  function resetParams(): void {
    paramsByPreset = {
      ...paramsByPreset,
      [activePreset.id]: { ...activePreset.defaultParams },
    };
    zoomPct = 100;
  }

  onMount(() => {
    const handoff = workspaceIntent.consumeStudioArtifact();
    if (handoff?.kind === "visualization_spec") {
      try {
        const obj = JSON.parse(handoff.rawText) as {
          presetId?: string;
          params?: Record<string, unknown>;
        };
        if (
          typeof obj.presetId === "string" &&
          VISUALIZATION_PRESETS.some((p) => p.id === obj.presetId)
        ) {
          selectedId = obj.presetId;
          if (obj.params && typeof obj.params === "object") {
            const base =
              VISUALIZATION_PRESETS.find((p) => p.id === obj.presetId)
                ?.defaultParams ?? {};
            paramsByPreset = {
              ...paramsByPreset,
              [obj.presetId]: { ...base, ...obj.params },
            };
          }
          statusNotice = `Loaded agent visualization "${handoff.title}".`;
        }
      } catch {
        // Ignore malformed handoff cleanly
      }
    }
  });

  async function handleSaveTemplate(): Promise<void> {
    error = null;
    try {
      const slug = activePreset.id.replace(/[^a-z0-9._-]+/g, "-");
      const tpl = visualizationToTemplateDefinition(
        activePreset,
        activeParams,
        `usr.${slug}-${Date.now().toString(36).slice(-4)}`,
      );
      const saved = await saveUserTemplate({
        definition: tpl,
        createOnly: true,
      });
      statusNotice = `Saved visualization preset as template '${saved.name}'.`;
    } catch (err) {
      error = classifyError(err, { source: "feature:visualizations:save" });
    }
  }

  async function handleExport(
    kind: "svg" | "json" | "markdown",
  ): Promise<void> {
    error = null;
    try {
      const base = activePreset.id.replace(/\./g, "-");
      if (kind === "svg") {
        const bytes = new TextEncoder().encode(svgMarkup);
        const p = await exportDiagramFileWithDialog(
          `${base}.svg`,
          "SVG Visualization",
          ["svg"],
          bytes,
        );
        if (p) statusNotice = `Exported SVG to ${p}`;
      } else if (kind === "json") {
        const bytes = new TextEncoder().encode(
          JSON.stringify(
            {
              schemaVersion: 1,
              presetId: activePreset.id,
              parameters: activeParams,
              metrics: computed.metrics,
            },
            null,
            2,
          ),
        );
        const p = await exportDiagramFileWithDialog(
          `${base}.json`,
          "Visualization JSON",
          ["json"],
          bytes,
        );
        if (p) statusNotice = `Exported JSON to ${p}`;
      } else {
        const md = `# ${activePreset.name}\n\n$$\n${activePreset.formulaLatex}\n$$\n\n**Units:** ${activePreset.units}\n\n${computed.metrics.map((m) => `- **${m.label}:** ${m.value}`).join("\n")}\n`;
        const bytes = new TextEncoder().encode(md);
        const p = await exportDiagramFileWithDialog(
          `${base}.md`,
          "Markdown Summary",
          ["md"],
          bytes,
        );
        if (p) statusNotice = `Exported Markdown summary to ${p}`;
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:visualizations:export" });
    }
  }
</script>

<div class="viz-view">
  <header class="view-header">
    <div>
      <h2>Math &amp; Science Visualizations</h2>
      <p class="subtitle">
        Explore bounded mathematical expressions, calculus, linear algebra,
        probability, physics, and ML/data plots interactively.
      </p>
    </div>

    <div class="toolbar">
      <Button variant="ghost" size="sm" onclick={() => resetParams()}>
        Reset Params
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => void handleSaveTemplate()}
      >
        Save as Template
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => void handleExport("svg")}
      >
        Export SVG
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => void handleExport("json")}
      >
        Export JSON
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => void handleExport("markdown")}
      >
        Export Markdown
      </Button>
    </div>
  </header>

  {#if error}
    <ErrorState
      {error}
      title="Visualization error"
      primaryLabel="Dismiss"
      onPrimary={() => (error = null)}
    />
  {/if}

  {#if statusNotice}
    <div class="notice" role="status">{statusNotice}</div>
  {/if}

  <div class="viz-layout">
    <aside class="card controls-pane" aria-label="Preset and parameters">
      <label class="field">
        <span>Visualization Preset</span>
        <select class="ctrl" bind:value={selectedId}>
          {#each VISUALIZATION_PRESETS as preset (preset.id)}
            <option value={preset.id}>
              [{preset.category}] {preset.name}
            </option>
          {/each}
        </select>
      </label>

      <p class="muted-note">{activePreset.description}</p>

      {#each activePreset.controls as ctrl (ctrl.key)}
        <label class="field">
          <span>{ctrl.label}</span>
          {#if ctrl.type === "enum"}
            <select
              class="ctrl"
              value={String(activeParams[ctrl.key] ?? ctrl.defaultValue ?? "")}
              onchange={(e) =>
                updateParam(ctrl.key, (e.target as HTMLSelectElement).value)}
            >
              {#each ctrl.options ?? [] as opt (opt.value)}
                <option value={opt.value}>{opt.label}</option>
              {/each}
            </select>
          {:else if ctrl.type === "multiline"}
            <textarea
              class="ctrl area"
              rows="5"
              value={String(activeParams[ctrl.key] ?? "")}
              oninput={(e) =>
                updateParam(ctrl.key, (e.target as HTMLTextAreaElement).value)}
            ></textarea>
          {:else if ctrl.type === "number"}
            <div class="num-row">
              <input
                type="number"
                class="ctrl"
                step={ctrl.step ?? (ctrl.integer ? 1 : 0.1)}
                min={ctrl.min}
                max={ctrl.max}
                value={Number(activeParams[ctrl.key] ?? ctrl.defaultValue ?? 0)}
                oninput={(e) =>
                  updateParam(
                    ctrl.key,
                    Number((e.target as HTMLInputElement).value),
                  )}
              />
              {#if ctrl.min !== undefined && ctrl.max !== undefined && ctrl.max - ctrl.min <= 100}
                <input
                  type="range"
                  min={ctrl.min}
                  max={ctrl.max}
                  step={ctrl.step ?? (ctrl.integer ? 1 : 0.1)}
                  value={Number(
                    activeParams[ctrl.key] ?? ctrl.defaultValue ?? 0,
                  )}
                  oninput={(e) =>
                    updateParam(
                      ctrl.key,
                      Number((e.target as HTMLInputElement).value),
                    )}
                />
              {/if}
            </div>
          {:else}
            <input
              type="text"
              class="ctrl"
              value={String(activeParams[ctrl.key] ?? "")}
              oninput={(e) =>
                updateParam(ctrl.key, (e.target as HTMLInputElement).value)}
            />
          {/if}
        </label>
      {/each}

      <div class="meta-box">
        <div><strong>Units:</strong> {activePreset.units}</div>
        {#if activePreset.numericalNotice}
          <div class="warn-txt">{activePreset.numericalNotice}</div>
        {/if}
        {#each activePreset.assumptions as a, idx (idx)}
          <div class="muted-note">• {a}</div>
        {/each}
      </div>
    </aside>

    <section
      class="card stage-pane"
      aria-label="Visualization plot and formulas"
    >
      <div class="stage-top">
        <div class="metrics-bar">
          {#each computed.metrics as m (m.label)}
            <div class="metric-chip">
              <span class="metric-lbl">{m.label}</span>
              <strong>{m.value}</strong>
            </div>
          {/each}
        </div>
        <div class="toolbar">
          <Button
            variant="ghost"
            size="sm"
            onclick={() => (zoomPct = Math.max(70, zoomPct - 15))}
          >
            −
          </Button>
          <span class="muted-note">{zoomPct}%</span>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => (zoomPct = Math.min(180, zoomPct + 15))}
          >
            +
          </Button>
        </div>
      </div>

      {#if computed.warnings.length > 0}
        <div class="warn-banner" role="status">
          {#each computed.warnings as w, idx (idx)}
            <div>{w}</div>
          {/each}
        </div>
      {/if}

      {#if computed.tableData}
        <table class="truth-table">
          <thead>
            <tr>
              {#each computed.tableData.headers as h (h)}
                <th>{h}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each computed.tableData.rows as row, idx (idx)}
              <tr>
                {#each row as cell, cIdx (cIdx)}
                  <td>{cell}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="plot-scroll">
          <img
            style={`width: ${zoomPct}%; max-width: none; height: auto;`}
            src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgMarkup)}`}
            alt={computed.title}
          />
        </div>
      {/if}

      <div class="formula-box">
        <MathBlock
          spec={{
            id: `viz-formula-${activePreset.id}`,
            tex: activePreset.formulaLatex,
            displayMode: true,
          }}
        />
      </div>
    </section>
  </div>
</div>

<style>
  .viz-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .view-header,
  .stage-top,
  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  h2 {
    margin: 0;
  }

  .subtitle,
  .muted-note {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .viz-layout {
    display: grid;
    grid-template-columns: 19rem minmax(0, 1fr);
    gap: var(--space-3);
    align-items: start;
  }

  .card {
    background: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    padding: var(--space-3);
    box-shadow: var(--shadow-sm);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .num-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ctrl {
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-xs);
  }

  .area {
    font-family: var(--font-mono);
    resize: vertical;
  }

  .meta-box {
    padding-top: var(--space-2);
    border-top: var(--border-subtle);
    font-size: var(--text-xs);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .warn-txt,
  .warn-banner {
    background: var(--color-status-warning-bg);
    color: var(--color-status-warning);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    font-size: var(--text-xs);
  }

  .notice {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .metrics-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .metric-chip {
    background: var(--color-bg-canvas);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: var(--space-1) var(--space-2);
    font-size: var(--text-xs);
    display: flex;
    gap: var(--space-2);
  }

  .metric-lbl {
    color: var(--color-text-muted);
  }

  .plot-scroll {
    overflow: auto;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
  }

  .truth-table {
    border-collapse: collapse;
    font-size: var(--text-sm);
  }

  .truth-table th,
  .truth-table td {
    border: var(--border-subtle);
    padding: var(--space-2) var(--space-3);
    text-align: center;
  }

  .formula-box {
    border-top: var(--border-subtle);
    padding-top: var(--space-2);
  }

  @media (max-width: 860px) {
    .viz-layout {
      grid-template-columns: 1fr;
    }
  }
</style>
