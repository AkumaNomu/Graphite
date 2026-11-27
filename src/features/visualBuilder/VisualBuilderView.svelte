<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import PseudocodePanel from "../../components/algorithms/PseudocodePanel.svelte";
  import TracePlayerControls from "../../components/algorithms/TracePlayerControls.svelte";
  import TraceVisualizer from "../../components/algorithms/TraceVisualizer.svelte";
  import {
    computeStepIntervalMs,
    jumpToFirst,
    jumpToLast,
    stepBackward,
    stepForward,
    type AlgorithmExecutionTrace,
    type TraceEventKind,
  } from "../../lib/algorithms/index.ts";
  import {
    exportGeneratedSourceWithDialog,
    saveUserTemplate,
  } from "../../lib/ipc/templates.ts";
  import {
    buildStoryboardTemplateDefinition,
    buildTraceMarkdownBlock,
    compileStoryboardToTrace,
    createDefaultStoryboard,
    parseAndValidateTraceJson,
    parsePseudocodeText,
    type StoryboardDocument,
    type StoryboardMode,
    type StoryboardStepDraft,
  } from "../../lib/visualBuilder/index.ts";
  import {
    cloneStepDraft,
    commitStoryboardEdit,
    createHistoryState,
    moveStepDraft,
    redoStoryboard,
    removeStepDraft,
    undoStoryboard,
  } from "./builderCore.ts";

  let { onNavigate }: FeatureViewProps = $props();

  type AuthorMode = "storyboard" | "json";
  let authorMode = $state<AuthorMode>("storyboard");
  let history = $state(createHistoryState(createDefaultStoryboard("array")));
  let selectedStepIndex = $state(0);
  let jsonDraft = $state(
    JSON.stringify(
      compileStoryboardToTrace(createDefaultStoryboard("array")),
      null,
      2,
    ),
  );
  let importedTrace = $state<AlgorithmExecutionTrace | null>(null);
  let presetName = $state("Custom Walkthrough Preset");

  let playbackIndex = $state(0);
  let playing = $state(false);
  let speed = $state(1);
  let errorMessage = $state<string | null>(null);
  let statusMessage = $state<string | null>(null);

  let doc = $derived(history.present);
  let pseudocodeLines = $derived(parsePseudocodeText(doc.pseudocodeText));

  let compiledTrace = $derived.by<AlgorithmExecutionTrace | null>(() => {
    if (authorMode === "json" && importedTrace) {
      return importedTrace;
    }
    try {
      return compileStoryboardToTrace(doc);
    } catch {
      return null;
    }
  });

  let activeStepDraft = $derived<StoryboardStepDraft>(
    doc.steps[Math.min(selectedStepIndex, doc.steps.length - 1)] ??
      doc.steps[0]!,
  );

  let activePlaybackEvent = $derived(
    compiledTrace && compiledTrace.events.length > 0
      ? (compiledTrace.events[
          Math.min(playbackIndex, compiledTrace.events.length - 1)
        ] ?? null)
      : null,
  );

  onMount(() => {
    const handoff = workspaceIntent.consumeStudioArtifact();
    if (handoff?.kind === "trace") {
      jsonDraft = handoff.rawText;
      authorMode = "json";
      applyJsonTrace();
    }
  });

  function updateDoc(nextDoc: StoryboardDocument): void {
    errorMessage = null;
    history = commitStoryboardEdit(history, nextDoc);
    try {
      const trace = compileStoryboardToTrace(nextDoc);
      jsonDraft = JSON.stringify(trace, null, 2);
      playbackIndex = Math.min(
        playbackIndex,
        Math.max(0, trace.events.length - 1),
      );
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  function switchTemplateMode(mode: StoryboardMode): void {
    playing = false;
    const fresh = createDefaultStoryboard(mode);
    history = createHistoryState(fresh);
    selectedStepIndex = 0;
    playbackIndex = 0;
    jsonDraft = JSON.stringify(compileStoryboardToTrace(fresh), null, 2);
    importedTrace = null;
    errorMessage = null;
    statusMessage = `Loaded ${mode.toUpperCase()} starter storyboard.`;
  }

  function updateCurrentStep(patch: Partial<StoryboardStepDraft>): void {
    const idx = Math.min(selectedStepIndex, doc.steps.length - 1);
    const nextSteps = doc.steps.map((s, i) =>
      i === idx ? { ...s, ...patch } : s,
    );
    updateDoc({ ...doc, steps: nextSteps });
  }

  function addStep(): void {
    const base = activeStepDraft;
    const next = cloneStepDraft(base, `st-${Date.now()}`);
    const nextSteps = [...doc.steps, next];
    updateDoc({ ...doc, steps: nextSteps });
    selectedStepIndex = nextSteps.length - 1;
    playbackIndex = selectedStepIndex;
  }

  function duplicateStep(idx: number): void {
    const base = doc.steps[idx];
    if (!base) return;
    const copy = cloneStepDraft(base, `st-${Date.now()}`);
    const nextSteps = [
      ...doc.steps.slice(0, idx + 1),
      copy,
      ...doc.steps.slice(idx + 1),
    ];
    updateDoc({ ...doc, steps: nextSteps });
    selectedStepIndex = idx + 1;
  }

  function moveStep(idx: number, delta: -1 | 1): void {
    const nextSteps = moveStepDraft(doc.steps, idx, delta);
    updateDoc({ ...doc, steps: nextSteps });
    selectedStepIndex = Math.max(
      0,
      Math.min(nextSteps.length - 1, idx + delta),
    );
  }

  function deleteStep(idx: number): void {
    if (doc.steps.length <= 1) return;
    const nextSteps = removeStepDraft(doc.steps, idx);
    updateDoc({ ...doc, steps: nextSteps });
    selectedStepIndex = Math.min(selectedStepIndex, nextSteps.length - 1);
  }

  function applyJsonTrace(): void {
    errorMessage = null;
    statusMessage = null;
    const res = parseAndValidateTraceJson(jsonDraft);
    if (!res.ok || !res.trace) {
      errorMessage = res.errors.join(" | ");
      return;
    }
    importedTrace = res.trace;
    playbackIndex = 0;
    statusMessage = `Validated ${res.trace.events.length}-step JSON trace (${res.trace.origin}).`;
  }

  async function saveAsPreset(): Promise<void> {
    if (!compiledTrace) return;
    errorMessage = null;
    statusMessage = null;
    try {
      const def = buildStoryboardTemplateDefinition(compiledTrace, presetName);
      const saved = await saveUserTemplate({ definition: def });
      statusMessage = `Saved reusable walkthrough preset "${saved.name}".`;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async function exportTraceJson(): Promise<void> {
    if (!compiledTrace) return;
    try {
      const savedPath = await exportGeneratedSourceWithDialog(
        `${compiledTrace.algorithmId.replace(/[^a-z0-9.-]/gi, "-")}.trace.json`,
        JSON.stringify(compiledTrace, null, 2),
      );
      if (savedPath) {
        statusMessage = `Exported trace JSON to ${savedPath}`;
      }
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  function sendToDocuments(): void {
    if (!compiledTrace) return;
    const md = buildTraceMarkdownBlock(compiledTrace);
    workspaceIntent.requestNewDraftDocument(`${compiledTrace.title}.md`, md);
    onNavigate("documents");
  }

  $effect(() => {
    if (!playing || !compiledTrace) return;
    if (playbackIndex >= compiledTrace.events.length - 1) {
      playing = false;
      return;
    }
    const timer = setInterval(() => {
      if (!compiledTrace) return;
      if (playbackIndex >= compiledTrace.events.length - 1) {
        playing = false;
      } else {
        playbackIndex = stepForward(playbackIndex, compiledTrace.events.length);
      }
    }, computeStepIntervalMs(speed));
    return () => clearInterval(timer);
  });

  const EVENT_KINDS: readonly TraceEventKind[] = [
    "init",
    "compare",
    "swap",
    "read",
    "write",
    "visit",
    "enqueue",
    "dequeue",
    "relax",
    "update_cell",
    "highlight",
    "complete",
  ];
</script>

<div class="builder-root">
  <aside class="builder-sidebar" aria-label="Custom trace storyboard controls">
    <div class="header-block">
      <h2>Interactive Block Builder</h2>
      <p class="subtitle">Author custom step-by-step demonstrations cleanly</p>
    </div>

    <div class="mode-switch">
      <button
        type="button"
        class="tab-btn"
        class:selected={authorMode === "storyboard"}
        onclick={() => {
          importedTrace = null;
          authorMode = "storyboard";
        }}
      >
        Storyboard Editor
      </button>
      <button
        type="button"
        class="tab-btn"
        class:selected={authorMode === "json"}
        onclick={() => {
          if (compiledTrace) {
            jsonDraft = JSON.stringify(compiledTrace, null, 2);
          }
          authorMode = "json";
        }}
      >
        Declarative Trace JSON
      </button>
    </div>

    {#if authorMode === "storyboard"}
      <section class="card">
        <div class="card-title">Starter Structure</div>
        <div class="row-wrap">
          <Button
            size="sm"
            variant={doc.mode === "array" ? "primary" : "secondary"}
            onclick={() => switchTemplateMode("array")}
          >
            Array
          </Button>
          <Button
            size="sm"
            variant={doc.mode === "graph" ? "primary" : "secondary"}
            onclick={() => switchTemplateMode("graph")}
          >
            Graph
          </Button>
          <Button
            size="sm"
            variant={doc.mode === "dp" ? "primary" : "secondary"}
            onclick={() => switchTemplateMode("dp")}
          >
            DP Table
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={history.past.length === 0}
            onclick={() => (history = undoStoryboard(history))}
          >
            Undo
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={history.future.length === 0}
            onclick={() => (history = redoStoryboard(history))}
          >
            Redo
          </Button>
        </div>

        <label class="field">
          Walkthrough Title
          <input
            type="text"
            value={doc.title}
            oninput={(e) =>
              updateDoc({
                ...doc,
                title: (e.currentTarget as HTMLInputElement).value,
              })}
          />
        </label>

        <label class="field">
          Pseudocode Lines
          <textarea
            rows="3"
            value={doc.pseudocodeText}
            oninput={(e) =>
              updateDoc({
                ...doc,
                pseudocodeText: (e.currentTarget as HTMLTextAreaElement).value,
              })}
          ></textarea>
        </label>
      </section>

      <section class="card">
        <div class="steps-header">
          <span class="card-title">Steps ({doc.steps.length})</span>
          <Button size="sm" variant="secondary" onclick={addStep}
            >+ Add Step</Button
          >
        </div>
        <div class="steps-list">
          {#each doc.steps as step, idx (step.id)}
            <div class="step-row" class:selected={idx === selectedStepIndex}>
              <button
                type="button"
                class="step-select"
                onclick={() => {
                  selectedStepIndex = idx;
                  playbackIndex = idx;
                }}
              >
                <strong>#{idx + 1}</strong> [{step.kind}] {step.explanation}
              </button>
              <div class="step-actions">
                <button
                  type="button"
                  onclick={() => moveStep(idx, -1)}
                  disabled={idx === 0}
                  title="Move up">↑</button
                >
                <button
                  type="button"
                  onclick={() => moveStep(idx, 1)}
                  disabled={idx === doc.steps.length - 1}
                  title="Move down">↓</button
                >
                <button
                  type="button"
                  onclick={() => duplicateStep(idx)}
                  title="Duplicate">⧉</button
                >
                <button
                  type="button"
                  onclick={() => deleteStep(idx)}
                  disabled={doc.steps.length <= 1}
                  title="Delete">✕</button
                >
              </div>
            </div>
          {/each}
        </div>
      </section>

      <section class="card">
        <div class="card-title">Edit Step #{selectedStepIndex + 1}</div>
        <div class="grid-2">
          <label class="field">
            Event Kind
            <select
              value={activeStepDraft.kind}
              onchange={(e) =>
                updateCurrentStep({
                  kind: (e.currentTarget as HTMLSelectElement)
                    .value as TraceEventKind,
                })}
            >
              {#each EVENT_KINDS as kind (kind)}
                <option value={kind}>{kind}</option>
              {/each}
            </select>
          </label>
          <label class="field">
            Highlight Line
            <select
              value={activeStepDraft.lineId}
              onchange={(e) =>
                updateCurrentStep({
                  lineId: (e.currentTarget as HTMLSelectElement).value,
                })}
            >
              {#each pseudocodeLines as line (line.id)}
                <option value={line.id}
                  >{line.id}: {line.text.slice(0, 22)}</option
                >
              {/each}
            </select>
          </label>
        </div>

        <label class="field">
          Explanation
          <input
            type="text"
            value={activeStepDraft.explanation}
            oninput={(e) =>
              updateCurrentStep({
                explanation: (e.currentTarget as HTMLInputElement).value,
              })}
          />
        </label>

        <label class="field">
          Variables (key=val, ...)
          <input
            type="text"
            value={activeStepDraft.varsText}
            oninput={(e) =>
              updateCurrentStep({
                varsText: (e.currentTarget as HTMLInputElement).value,
              })}
          />
        </label>

        {#if doc.mode === "array" && activeStepDraft.array}
          {@const arr = activeStepDraft.array}
          <label class="field">
            Array Values
            <input
              type="text"
              value={arr.valuesText}
              oninput={(e) =>
                updateCurrentStep({
                  array: {
                    ...arr,
                    valuesText: (e.currentTarget as HTMLInputElement).value,
                  },
                })}
            />
          </label>
          <div class="grid-2">
            <label class="field">
              Active Indices
              <input
                type="text"
                value={arr.activeText}
                oninput={(e) =>
                  updateCurrentStep({
                    array: {
                      ...arr,
                      activeText: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
            <label class="field">
              Compare Indices
              <input
                type="text"
                value={arr.compareText}
                oninput={(e) =>
                  updateCurrentStep({
                    array: {
                      ...arr,
                      compareText: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
            <label class="field">
              Swap Indices
              <input
                type="text"
                value={arr.swapText}
                oninput={(e) =>
                  updateCurrentStep({
                    array: {
                      ...arr,
                      swapText: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
            <label class="field">
              Sorted Indices
              <input
                type="text"
                value={arr.sortedText}
                oninput={(e) =>
                  updateCurrentStep({
                    array: {
                      ...arr,
                      sortedText: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
          </div>
          <label class="field">
            Pointers (L=0, R=4)
            <input
              type="text"
              value={arr.pointersText}
              oninput={(e) =>
                updateCurrentStep({
                  array: {
                    ...arr,
                    pointersText: (e.currentTarget as HTMLInputElement).value,
                  },
                })}
            />
          </label>
        {:else if doc.mode === "graph" && activeStepDraft.graph}
          {@const gr = activeStepDraft.graph}
          <label class="field">
            Edges (A-&gt;B:weight, ...)
            <textarea
              rows="2"
              value={gr.edgesText}
              oninput={(e) =>
                updateCurrentStep({
                  graph: {
                    ...gr,
                    edgesText: (e.currentTarget as HTMLTextAreaElement).value,
                  },
                })}
            ></textarea>
          </label>
          <div class="grid-2">
            <label class="field">
              Current Vertex
              <input
                type="text"
                value={gr.currentId}
                oninput={(e) =>
                  updateCurrentStep({
                    graph: {
                      ...gr,
                      currentId: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
            <label class="field">
              Visited IDs
              <input
                type="text"
                value={gr.visitedText}
                oninput={(e) =>
                  updateCurrentStep({
                    graph: {
                      ...gr,
                      visitedText: (e.currentTarget as HTMLInputElement).value,
                    },
                  })}
              />
            </label>
          </div>
          <label class="field">
            Distances (A=0, B=3)
            <input
              type="text"
              value={gr.distancesText}
              oninput={(e) =>
                updateCurrentStep({
                  graph: {
                    ...gr,
                    distancesText: (e.currentTarget as HTMLInputElement).value,
                  },
                })}
            />
          </label>
        {:else if doc.mode === "dp" && activeStepDraft.dp}
          {@const dp = activeStepDraft.dp}
          <label class="field">
            DP Rows (one row per line, comma-separated)
            <textarea
              rows="3"
              value={dp.rowsText}
              oninput={(e) =>
                updateCurrentStep({
                  dp: {
                    ...dp,
                    rowsText: (e.currentTarget as HTMLTextAreaElement).value,
                  },
                })}
            ></textarea>
          </label>
          <div class="grid-2">
            <label class="field">
              Active Cell (row,col)
              <input
                type="text"
                value={dp.activeCellText}
                oninput={(e) =>
                  updateCurrentStep({
                    dp: {
                      ...dp,
                      activeCellText: (e.currentTarget as HTMLInputElement)
                        .value,
                    },
                  })}
              />
            </label>
            <label class="field">
              Dependencies (r,c; r,c)
              <input
                type="text"
                value={dp.dependencyCellsText}
                oninput={(e) =>
                  updateCurrentStep({
                    dp: {
                      ...dp,
                      dependencyCellsText: (e.currentTarget as HTMLInputElement)
                        .value,
                    },
                  })}
              />
            </label>
          </div>
        {/if}
      </section>
    {:else}
      <section class="card">
        <div class="card-title">Schema-Validated Trace JSON (v1)</div>
        <textarea
          rows="16"
          class="mono-area"
          bind:value={jsonDraft}
          aria-label="Trace JSON editor"
        ></textarea>
        <div class="row-wrap">
          <Button size="sm" variant="primary" onclick={applyJsonTrace}>
            Validate &amp; Preview JSON
          </Button>
        </div>
      </section>
    {/if}

    <section class="card">
      <div class="card-title">Save &amp; Embed</div>
      <label class="field">
        Preset Name
        <input type="text" bind:value={presetName} />
      </label>
      <div class="row-wrap">
        <Button
          size="sm"
          variant="secondary"
          onclick={saveAsPreset}
          disabled={!compiledTrace}
        >
          Save as Template
        </Button>
        <Button
          size="sm"
          variant="secondary"
          onclick={exportTraceJson}
          disabled={!compiledTrace}
        >
          Export JSON
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onclick={sendToDocuments}
          disabled={!compiledTrace}
        >
          Open in Documents
        </Button>
      </div>
    </section>
  </aside>

  <main class="builder-stage">
    <header class="stage-header">
      <div>
        <h1>{compiledTrace?.title ?? doc.title}</h1>
        <p class="subtitle">
          Authored step walkthrough rendered through the shared deterministic
          trace player
        </p>
      </div>
    </header>

    {#if errorMessage}
      <div class="banner error" role="alert">{errorMessage}</div>
    {/if}
    {#if statusMessage}
      <div class="banner info" role="status">{statusMessage}</div>
    {/if}

    {#if compiledTrace && activePlaybackEvent}
      <TracePlayerControls
        currentIndex={playbackIndex}
        totalSteps={compiledTrace.events.length}
        {playing}
        {speed}
        origin={compiledTrace.origin}
        currentKind={activePlaybackEvent.kind}
        truncated={compiledTrace.truncated}
        onFirst={() => {
          playing = false;
          playbackIndex = jumpToFirst();
        }}
        onPrev={() => {
          playing = false;
          playbackIndex = stepBackward(
            playbackIndex,
            compiledTrace!.events.length,
          );
        }}
        onTogglePlay={() => (playing = !playing)}
        onNext={() => {
          playing = false;
          playbackIndex = stepForward(
            playbackIndex,
            compiledTrace!.events.length,
          );
        }}
        onLast={() => {
          playing = false;
          playbackIndex = jumpToLast(compiledTrace!.events.length);
        }}
        onScrub={(idx) => {
          playing = false;
          playbackIndex = idx;
        }}
        onChangeSpeed={(sp) => (speed = sp)}
      />

      <div class="stage-split">
        <TraceVisualizer snapshot={activePlaybackEvent.snapshot} />
        <PseudocodePanel
          pseudocode={compiledTrace.pseudocode}
          activeLineId={activePlaybackEvent.lineId}
          explanation={activePlaybackEvent.explanation}
        />
      </div>
    {/if}
  </main>
</div>

<style>
  .builder-root {
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
    gap: 14px;
    height: 100%;
    min-height: 0;
  }

  .builder-sidebar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .header-block h2,
  .stage-header h1 {
    margin: 0;
  }

  .header-block h2 {
    font-size: 1.08rem;
  }

  .stage-header h1 {
    font-size: 1.25rem;
  }

  .subtitle {
    margin: 2px 0 0;
    font-size: 0.78rem;
    color: var(--color-text-muted);
  }

  .mode-switch {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .tab-btn {
    border: 1px solid var(--color-border);
    background: var(--color-surface);
    color: var(--color-text-muted);
    border-radius: var(--radius-sm);
    padding: 6px 8px;
    font-size: 0.78rem;
    cursor: pointer;
  }

  .tab-btn.selected {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-surface);
    font-weight: 600;
  }

  .card {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .card-title {
    font-size: 0.74rem;
    font-weight: 600;
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .steps-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .steps-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 170px;
    overflow-y: auto;
  }

  .step-row {
    display: flex;
    align-items: center;
    gap: 4px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-sm);
    padding: 4px;
  }

  .step-row.selected {
    border-color: var(--color-accent);
    background: color-mix(
      in srgb,
      var(--color-accent) 10%,
      var(--color-surface)
    );
  }

  .step-select {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--color-text);
    text-align: left;
    font-size: 0.75rem;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .step-actions {
    display: inline-flex;
    gap: 2px;
  }

  .step-actions button {
    border: 1px solid var(--color-border);
    background: var(--color-surface-raised);
    color: var(--color-text);
    border-radius: 3px;
    padding: 1px 5px;
    font-size: 0.7rem;
    cursor: pointer;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.76rem;
  }

  .field input,
  .field textarea,
  .field select,
  .mono-area {
    width: 100%;
    box-sizing: border-box;
    padding: 5px 7px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-border);
    background: var(--color-surface-raised);
    color: var(--color-text);
    font-size: 0.8rem;
    font-family: inherit;
  }

  .mono-area {
    font-family: var(--font-mono);
    font-size: 0.74rem;
  }

  .grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .row-wrap {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .builder-stage {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    overflow-y: auto;
  }

  .stage-split {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(250px, 0.9fr);
    gap: 12px;
    align-items: start;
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

  @media (max-width: 1020px) {
    .builder-root,
    .stage-split {
      grid-template-columns: 1fr;
    }
  }
</style>
