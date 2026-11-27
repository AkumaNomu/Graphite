<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import type {
    TemplateCategory,
    TemplateInputType,
    TemplateOutputKind,
  } from "../../lib/templates/types.ts";
  import TemplateInputForm from "./TemplateInputForm.svelte";
  import TemplateOutputPreview from "./TemplateOutputPreview.svelte";
  import type { TemplateLibraryFilter } from "./studioCore.ts";
  import { createTemplatesController } from "./templates.svelte.ts";

  let { onNavigate }: FeatureViewProps = $props();
  const studio = createTemplatesController();

  let newBlankKind = $state<TemplateOutputKind>("markdown");
  let showImportBox = $state(false);
  let importJsonText = $state("");

  let sourceTextareaEl = $state<HTMLTextAreaElement | undefined>();
  let selStart = $state(0);
  let selEnd = $state(0);
  let extractKey = $state("");
  let extractLabel = $state("");
  let extractError = $state<string | null>(null);

  let studioSubTab = $state<"form" | "fields" | "source" | "raw_json">("form");
  let newFieldType = $state<TemplateInputType>("text");

  onMount(() => {
    void studio.initialize().then(() => {
      const handoff = workspaceIntent.consumeStudioArtifact();
      if (handoff?.kind === "template_definition") {
        importJsonText = handoff.rawText;
        showImportBox = true;
      }
    });
  });

  onDestroy(() => {
    studio.dispose();
  });

  function captureSourceSelection(): void {
    if (!sourceTextareaEl) return;
    selStart = sourceTextareaEl.selectionStart ?? 0;
    selEnd = sourceTextareaEl.selectionEnd ?? 0;
  }

  function insertSnippetAtCursor(snippet: string): void {
    const def = studio.draftDefinition;
    if (!def || def.output.mode !== "declarative_text") return;
    const prev = def.output.template ?? "";
    const pos = sourceTextareaEl?.selectionStart ?? prev.length;
    const nextText = `${prev.slice(0, pos)}${snippet}${prev.slice(pos)}`;
    studio.applyStudioDefinition({
      ...def,
      output: { ...def.output, template: nextText },
    });
  }

  function handleExtractVariable(event: SubmitEvent): void {
    event.preventDefault();
    captureSourceSelection();
    extractError = studio.extractVariable(
      selStart,
      selEnd,
      extractKey,
      extractLabel,
    );
    if (!extractError) {
      extractKey = "";
      extractLabel = "";
    }
  }

  function openGeneratedInDocuments(): void {
    const res = studio.generatedResult;
    if (!res?.ok) return;
    const title =
      studio.studioMode === "studio"
        ? (studio.draftDefinition?.name ?? "Template Output")
        : (studio.selectedItem?.definition.name ?? "Template Output");
    const wrapped =
      res.kind === "mermaid"
        ? `# ${title}\n\n\`\`\`mermaid\n${res.content.trim()}\n\`\`\`\n`
        : res.kind === "latex"
          ? `# ${title}\n\n$$\n${res.content.trim()}\n$$\n`
          : res.kind === "markdown"
            ? res.content
            : `# ${title}\n\n\`\`\`json\n${res.content}\n\`\`\`\n`;
    workspaceIntent.requestNewDraftDocument(title, wrapped);
    onNavigate("documents");
  }
</script>

<div class="templates-view">
  <header class="view-header">
    <div>
      <h2>Template Studio &amp; Presets</h2>
      <p class="subtitle">
        Instantiate built-in presets or author custom reusable templates with
        live validated previews.
      </p>
    </div>

    <div class="header-actions">
      <select
        class="select-ctrl"
        bind:value={newBlankKind}
        aria-label="Blank template output format"
      >
        <option value="markdown">Markdown</option>
        <option value="mermaid">Mermaid</option>
        <option value="latex">LaTeX</option>
        <option value="diagram_json">Diagram JSON</option>
        <option value="chart_json">Chart JSON</option>
        <option value="algorithm_config">Algorithm Config</option>
        <option value="svg">Declarative SVG</option>
      </select>
      <Button
        variant="primary"
        size="sm"
        onclick={() => studio.startBlankTemplate(newBlankKind)}
      >
        + New Blank
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => (showImportBox = !showImportBox)}
      >
        Import JSON
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => (studio.focusPreview = !studio.focusPreview)}
      >
        {studio.focusPreview ? "Show Library" : "Focus Mode"}
      </Button>
    </div>
  </header>

  {#if studio.error}
    <ErrorState
      error={studio.error}
      title="Template Studio error"
      primaryLabel="Dismiss"
      onPrimary={() => studio.clearError()}
    />
  {/if}

  {#if studio.warnings.length > 0}
    <div class="warn-banner" role="status">
      <strong>Recovered invalid template file(s):</strong>
      {#each studio.warnings as w, idx (`${w.filePath}:${idx}`)}
        <span class="warn-item">{w.code}: {w.message}</span>
      {/each}
    </div>
  {/if}

  {#if studio.statusNotice}
    <div class="notice-banner" role="status">{studio.statusNotice}</div>
  {/if}

  {#if studio.pendingDeleteWarning}
    <div class="warn-banner" role="alert">
      <span>
        Delete custom template
        <strong>{studio.pendingDeleteWarning.name}</strong>?
        {#if studio.pendingDeleteWarning.draftReferences > 0}
          ({studio.pendingDeleteWarning.draftReferences} Studio draft(s) reference
          this template.)
        {/if}
      </span>
      <div class="header-actions">
        <Button
          variant="primary"
          size="sm"
          onclick={() =>
            void studio.confirmDeletePreset(studio.pendingDeleteWarning!.id)}
        >
          Confirm Delete
        </Button>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => studio.clearDeleteWarning()}
        >
          Cancel
        </Button>
      </div>
    </div>
  {/if}

  {#if showImportBox}
    <section class="card" aria-label="Import template JSON">
      <textarea
        class="source-area"
        rows="5"
        placeholder="Paste exported TemplateDefinition v1 JSON here…"
        bind:value={importJsonText}
      ></textarea>
      <div class="header-actions">
        <Button
          variant="primary"
          size="sm"
          onclick={() => {
            void studio.importFromRawJson(importJsonText);
            showImportBox = false;
            importJsonText = "";
          }}
        >
          Validate &amp; Import
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onclick={() => (showImportBox = false)}
        >
          Cancel
        </Button>
      </div>
    </section>
  {/if}

  {#if studio.loading}
    <LoadingState label="Loading presets and Studio drafts…" />
  {:else}
    <div class="studio-layout" class:focus-only={studio.focusPreview}>
      {#if !studio.focusPreview}
        <aside class="catalog-pane" aria-label="Preset browser">
          <input
            type="search"
            class="ctrl"
            placeholder="Search presets, tags…"
            bind:value={studio.searchQuery}
          />

          <div class="filter-row">
            <select
              class="select-ctrl"
              bind:value={studio.libraryFilter}
              aria-label="Filter presets"
            >
              {#each ["all", "favorites", "builtin", "personal", "archived"] as opt (opt)}
                <option value={opt as TemplateLibraryFilter}>
                  {opt[0]?.toUpperCase()}{opt.slice(1)}
                </option>
              {/each}
            </select>
            <select
              class="select-ctrl"
              bind:value={studio.categoryFilter}
              aria-label="Filter by category"
            >
              <option value="all">All Categories</option>
              {#each ["document", "plan", "study", "diagram", "math", "chart", "algorithm", "custom"] as cat (cat)}
                <option value={cat as TemplateCategory}>{cat}</option>
              {/each}
            </select>
          </div>

          <ul class="preset-list">
            {#each studio.visibleCatalog as item (item.definition.id)}
              {@const active =
                studio.selectedItem?.definition.id === item.definition.id}
              <li class="preset-item" class:active>
                <button
                  type="button"
                  class="preset-select"
                  onclick={() => studio.selectPreset(item)}
                >
                  <div class="preset-title-row">
                    <strong>{item.definition.name}</strong>
                    <span class="badge">{item.definition.output.kind}</span>
                  </div>
                  <span class="preset-meta">
                    {item.definition.source} · rev {item.definition.revision}
                  </span>
                </button>
                <button
                  type="button"
                  class="star-btn"
                  title={item.favorite ? "Unfavorite" : "Favorite"}
                  onclick={() => void studio.toggleFavorite(item)}
                >
                  {item.favorite ? "★" : "☆"}
                </button>
              </li>
            {:else}
              <li class="muted-note">No presets match this filter.</li>
            {/each}
          </ul>
        </aside>
      {/if}

      <div class="workspace-pane">
        <div class="mode-toolbar">
          <div class="header-actions">
            <Button
              variant={studio.studioMode === "instantiate"
                ? "primary"
                : "ghost"}
              size="sm"
              onclick={() => (studio.studioMode = "instantiate")}
            >
              Use Preset
            </Button>
            <Button
              variant={studio.studioMode === "studio" ? "primary" : "ghost"}
              size="sm"
              onclick={() => {
                if (studio.draftDefinition) {
                  studio.studioMode = "studio";
                } else if (studio.selectedItem) {
                  studio.openInStudio(studio.selectedItem.definition);
                }
              }}
            >
              Studio Editor
            </Button>
          </div>

          {#if studio.studioMode === "instantiate" && studio.selectedItem}
            {@const sel = studio.selectedItem}
            <div class="header-actions">
              <Button
                variant="secondary"
                size="sm"
                onclick={() => studio.openInStudio(sel.definition)}
              >
                {sel.definition.readOnly
                  ? "Duplicate & Edit"
                  : "Edit in Studio"}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => void studio.toggleArchived(sel)}
              >
                {sel.archived ? "Restore" : "Archive"}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => void studio.copyTemplateJson(sel.definition.id)}
              >
                Copy Template JSON
              </Button>
              {#if !sel.definition.readOnly}
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() =>
                    void studio.requestDeletePreset(sel.definition)}
                >
                  Delete
                </Button>
              {/if}
            </div>
          {:else if studio.studioMode === "studio" && studio.draftDefinition}
            <div class="header-actions">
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
              <Button
                variant="primary"
                size="sm"
                disabled={studio.saving || Boolean(studio.rawDraftParseError)}
                onclick={() => void studio.saveDraftAsPreset(false)}
              >
                {studio.saving ? "Saving…" : "Save Preset"}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={studio.saving || Boolean(studio.rawDraftParseError)}
                onclick={() => void studio.saveDraftAsPreset(true)}
              >
                Save as Copy
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => void studio.discardStudioDraft()}
              >
                Discard Draft
              </Button>
            </div>
          {/if}
        </div>

        {#if studio.studioMode === "studio" && studio.draftDefinition}
          {@const def = studio.draftDefinition}
          <div class="subtab-bar">
            {#each ["form", "fields", "source", "raw_json"] as tab (tab)}
              <Button
                variant={studioSubTab === tab ? "secondary" : "ghost"}
                size="sm"
                onclick={() =>
                  (studioSubTab = tab as
                    "form" | "fields" | "source" | "raw_json")}
              >
                {tab === "form"
                  ? "Inputs & Meta"
                  : tab === "fields"
                    ? `Field Builder (${def.inputs.length})`
                    : tab === "source"
                      ? "Output Template"
                      : "Definition JSON"}
              </Button>
            {/each}
          </div>

          {#if studio.rawDraftParseError}
            <div class="warn-banner" role="alert">
              Draft preserved with validation error: {studio.rawDraftParseError}
            </div>
          {/if}
        {/if}

        <div class="split-grid">
          <section class="card panel" aria-label="Template inputs and editor">
            {#if studio.studioMode === "studio" && studio.draftDefinition}
              {@const def = studio.draftDefinition}
              {#if studioSubTab === "form"}
                <div class="meta-grid">
                  <label class="meta-field">
                    <span>Name</span>
                    <input
                      type="text"
                      class="ctrl"
                      value={def.name}
                      oninput={(e) =>
                        studio.applyStudioDefinition({
                          ...def,
                          name: (e.target as HTMLInputElement).value,
                        })}
                    />
                  </label>
                  <label class="meta-field">
                    <span>Template ID</span>
                    <input
                      type="text"
                      class="ctrl"
                      value={def.id}
                      oninput={(e) =>
                        studio.applyStudioDefinition({
                          ...def,
                          id: (e.target as HTMLInputElement).value,
                        })}
                    />
                  </label>
                  <label class="meta-field">
                    <span>Category</span>
                    <select
                      class="select-ctrl"
                      value={def.category}
                      onchange={(e) =>
                        studio.applyStudioDefinition({
                          ...def,
                          category: (e.target as HTMLSelectElement)
                            .value as TemplateCategory,
                        })}
                    >
                      {#each ["document", "plan", "study", "diagram", "math", "chart", "algorithm", "custom"] as cat (cat)}
                        <option value={cat}>{cat}</option>
                      {/each}
                    </select>
                  </label>
                </div>

                <TemplateInputForm
                  fields={def.inputs}
                  values={studio.formInputs}
                  fieldErrors={studio.generatedResult &&
                  !studio.generatedResult.ok
                    ? studio.generatedResult.fieldErrors
                    : {}}
                  onChange={(key, val) => studio.updateFormFieldValue(key, val)}
                />
              {:else if studioSubTab === "fields"}
                <div class="header-actions">
                  <select class="select-ctrl" bind:value={newFieldType}>
                    <option value="text">Text</option>
                    <option value="multiline">Multiline</option>
                    <option value="number">Number</option>
                    <option value="boolean">Boolean</option>
                    <option value="enum">Enum</option>
                    <option value="color">Color</option>
                    <option value="list">List</option>
                    <option value="table">Table</option>
                    <option value="asset_ref">Asset Ref</option>
                  </select>
                  <Button
                    variant="secondary"
                    size="sm"
                    onclick={() => studio.addField(newFieldType)}
                  >
                    + Add Field
                  </Button>
                </div>

                <div class="field-editor-list">
                  {#each def.inputs as field, idx (field.key + ":" + idx)}
                    <div class="field-editor-card">
                      <div class="header-actions">
                        <input
                          type="text"
                          class="ctrl"
                          value={field.label}
                          aria-label="Field label"
                          oninput={(e) =>
                            studio.updateFieldAt(idx, {
                              ...field,
                              label: (e.target as HTMLInputElement).value,
                            })}
                        />
                        <input
                          type="text"
                          class="ctrl mono"
                          value={field.key}
                          aria-label="Field key"
                          oninput={(e) =>
                            studio.updateFieldAt(idx, {
                              ...field,
                              key: (e.target as HTMLInputElement).value,
                            })}
                        />
                        <span class="badge">{field.type}</span>
                      </div>
                      <div class="header-actions">
                        <label class="check-inline">
                          <input
                            type="checkbox"
                            checked={Boolean(field.required)}
                            onchange={(e) =>
                              studio.updateFieldAt(idx, {
                                ...field,
                                required: (e.target as HTMLInputElement)
                                  .checked,
                              })}
                          />
                          Required
                        </label>
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={idx === 0}
                          onclick={() => studio.moveField(idx, -1)}
                        >
                          ↑
                        </Button>
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={idx === def.inputs.length - 1}
                          onclick={() => studio.moveField(idx, 1)}
                        >
                          ↓
                        </Button>
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={() => studio.removeFieldAt(idx)}
                        >
                          Remove
                        </Button>
                      </div>
                    </div>
                  {/each}
                </div>
              {:else if studioSubTab === "source"}
                {#if def.output.mode === "declarative_text"}
                  <div class="snippet-bar">
                    {#each def.inputs as f (f.key)}
                      <Button
                        variant="ghost"
                        size="sm"
                        onclick={() =>
                          insertSnippetAtCursor(
                            def.output.kind === "latex"
                              ? `{{${f.key} | math}}`
                              : `{{${f.key}}}`,
                          )}
                      >
                        + {`{{${f.key}}}`}
                      </Button>
                    {/each}
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() =>
                        insertSnippetAtCursor("{{#if flag}}...{{/if}}")}
                    >
                      + #if
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() =>
                        insertSnippetAtCursor(
                          "{{#each items}}- {{this}}\n{{/each}}",
                        )}
                    >
                      + #each
                    </Button>
                  </div>

                  <textarea
                    bind:this={sourceTextareaEl}
                    class="source-area"
                    rows="11"
                    value={def.output.template ?? ""}
                    onselect={captureSourceSelection}
                    onclick={captureSourceSelection}
                    onkeyup={captureSourceSelection}
                    oninput={(e) =>
                      studio.applyStudioDefinition({
                        ...def,
                        output: {
                          ...def.output,
                          template: (e.target as HTMLTextAreaElement).value,
                        },
                      })}
                  ></textarea>

                  <form
                    class="extract-bar"
                    onsubmit={(e) => handleExtractVariable(e)}
                  >
                    <input
                      type="text"
                      class="ctrl"
                      placeholder="New key (e.g. topic)"
                      bind:value={extractKey}
                      required
                    />
                    <input
                      type="text"
                      class="ctrl"
                      placeholder="Field label"
                      bind:value={extractLabel}
                    />
                    <Button type="submit" variant="secondary" size="sm">
                      Extract Selection → Variable
                    </Button>
                  </form>
                  {#if extractError}
                    <p class="field-err" role="alert">{extractError}</p>
                  {/if}
                {:else}
                  <p class="muted-note">
                    Structured JSON / SVG templates are edited in Definition
                    JSON.
                  </p>
                {/if}
              {:else}
                <textarea
                  class="source-area"
                  rows="16"
                  value={studio.rawDraftJson}
                  oninput={(e) =>
                    studio.loadRawDraftString(
                      (e.target as HTMLTextAreaElement).value,
                      def.id,
                    )}
                ></textarea>
              {/if}
            {:else if studio.selectedItem}
              <div class="panel-header">
                <div>
                  <h3>{studio.selectedItem.definition.name}</h3>
                  <p class="muted-note">
                    {studio.selectedItem.definition.description}
                  </p>
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => studio.loadSampleInputs()}
                >
                  Load Sample
                </Button>
              </div>
              <TemplateInputForm
                fields={studio.selectedItem.definition.inputs}
                values={studio.formInputs}
                fieldErrors={studio.generatedResult &&
                !studio.generatedResult.ok
                  ? studio.generatedResult.fieldErrors
                  : {}}
                onChange={(key, val) => studio.updateFormFieldValue(key, val)}
              />
            {/if}
          </section>

          <section class="card panel" aria-label="Generated output and preview">
            <div class="panel-header">
              <strong>Live Preview</strong>
              <div class="header-actions">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={!studio.generatedResult?.ok}
                  onclick={() => void studio.copyGeneratedOutput()}
                >
                  Copy Output
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={!studio.generatedResult?.ok}
                  onclick={() => void studio.exportGeneratedOutput()}
                >
                  Export File…
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={!studio.generatedResult?.ok}
                  onclick={() => openGeneratedInDocuments()}
                >
                  Open in Documents
                </Button>
              </div>
            </div>

            <TemplateOutputPreview model={studio.renderedPreview} />

            {#if studio.generatedResult?.ok}
              <details class="source-details">
                <summary
                  >Generated Source ({studio.generatedResult.kind})</summary
                >
                <pre class="source-pre">{studio.generatedResult.content}</pre>
              </details>
            {/if}
          </section>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .templates-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  h2,
  h3 {
    margin: 0;
  }

  .subtitle,
  .muted-note {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--text-sm);
  }

  .header-actions,
  .filter-row,
  .subtab-bar,
  .snippet-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    align-items: center;
  }

  .warn-banner,
  .notice-banner {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: var(--text-xs);
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
    align-items: center;
  }

  .warn-banner {
    background: var(--color-status-warning-bg);
    color: var(--color-status-warning);
  }

  .notice-banner {
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
  }

  .studio-layout {
    display: grid;
    grid-template-columns: 16rem minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }

  .studio-layout.focus-only {
    grid-template-columns: minmax(0, 1fr);
  }

  .catalog-pane,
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

  .preset-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    max-height: 62vh;
    overflow-y: auto;
  }

  .preset-item {
    display: flex;
    align-items: stretch;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
  }

  .preset-item.active {
    border-color: var(--color-accent);
  }

  .preset-select {
    flex: 1;
    min-width: 0;
    text-align: left;
    padding: var(--space-2);
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .preset-title-row {
    display: flex;
    justify-content: space-between;
    gap: var(--space-1);
    font-size: var(--text-xs);
  }

  .preset-meta {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .star-btn {
    border: none;
    background: transparent;
    padding: 0 var(--space-2);
    color: var(--color-text-secondary);
  }

  .badge {
    font-size: var(--text-xs);
    background: var(--color-bg-subtle);
    padding: 0 var(--space-1);
    border-radius: var(--radius-sm);
    color: var(--color-text-secondary);
  }

  .workspace-pane {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  .mode-toolbar,
  .panel-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .split-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(20rem, 1fr));
    gap: var(--space-3);
    align-items: start;
  }

  .meta-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: var(--space-2);
  }

  .meta-field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .ctrl,
  .select-ctrl,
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

  .field-editor-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .field-editor-card {
    padding: var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .extract-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .check-inline {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--text-xs);
  }

  .field-err {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--color-status-error);
  }

  .source-details summary {
    cursor: pointer;
    font-size: var(--text-xs);
    color: var(--color-text-secondary);
  }

  .source-pre {
    margin: var(--space-2) 0 0;
    padding: var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow: auto;
    white-space: pre-wrap;
  }

  .mono {
    font-family: var(--font-mono);
  }

  @media (max-width: 820px) {
    .studio-layout {
      grid-template-columns: 1fr;
    }
  }
</style>
