<script lang="ts">
  import { onMount } from "svelte";
  import {
    typesetFontStack,
    typesetPreferences,
  } from "../../../app/typesetPreferences.svelte.ts";
  import { readDocumentWidth } from "../../../app/uiPreferences.svelte.ts";
  import { resourcesInAtlasCollection } from "../../../lib/atlas-vault/atlasPresentationCore.ts";
  import type { DocumentWidthPreference } from "../../../lib/ipc/types.ts";
  import type { BlueprintResource } from "../../../lib/ipc/vault.ts";
  import DocumentViewer from "../../../lib/renderer/DocumentViewer.svelte";

  interface Props {
    resources: readonly BlueprintResource[];
    onCreateSkill: (name: string) => Promise<string | null>;
    onSaveSkill: (
      skill: BlueprintResource,
      patch: Record<string, unknown>,
    ) => Promise<BlueprintResource | null>;
  }

  let { resources, onCreateSkill, onSaveSkill }: Props = $props();

  const skills = $derived(resourcesInAtlasCollection(resources, "skills"));

  let selectedSkillId = $state("");
  let mode = $state<"split" | "source" | "preview">("preview");
  let editText = $state(false);
  let newSkillName = $state("");
  let creating = $state(false);
  let saving = $state(false);
  let documentWidth = $state<DocumentWidthPreference>("standard");

  onMount(() => {
    typesetPreferences.load();
    void readDocumentWidth().then((width) => (documentWidth = width));
  });

  const activeSkill = $derived(
    skills.find((s) => s.identity === selectedSkillId) ?? skills[0] ?? null,
  );

  let draftTitle = $state("");
  let draftDescription = $state("");
  let draftContent = $state("");
  let draftBase = $state.raw<BlueprintResource | null>(null);
  let focusedTextEdit = $state(false);

  function descriptionOf(skill: BlueprintResource): string {
    return typeof skill.value.description === "string"
      ? skill.value.description
      : "";
  }

  function contentKeyFor(skill: BlueprintResource): "content" | "markdown" {
    return typeof skill.value.content !== "string" &&
      typeof skill.value.markdown === "string"
      ? "markdown"
      : "content";
  }

  function contentOf(skill: BlueprintResource): string {
    const value = skill.value[contentKeyFor(skill)];
    return typeof value === "string" ? value : "";
  }

  function loadDraft(skill: BlueprintResource | null) {
    draftBase = skill;
    draftTitle = skill?.name ?? "";
    draftDescription = skill ? descriptionOf(skill) : "";
    draftContent = skill ? contentOf(skill) : "";
  }

  const dirty = $derived(
    draftBase !== null &&
      (draftTitle.trim() !== draftBase.name.trim() ||
        draftDescription.trim() !== descriptionOf(draftBase).trim() ||
        draftContent !== contentOf(draftBase)),
  );

  $effect(() => {
    if (saving || dirty || focusedTextEdit) return;
    if (
      draftBase?.identity !== activeSkill?.identity ||
      draftBase?.fingerprint !== activeSkill?.fingerprint
    ) {
      loadDraft(activeSkill);
    }
  });

  async function handleCreate() {
    const trimmed = newSkillName.trim();
    if (!trimmed || creating || saving || dirty) return;
    creating = true;
    try {
      const identity = await onCreateSkill(trimmed);
      if (identity) {
        selectedSkillId = identity;
        newSkillName = "";
      }
    } finally {
      creating = false;
    }
  }

  async function handleSave() {
    const base = draftBase;
    const name = draftTitle.trim();
    const description = draftDescription.trim();
    if (!base || !dirty || saving || !name) return;
    saving = true;
    try {
      const patch: Record<string, unknown> = {};
      if (name !== base.name.trim()) patch.name = name;
      if (description !== descriptionOf(base).trim())
        patch.description = description;
      if (draftContent !== contentOf(base))
        patch[contentKeyFor(base)] = draftContent;
      const saved = await onSaveSkill(base, patch);
      if (saved) loadDraft(saved);
    } finally {
      saving = false;
    }
  }
</script>

<div class="skills-workspace" aria-label="Project skills">
  <aside class="skills-sidebar" aria-label="Skill list">
    <div class="skills-sidebar-head">
      <h2>Skills &amp; Rules</h2>
      <p class="muted">Project-specific Markdown instructions and rules.</p>
    </div>

    <form
      class="skills-create-form"
      onsubmit={(e) => {
        e.preventDefault();
        void handleCreate();
      }}
    >
      <input
        bind:value={newSkillName}
        placeholder="New skill name..."
        aria-label="New skill name"
        maxlength="120"
        disabled={creating || saving || dirty}
      />
      <button
        type="submit"
        class="quiet-button"
        disabled={creating || saving || dirty || !newSkillName.trim()}
      >
        Add
      </button>
    </form>

    {#if skills.length > 0}
      <ul class="skills-list">
        {#each skills as skill (skill.identity)}
          <li>
            <button
              type="button"
              class="skill-item"
              class:active={draftBase?.identity === skill.identity}
              disabled={saving || dirty}
              onclick={() => (selectedSkillId = skill.identity)}
            >
              <strong>{skill.name}</strong>
              <small>{skill.relativePath}</small>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted skills-empty">
        No skills defined for this project yet. Add one above to write Markdown
        rules.
      </p>
    {/if}
  </aside>

  <section class="skills-editor-pane" aria-label="Skill Markdown editor">
    {#if draftBase}
      <header class="skills-toolbar">
        <div class="skills-title-fields">
          <input
            class="skill-title-input"
            bind:value={draftTitle}
            aria-label="Skill title"
            placeholder="Skill title"
            maxlength="120"
            disabled={saving}
          />
          <input
            class="skill-desc-input"
            bind:value={draftDescription}
            aria-label="Skill summary"
            placeholder="Short summary (optional)"
            maxlength="240"
            disabled={saving}
          />
        </div>
        <div class="skills-toolbar-actions">
          <div class="skills-mode-switch" role="group" aria-label="Editor view">
            <button
              type="button"
              class="quiet-button"
              aria-pressed={mode === "source"}
              onclick={() => {
                mode = "source";
                editText = false;
              }}>Source</button
            >
            <button
              type="button"
              class="quiet-button"
              aria-pressed={mode === "split"}
              onclick={() => {
                mode = "split";
                editText = false;
              }}>Split</button
            >
            <button
              type="button"
              class="quiet-button"
              aria-pressed={mode === "preview" && !editText}
              onclick={() => {
                mode = "preview";
                editText = false;
              }}>Preview</button
            >
            <button
              type="button"
              class="quiet-button"
              disabled={saving}
              aria-pressed={mode === "preview" && editText}
              onclick={() => {
                mode = "preview";
                editText = true;
              }}>Edit text</button
            >
          </div>
          {#if dirty}
            <button
              type="button"
              class="quiet-button"
              disabled={saving}
              onclick={() => loadDraft(activeSkill)}>Discard edits</button
            >
          {/if}
          <button
            type="button"
            class="primary-button compact"
            disabled={saving || !dirty || !draftTitle.trim()}
            onclick={() => void handleSave()}
          >
            {saving ? "Saving…" : dirty ? "Save rules" : "Saved"}
          </button>
        </div>
      </header>

      <div class={`skills-panes mode-${mode}`}>
        {#if mode !== "preview"}
          <textarea
            class="skills-markdown-input"
            bind:value={draftContent}
            aria-label="Skill rules Markdown"
            placeholder="# Skill Rules&#10;&#10;Write Markdown rules and guidelines for this project..."
            spellcheck="false"
            disabled={saving}
          ></textarea>
        {/if}
        {#if mode !== "source"}
          <div
            class="skills-preview-pane"
            style:--typeset-font-family={typesetFontStack(
              typesetPreferences.fontFamily,
            )}
            style:--typeset-font-size={`${typesetPreferences.fontSize}px`}
            style:--typeset-line-height={typesetPreferences.lineHeight}
          >
            <DocumentViewer
              source={{
                content: draftContent || "_No rules written yet._",
                title: draftTitle,
                mimeType: "text/markdown",
                allowRemoteImages: false,
                untrusted: true,
              }}
              readingWidth={documentWidth}
              showFrontmatter={false}
              editText={editText && !saving}
              onEditText={(content) => (draftContent = content)}
              onSaveText={() => void handleSave()}
              onEditFocusChange={(focused) => (focusedTextEdit = focused)}
            />
          </div>
        {/if}
      </div>
    {:else}
      <div class="skills-empty-editor">
        <h3>Select or create a skill</h3>
        <p class="muted">
          Skills store project-level rules, conventions, and workflows as
          Markdown inside your blueprint vault.
        </p>
      </div>
    {/if}
  </section>
</div>

<style>
  .skills-workspace {
    display: grid;
    grid-template-columns: 280px 1fr;
    height: 100%;
    min-height: 460px;
    background: var(--bg-canvas, #000000);
    color: var(--text-primary, #f2f2f2);
  }
  .skills-sidebar {
    border-right: 1px solid var(--border-subtle, #262626);
    background: var(--bg-surface, #0d0d0d);
    padding: 16px;
    display: grid;
    grid-template-rows: auto auto 1fr;
    gap: 12px;
    overflow: auto;
  }
  .skills-sidebar-head h2 {
    margin: 0 0 4px;
    font-size: 15px;
  }
  .skills-sidebar-head p {
    margin: 0;
    font-size: 12px;
  }
  .skills-create-form {
    display: flex;
    gap: 6px;
  }
  .skills-create-form input {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    padding: 6px 8px;
  }
  .skills-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
    align-content: start;
  }
  .skill-item {
    width: 100%;
    text-align: left;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle, #262626);
    background: var(--bg-elevated, #151515);
    color: var(--text-primary, #f2f2f2);
    display: grid;
    gap: 2px;
    cursor: pointer;
  }
  .skill-item.active {
    border-color: var(--accent-primary, #b42335);
    background: #211014;
  }
  .skill-item small {
    color: var(--text-secondary, #a1a1a1);
    font-size: 11px;
  }
  .skills-editor-pane {
    display: grid;
    grid-template-rows: auto 1fr;
    min-width: 0;
    height: 100%;
  }
  .skills-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-subtle, #262626);
    background: var(--bg-surface, #0d0d0d);
  }
  .skills-title-fields {
    display: grid;
    gap: 4px;
    flex: 1 1 260px;
  }
  .skill-title-input {
    font-size: 15px;
    font-weight: 600;
    padding: 4px 8px;
  }
  .skill-desc-input {
    font-size: 12px;
    padding: 4px 8px;
  }
  .skills-toolbar-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .skills-mode-switch {
    display: flex;
    gap: 4px;
  }
  .skills-mode-switch button[aria-pressed="true"] {
    border-color: var(--accent-primary, #b42335);
    color: var(--text-primary, #f2f2f2);
  }
  .skills-panes {
    display: grid;
    min-height: 0;
    height: 100%;
  }
  .skills-panes.mode-split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .skills-panes.mode-source,
  .skills-panes.mode-preview {
    grid-template-columns: 1fr;
  }
  .skills-markdown-input {
    width: 100%;
    height: 100%;
    min-height: 360px;
    resize: none;
    border: 0;
    border-right: 1px solid var(--border-subtle, #262626);
    border-radius: 0;
    padding: 16px;
    font-family: var(--font-mono);
    font-size: 13px;
    line-height: 1.55;
    background: #080808;
    color: var(--text-primary, #f2f2f2);
  }
  .skills-preview-pane {
    overflow: auto;
    padding: 16px 24px;
    background: var(--bg-canvas, #000000);
  }
  .skills-empty-editor {
    display: grid;
    place-content: center;
    text-align: center;
    padding: 32px;
  }
</style>
