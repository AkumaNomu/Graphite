import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  checkTemplateReferences,
  deleteStudioDraft,
  deleteUserTemplate,
  exportGeneratedSourceWithDialog,
  exportTemplateJson,
  importTemplateJson,
  listStudioDrafts,
  listTemplatePreferences,
  listUserTemplates,
  saveStudioDraft,
  saveUserTemplate,
  setTemplatePreference,
  type TemplatePreferenceRecord,
  type TemplateRecoveryWarning,
} from "../../lib/ipc/templates.ts";
import {
  defaultRendererRegistry,
  duplicatePresetForUser,
  generateFromTemplate,
  listBuiltinPresets,
  validateTemplateDefinitionSchema,
  type GeneratedOutputResult,
  type TemplateCategory,
  type TemplateDefinition,
  type TemplateInputField,
  type TemplateInputType,
  type TemplateOutputKind,
  type TemplateRenderViewModel,
} from "../../lib/templates/index.ts";
import {
  createBlankUserTemplate,
  createDefaultField,
  createStudioHistory,
  extractSelectionToVariable,
  filterTemplateCatalog,
  mergeTemplateCatalog,
  pushStudioHistory,
  redoStudioHistory,
  reorderFieldAt,
  sanitizeUserSlug,
  undoStudioHistory,
  type CatalogItem,
  type StudioHistoryState,
  type TemplateLibraryFilter,
} from "./studioCore.ts";

export function createTemplatesController() {
  const builtins = listBuiltinPresets();

  let userTemplates = $state<TemplateDefinition[]>([]);
  let preferences = $state<TemplatePreferenceRecord[]>([]);
  let warnings = $state<TemplateRecoveryWarning[]>([]);

  let libraryFilter = $state<TemplateLibraryFilter>("all");
  let categoryFilter = $state<TemplateCategory | "all">("all");
  let searchQuery = $state("");

  let selectedId = $state<string>(builtins[0]?.id ?? "");
  let studioMode = $state<"instantiate" | "studio">("instantiate");
  let focusPreview = $state(false);

  // Active editor/draft state
  let draftId = $state<string>("draft.studio.active");
  let editingBaseId = $state<string | null>(null);
  let draftDefinition = $state<TemplateDefinition | null>(null);
  let rawDraftJson = $state<string>("");
  let rawDraftParseError = $state<string | null>(null);
  let history = $state<StudioHistoryState>(createStudioHistory(""));

  // Current instantiation form values & debounced preview state
  let formInputs = $state<Record<string, unknown>>({});
  let generatedResult = $state<GeneratedOutputResult | null>(null);
  let renderedPreview = $state<TemplateRenderViewModel | null>(null);

  let loading = $state(false);
  let saving = $state(false);
  let statusNotice = $state<string | null>(null);
  let error = $state<StructuredError | null>(null);
  let pendingDeleteWarning = $state<{
    readonly id: string;
    readonly name: string;
    readonly draftReferences: number;
  } | null>(null);

  let previewSeq = 0;
  let previewTimer: ReturnType<typeof setTimeout> | null = null;
  let draftSaveTimer: ReturnType<typeof setTimeout> | null = null;

  const catalog = $derived(
    mergeTemplateCatalog(builtins, userTemplates, preferences),
  );
  const visibleCatalog = $derived(
    filterTemplateCatalog(catalog, libraryFilter, categoryFilter, searchQuery),
  );
  const selectedItem = $derived(
    catalog.find((c) => c.definition.id === selectedId) ?? null,
  );
  const canUndo = $derived(history.past.length > 0);
  const canRedo = $derived(history.future.length > 0);

  function computePreviewNow(
    def: TemplateDefinition | null,
    inputs: Readonly<Record<string, unknown>>,
    seq: number,
  ): void {
    if (seq !== previewSeq) return;
    if (!def) {
      generatedResult = null;
      renderedPreview = null;
      return;
    }
    const res = generateFromTemplate(def, inputs);
    if (seq !== previewSeq) return;
    generatedResult = res;
    if (res.ok) {
      renderedPreview = defaultRendererRegistry.render(res, def.name);
    } else {
      renderedPreview = {
        kind: "unsupported",
        title: def.name,
        sourceContent: res.fallbackContent,
        fallbackMessage: res.fallbackContent,
      };
    }
  }

  function schedulePreviewUpdate(
    def: TemplateDefinition | null,
    inputs: Readonly<Record<string, unknown>>,
    immediate = false,
  ): void {
    previewSeq += 1;
    const seq = previewSeq;
    if (previewTimer !== null) {
      clearTimeout(previewTimer);
      previewTimer = null;
    }
    if (immediate) {
      computePreviewNow(def, inputs, seq);
      return;
    }
    previewTimer = setTimeout(() => {
      previewTimer = null;
      computePreviewNow(def, inputs, seq);
    }, 120);
  }

  function schedulePersistDraft(jsonText: string, baseId: string | null): void {
    if (draftSaveTimer !== null) {
      clearTimeout(draftSaveTimer);
    }
    draftSaveTimer = setTimeout(() => {
      draftSaveTimer = null;
      void saveStudioDraft({
        draftId,
        baseTemplateId: baseId,
        draftJson: jsonText,
      }).catch(() => {});
    }, 450);
  }

  async function initialize(): Promise<void> {
    loading = true;
    error = null;
    try {
      const [report, prefs, drafts] = await Promise.all([
        listUserTemplates(),
        listTemplatePreferences(),
        listStudioDrafts(),
      ]);
      userTemplates = [...report.templates];
      warnings = [...report.warnings];
      preferences = [...prefs];

      const restoredDraft = drafts.find((d) => d.draftId === draftId);
      if (restoredDraft) {
        loadRawDraftString(
          restoredDraft.draftJson,
          restoredDraft.baseTemplateId,
          false,
        );
        statusNotice =
          "Restored unpublished Studio draft from previous session.";
      } else if (visibleCatalog[0]) {
        selectPreset(visibleCatalog[0]);
      } else if (builtins[0]) {
        selectDefinition(builtins[0]);
      }
    } catch (err) {
      const classified = classifyError(err, {
        source: "feature:templates:init",
      });
      if (classified.category === "ipc") {
        // Pure browser preview fallback using built-in presets
        if (builtins[0]) {
          selectDefinition(builtins[0]);
        }
      } else {
        error = classified;
      }
    } finally {
      loading = false;
    }
  }

  function selectDefinition(def: TemplateDefinition): void {
    selectedId = def.id;
    formInputs = { ...(def.preview?.sampleInputs ?? {}) };
    for (const f of def.inputs) {
      if (formInputs[f.key] === undefined && f.defaultValue !== undefined) {
        formInputs[f.key] = structuredClone(f.defaultValue);
      }
    }
    if (studioMode === "studio") {
      loadDefinitionIntoStudio(def);
    } else {
      schedulePreviewUpdate(def, formInputs, true);
    }
  }

  function selectPreset(item: CatalogItem): void {
    selectDefinition(item.definition);
  }

  function loadDefinitionIntoStudio(def: TemplateDefinition): void {
    const cloned = JSON.parse(JSON.stringify(def)) as TemplateDefinition;
    draftDefinition = cloned;
    editingBaseId = def.source === "builtin" ? null : def.id;
    rawDraftParseError = null;
    const pretty = JSON.stringify(cloned, null, 2);
    rawDraftJson = pretty;
    history = createStudioHistory(pretty);
    formInputs = { ...(cloned.preview?.sampleInputs ?? {}) };
    schedulePreviewUpdate(cloned, formInputs, true);
  }

  function openInStudio(def: TemplateDefinition): void {
    studioMode = "studio";
    if (def.readOnly) {
      const copyId = sanitizeUserSlug(
        `${def.name}-custom-${Date.now().toString(36).slice(-4)}`,
      );
      const copy = duplicatePresetForUser(def, copyId, `${def.name} (Custom)`);
      loadDefinitionIntoStudio(copy);
      schedulePersistDraft(JSON.stringify(copy, null, 2), def.id);
      statusNotice = `Opened editable copy of '${def.name}'.`;
    } else {
      loadDefinitionIntoStudio(def);
      schedulePersistDraft(JSON.stringify(def, null, 2), def.id);
    }
  }

  function startBlankTemplate(kind: TemplateOutputKind = "markdown"): void {
    studioMode = "studio";
    const id = sanitizeUserSlug(`custom-${Date.now().toString(36).slice(-5)}`);
    const blank = createBlankUserTemplate(id, "New Reusable Preset", kind);
    loadDefinitionIntoStudio(blank);
    schedulePersistDraft(JSON.stringify(blank, null, 2), null);
    statusNotice = "Created blank template draft.";
  }

  function applyStudioDefinition(
    next: TemplateDefinition,
    recordHistory = true,
  ): void {
    draftDefinition = next;
    rawDraftParseError = null;
    const pretty = JSON.stringify(next, null, 2);
    rawDraftJson = pretty;
    if (recordHistory) {
      history = pushStudioHistory(history, pretty);
    }
    schedulePersistDraft(pretty, editingBaseId);
    schedulePreviewUpdate(next, formInputs);
  }

  function loadRawDraftString(
    raw: string,
    baseId: string | null,
    recordHistory = true,
  ): void {
    rawDraftJson = raw;
    editingBaseId = baseId;
    if (recordHistory) {
      history = pushStudioHistory(history, raw);
    }
    schedulePersistDraft(raw, baseId);

    try {
      const parsed = JSON.parse(raw) as unknown;
      const check = validateTemplateDefinitionSchema(parsed);
      if (check.ok) {
        draftDefinition = check.definition;
        rawDraftParseError = null;
        schedulePreviewUpdate(check.definition, formInputs);
      } else {
        rawDraftParseError = check.error;
      }
    } catch (err) {
      rawDraftParseError = err instanceof Error ? err.message : "Invalid JSON";
    }
  }

  function undo(): void {
    const nextHist = undoStudioHistory(history);
    if (nextHist === history) return;
    history = nextHist;
    loadRawDraftString(nextHist.present, editingBaseId, false);
  }

  function redo(): void {
    const nextHist = redoStudioHistory(history);
    if (nextHist === history) return;
    history = nextHist;
    loadRawDraftString(nextHist.present, editingBaseId, false);
  }

  function updateFormFieldValue(key: string, value: unknown): void {
    formInputs = { ...formInputs, [key]: value };
    const activeDef =
      studioMode === "studio"
        ? draftDefinition
        : (selectedItem?.definition ?? null);
    schedulePreviewUpdate(activeDef, formInputs);
  }

  function loadSampleInputs(): void {
    const activeDef =
      studioMode === "studio"
        ? draftDefinition
        : (selectedItem?.definition ?? null);
    if (!activeDef) return;
    formInputs = { ...(activeDef.preview?.sampleInputs ?? {}) };
    schedulePreviewUpdate(activeDef, formInputs, true);
  }

  function addField(type: TemplateInputType): void {
    if (!draftDefinition) return;
    const existing = new Set(draftDefinition.inputs.map((f) => f.key));
    const field = createDefaultField(existing, type);
    applyStudioDefinition({
      ...draftDefinition,
      inputs: [...draftDefinition.inputs, field],
      preview: {
        ...draftDefinition.preview,
        sampleInputs: {
          ...draftDefinition.preview.sampleInputs,
          [field.key]: field.defaultValue ?? "",
        },
      },
    });
  }

  function updateFieldAt(index: number, updated: TemplateInputField): void {
    if (!draftDefinition) return;
    const copy = [...draftDefinition.inputs];
    copy[index] = updated;
    applyStudioDefinition({ ...draftDefinition, inputs: copy });
  }

  function removeFieldAt(index: number): void {
    if (!draftDefinition) return;
    applyStudioDefinition({
      ...draftDefinition,
      inputs: draftDefinition.inputs.filter((_, idx) => idx !== index),
    });
  }

  function moveField(index: number, direction: -1 | 1): void {
    if (!draftDefinition) return;
    applyStudioDefinition({
      ...draftDefinition,
      inputs: reorderFieldAt(draftDefinition.inputs, index, direction),
    });
  }

  function extractVariable(
    selectionStart: number,
    selectionEnd: number,
    key: string,
    label: string,
    type: "text" | "multiline" | "number" = "text",
  ): string | null {
    if (!draftDefinition) return "Open a template in Studio first.";
    const res = extractSelectionToVariable(
      draftDefinition,
      selectionStart,
      selectionEnd,
      key,
      label,
      type,
    );
    if (!res.ok) {
      return res.error;
    }
    formInputs = {
      ...formInputs,
      [key.trim()]: res.definition.preview.sampleInputs[key.trim()],
    };
    applyStudioDefinition(res.definition);
    statusNotice = `Extracted variable '{{${key.trim()}}}'.`;
    return null;
  }

  async function saveDraftAsPreset(asNewCopy = false): Promise<void> {
    if (!draftDefinition || rawDraftParseError) {
      statusNotice =
        rawDraftParseError ?? "Fix template validation errors before saving.";
      return;
    }
    saving = true;
    error = null;
    try {
      const targetDef: TemplateDefinition = asNewCopy
        ? duplicatePresetForUser(
            draftDefinition,
            sanitizeUserSlug(
              `${draftDefinition.name}-${Date.now().toString(36).slice(-4)}`,
            ),
            `${draftDefinition.name} (Copy)`,
          )
        : {
            ...draftDefinition,
            source:
              draftDefinition.source === "builtin"
                ? "user"
                : draftDefinition.source,
            readOnly: false,
            preview: {
              ...draftDefinition.preview,
              sampleInputs: { ...formInputs },
            },
          };

      const existsAlready = userTemplates.some((t) => t.id === targetDef.id);
      const saved = await saveUserTemplate({
        definition: targetDef,
        ...(existsAlready && !asNewCopy
          ? { expectedRevision: targetDef.revision }
          : {}),
        createOnly: asNewCopy || !existsAlready,
      });

      const report = await listUserTemplates();
      userTemplates = [...report.templates];
      warnings = [...report.warnings];
      await deleteStudioDraft(draftId).catch(() => {});
      loadDefinitionIntoStudio(saved);
      selectedId = saved.id;
      statusNotice = `Saved '${saved.name}' (rev ${saved.revision}).`;
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:save" });
    } finally {
      saving = false;
    }
  }

  async function discardStudioDraft(): Promise<void> {
    await deleteStudioDraft(draftId).catch(() => {});
    if (selectedItem) {
      selectDefinition(selectedItem.definition);
    }
    studioMode = "instantiate";
    statusNotice = "Discarded unpublished Studio draft.";
  }

  async function requestDeletePreset(def: TemplateDefinition): Promise<void> {
    try {
      const refs = await checkTemplateReferences(def.id);
      pendingDeleteWarning = {
        id: def.id,
        name: def.name,
        draftReferences: refs.draftReferences,
      };
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:refs" });
    }
  }

  async function confirmDeletePreset(id: string): Promise<void> {
    error = null;
    try {
      await deleteUserTemplate(id);
      const report = await listUserTemplates();
      userTemplates = [...report.templates];
      pendingDeleteWarning = null;
      if (selectedId === id && builtins[0]) {
        selectDefinition(builtins[0]);
      }
      statusNotice = `Deleted template '${id}'.`;
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:delete" });
    }
  }

  async function toggleFavorite(item: CatalogItem): Promise<void> {
    try {
      const updated = await setTemplatePreference({
        templateId: item.definition.id,
        favorite: !item.favorite,
      });
      preferences = [
        ...preferences.filter((p) => p.templateId !== updated.templateId),
        updated,
      ];
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:fav" });
    }
  }

  async function toggleArchived(item: CatalogItem): Promise<void> {
    try {
      const updated = await setTemplatePreference({
        templateId: item.definition.id,
        archived: !item.archived,
      });
      preferences = [
        ...preferences.filter((p) => p.templateId !== updated.templateId),
        updated,
      ];
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:archive" });
    }
  }

  async function copyGeneratedOutput(): Promise<void> {
    if (!generatedResult?.ok) return;
    try {
      await navigator.clipboard.writeText(generatedResult.content);
      statusNotice = "Copied generated output to clipboard.";
    } catch {
      statusNotice = "Clipboard unavailable in this environment.";
    }
  }

  async function exportGeneratedOutput(): Promise<void> {
    if (!generatedResult?.ok) return;
    const ext =
      generatedResult.kind === "mermaid"
        ? "mmd"
        : generatedResult.kind === "latex"
          ? "tex"
          : generatedResult.kind === "svg"
            ? "svg"
            : generatedResult.kind.endsWith("json") ||
                generatedResult.kind === "algorithm_config"
              ? "json"
              : "md";
    const baseName = sanitizeUserSlug(
      selectedItem?.definition.name ?? "template-output",
    ).replace(/^usr\./, "");
    try {
      const savedPath = await exportGeneratedSourceWithDialog(
        `${baseName}.${ext}`,
        generatedResult.content,
      );
      if (savedPath) {
        statusNotice = `Exported output to ${savedPath}`;
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:export" });
    }
  }

  async function importFromRawJson(rawJson: string): Promise<void> {
    error = null;
    try {
      const imported = await importTemplateJson(rawJson);
      const report = await listUserTemplates();
      userTemplates = [...report.templates];
      selectDefinition(imported);
      statusNotice = `Imported template '${imported.name}'.`;
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:import" });
    }
  }

  async function copyTemplateJson(id: string): Promise<void> {
    try {
      const raw = userTemplates.some((u) => u.id === id)
        ? await exportTemplateJson(id)
        : JSON.stringify(
            builtins.find((b) => b.id === id),
            null,
            2,
          );
      if (raw) {
        await navigator.clipboard.writeText(raw);
        statusNotice = `Copied template JSON for '${id}'.`;
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:templates:exportJson" });
    }
  }

  function dispose(): void {
    if (previewTimer !== null) clearTimeout(previewTimer);
    if (draftSaveTimer !== null) clearTimeout(draftSaveTimer);
  }

  return {
    get visibleCatalog() {
      return visibleCatalog;
    },
    get warnings() {
      return warnings;
    },
    get libraryFilter() {
      return libraryFilter;
    },
    set libraryFilter(v: TemplateLibraryFilter) {
      libraryFilter = v;
    },
    get categoryFilter() {
      return categoryFilter;
    },
    set categoryFilter(v: TemplateCategory | "all") {
      categoryFilter = v;
    },
    get searchQuery() {
      return searchQuery;
    },
    set searchQuery(v: string) {
      searchQuery = v;
    },
    get selectedItem() {
      return selectedItem;
    },
    get studioMode() {
      return studioMode;
    },
    set studioMode(v: "instantiate" | "studio") {
      studioMode = v;
      if (v === "studio" && selectedItem && !draftDefinition) {
        openInStudio(selectedItem.definition);
      } else if (v === "instantiate" && selectedItem) {
        selectDefinition(selectedItem.definition);
      }
    },
    get focusPreview() {
      return focusPreview;
    },
    set focusPreview(v: boolean) {
      focusPreview = v;
    },
    get draftDefinition() {
      return draftDefinition;
    },
    get rawDraftJson() {
      return rawDraftJson;
    },
    get rawDraftParseError() {
      return rawDraftParseError;
    },
    get canUndo() {
      return canUndo;
    },
    get canRedo() {
      return canRedo;
    },
    get formInputs() {
      return formInputs;
    },
    get generatedResult() {
      return generatedResult;
    },
    get renderedPreview() {
      return renderedPreview;
    },
    get loading() {
      return loading;
    },
    get saving() {
      return saving;
    },
    get statusNotice() {
      return statusNotice;
    },
    get error() {
      return error;
    },
    get pendingDeleteWarning() {
      return pendingDeleteWarning;
    },
    clearError: () => {
      error = null;
    },
    clearDeleteWarning: () => {
      pendingDeleteWarning = null;
    },
    initialize,
    selectPreset,
    openInStudio,
    startBlankTemplate,
    applyStudioDefinition,
    loadRawDraftString,
    undo,
    redo,
    updateFormFieldValue,
    loadSampleInputs,
    addField,
    updateFieldAt,
    removeFieldAt,
    moveField,
    extractVariable,
    saveDraftAsPreset,
    discardStudioDraft,
    requestDeletePreset,
    confirmDeletePreset,
    toggleFavorite,
    toggleArchived,
    copyGeneratedOutput,
    exportGeneratedOutput,
    importFromRawJson,
    copyTemplateJson,
    dispose,
  };
}
