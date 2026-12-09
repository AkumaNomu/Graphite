<script lang="ts">
  import type { BlueprintResource } from "../../../lib/ipc/vault.ts";
  import {
    flowsForPage,
    listCompositionRowSummaries,
    pagePathParams,
    pageQueryParams,
    pageRedirects,
    resourceDataDependencies,
    uniqueLocalId,
  } from "../../../lib/atlas-vault/behaviorCore.ts";
  import { pageStateSpecs } from "../../../lib/atlas-vault/pageSpecCore.ts";

  interface Props {
    selected: BlueprintResource;
    resources: readonly BlueprintResource[];
    onPatch: (patch: Record<string, unknown>) => Promise<void>;
    onNavigate: (identity: string) => void;
  }

  let { selected, resources, onPatch, onNavigate }: Props = $props();

  const pages = $derived(resources.filter((r) => r.kind === "page"));
  const dataResources = $derived(
    resources.filter((r) => r.kind === "data" || r.kind === "model"),
  );
  const resourceNames = $derived(
    new Map(resources.map((r) => [r.identity, r.name])),
  );
  const rowSummaries = $derived(
    listCompositionRowSummaries(selected.value.children, resourceNames),
  );
  const pathParams = $derived(pagePathParams(selected.value));
  const queryParams = $derived(pageQueryParams(selected.value));
  const redirects = $derived(pageRedirects(selected.value));
  const states = $derived(pageStateSpecs(selected.value));
  const dataDeps = $derived(resourceDataDependencies(selected, resources));
  const pageFlows = $derived(flowsForPage(selected.id, resources));

  let newPathParamName = $state("");
  let newPathParamDesc = $state("");
  let newQueryName = $state("");
  let newQueryAllowed = $state("");
  let newQueryDefault = $state("");
  let newQueryDesc = $state("");
  let newRedirectCond = $state("");
  let newRedirectTarget = $state("");
  let newRedirectMap = $state("");
  let newStateName = $state("");
  let newStateCondition = $state("");
  let newStateSummary = $state("");
  let editingStateIndex = $state(-1);
  let newDataTarget = $state("");
  let newDataRole = $state<"reads" | "writes">("reads");

  function rawArray(key: string): unknown[] {
    const val = selected.value[key];
    return Array.isArray(val) ? [...val] : [];
  }

  async function addPathParam() {
    const name = newPathParamName.trim();
    if (!name) return;
    const current = rawArray("pathParams");
    const entry: Record<string, unknown> = { name };
    if (newPathParamDesc.trim()) entry.description = newPathParamDesc.trim();
    await onPatch({ pathParams: [...current, entry] });
    newPathParamName = "";
    newPathParamDesc = "";
  }

  async function removePathParam(index: number) {
    const current = rawArray("pathParams");
    await onPatch({ pathParams: current.filter((_, i) => i !== index) });
  }

  async function addQueryParam() {
    const name = newQueryName.trim();
    if (!name) return;
    const current = rawArray("queryParams");
    const entry: Record<string, unknown> = { name };
    if (newQueryDesc.trim()) entry.description = newQueryDesc.trim();
    const allowed = newQueryAllowed
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    if (allowed.length) entry.allowedValues = allowed;
    if (newQueryDefault.trim()) entry.default = newQueryDefault.trim();
    await onPatch({ queryParams: [...current, entry] });
    newQueryName = "";
    newQueryAllowed = "";
    newQueryDefault = "";
    newQueryDesc = "";
  }

  async function updateQueryParam(
    index: number,
    patch: Record<string, unknown>,
  ) {
    const current = rawArray("queryParams");
    const existing =
      current[index] &&
      typeof current[index] === "object" &&
      !Array.isArray(current[index])
        ? (current[index] as Record<string, unknown>)
        : { name: String(current[index] ?? "") };
    const next = { ...existing, ...patch };
    if (patch.default === "") delete next.default;
    current[index] = next;
    await onPatch({ queryParams: current });
  }

  async function removeQueryParam(index: number) {
    const current = rawArray("queryParams");
    await onPatch({ queryParams: current.filter((_, i) => i !== index) });
  }

  async function addRedirect() {
    if (!newRedirectTarget) return;
    const [kind, ...rest] = newRedirectTarget.split(":");
    const id = rest.join(":");
    if (!kind || !id) return;
    const current = rawArray("redirects");
    const entry: Record<string, unknown> = {
      id: uniqueLocalId("redirect", new Set(), "redirect"),
      target: { kind, id },
    };
    if (newRedirectCond.trim()) entry.condition = newRedirectCond.trim();
    if (newRedirectMap.trim()) {
      const mappings: Record<string, string> = {};
      for (const pair of newRedirectMap.split(",")) {
        const [k, v] = pair.split("=").map((s) => s.trim());
        if (k && v) mappings[k] = v;
      }
      if (Object.keys(mappings).length) entry.paramMappings = mappings;
    }
    await onPatch({ redirects: [...current, entry] });
    newRedirectCond = "";
    newRedirectTarget = "";
    newRedirectMap = "";
  }

  async function removeRedirect(index: number) {
    const current = rawArray("redirects");
    await onPatch({ redirects: current.filter((_, i) => i !== index) });
  }

  async function addState() {
    const name = newStateName.trim();
    if (!name) return;
    const current = rawArray("states");
    const existingIds = new Set(
      states.map((s) => s.id).filter((id): id is string => Boolean(id)),
    );
    const id = uniqueLocalId(name, existingIds, "state");
    const entry: Record<string, unknown> = { id, name };
    if (newStateCondition.trim()) entry.condition = newStateCondition.trim();
    if (newStateSummary.trim()) entry.summary = newStateSummary.trim();
    await onPatch({ states: [...current, entry] });
    newStateName = "";
    newStateCondition = "";
    newStateSummary = "";
  }

  async function updateState(index: number, patch: Record<string, unknown>) {
    const current = rawArray("states");
    const raw = current[index];
    const existingIds = new Set(
      states.map((s) => s.id).filter((id): id is string => Boolean(id)),
    );
    let base: Record<string, unknown>;
    if (typeof raw === "string") {
      base = { id: uniqueLocalId(raw, existingIds, "state"), name: raw };
    } else if (raw && typeof raw === "object" && !Array.isArray(raw)) {
      base = { ...(raw as Record<string, unknown>) };
      if (typeof base.id !== "string" || !base.id.trim()) {
        base.id = uniqueLocalId(
          String(base.name ?? base.label ?? "state"),
          existingIds,
          "state",
        );
      }
    } else {
      return;
    }
    current[index] = { ...base, ...patch };
    await onPatch({ states: current });
  }

  async function toggleStateRow(index: number, rowId: string) {
    const spec = states[index];
    if (!spec) return;
    const current = new Set(spec.affectedRowIds ?? []);
    if (current.has(rowId)) current.delete(rowId);
    else current.add(rowId);
    await updateState(index, { affectedRowIds: [...current] });
  }

  async function removeState(index: number) {
    const current = rawArray("states");
    if (editingStateIndex === index) editingStateIndex = -1;
    await onPatch({ states: current.filter((_, i) => i !== index) });
  }

  async function addDataRef() {
    if (!newDataTarget) return;
    const [kind, ...rest] = newDataTarget.split(":");
    const id = rest.join(":");
    if (!kind || !id) return;
    const current = rawArray("data");
    await onPatch({
      data: [...current, { kind, id, role: newDataRole }],
    });
    newDataTarget = "";
  }

  async function removeDataRef(targetIdentity: string, role: string) {
    const current = rawArray("data").filter((item) => {
      if (!item || typeof item !== "object" || Array.isArray(item)) return true;
      const rec = item as Record<string, unknown>;
      return !(
        `${String(rec.kind)}:${String(rec.id)}` === targetIdentity &&
        rec.role === role
      );
    });
    await onPatch({ data: current });
  }
</script>

<details class="page-spec-section" open>
  <summary>
    <span>Route parameters &amp; redirects</span>
    <span class="count"
      >{pathParams.length + queryParams.length + redirects.length}</span
    >
  </summary>

  <div class="structured-group">
    <span class="spec-label">Path parameters</span>
    {#if pathParams.length > 0}
      <ul class="page-spec-list">
        {#each pathParams as param, idx (`pp-${param.name}-${idx}`)}
          <li>
            <div>
              <code>{param.name}</code>
              {#if param.description}<small>{param.description}</small>{/if}
            </div>
            <button
              type="button"
              class="quiet-button"
              aria-label={`Remove path param ${param.name}`}
              onclick={() => void removePathParam(idx)}>×</button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <details class="mini-create">
      <summary>+ Add parameter</summary>
      <form
        class="inline-mini-form"
        onsubmit={(e) => {
          e.preventDefault();
          void addPathParam();
        }}
      >
        <input
          bind:value={newPathParamName}
          placeholder="Param name (e.g. id)"
          aria-label="New path parameter name"
        />
        <input
          bind:value={newPathParamDesc}
          placeholder="Description (optional)"
          aria-label="New path parameter description"
        />
        <button type="submit" class="quiet-button">Add parameter</button>
      </form>
    </details>
  </div>

  <div class="structured-group">
    <span class="spec-label">Query parameters</span>
    {#if queryParams.length > 0}
      <ul class="page-spec-list">
        {#each queryParams as qp, idx (`qp-${qp.name}-${idx}`)}
          <li class="structured-item-col">
            <div class="structured-row-head">
              <code>?{qp.name}</code>
              <button
                type="button"
                class="quiet-button"
                aria-label={`Remove query param ${qp.name}`}
                onclick={() => void removeQueryParam(idx)}>×</button
              >
            </div>
            {#if qp.description}<small>{qp.description}</small>{/if}
            {#if qp.allowedValues?.length}
              <small>Allowed: {qp.allowedValues.join(", ")}</small>
            {/if}
            <label class="mini-field">
              <span>Default</span>
              <input
                value={qp.default ?? ""}
                placeholder="(none)"
                aria-label={`Default for ${qp.name}`}
                onchange={(e) =>
                  void updateQueryParam(idx, {
                    default: e.currentTarget.value.trim(),
                  })}
              />
            </label>
          </li>
        {/each}
      </ul>
    {/if}
    <details class="mini-create">
      <summary>+ Add parameter</summary>
      <form
        class="inline-mini-form"
        onsubmit={(e) => {
          e.preventDefault();
          void addQueryParam();
        }}
      >
        <input
          bind:value={newQueryName}
          placeholder="Query name (e.g. next)"
          aria-label="New query parameter name"
        />
        <input
          bind:value={newQueryAllowed}
          placeholder="Allowed values (comma-sep)"
          aria-label="Allowed query values"
        />
        <input
          bind:value={newQueryDefault}
          placeholder="Default value"
          aria-label="Default query value"
        />
        <input
          bind:value={newQueryDesc}
          placeholder="Description"
          aria-label="Query parameter description"
        />
        <button type="submit" class="quiet-button">Add parameter</button>
      </form>
    </details>
  </div>

  <div class="structured-group">
    <span class="spec-label">Redirects</span>
    {#if redirects.length > 0}
      <ul class="page-spec-list">
        {#each redirects as redir, idx (`redir-${idx}`)}
          {@const targetId = `${redir.target.kind}:${redir.target.id}`}
          {@const resolved = resources.find((r) => r.identity === targetId)}
          <li>
            <div>
              <button
                type="button"
                class="link-button"
                onclick={() => onNavigate(targetId)}
              >
                → {resolved?.name ?? `Missing · ${targetId}`}
              </button>
              {#if redir.condition}<small>when {redir.condition}</small>{/if}
              {#if redir.paramMappings}
                <small>
                  params: {Object.entries(redir.paramMappings)
                    .map(([k, v]) => `${k}=${v}`)
                    .join(", ")}
                </small>
              {/if}
            </div>
            <button
              type="button"
              class="quiet-button"
              aria-label="Remove redirect"
              onclick={() => void removeRedirect(idx)}>×</button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <details class="mini-create">
      <summary>+ Add redirect</summary>
      <form
        class="inline-mini-form"
        onsubmit={(e) => {
          e.preventDefault();
          void addRedirect();
        }}
      >
        <select
          bind:value={newRedirectTarget}
          aria-label="Redirect destination page"
        >
          <option value="">Destination page…</option>
          {#each pages as p (p.identity)}
            <option value={p.identity}>{p.name}</option>
          {/each}
        </select>
        <input
          bind:value={newRedirectCond}
          placeholder="Condition (e.g. !user)"
          aria-label="Redirect condition"
        />
        <input
          bind:value={newRedirectMap}
          placeholder="Mappings (e.g. next=/events/[id])"
          aria-label="Redirect parameter mappings"
        />
        <button
          type="submit"
          class="quiet-button"
          disabled={!newRedirectTarget}
        >
          Add redirect
        </button>
      </form>
    </details>
  </div>
</details>

<details class="page-spec-section" open>
  <summary>
    <span>Page states</span>
    <span class="count">{states.length}</span>
  </summary>
  {#if states.length > 0}
    <ul class="page-spec-list">
      {#each states as st, idx (`state-${st.id ?? st.name}-${idx}`)}
        <li class="structured-item-col page-state-card">
          <div class="structured-row-head">
            <button
              type="button"
              class="link-button state-title-button"
              onclick={() =>
                (editingStateIndex = editingStateIndex === idx ? -1 : idx)}
            >
              <strong>{st.name}</strong>
              {#if st.id}<span class="spec-badge">{st.id}</span>{/if}
            </button>
            <button
              type="button"
              class="compact-remove-button"
              aria-label={`Remove state ${st.name}`}
              onclick={() => void removeState(idx)}>×</button
            >
          </div>
          {#if st.condition}<small>Condition: {st.condition}</small>{/if}
          {#if st.summary}<small>{st.summary}</small>{/if}
          {#if st.affectedRowIds?.length}
            <small>Affects: {st.affectedRowIds.join(", ")}</small>
          {/if}
          {#if editingStateIndex === idx}
            <div class="state-edit-box">
              <label class="mini-field">
                <span>Label</span>
                <input
                  value={st.name}
                  aria-label="State label"
                  onchange={(e) =>
                    void updateState(idx, {
                      name: e.currentTarget.value.trim() || st.name,
                    })}
                />
              </label>
              <label class="mini-field">
                <span>Condition</span>
                <input
                  value={st.condition ?? ""}
                  aria-label="State condition"
                  onchange={(e) =>
                    void updateState(idx, {
                      condition: e.currentTarget.value.trim(),
                    })}
                />
              </label>
              <label class="mini-field">
                <span>Summary</span>
                <input
                  value={st.summary ?? ""}
                  aria-label="State summary"
                  onchange={(e) =>
                    void updateState(idx, {
                      summary: e.currentTarget.value.trim(),
                    })}
                />
              </label>
              {#if rowSummaries.length > 0}
                <div class="affected-rows-picker">
                  <span class="spec-label">Affected composition rows</span>
                  {#each rowSummaries as row (row.id)}
                    <label class="checkbox-row">
                      <input
                        type="checkbox"
                        checked={st.affectedRowIds?.includes(row.id) ?? false}
                        onchange={() => void toggleStateRow(idx, row.id)}
                      />
                      <span>{row.label} <code>({row.id})</code></span>
                    </label>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted">No page states declared.</p>
  {/if}
  <details class="mini-create">
    <summary>+ Add state</summary>
    <form
      class="inline-mini-form"
      onsubmit={(e) => {
        e.preventDefault();
        void addState();
      }}
    >
      <input
        bind:value={newStateName}
        placeholder="State label (e.g. Cancelled)"
        aria-label="New state label"
      />
      <input
        bind:value={newStateCondition}
        placeholder="Condition (optional)"
        aria-label="New state condition"
      />
      <input
        bind:value={newStateSummary}
        placeholder="Summary (optional)"
        aria-label="New state summary"
      />
      <button
        type="submit"
        class="quiet-button"
        disabled={!newStateName.trim()}
      >
        Add state
      </button>
    </form>
  </details>
</details>

<details class="page-spec-section" open>
  <summary>
    <span>Data &amp; flows</span>
    <span class="count">{dataDeps.length + pageFlows.length}</span>
  </summary>
  {#if pageFlows.length > 0}
    <span class="spec-label">Flows using this page</span>
    <ul class="page-spec-list">
      {#each pageFlows as fl (fl.identity)}
        <li>
          <button
            type="button"
            class="link-button"
            onclick={() => onNavigate(fl.identity)}>{fl.name}</button
          >
          <span class="spec-badge">flow</span>
        </li>
      {/each}
    </ul>
  {/if}
  {#if dataDeps.length > 0}
    <span class="spec-label">Data dependencies</span>
    <ul class="page-spec-list">
      {#each dataDeps as dep (`${dep.targetIdentity}-${dep.role}-${dep.actorIdentity}-${dep.stepId ?? ""}`)}
        <li class="dependency-row">
          <div class="dependency-copy">
            <button
              type="button"
              class="link-button dependency-model-name"
              onclick={() => onNavigate(dep.targetIdentity)}
            >
              {resourceNames.get(dep.targetIdentity) ?? dep.targetIdentity}
            </button>
            {#if dep.indirect}
              <small>
                via
                <button
                  type="button"
                  class="link-button"
                  onclick={() => onNavigate(dep.actorIdentity)}
                  >{dep.actorName}</button
                >
                {#if dep.stepLabel}({dep.stepLabel}){/if}
              </small>
            {/if}
          </div>
          <div class="dependency-actions">
            <span class="dependency-role-tag">{dep.role}</span>
            {#if !dep.indirect}
              <button
                type="button"
                class="compact-remove-button"
                aria-label={`Remove ${dep.role} ${dep.targetIdentity}`}
                onclick={() => void removeDataRef(dep.targetIdentity, dep.role)}
                >×</button
              >
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
  {#if dataResources.length > 0}
    <form
      class="data-add-form"
      onsubmit={(e) => {
        e.preventDefault();
        void addDataRef();
      }}
    >
      <select bind:value={newDataTarget} aria-label="Data or model target">
        <option value="">Add data/model…</option>
        {#each dataResources as d (d.identity)}
          <option value={d.identity}>{d.name}</option>
        {/each}
      </select>
      <select bind:value={newDataRole} aria-label="Data role">
        <option value="reads">reads</option>
        <option value="writes">writes</option>
      </select>
      <button type="submit" class="quiet-button" disabled={!newDataTarget}>
        Add
      </button>
    </form>
  {/if}
</details>

<style>
  .page-spec-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    padding-top: 14px;
    margin-top: 14px;
  }
  .page-spec-section > summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    color: #e5e5e5;
    list-style: none;
  }
  .page-spec-section > summary::-webkit-details-marker {
    display: none;
  }
  .page-spec-section > summary .count {
    background: rgba(255, 255, 255, 0.08);
    padding: 1px 6px;
    border-radius: 99px;
    font-size: 11px;
    font-weight: 500;
    color: var(--color-text-secondary, #a1a1a1);
  }
  .spec-label {
    display: block;
    font-size: 11px;
    color: #888888;
    font-weight: 500;
  }
  .spec-badge {
    display: inline-block;
    padding: 2px 6px;
    border-radius: 4px;
    background: #222222;
    color: var(--color-text-secondary, #a1a1a1);
    font-size: 11px;
  }
  .page-spec-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .page-spec-list > li:not(.page-state-card):not(.dependency-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 6px;
    background: #181818;
    font-size: 12px;
  }
  .page-spec-list li small {
    display: block;
    color: var(--color-text-secondary, #a1a1a1);
    font-size: 11px;
  }
  .link-button {
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--color-text-primary, #f2f2f2);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .link-button:hover {
    text-decoration: underline;
  }
  .muted {
    margin: 0;
    color: #888888;
    font-size: 12px;
  }
  .structured-group {
    display: grid;
    gap: 6px;
    margin-top: 6px;
  }
  .structured-group + .structured-group {
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    padding-top: 10px;
    margin-top: 10px;
  }
  .mini-create {
    margin-top: 4px;
  }
  .mini-create summary {
    cursor: pointer;
    color: var(--color-text-secondary, #a1a1a1);
    font-size: 12px;
  }
  .mini-create .inline-mini-form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    background: #141414;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 6px;
    padding: 10px;
    margin-top: 6px;
  }
  .mini-create .inline-mini-form > input,
  .mini-create .inline-mini-form > select {
    min-width: 0;
    width: 100%;
    height: 30px;
    font-size: 12px;
  }
  .mini-create .inline-mini-form > button {
    width: auto;
    justify-self: end;
    height: 30px;
    padding: 0 14px;
    font-size: 12px;
    cursor: pointer;
  }
  .page-state-card {
    background: #1a1a1a;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 6px;
    padding: 10px;
  }
  .state-title-button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .compact-remove-button {
    display: inline-grid;
    place-items: center;
    flex: 0 0 auto;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 4px;
    background: #222222;
    color: var(--color-text-secondary, #a1a1a1);
    font-size: 13px;
    line-height: 1;
    cursor: pointer;
  }
  .compact-remove-button:hover {
    border-color: #69454b;
    background: #25191b;
    color: var(--color-status-error, #e04455);
  }
  .dependency-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    width: 100%;
    box-sizing: border-box;
    padding: 6px 8px;
    background: #181818;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 4px;
    margin-bottom: 4px;
  }
  .dependency-copy {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .dependency-model-name {
    font: 12px var(--font-mono, "Cantarell");
    color: #e5e5e5;
    overflow-wrap: anywhere;
  }
  .dependency-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .dependency-role-tag {
    padding: 2px 6px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.06);
    color: #888888;
    font-size: 11px;
  }
  .data-add-form {
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: 6px;
    height: 32px;
    margin-top: 6px;
    align-items: stretch;
  }
  .data-add-form select,
  .data-add-form button,
  .inline-mini-form input,
  .inline-mini-form select,
  .inline-mini-form button,
  .state-edit-box input {
    box-sizing: border-box;
    height: 32px;
    padding: 0 8px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #222222;
    color: #e5e5e5;
    font: inherit;
    font-size: 12px;
  }
  .data-add-form select {
    min-width: 0;
    width: 100%;
  }
  .data-add-form button {
    padding: 0 10px;
    cursor: pointer;
    white-space: nowrap;
  }
  .data-add-form button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .inline-mini-form {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .inline-mini-form input,
  .inline-mini-form select {
    min-width: 110px;
    flex: 1 1 110px;
  }
  .structured-item-col {
    display: grid;
    gap: 4px;
    align-items: stretch;
  }
  .structured-row-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .mini-field {
    display: grid;
    grid-template-columns: 72px 1fr;
    gap: 6px;
    align-items: center;
    font-size: 12px;
  }
  .state-edit-box {
    display: grid;
    gap: 6px;
    padding: 6px;
    border: 1px solid var(--border-subtle, #262626);
    border-radius: 6px;
    margin-top: 4px;
  }
  .affected-rows-picker {
    display: grid;
    gap: 4px;
  }
  .checkbox-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
</style>
