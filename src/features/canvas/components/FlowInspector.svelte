<script lang="ts">
  import type { BlueprintResource } from "../../../lib/ipc/vault.ts";
  import {
    flowSpec,
    listCompositionRowSummaries,
    uniqueLocalId,
    type FlowOutcomeKind,
  } from "../../../lib/atlas-vault/behaviorCore.ts";
  import ResourcePicker from "./ResourcePicker.svelte";

  interface Props {
    selected: BlueprintResource;
    resources: readonly BlueprintResource[];
    onPatch: (patch: Record<string, unknown>) => Promise<void>;
    onNavigate: (identity: string) => void;
  }

  let { selected, resources, onPatch, onNavigate }: Props = $props();

  const flow = $derived(flowSpec(selected.value));
  const pages = $derived(resources.filter((r) => r.kind === "page"));
  const endpoints = $derived(resources.filter((r) => r.kind === "endpoint"));
  const dataResources = $derived(
    resources.filter((r) => r.kind === "data" || r.kind === "model"),
  );
  const resourceNames = $derived(
    new Map(resources.map((r) => [r.identity, r.name])),
  );

  let newStepLabel = $state("");
  let newStepPage = $state("");
  let newStepOutcome = $state<"" | FlowOutcomeKind>("");
  let newTrFrom = $state("");
  let newTrTo = $state("");
  let newTrLabel = $state("");
  let newTrCondition = $state("");
  let pendingDeleteStepId = $state<string | null>(null);

  function rawSteps(): Record<string, unknown>[] {
    return Array.isArray(selected.value.steps)
      ? selected.value.steps.map((s) =>
          s && typeof s === "object" && !Array.isArray(s)
            ? { ...(s as Record<string, unknown>) }
            : {},
        )
      : [];
  }

  function rawTransitions(): Record<string, unknown>[] {
    return Array.isArray(selected.value.transitions)
      ? selected.value.transitions.map((t) =>
          t && typeof t === "object" && !Array.isArray(t)
            ? { ...(t as Record<string, unknown>) }
            : {},
        )
      : [];
  }

  function rowsForPageId(pageId: string | undefined) {
    if (!pageId) return [];
    const page = pages.find((p) => p.id === pageId);
    if (!page) return [];
    return listCompositionRowSummaries(page.value.children, resourceNames);
  }

  async function setEntryStep(stepId: string) {
    await onPatch({ entryStepId: stepId || undefined });
  }

  async function addStep() {
    const label = newStepLabel.trim();
    if (!label) return;
    const ids = new Set(flow.steps.map((s) => s.id));
    const id = uniqueLocalId(label, ids, "step");
    const entry: Record<string, unknown> = { id, label };
    if (newStepPage) {
      const page = pages.find((item) => item.identity === newStepPage);
      if (page) entry.page = { kind: page.kind, id: page.id };
    }
    if (newStepOutcome) entry.outcome = newStepOutcome;
    const patch: Record<string, unknown> = { steps: [...rawSteps(), entry] };
    if (!flow.entryStepId) patch.entryStepId = id;
    await onPatch(patch);
    newStepLabel = "";
    newStepPage = "";
    newStepOutcome = "";
  }

  async function updateStep(index: number, patch: Record<string, unknown>) {
    const steps = rawSteps();
    const cur = steps[index];
    if (!cur) return;
    const next = { ...cur, ...patch };
    for (const key of Object.keys(patch)) {
      if (patch[key] === undefined || patch[key] === "") delete next[key];
    }
    steps[index] = next;
    await onPatch({ steps });
  }

  function stepUseCount(stepId: string): number {
    let count = flow.entryStepId === stepId ? 1 : 0;
    for (const tr of flow.transitions) {
      if (tr.from === stepId || tr.to === stepId) count += 1;
    }
    return count;
  }

  async function removeStep(stepId: string, repairLinks: boolean) {
    const steps = rawSteps().filter((s) => s.id !== stepId);
    const patch: Record<string, unknown> = { steps };
    if (repairLinks) {
      if (flow.entryStepId === stepId) {
        patch.entryStepId = typeof steps[0]?.id === "string" ? steps[0].id : "";
      }
      patch.transitions = rawTransitions().filter(
        (t) =>
          t.from !== stepId &&
          t.to !== stepId &&
          t.source !== stepId &&
          t.target !== stepId,
      );
    }
    pendingDeleteStepId = null;
    await onPatch(patch);
  }

  async function addTransition() {
    if (!newTrFrom || !newTrTo) return;
    const entry: Record<string, unknown> = { from: newTrFrom, to: newTrTo };
    if (newTrLabel.trim()) entry.label = newTrLabel.trim();
    if (newTrCondition.trim()) entry.condition = newTrCondition.trim();
    await onPatch({ transitions: [...rawTransitions(), entry] });
    newTrFrom = "";
    newTrTo = "";
    newTrLabel = "";
    newTrCondition = "";
  }

  async function updateTransition(
    index: number,
    patch: Record<string, unknown>,
  ) {
    const transitions = rawTransitions();
    const cur = transitions[index];
    if (!cur) return;
    const next = { ...cur, ...patch };
    for (const key of Object.keys(patch)) {
      if (patch[key] === undefined || patch[key] === "") delete next[key];
    }
    transitions[index] = next;
    await onPatch({ transitions });
  }

  async function removeTransition(index: number) {
    const transitions = rawTransitions().filter((_, i) => i !== index);
    await onPatch({ transitions });
  }

  async function addStepData(
    stepIndex: number,
    targetIdentity: string,
    role: "reads" | "writes",
  ) {
    if (!targetIdentity) return;
    const [kind, ...rest] = targetIdentity.split(":");
    const id = rest.join(":");
    if (!kind || !id) return;
    const steps = rawSteps();
    const cur = steps[stepIndex];
    if (!cur) return;
    const existing = Array.isArray(cur.data) ? [...cur.data] : [];
    await updateStep(stepIndex, { data: [...existing, { kind, id, role }] });
  }
</script>

<details class="page-spec-section" open>
  <summary>
    <span>Flow structure</span>
    <span class="count">{flow.steps.length} steps</span>
  </summary>

  <label class="mini-field">
    <span>Entry step</span>
    <select
      value={flow.entryStepId ?? ""}
      aria-label="Flow entry step"
      onchange={(e) => void setEntryStep(e.currentTarget.value)}
    >
      <option value="">Choose entry step…</option>
      {#if flow.entryStepId && !flow.steps.some((s) => s.id === flow.entryStepId)}
        <option value={flow.entryStepId}>Missing · {flow.entryStepId}</option>
      {/if}
      {#each flow.steps as step (step.id)}
        <option value={step.id}>{step.label} ({step.id})</option>
      {/each}
    </select>
  </label>

  <span class="spec-label">Steps</span>
  {#if flow.steps.length > 0}
    <ul class="page-spec-list">
      {#each flow.steps as step, idx (step.id)}
        {@const stepPageRows = rowsForPageId(step.page?.id)}
        <li class="structured-item-col">
          <div class="structured-row-head">
            <strong>{step.label}</strong>
            <div class="step-badges">
              <code>{step.id}</code>
              {#if step.outcome}
                <span class={`spec-badge outcome-${step.outcome}`}
                  >{step.outcome}</span
                >
              {/if}
              <button
                type="button"
                class="quiet-button"
                aria-label={`Remove step ${step.label}`}
                onclick={() => {
                  if (stepUseCount(step.id) > 0) {
                    pendingDeleteStepId = step.id;
                  } else {
                    void removeStep(step.id, false);
                  }
                }}>×</button
              >
            </div>
          </div>

          {#if pendingDeleteStepId === step.id}
            <div class="repair-banner" role="alert">
              <p>
                Step <code>{step.id}</code> is referenced {stepUseCount(
                  step.id,
                )} time(s). Remove and clean up links?
              </p>
              <button
                type="button"
                class="quiet-button"
                onclick={() => void removeStep(step.id, true)}
                >Remove &amp; repair links</button
              >
              <button
                type="button"
                class="quiet-button"
                onclick={() => (pendingDeleteStepId = null)}>Cancel</button
              >
            </div>
          {/if}

          <div class="step-fields-grid">
            <label class="mini-field">
              <span>Label</span>
              <input
                value={step.label}
                aria-label={`Label for step ${step.id}`}
                onchange={(e) =>
                  void updateStep(idx, {
                    label: e.currentTarget.value.trim() || step.id,
                  })}
              />
            </label>
            <label class="mini-field">
              <span>Page</span>
              <ResourcePicker
                id={`flow-step-page-${idx}`}
                label={`Page for step ${step.id}`}
                options={pages}
                value={step.page ? `${step.page.kind}:${step.page.id}` : ""}
                placeholder="No page linked"
                allowClear
                onChange={(identity) => {
                  if (!identity)
                    void updateStep(idx, { page: undefined, rowId: undefined });
                  else {
                    const page = pages.find(
                      (item) => item.identity === identity,
                    );
                    if (page)
                      void updateStep(idx, {
                        page: { kind: page.kind, id: page.id },
                      });
                  }
                }}
              />
            </label>
            {#if step.page}
              <label class="mini-field">
                <span>Control</span>
                <select
                  value={step.rowId ?? ""}
                  aria-label={`Composition row for step ${step.id}`}
                  onchange={(e) =>
                    void updateStep(idx, {
                      rowId: e.currentTarget.value || undefined,
                    })}
                >
                  <option value="">(none)</option>
                  {#if step.rowId && !stepPageRows.some((r) => r.id === step.rowId)}
                    <option value={step.rowId}>Missing · {step.rowId}</option>
                  {/if}
                  {#each stepPageRows as row (row.id)}
                    <option value={row.id}>{row.label} ({row.id})</option>
                  {/each}
                </select>
              </label>
            {/if}
            <label class="mini-field">
              <span>Endpoint</span>
              <select
                value={step.endpoint
                  ? `${step.endpoint.kind}:${step.endpoint.id}`
                  : ""}
                aria-label={`Endpoint for step ${step.id}`}
                onchange={(e) => {
                  const val = e.currentTarget.value;
                  if (!val) void updateStep(idx, { endpoint: undefined });
                  else {
                    const [kind, ...rest] = val.split(":");
                    void updateStep(idx, {
                      endpoint: { kind, id: rest.join(":") },
                    });
                  }
                }}
              >
                <option value="">(none)</option>
                {#each endpoints as ep (ep.identity)}
                  <option value={ep.identity}>{ep.name}</option>
                {/each}
              </select>
            </label>
            <label class="mini-field">
              <span>Outcome</span>
              <select
                value={step.outcome ?? ""}
                aria-label={`Outcome for step ${step.id}`}
                onchange={(e) =>
                  void updateStep(idx, {
                    outcome: e.currentTarget.value || undefined,
                  })}
              >
                <option value="">Intermediate step</option>
                <option value="success">success</option>
                <option value="failure">failure</option>
                <option value="cancelled">cancelled</option>
              </select>
            </label>
          </div>

          <div class="step-links-row">
            {#if step.page}
              <button
                type="button"
                class="link-button"
                onclick={() =>
                  onNavigate(`${step.page!.kind}:${step.page!.id}`)}
                >Open page</button
              >
            {/if}
            {#if step.endpoint}
              <button
                type="button"
                class="link-button"
                onclick={() =>
                  onNavigate(`${step.endpoint!.kind}:${step.endpoint!.id}`)}
                >Open endpoint</button
              >
            {/if}
            {#if dataResources.length > 0}
              <select
                aria-label={`Add data dependency to ${step.id}`}
                value=""
                onchange={(e) => {
                  const val = e.currentTarget.value;
                  if (val) {
                    const [role, identity] = val.split("|");
                    if (identity && (role === "reads" || role === "writes")) {
                      void addStepData(idx, identity, role);
                    }
                    e.currentTarget.value = "";
                  }
                }}
              >
                <option value="">+ Data ref…</option>
                {#each dataResources as d (d.identity)}
                  <option value={`reads|${d.identity}`}>reads {d.name}</option>
                  <option value={`writes|${d.identity}`}>writes {d.name}</option
                  >
                {/each}
              </select>
            {/if}
          </div>
          {#if step.data?.length}
            <div class="step-data-pills">
              {#each step.data as dRef, dIdx (`${dRef.kind}:${dRef.id}:${dIdx}`)}
                <button
                  type="button"
                  class="link-button"
                  onclick={() => onNavigate(`${dRef.kind}:${dRef.id}`)}
                >
                  {dRef.role ?? "reads"}
                  {resourceNames.get(`${dRef.kind}:${dRef.id}`) ?? dRef.id}
                </button>
              {/each}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted">No steps yet.</p>
  {/if}

  <form
    class="inline-mini-form"
    onsubmit={(e) => {
      e.preventDefault();
      void addStep();
    }}
  >
    <input
      bind:value={newStepLabel}
      placeholder="Step label"
      aria-label="New flow step label"
    />
    <ResourcePicker
      id="flow-step-page-new"
      label="New flow step page"
      options={pages}
      value={newStepPage}
      placeholder="Page (optional)"
      allowClear
      onChange={(identity) => (newStepPage = identity)}
    />
    <select bind:value={newStepOutcome} aria-label="New flow step outcome">
      <option value="">Intermediate</option>
      <option value="success">success</option>
      <option value="failure">failure</option>
      <option value="cancelled">cancelled</option>
    </select>
    <button type="submit" class="quiet-button" disabled={!newStepLabel.trim()}>
      Add step
    </button>
  </form>

  <span class="spec-label">Transitions</span>
  {#if flow.transitions.length > 0}
    <ul class="page-spec-list">
      {#each flow.transitions as tr, idx (`tr-${tr.from}-${tr.to}-${idx}`)}
        {@const missingFrom = !flow.steps.some((s) => s.id === tr.from)}
        {@const missingTo = !flow.steps.some((s) => s.id === tr.to)}
        <li class="structured-item-col">
          <div class="structured-row-head">
            <span>
              <code>{tr.from}</code> → <code>{tr.to}</code>
              {#if missingFrom || missingTo}
                <span class="spec-badge">Missing step</span>
              {/if}
            </span>
            <button
              type="button"
              class="quiet-button"
              aria-label={`Remove transition ${tr.from} to ${tr.to}`}
              onclick={() => void removeTransition(idx)}>×</button
            >
          </div>
          <div class="inline-mini-form">
            <select
              value={tr.from}
              aria-label={`Transition ${idx + 1} source`}
              onchange={(e) =>
                void updateTransition(idx, { from: e.currentTarget.value })}
            >
              {#if missingFrom}
                <option value={tr.from}>Missing · {tr.from}</option>
              {/if}
              {#each flow.steps as s (s.id)}
                <option value={s.id}>{s.label} ({s.id})</option>
              {/each}
            </select>
            <select
              value={tr.to}
              aria-label={`Transition ${idx + 1} destination`}
              onchange={(e) =>
                void updateTransition(idx, { to: e.currentTarget.value })}
            >
              {#if missingTo}
                <option value={tr.to}>Missing · {tr.to}</option>
              {/if}
              {#each flow.steps as s (s.id)}
                <option value={s.id}>{s.label} ({s.id})</option>
              {/each}
            </select>
            <input
              value={tr.label ?? ""}
              placeholder="Label"
              aria-label={`Transition ${idx + 1} label`}
              onchange={(e) =>
                void updateTransition(idx, {
                  label: e.currentTarget.value.trim(),
                })}
            />
            <input
              value={tr.condition ?? ""}
              placeholder="Condition"
              aria-label={`Transition ${idx + 1} condition`}
              onchange={(e) =>
                void updateTransition(idx, {
                  condition: e.currentTarget.value.trim(),
                })}
            />
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted">No transitions yet.</p>
  {/if}

  <form
    class="inline-mini-form"
    onsubmit={(e) => {
      e.preventDefault();
      void addTransition();
    }}
  >
    <select bind:value={newTrFrom} aria-label="New transition source">
      <option value="">From step…</option>
      {#each flow.steps as s (s.id)}
        <option value={s.id}>{s.label}</option>
      {/each}
    </select>
    <select bind:value={newTrTo} aria-label="New transition destination">
      <option value="">To step…</option>
      {#each flow.steps as s (s.id)}
        <option value={s.id}>{s.label}</option>
      {/each}
    </select>
    <input
      bind:value={newTrLabel}
      placeholder="Label (optional)"
      aria-label="New transition label"
    />
    <input
      bind:value={newTrCondition}
      placeholder="Condition (optional)"
      aria-label="New transition condition"
    />
    <button
      type="submit"
      class="quiet-button"
      disabled={!newTrFrom || !newTrTo}
    >
      Add transition
    </button>
  </form>
</details>

<style>
  .structured-item-col {
    display: grid;
    gap: 6px;
    align-items: stretch;
  }
  .structured-row-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .step-badges {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .step-fields-grid {
    display: grid;
    gap: 4px;
  }
  .mini-field {
    display: grid;
    grid-template-columns: 72px 1fr;
    gap: 6px;
    align-items: center;
    font-size: 12px;
  }
  .inline-mini-form {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .inline-mini-form input,
  .inline-mini-form select {
    min-width: 100px;
    flex: 1 1 100px;
    font-size: 12px;
    padding: 4px 6px;
  }
  .step-links-row,
  .step-data-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    font-size: 12px;
  }
  .repair-banner {
    padding: 6px 8px;
    border: 1px solid var(--accent-primary, #b42335);
    border-radius: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    font-size: 12px;
  }
  .outcome-success {
    border-color: #2f855a;
    color: #9ae6b4;
  }
  .outcome-failure {
    border-color: #b42335;
    color: #feb2b2;
  }
  .outcome-cancelled {
    border-color: #975a16;
    color: #fbd38d;
  }
</style>
