<script lang="ts">
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import Button from "../../components/Button.svelte";
  import PseudocodePanel from "../../components/algorithms/PseudocodePanel.svelte";
  import TracePlayerControls from "../../components/algorithms/TracePlayerControls.svelte";
  import TraceVisualizer from "../../components/algorithms/TraceVisualizer.svelte";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import {
    ALGORITHM_DEFINITIONS,
    computeStepIntervalMs,
    findNextMilestoneStep,
    generateSeededArrayString,
    getAlgorithmDefinition,
    jumpToFirst,
    jumpToLast,
    runAlgorithmTrace,
    stepBackward,
    stepForward,
    type AlgorithmExecutionTrace,
    type AlgorithmFamily,
    type TraceEventKind,
  } from "../../lib/algorithms/index.ts";
  import { saveUserTemplate } from "../../lib/ipc/templates.ts";
  import {
    buildAlgorithmMarkdownSummary,
    buildAlgorithmTemplateDefinition,
    defaultParamsForAlgorithm,
    filterAlgorithms,
  } from "./algorithmsCore.ts";

  type FamilyFilter = "all" | Exclude<AlgorithmFamily, "custom">;

  let { onNavigate }: FeatureViewProps = $props();

  let familyFilter = $state<FamilyFilter>("all");
  let searchQuery = $state("");
  let selectedId = $state<string>(ALGORITHM_DEFINITIONS[0]!.id);
  let params = $state<Record<string, string | number | boolean>>(
    defaultParamsForAlgorithm(ALGORITHM_DEFINITIONS[0]!),
  );
  let seedCounter = $state(42);

  let trace = $state<AlgorithmExecutionTrace | null>(null);
  let currentIndex = $state(0);
  let playing = $state(false);
  let speed = $state(1);
  let errorMessage = $state<string | null>(null);
  let statusMessage = $state<string | null>(null);
  let presetName = $state("");

  let filteredAlgorithms = $derived(
    filterAlgorithms(familyFilter, searchQuery),
  );
  let activeDef = $derived(
    getAlgorithmDefinition(selectedId) ?? ALGORITHM_DEFINITIONS[0]!,
  );
  let activeEvent = $derived(
    trace && trace.events.length > 0
      ? (trace.events[Math.min(currentIndex, trace.events.length - 1)] ?? null)
      : null,
  );

  function executeTrace(): void {
    playing = false;
    errorMessage = null;
    statusMessage = null;
    try {
      const nextTrace = runAlgorithmTrace(activeDef.id, params);
      trace = nextTrace;
      currentIndex = 0;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  function selectAlgorithm(id: string): void {
    const def = getAlgorithmDefinition(id);
    if (!def) return;
    selectedId = def.id;
    params = defaultParamsForAlgorithm(def);
    presetName = `${def.name} Preset`;
    executeTrace();
  }

  function applyExample(
    exParams: Readonly<Record<string, string | number | boolean>>,
  ): void {
    params = { ...exParams };
    executeTrace();
  }

  function randomizeArrayInput(): void {
    seedCounter += 17;
    params = {
      ...params,
      values: generateSeededArrayString(8, seedCounter),
    };
    executeTrace();
  }

  function resetToDefault(): void {
    params = defaultParamsForAlgorithm(activeDef);
    executeTrace();
  }

  async function saveAsPreset(): Promise<void> {
    errorMessage = null;
    statusMessage = null;
    try {
      const def = buildAlgorithmTemplateDefinition(
        activeDef,
        params,
        presetName,
      );
      const saved = await saveUserTemplate({ definition: def });
      statusMessage = `Saved algorithm preset "${saved.name}" (${saved.id}).`;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  function sendStudyNoteToDocuments(): void {
    if (!trace) return;
    const md = buildAlgorithmMarkdownSummary(activeDef, trace, params);
    workspaceIntent.requestNewDraftDocument(`${activeDef.name} Trace.md`, md);
    onNavigate("documents");
  }

  // Run initial trace once on mount
  $effect(() => {
    if (trace === null) {
      presetName = `${activeDef.name} Preset`;
      executeTrace();
    }
  });

  // Playback loop
  $effect(() => {
    if (!playing || !trace) return;
    const total = trace.events.length;
    if (currentIndex >= total - 1) {
      playing = false;
      return;
    }
    const timer = setInterval(() => {
      if (!trace) return;
      if (currentIndex >= trace.events.length - 1) {
        playing = false;
      } else {
        currentIndex = stepForward(currentIndex, trace.events.length);
      }
    }, computeStepIntervalMs(speed));

    return () => clearInterval(timer);
  });

  const MILESTONES: readonly TraceEventKind[] = [
    "swap",
    "relax",
    "update_cell",
    "partition",
    "visit",
    "complete",
  ];
</script>

<div class="algo-studio">
  <aside class="studio-sidebar" aria-label="Algorithm catalog and parameters">
    <div class="panel-header">
      <h2>Algorithm Studio</h2>
      <p class="subtitle">12 deterministic step-by-step trace engines</p>
    </div>

    <div class="filter-controls">
      <input
        type="search"
        placeholder="Filter algorithms..."
        bind:value={searchQuery}
        aria-label="Filter algorithms"
      />
      <div class="family-tabs" role="tablist" aria-label="Algorithm families">
        {#each [{ id: "all", label: "All" }, { id: "sorting", label: "Sort" }, { id: "search", label: "Search" }, { id: "graph", label: "Graph" }, { id: "dynamic_programming", label: "DP" }] as tab (tab.id)}
          <button
            type="button"
            class="chip-btn"
            class:selected={familyFilter === tab.id}
            onclick={() => (familyFilter = tab.id as FamilyFilter)}
          >
            {tab.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="algo-list" role="listbox" aria-label="Algorithms">
      {#each filteredAlgorithms as item (item.id)}
        <button
          type="button"
          class="algo-item"
          class:active={item.id === activeDef.id}
          onclick={() => selectAlgorithm(item.id)}
        >
          <span class="algo-name">{item.name}</span>
          <span class="algo-fam">{item.family.replace("_", " ")}</span>
        </button>
      {/each}
    </div>

    <section class="param-card" aria-label="Algorithm inputs">
      <div class="section-title">Input & Examples</div>
      <div class="example-row">
        {#each activeDef.examples as ex (ex.id)}
          <button
            type="button"
            class="mini-btn"
            onclick={() => applyExample(ex.params)}
          >
            {ex.label}
          </button>
        {/each}
        {#if activeDef.inputKind === "array" || activeDef.inputKind === "array_target"}
          <button type="button" class="mini-btn" onclick={randomizeArrayInput}>
            Seeded Random
          </button>
        {/if}
      </div>

      {#each activeDef.inputs as field (field.key)}
        <div class="field-row">
          <label for={`alg-in-${field.key}`}>{field.label}</label>
          {#if field.type === "multiline"}
            <textarea
              id={`alg-in-${field.key}`}
              rows="3"
              value={String(params[field.key] ?? "")}
              oninput={(e) =>
                (params = {
                  ...params,
                  [field.key]: (e.currentTarget as HTMLTextAreaElement).value,
                })}
            ></textarea>
          {:else if field.type === "number"}
            <input
              id={`alg-in-${field.key}`}
              type="number"
              min={field.min}
              max={field.max}
              value={Number(params[field.key] ?? 0)}
              oninput={(e) =>
                (params = {
                  ...params,
                  [field.key]: Number(
                    (e.currentTarget as HTMLInputElement).value,
                  ),
                })}
            />
          {:else if field.type === "boolean"}
            <label class="bool-check">
              <input
                id={`alg-in-${field.key}`}
                type="checkbox"
                checked={Boolean(params[field.key])}
                onchange={(e) =>
                  (params = {
                    ...params,
                    [field.key]: (e.currentTarget as HTMLInputElement).checked,
                  })}
              />
              <span>Enabled</span>
            </label>
          {:else}
            <input
              id={`alg-in-${field.key}`}
              type="text"
              value={String(params[field.key] ?? "")}
              oninput={(e) =>
                (params = {
                  ...params,
                  [field.key]: (e.currentTarget as HTMLInputElement).value,
                })}
            />
          {/if}
        </div>
      {/each}

      <div class="btn-row">
        <Button variant="primary" size="sm" onclick={executeTrace}
          >Run Trace</Button
        >
        <Button variant="secondary" size="sm" onclick={resetToDefault}
          >Reset</Button
        >
      </div>

      <hr class="sep" />

      <div class="field-row">
        <label for="alg-preset-name">Save as Preset</label>
        <input
          id="alg-preset-name"
          type="text"
          bind:value={presetName}
          placeholder="Preset title"
        />
      </div>
      <div class="btn-row">
        <Button variant="secondary" size="sm" onclick={saveAsPreset}>
          Save Preset
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={sendStudyNoteToDocuments}
          disabled={!trace}
        >
          To Markdown
        </Button>
      </div>
    </section>
  </aside>

  <main class="studio-stage">
    <header class="stage-header">
      <div>
        <h1>{activeDef.name}</h1>
        <p class="stage-desc">{activeDef.summary}</p>
      </div>
      {#if trace}
        <div class="outcome-pill">{trace.finalSummary}</div>
      {/if}
    </header>

    {#if errorMessage}
      <div class="banner error" role="alert">{errorMessage}</div>
    {/if}
    {#if statusMessage}
      <div class="banner info" role="status">{statusMessage}</div>
    {/if}

    {#if trace && activeEvent}
      <TracePlayerControls
        {currentIndex}
        totalSteps={trace.events.length}
        {playing}
        {speed}
        origin={trace.origin}
        currentKind={activeEvent.kind}
        truncated={trace.truncated}
        onFirst={() => {
          playing = false;
          currentIndex = jumpToFirst();
        }}
        onPrev={() => {
          playing = false;
          currentIndex = stepBackward(currentIndex, trace!.events.length);
        }}
        onTogglePlay={() => (playing = !playing)}
        onNext={() => {
          playing = false;
          currentIndex = stepForward(currentIndex, trace!.events.length);
        }}
        onLast={() => {
          playing = false;
          currentIndex = jumpToLast(trace!.events.length);
        }}
        onScrub={(idx) => {
          playing = false;
          currentIndex = idx;
        }}
        onChangeSpeed={(sp) => (speed = sp)}
        onNextMilestone={() => {
          playing = false;
          currentIndex = findNextMilestoneStep(
            trace!.events,
            currentIndex,
            MILESTONES,
          );
        }}
      />

      <div class="stage-split">
        <div class="viz-col">
          <TraceVisualizer snapshot={activeEvent.snapshot} />
        </div>

        <div class="code-col">
          <PseudocodePanel
            pseudocode={trace.pseudocode}
            activeLineId={activeEvent.lineId}
            explanation={activeEvent.explanation}
            invariants={activeEvent.invariants ?? activeDef.invariants}
            complexity={activeDef.complexity}
            prerequisites={activeDef.prerequisites}
          />
        </div>
      </div>
    {/if}
  </main>
</div>

<style>
  .algo-studio {
    display: grid;
    grid-template-columns: 310px minmax(0, 1fr);
    gap: 14px;
    height: 100%;
    min-height: 0;
  }

  .studio-sidebar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .panel-header h2 {
    margin: 0;
    font-size: 1.08rem;
  }

  .subtitle {
    margin: 2px 0 0;
    font-size: 0.78rem;
    color: var(--color-text-muted);
  }

  .filter-controls {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .filter-controls input,
  .field-row input[type="text"],
  .field-row input[type="number"],
  .field-row textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-border);
    background: var(--color-surface);
    color: var(--color-text);
    font-size: 0.82rem;
    font-family: inherit;
  }

  .family-tabs,
  .example-row,
  .btn-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip-btn,
  .mini-btn {
    border: 1px solid var(--color-border);
    background: var(--color-surface);
    color: var(--color-text-muted);
    border-radius: var(--radius-sm);
    padding: 3px 8px;
    font-size: 0.74rem;
    cursor: pointer;
  }

  .chip-btn.selected {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-surface);
    font-weight: 600;
  }

  .algo-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 220px;
    overflow-y: auto;
  }

  .algo-item {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-border);
    background: var(--color-surface);
    color: var(--color-text);
    cursor: pointer;
    text-align: left;
    font-size: 0.82rem;
  }

  .algo-item.active {
    border-color: var(--color-accent);
    background: color-mix(
      in srgb,
      var(--color-accent) 12%,
      var(--color-surface)
    );
    font-weight: 600;
  }

  .algo-fam {
    font-size: 0.7rem;
    color: var(--color-text-muted);
    text-transform: capitalize;
  }

  .param-card {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .section-title {
    font-size: 0.74rem;
    font-weight: 600;
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .field-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.78rem;
  }

  .bool-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .sep {
    border: none;
    border-top: 1px solid var(--color-border);
    margin: 2px 0;
  }

  .studio-stage {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    overflow-y: auto;
  }

  .stage-header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
  }

  .stage-header h1 {
    margin: 0;
    font-size: 1.25rem;
  }

  .stage-desc {
    margin: 2px 0 0;
    font-size: 0.84rem;
    color: var(--color-text-muted);
  }

  .outcome-pill {
    font-family: var(--font-mono);
    font-size: 0.78rem;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border);
  }

  .banner {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    font-size: 0.82rem;
  }

  .banner.error {
    background: #fee2e2;
    color: #991b1b;
    border: 1px solid #fca5a5;
  }

  .banner.info {
    background: #dcfce7;
    color: #166534;
    border: 1px solid #86efac;
  }

  .stage-split {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(260px, 0.9fr);
    gap: 12px;
    align-items: start;
  }

  @media (max-width: 1020px) {
    .algo-studio {
      grid-template-columns: 1fr;
    }

    .stage-split {
      grid-template-columns: 1fr;
    }
  }
</style>
