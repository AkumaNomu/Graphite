import {
  PAGE_FLOW_WIDTH,
  projectPageFlow,
} from "../../lib/atlas-vault/pageFlowCore.ts";
import {
  arrangeAtlasBoard,
  projectArrangementInputs,
} from "../../lib/atlas-vault/boardArrangeCore.ts";
import {
  containingBoardFrame,
  collapsedAncestor,
  fitFrameToContents,
  moveFrameSubtree,
  reparentMovedFrame,
} from "../../lib/atlas-vault/boardFrameCore.ts";
import {
  arrangeBoardItems,
  extractionPlacement,
  projectSupplementaryCards,
  supplementaryCardHeight,
  supplementaryCardWidth,
  translateBoardSelection,
} from "../../lib/atlas-vault/unifiedBoardCore.ts";
import {
  applyWheelGesture,
  panBoardBy,
  resolvePanArrowDelta,
  stepZoomLevel,
  zoomBoardAt,
} from "../../lib/atlas-vault/boardViewportCore.ts";
import type {
  BoardLayerVisibility,
  PageNodeDisplayMode,
} from "../../lib/atlas-vault/pageSpecCore.ts";
import {
  buildPageConnectionPatch,
  buildInstanceConnectionPatch,
  resetInstanceConnectionPatch,
  pageConnectionTarget,
} from "../../lib/atlas-vault/pageConnectionCore.ts";
import { onDestroy, onMount, tick, untrack } from "svelte";
import { RESOURCE_REGISTRY } from "../../lib/atlas-vault/contract.ts";
import {
  formatDesignTokenDraft,
  parseDesignTokenValue,
} from "../../lib/atlas-vault/designSystemCore.ts";
import {
  cullBlueprintGraphToViewport,
  projectBlueprintGraph,
  graphViewportTransform,
  type BlueprintGraphLens,
} from "../../lib/atlas-vault/graphProjectionCore.ts";
import {
  ATLAS_COLLECTIONS,
  deriveAtlasCollections,
  projectAtlasScopeGraph,
  resourcesInAtlasCollection,
  type AtlasCollectionId,
  type AtlasScope,
} from "../../lib/atlas-vault/atlasPresentationCore.ts";
import {
  blueprintPaletteCommandLens,
  buildBlueprintPaletteResults,
  boardSearchRows,
} from "../../lib/atlas-vault/commandPaletteCore.ts";
import { computeResourceListRange } from "../../lib/atlas-vault/resourceListCore.ts";
import {
  addBlueprintCompositionElement,
  compositionComponentIdentity,
  compositionField,
  findCompositionIncludingTemplates,
  extractCompositionRange,
  extractCollectionTemplate,
  extractCollectionTemplateRange,
  extractionStateBindings,
  componentVariantOptions,
  replaceComponentVariantReferences,
  resolveComponentVariant,
  componentPropOptions,
  componentSlotOptions,
  componentStateOptions,
  setComponentPropOverride,
  setComponentSlotOverride,
  setComponentStateBinding,
  setCompositionVariant,
  setCompositionVisibilityCondition,
  duplicateBlueprintCompositionElement,
  filterBoardElementKinds,
  isBlueprintCompositionTree,
  moveBlueprintCompositionElement,
  updateBlueprintCompositionElement,
  type BlueprintCompositionOperation,
} from "../../lib/atlas-vault/compositionCore.ts";
import {
  applyCollectionDraft,
  collectionHasState,
  collectionTemplateRows,
  readCollectionDraft,
  type CollectionDraft,
} from "../../lib/atlas-vault/collectionCore.ts";
import {
  removeBlueprintInteraction,
  updateBlueprintInteraction,
  updateBlueprintInteractionAction,
} from "../../lib/atlas-vault/interactionCore.ts";
import {
  mergeBlueprintResourceJson,
  type BlueprintMergeChoice,
} from "../../lib/atlas-vault/conflictMergeCore.ts";
import {
  blueprintResourceDraftKey,
  restoreBlueprintResourceDraft,
  retainBlueprintResourceDraft,
  type BlueprintStoredResourceDraft,
} from "../../lib/atlas-vault/resourceDraftCore.ts";
import { buildBlueprintRelationshipPatch } from "../../lib/atlas-vault/relationshipCore.ts";
import {
  editableBlueprintResourceFields,
  parseBlueprintResourceFieldsDraft,
} from "../../lib/atlas-vault/resourceFieldsCore.ts";
import { sanitizeSvgMarkup } from "../../lib/templates/escaping.ts";
import {
  classifyError,
  ApplicationError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  applyBlueprintResourcePatch,
  applyBlueprintResourcePatches,
  closeBlueprintVault,
  createBlueprintResource,
  deleteBlueprintResource,
  createBlueprintPageAndConnect,
  createBlueprintComponentAndExtract,
  inspectBlueprintConflict,
  initializeBlueprintVault,
  openBlueprintVault,
  pickBlueprintVaultDirectory,
  pollBlueprintVaultChanges,
  previewBlueprintVaultInitialization,
  readBlueprintAsset,
  replaceBlueprintAsset,
  readBlueprintLayout,
  readBlueprintBoard,
  readBlueprintSession,
  resolveBlueprintConflict,
  inspectBlueprintStagedOperation,
  resolveBlueprintStagedOperation,
  undoBlueprintResourceEdit,
  redoBlueprintResourceEdit,
  saveBlueprintLayout,
  saveBlueprintBoard,
  commitBlueprintBoardArrangement,
  setBlueprintEntryPage,
  saveBlueprintSession,
  type BlueprintConflictReview,
  type BlueprintBoardRead,
  type BlueprintBoard,
  type BlueprintResource,
  type BlueprintStagedOperationReview,
  type BlueprintSavedView,
  type BlueprintVisualGroup,
  type BlueprintVaultInitPreview,
  type BlueprintVaultManifest,
  type BlueprintVaultSnapshot,
} from "../../lib/ipc/vault.ts";

export function createBlueprintWorkspaceController(isActive: () => boolean) {
  type AtlasLocation = {
    readonly scope: AtlasScope;
    readonly identity: string;
  };

  type ResourceEditorDraft = {
    draftName: string;
    pageRouteDraft: string;
    pagePurposeDraft: string;
    pageAccessDraft: string;
    promptsDraft: string;
    pageStatesDraft: string;
    interactionsDraft: string;
    compositionDraft: string;
    componentFieldsDraft: string;
    tokenValueDraft: string;
    themeTokensDraft: string;
    assetPathDraft: string;
    assetTagsDraft: string;
    assetLicenseDraft: string;
    assetAttributionDraft: string;
    assetDescriptionDraft: string;
    relationshipFromDraft: string;
    relationshipToDraft: string;
    relationshipTypeDraft: string;
    genericResourceFieldsDraft: string;
  };

  let snapshot = $state<BlueprintVaultSnapshot | null>(null);
  let preview = $state<BlueprintVaultInitPreview | null>(null);
  let name = $state("");
  let id = $derived(
    name
      .toLowerCase()
      .trim()
      .replace(/[^a-z0-9._-]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 80),
  );
  let selectedIdentity = $state("");
  let hydratedDraftKey = "";
  let resourceDrafts = $state<
    Record<
      string,
      BlueprintStoredResourceDraft<
        ResourceEditorDraft,
        Readonly<Record<string, unknown>>
      >
    >
  >({});
  let draftBase = $state<{
    readonly identity: string;
    readonly fingerprint: string;
    readonly value: Readonly<Record<string, unknown>>;
  } | null>(null);
  let commandPaletteOpen = $state(false);
  let commandQuery = $state("");
  let commandIndex = $state(0);
  let commandOpener: HTMLElement | SVGElement | null = null;
  let commandInput: HTMLInputElement | undefined = $state();
  let quickCreateOpen = $state(false);
  let newResourceBoardPoint = $state<{ x: number; y: number } | null>(null);
  let navigationHistory = $state<string[]>([]);
  let atlasScope = $state<AtlasScope>("overview");
  let atlasBackHistory = $state<AtlasLocation[]>([]);
  let atlasForwardHistory = $state<AtlasLocation[]>([]);
  let atlasScopeTabs = $state<AtlasScope[]>(["overview"]);
  let scopeViewports = $state<
    Record<
      string,
      { readonly zoom: number; readonly panX: number; readonly panY: number }
    >
  >({});
  let selectedCollectionId = $state<AtlasCollectionId | "">("");
  let inspectorOpen = $state(false);
  let tabsRailOpen = $state(false);
  let openResourceTabs = $state<string[]>([]);
  let searchInput: HTMLInputElement | undefined = $state();
  let resourceListElement: HTMLDivElement | undefined = $state();
  let resourceListScrollTop = $state(0);
  let resourceListViewportHeight = $state(480);
  let draftName = $state("");
  let conflictReview = $state<BlueprintConflictReview | null>(null);
  let stagedReview = $state<BlueprintStagedOperationReview | null>(null);
  let mergeText = $state("");
  let mergeChoices = $state<Record<string, BlueprintMergeChoice>>({});
  let newButtonLabel = $state("");
  let newButtonTarget = $state("");
  let newComponentTarget = $state("");
  let componentPropName = $state("");
  let componentPropType = $state("string");
  let componentPropRequired = $state(false);
  let componentFieldsDraft = $state("{}");
  let tokenValueDraft = $state("");
  let themeTokensDraft = $state("");
  let assetPathDraft = $state("");
  let assetTagsDraft = $state("");
  let assetLicenseDraft = $state("");
  let assetAttributionDraft = $state("");
  let assetDescriptionDraft = $state("");
  let relationshipFromDraft = $state("");
  let relationshipToDraft = $state("");
  let relationshipTypeDraft = $state("");
  let genericResourceFieldsDraft = $state("{}");
  let pageStatesDraft = $state("");
  let pageRouteDraft = $state("");
  let pagePurposeDraft = $state("");
  let promptsDraft = $state("");
  let pageAccessDraft = $state("public");
  let interactionsDraft = $state("[]");
  let newInteractionSource = $state("");
  let newInteractionEvent = $state("activate");
  let newInteractionAction = $state("navigate");
  let newInteractionTarget = $state("");
  let compositionDraft = $state("[]");
  let newPrimitiveKind = $state("div");
  let newPrimitiveText = $state("");
  let primitiveCounter = 0;
  let newResourceName = $state("");
  let newResourceRoute = $state("");
  let quickCreateNameInput: HTMLInputElement | undefined = $state();
  let quickCreateReturnFocus: HTMLElement | null = null;
  let newComponentCategory = $state("navigation");
  let newComponentPurpose = $state("");
  let newResourceKind = $state("page");
  let newRelationshipTarget = $state("");
  let newResourceId = $derived(
    newResourceName
      .toLowerCase()
      .trim()
      .replace(/[^a-z0-9._/-]+/g, "-")
      .replace(/^[-/]+|[-/]+$/g, "")
      .slice(0, 100),
  );
  let query = $state("");
  let loading = $state(false);
  let error = $state<StructuredError | null>(null);
  let refreshNotice = $state("");
  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let polling = false;
  let graphZoom = $state(1);
  let graphPanX = $state(0);
  let graphPanY = $state(0);
  let resourceViewports = $state<
    Record<
      string,
      { readonly zoom: number; readonly panX: number; readonly panY: number }
    >
  >({});
  let assetPreview = $state<{
    readonly url: string;
    readonly mimeType: string;
    readonly path: string;
  } | null>(null);
  let assetLoading = $state(false);
  let graphFocus = $state(false);
  let canvasTool = $state<
    "select" | "pan" | "connect" | "insert" | "group" | "note"
  >("select");
  let spacePanning = $state(false);
  let minimapOpen = $state(false);
  let pageNodeMode = $state<PageNodeDisplayMode>("structural");
  let boardLayers = $state<BoardLayerVisibility>({
    navigation: true,
    components: true,
    assets: false,
    conditions: true,
  });
  let graphLens = $state<BlueprintGraphLens>("overview");
  let graphViewportSize = $state({ width: 1200, height: 720 });
  let graphViewportElement: HTMLDivElement | undefined = $state();
  const atlasCollections = $derived(
    deriveAtlasCollections(snapshot?.resources ?? []),
  );
  const currentCollectionResources = $derived(
    atlasScope !== "overview" &&
      atlasScope !== "composition" &&
      atlasScope !== "settings"
      ? resourcesInAtlasCollection(snapshot?.resources ?? [], atlasScope)
      : [],
  );
  let visibleDiagnostics = $derived.by(() => {
    const diagnostics = snapshot?.diagnostics ?? [];
    return [
      ...diagnostics.filter((item) => item.recoveryId),
      ...diagnostics.filter((item) => !item.recoveryId),
    ].slice(0, 12);
  });
  let layoutPositions = $state<
    Record<string, { readonly x: number; readonly y: number }>
  >({});
  let legacyPositions: Record<
    string,
    { readonly x: number; readonly y: number }
  > = {};
  let autoBoardPositions = $state<
    Record<string, { readonly x: number; readonly y: number }>
  >({});
  let boardPresentationReady = $state(false);
  let expandedBoardRows = $state<Record<string, boolean>>({});
  let collapsedFrames = $state<Record<string, boolean>>({});
  let boardElementTarget = $state("");
  let boardElementParent = $state<string | null>(null);
  let boardElementKind = $state("div");
  let boardElementName = $state("");
  let boardElementComponent = $state("");
  let boardElementAsset = $state("");
  let boardElementQuery = $state("");
  const boardElementOptions = $derived(
    filterBoardElementKinds(boardElementQuery),
  );
  let boardElementSaving = $state(false);
  let collectionEditor = $state<{
    identity: string;
    rowId: string;
    fingerprint: string;
    value: Readonly<Record<string, unknown>>;
    row: Readonly<Record<string, unknown>>;
    draft: CollectionDraft;
    field: "children" | "composition";
  } | null>(null);
  let collectionParents = $state<
    { row: Readonly<Record<string, unknown>>; draft: CollectionDraft }[]
  >([]);
  let collectionSaving = $state(false);
  let extraction = $state<{
    identity: string;
    rowId: string;
    label: string;
    name: string;
    fingerprint: string;
    value: Readonly<Record<string, unknown>>;
    mode: "row" | "template" | "templateRows";
    rowIds: readonly string[];
  } | null>(null);
  let extractionSaving = $state(false);
  let extractionInput: HTMLInputElement | undefined = $state();
  let variantEditor = $state<{
    identity: string;
    rowId: string;
    fingerprint: string;
    value: Readonly<Record<string, unknown>>;
    component: string;
    variantId: string;
    visibilityCondition: string;
  } | null>(null);
  let variantSaving = $state(false);
  let variantEditIndex = $state(-1);
  let variantEditTarget = $state("");
  let variantEditKind = $state<
    "update" | "props" | "action" | "hide" | "insertAfter"
  >("update");
  let variantEditValue = $state("");
  let overrideEditor = $state<{
    identity: string;
    rowId: string;
    fingerprint: string;
    value: Readonly<Record<string, unknown>>;
    component: string;
    category: "prop" | "slot" | "state";
    prop: string;
    text: string;
    reset: boolean;
  } | null>(null);
  let overrideSaving = $state(false);
  let collectionTemplateKind = $state("heading");
  let collectionTemplateName = $state("");
  let collectionTemplateComponent = $state("");
  let collectionTemplateAsset = $state("");
  let collectionInput: HTMLInputElement | undefined = $state();
  let boardElementInput: HTMLInputElement | undefined = $state();
  let connectionPicker = $state<{
    source: string;
    element: string;
    label: string;
    target: string;
    fingerprint: string;
    value: Readonly<Record<string, unknown>>;
    position: { x: number; y: number };
    createOnly: boolean;
    instancePath?: readonly string[];
  } | null>(null);
  let connectionQuery = $state("");
  let connectionCreateKind = $state<"" | "page" | "overlay">("");
  let connectionCreateName = $state("");
  let connectionCreateInput: HTMLInputElement | undefined = $state();
  const connectionCreateId = $derived(
    connectionCreateName
      .toLowerCase()
      .trim()
      .replace(/[^a-z0-9._/-]+/g, "-")
      .replace(/^[-/]+|[-/]+$/g, "")
      .slice(0, 100),
  );
  let connectionSaving = $state(false);
  let connectionInput: HTMLInputElement | undefined = $state();
  let savedViews = $state<BlueprintSavedView[]>([]);
  let visualGroups = $state<BlueprintVisualGroup[]>([]);
  let groupSelection = $state<string[]>([]);
  let boardCompositionClipboard: Record<string, unknown> | null = null;
  let groupSelectMode = $state(false);
  let newSavedViewName = $state("");
  let selectedSavedViewId = $state("");
  let newVisualGroupName = $state("");
  let graphNodeDrag: {
    readonly identity: string;
    readonly pointerId: number;
    readonly startX: number;
    readonly startY: number;
    readonly origins: Readonly<
      Record<string, { readonly x: number; readonly y: number }>
    >;
    readonly previous: typeof layoutPositions;
  } | null = null;
  let suppressGraphNodeClick = false;
  let frameDrag: {
    readonly id: string;
    readonly pointerId: number;
    readonly startX: number;
    readonly startY: number;
    readonly board: BlueprintBoardRead;
    readonly positions: typeof layoutPositions;
  } | null = null;
  let frameResize: {
    readonly id: string;
    readonly pointerId: number;
    readonly startX: number;
    readonly startY: number;
    readonly board: BlueprintBoardRead;
    readonly width: number;
    readonly height: number;
  } | null = null;
  let layoutSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let boardSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let boardRead = $state<BlueprintBoardRead | null>(null);
  let arrangement = $state.raw<{
    board: BlueprintBoard;
    handle: string;
    revision: number;
    fingerprint: string | null;
    camera: { zoom: number; panX: number; panY: number };
  } | null>(null);
  let arrangingBoard = $state(false);
  const boardFrames = $derived(
    arrangement?.board.frames ?? boardRead?.board.frames ?? [],
  );
  const displayedBoardPositions = $derived(
    arrangement?.board.positions ?? layoutPositions,
  );
  let boardDirty = false;
  let boardBlocked = false;
  let boardSavePromise: Promise<boolean> | null = null;
  let sessionSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let graphDrag = $state<{
    readonly pointerId: number;
    readonly x: number;
    readonly y: number;
    readonly panX: number;
    readonly panY: number;
  } | null>(null);

  const resources = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return [...(snapshot?.resources ?? [])]
      .filter(
        (resource) =>
          !q ||
          `${resource.kind} ${resource.id} ${resource.name} ${resource.relativePath}`
            .toLowerCase()
            .includes(q),
      )
      .sort(
        (a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name),
      );
  });
  const resourceRowHeight = 48;
  const resourceListOverscan = 8;
  const resourceListRange = $derived(
    computeResourceListRange(
      resources.length,
      resourceListScrollTop,
      resourceListViewportHeight,
      resourceRowHeight,
      resourceListOverscan,
    ),
  );
  const resourceListStart = $derived(resourceListRange.start);
  const resourceListEnd = $derived(resourceListRange.end);
  const visibleResources = $derived(
    resources.slice(resourceListStart, resourceListEnd),
  );
  const commandResults = $derived(
    buildBlueprintPaletteResults(
      snapshot?.resources ?? [],
      commandQuery,
    ).filter(
      (result) =>
        result.id.startsWith("resource:") ||
        result.id.startsWith("row:") ||
        [
          "create:page",
          "create:overlay",
          "create:component",
          "create:token",
          "focus",
          "lens:overview",
          "lens:pages",
          "lens:navigation",
          "lens:composition",
          "lens:components",
          "lens:design",
          "scope:skills",
          "undo",
          "redo",
        ].includes(result.id),
    ),
  );
  const inspectorReferenceGroups = $derived.by(() => {
    if (!snapshot || !selected) return [];
    const names = new Map(
      snapshot.resources.map((item) => [item.identity, item.name]),
    );
    const groups = new Map<string, { identity: string; name: string }[]>([
      ["Connected pages", []],
    ]);
    for (const identity of selected.references) {
      if (identity.startsWith("page:"))
        groups
          .get("Connected pages")
          ?.push({ identity, name: names.get(identity) ?? identity });
    }
    return [...groups].filter(([, links]) => links.length > 0);
  });
  const selected = $derived(
    snapshot?.resources.find(
      (resource) => resource.identity === selectedIdentity,
    ) ?? null,
  );
  const draftSourceChanged = $derived(
    Boolean(
      selected &&
      draftBase?.identity === selected.identity &&
      draftBase.fingerprint !== selected.fingerprint,
    ),
  );
  const conflictMerge = $derived.by(() => {
    if (
      !conflictReview?.baseResource ||
      !conflictReview.externalResource ||
      !conflictReview.intendedResource
    )
      return null;
    return mergeBlueprintResourceJson(
      conflictReview.baseResource,
      conflictReview.externalResource,
      conflictReview.intendedResource,
      mergeChoices,
    );
  });
  const unresolvedMergePaths = $derived(
    conflictMerge?.conflicts.filter((path) => !mergeChoices[path]) ?? [],
  );
  const openTabs = $derived(
    openResourceTabs
      .map((identity) =>
        snapshot?.resources.find((resource) => resource.identity === identity),
      )
      .filter((resource): resource is NonNullable<typeof resource> =>
        Boolean(resource && resource.kind === "page"),
      ),
  );
  const breadcrumbs = $derived(
    atlasScope === "overview"
      ? [{ identity: "scope:overview", name: snapshot?.name ?? "Project" }]
      : atlasScope === "composition"
        ? [
            { identity: "scope:overview", name: snapshot?.name ?? "Project" },
            { identity: "scope:pages", name: "Pages" },
            ...(selected ? [selected] : []),
          ]
        : [
            { identity: "scope:overview", name: snapshot?.name ?? "Project" },
            {
              identity: `scope:${atlasScope}`,
              name:
                atlasScope === "settings"
                  ? "Settings"
                  : (ATLAS_COLLECTIONS.find((item) => item.id === atlasScope)
                      ?.name ?? atlasScope),
            },
            ...(selected ? [selected] : []),
          ],
  );
  const pageChildren = $derived.by(() => {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return [];
    const value =
      selected.value[compositionField(selected.kind, selected.value)];
    return isBlueprintCompositionTree(value) ? value : [];
  });
  const pageInteractions = $derived.by(() =>
    selected?.kind === "page" && Array.isArray(selected.value.interactions)
      ? (selected.value.interactions as Record<string, unknown>[])
      : [],
  );
  const pageInteractionSources = $derived.by(() => {
    const sources: { id: string; label: string }[] = [];
    const visit = (items: readonly Record<string, unknown>[], prefix = "") => {
      for (const item of items) {
        if (typeof item.id === "string") {
          const label = String(
            (item.props as Record<string, unknown> | undefined)?.label ??
              (item.props as Record<string, unknown> | undefined)?.text ??
              item.type ??
              item.id,
          );
          sources.push({
            id: item.id,
            label: prefix ? `${prefix} / ${label}` : label,
          });
        }
        if (Array.isArray(item.children))
          visit(
            item.children as Record<string, unknown>[],
            prefix || String(item.type ?? ""),
          );
      }
    };
    visit(pageChildren);
    return sources;
  });
  const pageDetailsDirty = $derived(
    selected?.kind === "page" &&
      (pageRouteDraft.trim() !== String(selected.value.route ?? "") ||
        pagePurposeDraft !== String(selected.value.purpose ?? "") ||
        (!boardRead?.board.positions[selected.identity]?.parentFrameId &&
          pageAccessDraft !== String(selected.value.access ?? "public"))),
  );
  const selectedPageAccess = $derived.by(() => {
    if (!selected || selected.kind !== "page") return "public";
    const parentFrameId =
      boardRead?.board.positions[selected.identity]?.parentFrameId;
    const parentAccess = boardFrames.find(
      (frame) => frame.id === parentFrameId,
    )?.access;
    return String(
      parentAccess ??
        (parentFrameId ? "public" : (selected.value.access ?? "public")),
    );
  });
  const pageResources = $derived(
    (snapshot?.resources ?? []).filter((resource) => resource.kind === "page"),
  );
  const connectionTargets = $derived.by(() => {
    const query = connectionQuery.trim().toLowerCase();
    return pageResources.filter(
      (item) =>
        item.identity !== connectionPicker?.source &&
        (!query ||
          `${item.name} ${item.id} ${item.value.route ?? ""}`
            .toLowerCase()
            .includes(query)),
    );
  });
  const connectionPlan = $derived.by(() => {
    if (!connectionPicker) return null;
    const target = pageResources.find(
      (item) => item.identity === connectionPicker?.target,
    );
    if (!target) return null;
    const destination = {
      id: target.id,
      overlay: target.value.presentation === "overlay",
    };
    return connectionPicker.instancePath
      ? buildInstanceConnectionPatch(
          connectionPicker.value,
          connectionPicker.instancePath,
          destination,
        )
      : buildPageConnectionPatch(
          connectionPicker.value,
          connectionPicker.element,
          destination,
        );
  });
  const connectionResetPlan = $derived.by(() =>
    connectionPicker?.instancePath
      ? resetInstanceConnectionPatch(
          connectionPicker.value,
          connectionPicker.instancePath,
        )
      : null,
  );
  const connectionCreatePlan = $derived.by(() => {
    if (!connectionPicker || !connectionCreateKind || !connectionCreateId)
      return null;
    const destination = {
      id: connectionCreateId,
      overlay: connectionCreateKind === "overlay",
    };
    return connectionPicker.instancePath
      ? buildInstanceConnectionPatch(
          connectionPicker.value,
          connectionPicker.instancePath,
          destination,
        )
      : buildPageConnectionPatch(
          connectionPicker.value,
          connectionPicker.element,
          destination,
        );
  });
  const endpointResources = $derived(
    (snapshot?.resources ?? []).filter(
      (resource) => resource.kind === "endpoint",
    ),
  );
  const componentResources = $derived(
    (snapshot?.resources ?? []).filter(
      (resource) => resource.kind === "component",
    ),
  );
  const componentChoices = $derived(
    componentResources.flatMap((component) => [
      {
        key: component.identity,
        component,
        variantId: "",
        name: component.name,
      },
      ...componentVariantOptions(component.value.variants).map((variant) => ({
        key: `${component.identity}::variant:${encodeURIComponent(variant.id)}`,
        component,
        variantId: variant.id,
        name: `${component.name} · ${variant.name}`,
      })),
    ]),
  );
  function componentChoice(key: string) {
    return componentChoices.find((choice) => choice.key === key) ?? null;
  }
  const assetResources = $derived(
    (snapshot?.resources ?? []).filter((resource) => resource.kind === "asset"),
  );
  const relationshipTargets = $derived(
    (snapshot?.resources ?? []).filter(
      (resource) => resource.identity !== selectedIdentity,
    ),
  );
  const selectedEditable = $derived(
    selected && RESOURCE_REGISTRY.get(selected.kind)?.editable === true,
  );
  const genericResourceEditor = $derived(
    selectedEditable &&
      selected &&
      ![
        "page",
        "component",
        "token",
        "theme",
        "asset",
        "relationship",
      ].includes(selected.kind),
  );
  const graph = $derived.by(() => {
    const projected = projectBlueprintGraph(snapshot?.resources ?? []);
    return {
      ...projected,
      nodes: projected.nodes
        .filter((node) => node.kind !== "component")
        .map((node) => ({
          ...node,
          ...(layoutPositions[node.identity] ?? {}),
        })),
    };
  });
  const graphNodesById = $derived(
    new Map(graph.nodes.map((node) => [node.identity, node])),
  );
  const isPageFlow = $derived(
    atlasScope === "overview" || atlasScope === "pages",
  );
  const pageFlow = $derived.by(() =>
    isPageFlow
      ? projectPageFlow(
          snapshot?.resources ?? [],
          snapshot?.entry ?? undefined,
          { ...autoBoardPositions, ...displayedBoardPositions },
          expandedBoardRows,
          pageNodeMode,
        )
      : null,
  );
  const supplementaryProjection = $derived.by(() =>
    projectSupplementaryCards(
      snapshot?.resources ?? [],
      pageFlow?.nodes ?? [],
      boardFrames,
      displayedBoardPositions,
      autoBoardPositions,
    ),
  );
  $effect(() => {
    if (arrangement || !boardPresentationReady || !snapshot || !pageFlow)
      return;
    const next = { ...supplementaryProjection.remembered };
    for (const node of pageFlow.nodes) {
      if (!layoutPositions[node.page.identity] && !next[node.page.identity])
        next[node.page.identity] = { x: node.x, y: node.y };
    }
    if (Object.keys(next).length !== Object.keys(autoBoardPositions).length)
      autoBoardPositions = next;
  });
  const supplementaryCards = $derived.by(() =>
    atlasScope !== "overview"
      ? []
      : supplementaryProjection.cards.filter(
          (card) =>
            !collapsedAncestor(
              boardFrames,
              boardRead?.board.positions[card.resource.identity]?.parentFrameId,
              collapsedFrames,
            ) &&
            (arrangement ||
              !graphFocus ||
              card.resource.identity === selectedIdentity) &&
            (card.resource.identity === selectedIdentity ||
              (card.x * graphZoom + graphPanX < graphViewportSize.width + 100 &&
                (card.x + card.width) * graphZoom + graphPanX > -100 &&
                card.y * graphZoom + graphPanY <
                  graphViewportSize.height + 100 &&
                (card.y + card.height) * graphZoom + graphPanY > -100)),
        ),
  );
  const lensGraph = $derived(
    projectAtlasScopeGraph(graph, atlasScope, snapshot?.resources ?? []),
  );
  const visiblePageFlow = $derived.by(() => {
    if (!pageFlow) return null;
    const neighborhood =
      !arrangement && graphFocus && selectedIdentity
        ? new Set([selectedIdentity])
        : null;
    if (neighborhood) {
      for (const edge of pageFlow.edges) {
        if (edge.source === selectedIdentity) neighborhood.add(edge.target);
        if (edge.target === selectedIdentity) neighborhood.add(edge.source);
      }
    }
    const nodes = pageFlow.nodes.filter(
      (node) =>
        !collapsedAncestor(
          boardFrames,
          boardRead?.board.positions[node.page.identity]?.parentFrameId,
          collapsedFrames,
        ) &&
        (!neighborhood || neighborhood.has(node.page.identity)) &&
        (node.page.identity === selectedIdentity ||
          (node.x * graphZoom + graphPanX < graphViewportSize.width + 100 &&
            (node.x + PAGE_FLOW_WIDTH) * graphZoom + graphPanX > -100 &&
            node.y * graphZoom + graphPanY < graphViewportSize.height + 100 &&
            (node.y + node.height) * graphZoom + graphPanY > -100)),
    );
    const visible = new Set(nodes.map((node) => node.page.identity));
    const grouped = new Map<
      string,
      (typeof pageFlow.edges)[number] & { count: number }
    >();
    for (const edge of pageFlow.edges) {
      if (
        neighborhood &&
        (!neighborhood.has(edge.source) || !neighborhood.has(edge.target))
      )
        continue;
      const sourceFrame = collapsedAncestor(
        boardFrames,
        boardRead?.board.positions[edge.source]?.parentFrameId,
        collapsedFrames,
      );
      const targetFrame = collapsedAncestor(
        boardFrames,
        boardRead?.board.positions[edge.target]?.parentFrameId,
        collapsedFrames,
      );
      if (sourceFrame && sourceFrame.id === targetFrame?.id) continue;
      if (
        !sourceFrame &&
        !targetFrame &&
        !visible.has(edge.source) &&
        !visible.has(edge.target)
      )
        continue;
      if (!sourceFrame && !targetFrame) {
        grouped.set(edge.id, { ...edge, count: 1 });
        continue;
      }
      const x1 = sourceFrame ? sourceFrame.x + sourceFrame.width : edge.x1;
      const y1 = sourceFrame ? sourceFrame.y + 16 : edge.y1;
      const x2 = targetFrame ? targetFrame.x : edge.x2;
      const y2 = targetFrame ? targetFrame.y + 16 : edge.y2;
      const key = JSON.stringify([
        sourceFrame?.id ?? edge.source,
        targetFrame?.id ?? edge.target,
        edge.kind,
        x1,
        y1,
        x2,
        y2,
      ]);
      const existing = grouped.get(key);
      if (existing) {
        existing.count++;
        continue;
      }
      const curve = Math.max(45, Math.abs(x2 - x1) * 0.43);
      grouped.set(key, {
        ...edge,
        id: key,
        x1,
        y1,
        x2,
        y2,
        path: `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`,
        count: 1,
      });
    }
    const edges = [...grouped.values()].map((edge) =>
      edge.count > 1
        ? { ...edge, label: `${edge.label} · ${edge.count} links` }
        : edge,
    );
    return { ...pageFlow, nodes, edges, pageCount: pageFlow.nodes.length };
  });
  const graphTransform = $derived(
    graphViewportTransform(graphZoom, graphPanX, graphPanY),
  );
  const focusedGraph = $derived.by(() => {
    if (!graphFocus || !selectedIdentity) return lensGraph;
    const focused = new Set([selectedIdentity]);
    for (const edge of lensGraph.edges) {
      if (edge.source === selectedIdentity) focused.add(edge.target);
      if (edge.target === selectedIdentity) focused.add(edge.source);
    }
    return {
      ...lensGraph,
      nodes: lensGraph.nodes.filter((node) => focused.has(node.identity)),
      edges: lensGraph.edges.filter(
        (edge) => focused.has(edge.source) && focused.has(edge.target),
      ),
    };
  });
  const visibleGraph = $derived(
    cullBlueprintGraphToViewport(focusedGraph, {
      ...graphViewportSize,
      zoom: graphZoom,
      panX: graphPanX,
      panY: graphPanY,
    }),
  );
  const visibleGraphNodes = $derived(visibleGraph.nodes);
  const visibleGraphEdges = $derived(visibleGraph.edges);
  $effect(() => {
    const element = resourceListElement;
    if (!element) return;
    const syncViewport = () => {
      resourceListScrollTop = element.scrollTop;
      resourceListViewportHeight = element.clientHeight;
    };
    syncViewport();
    const observer = new ResizeObserver(syncViewport);
    observer.observe(element);
    return () => observer.disconnect();
  });
  $effect(() => {
    const element = graphViewportElement;
    if (!element) return;
    const syncViewport = () => {
      const rect = element.getBoundingClientRect();
      if (rect.width < 1 || rect.height < 1) return;
      graphViewportSize = {
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      };
    };
    syncViewport();
    const observer = new ResizeObserver(syncViewport);
    observer.observe(element);
    return () => observer.disconnect();
  });
  const visualGroupBounds = $derived.by(() =>
    visualGroups.flatMap((group) => {
      const members = visibleGraphNodes.filter((node) =>
        group.members.includes(node.identity),
      );
      if (members.length === 0) return [];
      const left = Math.min(...members.map((node) => node.x)) - 12;
      const top = Math.min(...members.map((node) => node.y)) - 28;
      const right = Math.max(...members.map((node) => node.x + 188)) + 12;
      const bottom = Math.max(...members.map((node) => node.y + 68)) + 12;
      return [
        {
          ...group,
          x: left,
          y: top,
          width: right - left,
          height: bottom - top,
        },
      ];
    }),
  );

  function captureResourceEditorDraft(): ResourceEditorDraft {
    return {
      draftName,
      pageRouteDraft,
      pagePurposeDraft,
      pageAccessDraft,
      promptsDraft,
      pageStatesDraft,
      interactionsDraft,
      compositionDraft,
      componentFieldsDraft,
      tokenValueDraft,
      themeTokensDraft,
      assetPathDraft,
      assetTagsDraft,
      assetLicenseDraft,
      assetAttributionDraft,
      assetDescriptionDraft,
      relationshipFromDraft,
      relationshipToDraft,
      relationshipTypeDraft,
      genericResourceFieldsDraft,
    };
  }

  function restoreResourceEditorDraft(draft: ResourceEditorDraft): void {
    draftName = draft.draftName;
    pageRouteDraft = draft.pageRouteDraft;
    pagePurposeDraft = draft.pagePurposeDraft;
    pageAccessDraft = draft.pageAccessDraft;
    promptsDraft = draft.promptsDraft;
    pageStatesDraft = draft.pageStatesDraft;
    interactionsDraft = draft.interactionsDraft;
    compositionDraft = draft.compositionDraft;
    componentFieldsDraft = draft.componentFieldsDraft;
    tokenValueDraft = draft.tokenValueDraft;
    themeTokensDraft = draft.themeTokensDraft;
    assetPathDraft = draft.assetPathDraft;
    assetTagsDraft = draft.assetTagsDraft;
    assetLicenseDraft = draft.assetLicenseDraft;
    assetAttributionDraft = draft.assetAttributionDraft;
    assetDescriptionDraft = draft.assetDescriptionDraft;
    relationshipFromDraft = draft.relationshipFromDraft;
    relationshipToDraft = draft.relationshipToDraft;
    relationshipTypeDraft = draft.relationshipTypeDraft;
    genericResourceFieldsDraft = draft.genericResourceFieldsDraft;
  }

  function resourceEditorDraftKey(
    vault: BlueprintVaultSnapshot | null,
    identity: string | undefined,
  ): string {
    return vault && identity
      ? blueprintResourceDraftKey(vault.rootPath, identity)
      : "";
  }

  function retainActiveResourceDraft(): void {
    if (!hydratedDraftKey || !draftBase) return;
    resourceDrafts = retainBlueprintResourceDraft(
      resourceDrafts,
      hydratedDraftKey,
      {
        draft: untrack(captureResourceEditorDraft),
        fingerprint: draftBase.fingerprint,
        value: draftBase.value,
      },
    );
  }

  $effect(() => {
    const nextDraftKey = resourceEditorDraftKey(snapshot, selected?.identity);
    const shouldHydrateDraft = nextDraftKey !== hydratedDraftKey;
    if (shouldHydrateDraft) {
      retainActiveResourceDraft();
      hydratedDraftKey = nextDraftKey;
      if (!selected || !nextDraftKey) {
        draftBase = null;
      } else {
        const savedDraft = restoreBlueprintResourceDraft(
          resourceDrafts,
          nextDraftKey,
        );
        draftBase = {
          identity: selected.identity,
          fingerprint: savedDraft?.fingerprint ?? selected.fingerprint,
          value: savedDraft?.value ?? selected.value,
        };
        if (savedDraft) restoreResourceEditorDraft(savedDraft.draft);
        else draftName = selected.name;
      }
    }
    if (
      !pageResources.some((resource) => resource.identity === newButtonTarget)
    ) {
      newButtonTarget =
        pageResources.find((resource) => resource.identity !== selectedIdentity)
          ?.identity ?? "";
    }
    if (!componentChoices.some((choice) => choice.key === newComponentTarget)) {
      newComponentTarget = componentChoices[0]?.key ?? "";
    }
    if (
      !relationshipTargets.some(
        (resource) => resource.identity === newRelationshipTarget,
      )
    ) {
      newRelationshipTarget = relationshipTargets[0]?.identity ?? "";
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "token"
    ) {
      tokenValueDraft = formatDesignTokenDraft(selected);
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "theme"
    ) {
      themeTokensDraft = JSON.stringify(selected.value.tokens ?? {}, null, 2);
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "asset"
    ) {
      assetPathDraft = String(selected.value.path ?? "");
      assetTagsDraft = Array.isArray(selected.value.tags)
        ? selected.value.tags.map(String).join(", ")
        : "";
      assetLicenseDraft = String(selected.value.license ?? "");
      assetAttributionDraft = String(selected.value.attribution ?? "");
      assetDescriptionDraft = String(selected.value.description ?? "");
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "page"
    ) {
      pageRouteDraft = String(selected.value.route ?? "");
      pagePurposeDraft = String(selected.value.purpose ?? "");
      pageAccessDraft = String(
        boardRead?.board.positions[selected.identity]?.parentFrameId
          ? (boardFrames.find(
              (frame) =>
                frame.id ===
                boardRead?.board.positions[selected.identity]?.parentFrameId,
            )?.access ?? "public")
          : (selected.value.access ?? "public"),
      );
      pageStatesDraft = Array.isArray(selected.value.states)
        ? JSON.stringify(
            selected.value.states.map((state) =>
              typeof state === "string" ? { name: state } : state,
            ),
            null,
            2,
          )
        : "";
      interactionsDraft = JSON.stringify(
        selected.value.interactions ?? [],
        null,
        2,
      );
      compositionDraft = JSON.stringify(
        selected.value[compositionField(selected.kind, selected.value)] ?? [],
        null,
        2,
      );
      promptsDraft = Array.isArray(selected.value.prompts)
        ? selected.value.prompts.map(String).join("\n")
        : String(selected.value.prompts ?? "");
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "component"
    ) {
      const componentFields = Object.fromEntries(
        [
          "props",
          "children",
          "slots",
          "variants",
          "sizes",
          "states",
          "events",
          "tokens",
          "assets",
          "accessibility",
          "implementation",
          "description",
        ]
          .filter((field) => field in selected.value)
          .map((field) => [field, selected.value[field]]),
      );
      componentFieldsDraft = JSON.stringify(componentFields, null, 2);
      promptsDraft = Array.isArray(selected.value.prompts)
        ? selected.value.prompts.map(String).join("\n")
        : String(selected.value.prompts ?? "");
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected?.kind === "relationship"
    ) {
      relationshipFromDraft = typedResourceReferenceIdentity(
        selected.value.from,
      );
      relationshipToDraft = typedResourceReferenceIdentity(selected.value.to);
      relationshipTypeDraft = String(
        selected.value.type ?? selected.value.label ?? "references",
      );
    }
    if (
      shouldHydrateDraft &&
      !restoreBlueprintResourceDraft(resourceDrafts, nextDraftKey) &&
      selected &&
      RESOURCE_REGISTRY.get(selected.kind)?.editable === true &&
      ![
        "page",
        "component",
        "token",
        "theme",
        "asset",
        "relationship",
      ].includes(selected.kind)
    ) {
      genericResourceFieldsDraft = JSON.stringify(
        editableBlueprintResourceFields(selected.value),
        null,
        2,
      );
    }
  });

  onMount(() => {
    const handleShortcut = (event: KeyboardEvent) => {
      if (!isActive() || arrangement) return;
      if (
        event.key === "Escape" &&
        (graphNodeDrag || frameDrag || frameResize)
      ) {
        event.preventDefault();
        if (graphNodeDrag) layoutPositions = graphNodeDrag.previous;
        if (frameDrag) {
          boardRead = frameDrag.board;
          layoutPositions = frameDrag.positions;
        }
        if (frameResize) boardRead = frameResize.board;
        graphNodeDrag = null;
        frameDrag = null;
        frameResize = null;
        suppressGraphNodeClick = true;
        setTimeout(() => {
          suppressGraphNodeClick = false;
        }, 0);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (snapshot) {
          commandPaletteOpen = true;
          commandQuery = "";
          commandIndex = 0;
          commandOpener =
            document.activeElement instanceof HTMLElement ||
            document.activeElement instanceof SVGElement
              ? document.activeElement
              : null;
          requestAnimationFrame(() => commandInput?.focus());
        } else {
          searchInput?.focus();
          searchInput?.select();
        }
      } else if (
        (event.ctrlKey || event.metaKey) &&
        event.key.toLowerCase() === "z" &&
        snapshot &&
        !commandPaletteOpen &&
        !quickCreateOpen &&
        !boardElementTarget &&
        !connectionPicker &&
        !conflictReview
      ) {
        const target = event.target as HTMLElement | null;
        if (
          target?.isContentEditable ||
          ["INPUT", "TEXTAREA", "SELECT"].includes(target?.tagName ?? "")
        )
          return;
        event.preventDefault();
        if (event.shiftKey ? snapshot.canRedo : snapshot.canUndo)
          void runResourceHistory(event.shiftKey ? "redo" : "undo");
      } else if (commandPaletteOpen && event.key === "Escape") {
        event.preventDefault();
        closeCommandPalette();
      } else if (
        commandPaletteOpen &&
        (event.key === "ArrowDown" || event.key === "ArrowUp")
      ) {
        event.preventDefault();
        const count = commandResults.length;
        if (count)
          commandIndex =
            (commandIndex + (event.key === "ArrowDown" ? 1 : -1) + count) %
            count;
      } else if (commandPaletteOpen && event.key === "Enter") {
        event.preventDefault();
        const first =
          commandResults[Math.min(commandIndex, commandResults.length - 1)];
        if (first) runCommand(first.id);
      } else if (
        (event.ctrlKey || event.metaKey) &&
        !event.altKey &&
        snapshot &&
        !commandPaletteOpen &&
        !quickCreateOpen &&
        !boardElementTarget &&
        !connectionPicker &&
        !conflictReview &&
        !["design", "assets", "components", "composition", "settings"].includes(
          atlasScope,
        )
      ) {
        const target = event.target as HTMLElement | null;
        if (
          target?.isContentEditable ||
          ["INPUT", "TEXTAREA", "SELECT"].includes(target?.tagName ?? "")
        )
          return;
        if (event.key === "=" || event.key === "+") {
          event.preventDefault();
          zoomGraphIn();
        } else if (event.key === "-" || event.key === "_") {
          event.preventDefault();
          zoomGraphOut();
        } else if (event.key === "0") {
          event.preventDefault();
          resetGraphZoom();
        }
      } else if (!event.ctrlKey && !event.metaKey && !event.altKey) {
        const target = event.target as HTMLElement | null;
        if (
          target?.isContentEditable ||
          ["INPUT", "TEXTAREA", "SELECT", "BUTTON"].includes(
            target?.tagName ?? "",
          ) ||
          target?.closest("[role='button']")
        )
          return;
        const boardActive =
          Boolean(snapshot) &&
          !commandPaletteOpen &&
          !quickCreateOpen &&
          !boardElementTarget &&
          !connectionPicker &&
          !conflictReview &&
          !["design", "assets", "components", "composition"].includes(
            atlasScope,
          );
        if (boardActive && event.key === " ") {
          event.preventDefault();
          if (!event.repeat) spacePanning = true;
          return;
        }
        if (boardActive && event.shiftKey) {
          if (event.code === "Digit1") {
            event.preventDefault();
            resetGraphViewport();
            return;
          }
          if (
            event.code === "Digit2" &&
            (selectedIdentity || groupSelection.length > 0)
          ) {
            event.preventDefault();
            fitGraphSelection();
            return;
          }
        }
        if (boardActive && !event.shiftKey) {
          if (event.key === "Home") {
            event.preventDefault();
            centerGraphOnEntry();
            return;
          }
          if (event.key.toLowerCase() === "m") {
            event.preventDefault();
            minimapOpen = !minimapOpen;
            scheduleSessionSave();
            return;
          }
        }
        if (
          boardActive &&
          !target?.closest(".graph-node, .visual-group-header")
        ) {
          const panDelta = resolvePanArrowDelta(event.key, event.shiftKey);
          if (panDelta) {
            event.preventDefault();
            const next = panBoardBy(
              { zoom: graphZoom, panX: graphPanX, panY: graphPanY },
              panDelta.dx,
              panDelta.dy,
            );
            graphPanX = next.panX;
            graphPanY = next.panY;
            scheduleSessionSave();
            return;
          }
        }
        if (event.shiftKey) return;
        const toolKeys: Readonly<Record<string, typeof canvasTool>> = {
          v: "select",
          h: "pan",
          c: "connect",
          a: "insert",
          g: "group",
          n: "note",
        };
        const tool = toolKeys[event.key.toLowerCase()];
        if (
          tool &&
          snapshot &&
          atlasScope !== "components" &&
          atlasScope !== "settings"
        ) {
          event.preventDefault();
          setCanvasTool(tool);
        }
      }
    };
    const handleKeyup = (event: KeyboardEvent) => {
      if (event.key === " ") spacePanning = false;
    };
    const handleWindowBlur = () => {
      spacePanning = false;
    };
    window.addEventListener("keydown", handleShortcut);
    window.addEventListener("keyup", handleKeyup);
    window.addEventListener("blur", handleWindowBlur);
    return () => {
      window.removeEventListener("keydown", handleShortcut);
      window.removeEventListener("keyup", handleKeyup);
      window.removeEventListener("blur", handleWindowBlur);
    };
  });

  function runCommand(id: string): void {
    const lens = blueprintPaletteCommandLens(id);
    commandPaletteOpen = false;
    if (id.startsWith("create:")) {
      openQuickCreate(id.slice("create:".length));
    } else if (id.startsWith("resource:")) {
      focusBoardResource(id.slice("resource:".length));
    } else if (id.startsWith("row:")) {
      const [encodedIdentity, encodedRow] = id.slice(4).split("|");
      if (encodedIdentity && encodedRow) {
        try {
          void focusBoardRow(
            decodeURIComponent(encodedIdentity),
            decodeURIComponent(encodedRow),
          );
        } catch (cause) {
          error = classifyError(cause, { source: "vault:search-row" });
        }
      }
    } else if (id === "scope:skills") {
      navigateAtlasScope("skills");
    } else if (lens) {
      if (lens === "overview" || lens === "all") {
        navigateAtlasScope("overview");
      } else if (lens === "navigation") {
        navigateAtlasScope("pages");
      } else if (lens === "composition") {
        navigateAtlasScope(
          selected?.kind === "page" ? "composition" : "layouts",
        );
      } else if (lens === "tokens") {
        navigateAtlasScope("design");
      } else if (lens === "assets") {
        navigateAtlasScope("assets");
      } else if (lens === "architecture") {
        navigateAtlasScope("layouts");
      } else if (lens === "requirements") {
        navigateAtlasScope("documentation");
      } else {
        navigateAtlasScope(lens);
      }
    } else if (id === "focus") {
      graphFocus = !graphFocus;
    } else if (id === "undo" || id === "redo") {
      void runResourceHistory(id);
    }
  }

  function openQuickCreate(
    requestedKind?: string,
    boardPoint?: { readonly x: number; readonly y: number },
  ): void {
    if (!snapshot) return;
    quickCreateReturnFocus =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    newResourceKind =
      requestedKind === "overlay" ||
      requestedKind === "component" ||
      requestedKind === "token" ||
      requestedKind === "theme"
        ? requestedKind
        : "page";
    newResourceName = "";
    newResourceRoute = "";
    newResourceBoardPoint = boardPoint ? { ...boardPoint } : null;
    error = null;
    quickCreateOpen = true;
    void tick().then(() => quickCreateNameInput?.focus());
  }

  function cancelQuickCreate(): void {
    quickCreateOpen = false;
    const returnFocus = quickCreateReturnFocus;
    quickCreateReturnFocus = null;
    void tick().then(() => returnFocus?.focus());
  }

  function scopeForResourceKind(kind: string): AtlasScope {
    if (kind === "page" || kind === "flow") return "pages";
    if (kind === "component" || kind === "instance") return "components";
    if (kind === "layout" || kind === "module") return "layouts";
    if (["tokenCollection", "theme", "token"].includes(kind)) return "design";
    if (kind === "asset") return "assets";
    if (["model", "endpoint", "data"].includes(kind)) return "data";
    if (["state", "relationship"].includes(kind)) return "behavior";
    return "documentation";
  }

  function rememberAtlasLocation(): void {
    const viewport = { zoom: graphZoom, panX: graphPanX, panY: graphPanY };
    if (selectedIdentity) {
      resourceViewports = {
        ...resourceViewports,
        [selectedIdentity]: viewport,
      };
    } else {
      scopeViewports = { ...scopeViewports, [atlasScope]: viewport };
    }
  }

  function restoreAtlasLocation(location: AtlasLocation): void {
    atlasScope = location.scope;
    selectedIdentity = location.identity;
    inspectorOpen = Boolean(location.identity);
    selectedCollectionId =
      location.scope === "overview" || location.scope === "settings"
        ? ""
        : location.scope === "composition"
          ? "pages"
          : location.scope;
    graphLens =
      location.scope === "overview" || location.scope === "settings"
        ? "overview"
        : location.scope === "composition" || location.scope === "layouts"
          ? "composition"
          : location.scope;
    const viewport =
      (location.identity && resourceViewports[location.identity]) ||
      scopeViewports[location.scope];
    graphZoom = viewport?.zoom ?? 1;
    graphPanX = viewport?.panX ?? 0;
    graphPanY = viewport?.panY ?? 0;
    if (
      location.scope !== "overview" &&
      location.scope !== "composition" &&
      location.scope !== "settings"
    ) {
      selectedCollectionId = location.scope;
      if (!atlasScopeTabs.includes(location.scope)) {
        atlasScopeTabs = [...atlasScopeTabs, location.scope].slice(-12);
      }
    }
    scheduleSessionSave();
  }

  function enterAtlasCollection(collectionId: AtlasCollectionId): void {
    if (atlasScope === collectionId && !selectedIdentity) return;
    rememberAtlasLocation();
    atlasBackHistory = [
      ...atlasBackHistory,
      { scope: atlasScope, identity: selectedIdentity },
    ].slice(-40);
    atlasForwardHistory = [];
    selectedCollectionId = collectionId;
    if (!atlasScopeTabs.includes(collectionId)) {
      atlasScopeTabs = [...atlasScopeTabs, collectionId].slice(-12);
    }
    restoreAtlasLocation({ scope: collectionId, identity: "" });
    graphLens = collectionId === "layouts" ? "composition" : collectionId;
    graphFocus = false;
  }

  function navigateAtlasScope(scope: AtlasScope): void {
    if (
      scope !== "overview" &&
      scope !== "pages" &&
      scope !== "composition" &&
      scope !== "components" &&
      scope !== "design" &&
      scope !== "skills" &&
      scope !== "settings"
    )
      return;
    if (scope === "settings") {
      if (atlasScope === "settings") return;
      rememberAtlasLocation();
      atlasBackHistory = [
        ...atlasBackHistory,
        { scope: atlasScope, identity: selectedIdentity },
      ].slice(-40);
      atlasForwardHistory = [];
      restoreAtlasLocation({ scope: "settings", identity: "" });
      selectedCollectionId = "";
      graphFocus = false;
      inspectorOpen = false;
      return;
    }
    if (scope === "overview") {
      if (atlasScope === "overview" && !selectedIdentity) return;
      rememberAtlasLocation();
      atlasBackHistory = [
        ...atlasBackHistory,
        { scope: atlasScope, identity: selectedIdentity },
      ].slice(-40);
      atlasForwardHistory = [];
      restoreAtlasLocation({ scope: "overview", identity: "" });
      selectedCollectionId = "";
      return;
    }
    if (scope === "composition") {
      if (selected?.kind === "page") navigateResource(selected.identity);
      return;
    }
    enterAtlasCollection(scope);
  }

  function selectAtlasResource(identity: string): void {
    if (!snapshot?.resources.some((resource) => resource.identity === identity))
      return;
    selectedIdentity = identity;
    inspectorOpen = true;
  }

  function toggleBoardRow(identity: string, rowId: string): void {
    const key = JSON.stringify([identity, rowId]);
    expandedBoardRows = {
      ...expandedBoardRows,
      [key]: !expandedBoardRows[key],
    };
    scheduleSessionSave();
  }

  function openCollectionEditor(identity: string, rowId: string): void {
    const source = snapshot?.resources.find(
      (item) =>
        item.identity === identity &&
        (item.kind === "page" || item.kind === "component"),
    );
    if (!source) return;
    const base = draftBase?.identity === identity ? draftBase : source;
    const field = compositionField(source.kind, base.value);
    if (!isBlueprintCompositionTree(base.value[field] ?? [])) return;
    const row = compositionElementById(
      (base.value[field] ?? []) as Record<string, unknown>[],
      rowId,
    );
    const draft = row && readCollectionDraft(row);
    if (!row || !draft) {
      error = classifyError(
        new ApplicationError(
          "COLLECTION_UNSUPPORTED",
          "This collection contains unsupported fields. Edit them in Advanced JSON.",
        ),
        { source: "vault:collection" },
      );
      return;
    }
    collectionEditor = {
      identity,
      rowId,
      fingerprint: base.fingerprint,
      value: base.value,
      row,
      draft,
      field,
    };
    collectionParents = [];
    collectionTemplateKind = "heading";
    collectionTemplateName = "";
    collectionTemplateComponent = "";
    collectionTemplateAsset = "";
    error = null;
    void tick().then(() => collectionInput?.focus());
  }

  function addCollectionTemplateElement(): void {
    if (!collectionEditor || !collectionTemplateName.trim()) return;
    if (
      !filterBoardElementKinds("").some(
        ([kind]) => kind === collectionTemplateKind,
      )
    )
      return;
    const choice =
      collectionTemplateKind === "component"
        ? componentChoice(collectionTemplateComponent)
        : null;
    if (collectionTemplateKind === "component" && !choice) return;
    const asset = ["image", "svg"].includes(collectionTemplateKind)
      ? assetResources.find((item) => item.identity === collectionTemplateAsset)
      : null;
    if (["image", "svg"].includes(collectionTemplateKind) && !asset) return;
    const used = new Set<string>();
    const collect = (value: unknown): void => {
      if (Array.isArray(value)) {
        value.forEach(collect);
      } else if (value && typeof value === "object") {
        const item = value as Record<string, unknown>;
        if (typeof item.id === "string") used.add(item.id);
        collect(item.children);
        collect(item.itemTemplate);
      }
    };
    collect(collectionEditor.value[collectionEditor.field]);
    collect(collectionEditor.draft.templateChildren);
    for (const parent of collectionParents)
      collect(parent.draft.templateChildren);
    let id: string;
    do {
      primitiveCounter += 1;
      id = `item-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`;
    } while (used.has(id) || used.has(`${id}-item`));
    const row: Record<string, unknown> = choice
      ? {
          id,
          name: collectionTemplateName.trim(),
          component: { kind: "component", id: choice.component.id },
          props: {},
          ...(choice.variantId ? { variantId: choice.variantId } : {}),
        }
      : {
          id,
          type: collectionTemplateKind,
          props: ["image", "svg"].includes(collectionTemplateKind)
            ? { alt: collectionTemplateName.trim() }
            : { text: collectionTemplateName.trim() },
          ...(asset ? { asset: { kind: "asset", id: asset.id } } : {}),
        };
    if (
      [
        "div",
        "section",
        "group",
        "container",
        "stack",
        "row",
        "grid",
        "form",
        "card",
        "list",
      ].includes(collectionTemplateKind)
    )
      row.children = [];
    if (collectionTemplateKind === "collection") {
      row.children = [];
      row.itemTemplate = { id: `${id}-item`, name: "Item", children: [] };
    }
    collectionEditor.draft.templateChildren = [
      ...collectionEditor.draft.templateChildren,
      row,
    ];
    collectionTemplateName = "";
  }

  function editCollectionTemplateElement(
    id: string,
    operation: BlueprintCompositionOperation,
  ): void {
    if (!collectionEditor || collectionSaving) return;
    collectionEditor.draft.templateChildren = moveBlueprintCompositionElement(
      collectionEditor.draft.templateChildren,
      id,
      operation,
    );
  }

  function renameCollectionTemplateElement(id: string, name: string): void {
    if (!collectionEditor || collectionSaving || !name.trim()) return;
    collectionEditor.draft.templateChildren = updateBlueprintCompositionElement(
      collectionEditor.draft.templateChildren,
      id,
      (element) => {
        if (element.component !== undefined || typeof element.name === "string")
          return { ...element, name: name.trim() };
        const props =
          element.props &&
          typeof element.props === "object" &&
          !Array.isArray(element.props)
            ? (element.props as Record<string, unknown>)
            : {};
        return { ...element, props: { ...props, text: name.trim() } };
      },
    );
  }

  function openNestedCollection(id: string): void {
    if (!collectionEditor || collectionSaving) return;
    const row = compositionElementById(
      collectionEditor.draft.templateChildren,
      id,
    );
    const draft = row && readCollectionDraft(row);
    if (!row || !draft) {
      error = classifyError(
        new ApplicationError(
          "COLLECTION_UNSUPPORTED",
          "This collection contains unsupported fields. Edit them in Advanced JSON.",
        ),
        { source: "vault:collection" },
      );
      return;
    }
    collectionParents = [
      ...collectionParents,
      { row: collectionEditor.row, draft: collectionEditor.draft },
    ];
    collectionEditor = { ...collectionEditor, row, draft };
    error = null;
    void tick().then(() => collectionInput?.focus());
  }

  function cancelNestedCollection(): void {
    if (!collectionEditor || !collectionParents.length || collectionSaving)
      return;
    const parent = collectionParents[collectionParents.length - 1]!;
    collectionParents = collectionParents.slice(0, -1);
    collectionEditor = { ...collectionEditor, ...parent };
    error = null;
  }

  function closeCollectionEditor(): void {
    const editor = collectionEditor;
    collectionEditor = null;
    collectionParents = [];
    if (editor)
      void tick().then(() => {
        const suffix = `${encodeURIComponent(editor.identity)}-${encodeURIComponent(editor.rowId)}`;
        (
          document.getElementById(`component-collection-${suffix}`) ??
          document.getElementById(`board-row-menu-${suffix}`)
        )?.focus();
      });
  }

  async function saveCollectionEditor(): Promise<void> {
    if (!snapshot || !collectionEditor || collectionSaving) return;
    const editor = collectionEditor;
    if (collectionParents.length) {
      const parent = collectionParents[collectionParents.length - 1]!;
      const nestedId = typeof editor.row.id === "string" ? editor.row.id : "";
      const existingTemplate = editor.row.itemTemplate;
      if (!nestedId) return;
      const used = new Set<string>();
      const collect = (value: unknown): void => {
        if (Array.isArray(value)) {
          value.forEach(collect);
          return;
        }
        if (!value || typeof value !== "object") return;
        const item = value as Record<string, unknown>;
        if (typeof item.id === "string") used.add(item.id);
        collect(item.children);
        collect(item.itemTemplate);
      };
      collect(editor.value[editor.field]);
      collect(editor.draft.templateChildren);
      for (const ancestor of collectionParents)
        collect(ancestor.draft.templateChildren);
      let templateId = `${nestedId.slice(0, 80)}-item`;
      const stem = templateId;
      for (let suffix = 2; used.has(templateId); suffix++)
        templateId = `${stem}-${suffix}`;
      if (
        existingTemplate &&
        typeof existingTemplate === "object" &&
        !Array.isArray(existingTemplate) &&
        typeof (existingTemplate as Record<string, unknown>).id === "string"
      )
        templateId = (existingTemplate as Record<string, string>).id!;
      const updated = applyCollectionDraft(
        editor.row,
        editor.draft,
        templateId,
      );
      if (!updated) return;
      const draft = {
        ...parent.draft,
        templateChildren: updateBlueprintCompositionElement(
          parent.draft.templateChildren,
          nestedId,
          () => updated,
        ),
      };
      collectionParents = collectionParents.slice(0, -1);
      collectionEditor = { ...editor, row: parent.row, draft };
      error = null;
      return;
    }
    if (!isBlueprintCompositionTree(editor.value[editor.field] ?? [])) return;
    const children = (editor.value[editor.field] ?? []) as Record<
      string,
      unknown
    >[];
    const used = new Set<string>();
    const collect = (value: unknown): void => {
      if (Array.isArray(value)) {
        value.forEach(collect);
        return;
      }
      if (!value || typeof value !== "object") return;
      const item = value as Record<string, unknown>;
      if (typeof item.id === "string") used.add(item.id);
      collect(item.children);
      collect(item.itemTemplate);
    };
    collect(children);
    const stem = `${editor.rowId.slice(0, 80)}-item`;
    let templateId = stem;
    for (let suffix = 2; used.has(templateId); suffix++)
      templateId = `${stem}-${suffix}`;
    const updated = applyCollectionDraft(editor.row, editor.draft, templateId);
    if (!updated) return;
    const next = updateBlueprintCompositionElement(
      children,
      editor.rowId,
      () => updated,
    );
    collectionSaving = true;
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        editor.identity,
        editor.fingerprint,
        { [editor.field]: next },
        editor.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      const refreshed = result.snapshot.resources.find(
        (item) => item.identity === editor.identity,
      );
      if (refreshed && selectedIdentity === editor.identity) {
        draftBase = {
          identity: editor.identity,
          fingerprint: refreshed.fingerprint,
          value: refreshed.value,
        };
        retainActiveResourceDraft();
      }
      closeCollectionEditor();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:collection" });
    } finally {
      collectionSaving = false;
    }
  }

  async function editBoardRow(
    identity: string,
    rowId: string,
    operation: BlueprintCompositionOperation | "duplicate",
  ): Promise<void> {
    if (!snapshot) return;
    const source = snapshot.resources.find(
      (item) => item.identity === identity && item.kind === "page",
    );
    if (!source) return;
    const base = draftBase?.identity === identity ? draftBase : source;
    const children = base.value.children ?? [];
    if (!isBlueprintCompositionTree(children)) {
      error = classifyError(
        new ApplicationError(
          "COMPOSITION_INVALID",
          "The composition contains invalid rows. Repair it in Advanced JSON before editing.",
        ),
        { source: "vault:board-row" },
      );
      return;
    }
    const selectedRow = compositionElementById(children, rowId);
    if (!selectedRow) return;
    const interactions = Array.isArray(base.value.interactions)
      ? base.value.interactions
      : [];
    let patch: Readonly<Record<string, unknown>>;
    let focusId = rowId;
    if (operation === "duplicate") {
      const copied = duplicateBlueprintCompositionElement(
        children,
        interactions,
        rowId,
      );
      if (!copied) {
        error = classifyError(
          new ApplicationError(
            "COMPOSITION_INVALID",
            "Rows need unique IDs before they can be duplicated.",
          ),
          { source: "vault:board-row" },
        );
        return;
      }
      patch = {
        children: copied.children,
        ...(Array.isArray(base.value.interactions)
          ? { interactions: copied.interactions }
          : {}),
      };
      focusId = copied.newId;
    } else {
      const changed = moveBlueprintCompositionElement(
        children,
        rowId,
        operation,
      );
      if (operation === "remove") {
        const removed = subtreeElementIds(selectedRow);
        const isSourced = (item: unknown) => {
          if (!item || typeof item !== "object" || Array.isArray(item))
            return false;
          const rule = item as Record<string, unknown>;
          return (
            (typeof rule.source === "string" && removed.has(rule.source)) ||
            (Array.isArray(rule.sourcePath) &&
              typeof rule.sourcePath[0] === "string" &&
              removed.has(rule.sourcePath[0]))
          );
        };
        const count = interactions.filter(isSourced).length;
        if (
          count &&
          !window.confirm(
            `Delete this element and remove ${count} associated interaction${count === 1 ? "" : "s"}?`,
          )
        )
          return;
        patch = {
          children: changed,
          ...(Array.isArray(base.value.interactions)
            ? { interactions: interactions.filter((item) => !isSourced(item)) }
            : {}),
        };
        const rows =
          pageFlow?.nodes.find((node) => node.page.identity === identity)
            ?.rows ?? [];
        const index = rows.findIndex((row) => row.id === rowId);
        const depth = rows[index]?.depth ?? 0;
        let next = index + 1;
        while (next < rows.length && rows[next]!.depth > depth) next++;
        const following = rows[next]?.depth === depth ? rows[next] : undefined;
        let previous = index - 1;
        while (previous >= 0 && rows[previous]!.depth > depth) previous--;
        const prior =
          rows[previous]?.depth === depth ? rows[previous] : undefined;
        let parent = index - 1;
        while (parent >= 0 && rows[parent]!.depth >= depth) parent--;
        focusId = following?.id ?? prior?.id ?? rows[parent]?.id ?? "";
      } else patch = { children: changed };
    }
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        identity,
        base.fingerprint,
        patch,
        base.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      const updated = result.snapshot.resources.find(
        (item) => item.identity === identity,
      );
      if (updated && selectedIdentity === identity) {
        draftBase = {
          identity,
          fingerprint: updated.fingerprint,
          value: updated.value,
        };
        retainActiveResourceDraft();
      }
      await tick();
      const target = focusId
        ? `board-row-${encodeURIComponent(identity)}-${encodeURIComponent(focusId)}`
        : `board-add-section-${encodeURIComponent(identity)}`;
      document.getElementById(target)?.focus();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:board-row" });
    }
  }

  async function copyBoardCompositionRow(
    identity: string,
    rowId: string,
    cut = false,
  ): Promise<void> {
    const page = snapshot?.resources.find(
      (resource) => resource.identity === identity && resource.kind === "page",
    );
    const children = page?.value.children;
    if (!children || !isBlueprintCompositionTree(children)) return;
    const row = compositionElementById(children, rowId);
    if (!row) return;
    boardCompositionClipboard = structuredClone(row);
    if (cut) await editBoardRow(identity, rowId, "remove");
  }

  async function pasteBoardCompositionRow(): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component") ||
      !boardCompositionClipboard
    )
      return;
    const nextId = () =>
      `paste-${Date.now().toString(36)}-${(++primitiveCounter).toString(36)}`;
    const cloneWithFreshIds = (value: unknown): unknown => {
      if (Array.isArray(value)) return value.map(cloneWithFreshIds);
      if (!value || typeof value !== "object") return value;
      const object = value as Record<string, unknown>;
      return Object.fromEntries(
        Object.entries(object).map(([key, item]) => [
          key,
          key === "id" && typeof item === "string"
            ? nextId()
            : cloneWithFreshIds(item),
        ]),
      );
    };
    const clone = cloneWithFreshIds(boardCompositionClipboard) as Record<
      string,
      unknown
    >;
    await savePageChildren(
      addBlueprintCompositionElement(pageChildren, null, clone),
    );
  }

  function openBoardComponentDefinition(identity: string, rowId: string): void {
    const source = snapshot?.resources.find(
      (item) =>
        item.identity === identity &&
        (item.kind === "page" || item.kind === "component"),
    );
    const base = draftBase?.identity === identity ? draftBase : source;
    const ownerKind =
      source?.kind ??
      (identity.startsWith("component:") ? "component" : "page");
    const children = base
      ? base.value[compositionField(ownerKind, base.value)]
      : undefined;
    const row = isBlueprintCompositionTree(children)
      ? findCompositionIncludingTemplates(children, rowId)
      : null;
    const target = row && compositionComponentIdentity(row);
    if (
      !target ||
      !snapshot?.resources.some(
        (item) => item.identity === target && item.kind === "component",
      )
    ) {
      error = classifyError(
        new ApplicationError(
          "COMPONENT_MISSING",
          "The component definition is missing or invalid.",
        ),
        { source: "vault:component" },
      );
      return;
    }
    error = null;
    focusBoardResource(target);
  }

  function openExtraction(
    identity: string,
    rowId: string,
    label: string,
    mode: "row" | "template" | "templateRows" = "row",
    rowIds: readonly string[] = [rowId],
  ): void {
    const source = snapshot?.resources.find(
      (item) => item.identity === identity && item.kind === "page",
    );
    const base = draftBase?.identity === identity ? draftBase : source;
    let templateCollectionId: string | null = null;
    if (mode === "templateRows") {
      try {
        const parsed: unknown = JSON.parse(rowId);
        if (
          Array.isArray(parsed) &&
          parsed[0] === "template-preview" &&
          typeof parsed[1] === "string"
        )
          templateCollectionId = parsed[1];
      } catch {
        templateCollectionId = null;
      }
    }
    const row =
      base && isBlueprintCompositionTree(base.value.children)
        ? compositionElementById(
            base.value.children,
            mode === "templateRows" ? (templateCollectionId ?? "") : rowId,
          )
        : null;
    if (
      !base ||
      !row ||
      (mode === "row"
        ? rowIds.length === 1 &&
          !["div", "section", "group"].includes(String(row.type))
        : mode === "templateRows"
          ? row.type !== "collection" ||
            !isBlueprintCompositionTree(
              (row.itemTemplate as Record<string, unknown> | undefined)
                ?.children ?? [],
            ) ||
            rowIds.some((id) => {
              try {
                const parsed: unknown = JSON.parse(id);
                return (
                  !Array.isArray(parsed) ||
                  parsed[0] !== "template-preview" ||
                  parsed[1] !== templateCollectionId
                );
              } catch {
                return true;
              }
            })
          : row.type !== "collection" || !readCollectionDraft(row))
    )
      return;
    extraction = {
      identity,
      rowId,
      label,
      name: label,
      fingerprint: base.fingerprint,
      value: base.value,
      mode,
      rowIds,
    };
    error = null;
    void tick().then(() => {
      extractionInput?.focus();
      extractionInput?.select();
    });
  }

  function closeExtraction(): void {
    const current = extraction;
    extraction = null;
    if (current)
      void tick().then(() =>
        document
          .getElementById(
            `board-row-menu-${encodeURIComponent(current.identity)}-${encodeURIComponent(current.rowId)}`,
          )
          ?.focus(),
      );
  }

  async function saveExtraction(): Promise<void> {
    if (!snapshot || !extraction || extractionSaving || !extraction.name.trim())
      return;
    const draft = extraction;
    const name = draft.name.trim();
    const id = name
      .toLowerCase()
      .replace(/[^a-z0-9._-]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 80);
    if (
      !id ||
      snapshot.resources.some((item) => item.identity === `component:${id}`)
    ) {
      error = classifyError(
        new ApplicationError(
          "COMPONENT_ID_INVALID",
          "Choose a name that produces a unique component ID.",
        ),
        { source: "vault:extract" },
      );
      return;
    }
    if (!isBlueprintCompositionTree(draft.value.children ?? [])) return;
    const sourceRows = (draft.value.children ?? []) as Record<
      string,
      unknown
    >[];
    let templateCollectionId: string | null = null;
    if (draft.mode === "templateRows") {
      try {
        const parsed: unknown = JSON.parse(draft.rowId);
        if (Array.isArray(parsed) && typeof parsed[1] === "string")
          templateCollectionId = parsed[1];
      } catch {
        templateCollectionId = null;
      }
    }
    const row = compositionElementById(
      sourceRows,
      draft.mode === "templateRows"
        ? (templateCollectionId ?? "")
        : draft.rowId,
    );
    if (!row) return;
    primitiveCounter++;
    const instanceId = `instance-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`;
    const interactions = Array.isArray(draft.value.interactions)
      ? draft.value.interactions
      : [];
    if (
      draft.value.interactions !== undefined &&
      !Array.isArray(draft.value.interactions)
    ) {
      error = classifyError(
        new ApplicationError(
          "EXTRACTION_UNSUPPORTED",
          "The page interactions are not a supported list.",
        ),
        { source: "vault:extract" },
      );
      return;
    }
    const plan =
      draft.mode === "template"
        ? extractCollectionTemplate(
            sourceRows,
            interactions,
            draft.rowId,
            id,
            instanceId,
            name,
          )
        : draft.mode === "templateRows"
          ? templateCollectionId
            ? extractCollectionTemplateRange(
                sourceRows,
                interactions,
                templateCollectionId,
                draft.rowIds,
                id,
                instanceId,
                name,
              )
            : null
          : extractCompositionRange(
              sourceRows,
              interactions,
              draft.rowIds,
              id,
              instanceId,
              name,
            );
    if (!plan) {
      error = classifyError(
        new ApplicationError(
          "EXTRACTION_UNSUPPORTED",
          "The selected row or its interaction paths need repair before extraction.",
        ),
        { source: "vault:extract" },
      );
      return;
    }
    const statePlan = extractionStateBindings(plan.moved, draft.value.states);
    if (!statePlan) {
      error = classifyError(
        new ApplicationError(
          "EXTRACTION_STATE_UNSUPPORTED",
          "The selection contains an unsupported or undeclared state reference. Repair it before extraction.",
        ),
        { source: "vault:extract" },
      );
      return;
    }
    const extractedChildren = statePlan.states.length
      ? draft.mode === "template" || draft.mode === "templateRows"
        ? updateBlueprintCompositionElement(
            plan.children,
            draft.mode === "templateRows"
              ? (templateCollectionId ?? "")
              : draft.rowId,
            (item) => {
              const template = item.itemTemplate as Record<string, unknown>;
              const children = template.children as Record<string, unknown>[];
              return {
                ...item,
                itemTemplate: {
                  ...template,
                  children: updateBlueprintCompositionElement(
                    children,
                    instanceId,
                    (instance) => ({
                      ...instance,
                      stateBindings: statePlan.bindings,
                    }),
                  ),
                },
              };
            },
          )
        : updateBlueprintCompositionElement(
            plan.children,
            instanceId,
            (item) => ({ ...item, stateBindings: statePlan.bindings }),
          )
      : plan.children;
    extractionSaving = true;
    error = null;
    try {
      if (!(await flushBoardSave()) || !snapshot || !boardRead) return;
      const sourceNode = pageFlow?.nodes.find(
        (item) => item.page.identity === draft.identity,
      );
      if (!sourceNode)
        throw new ApplicationError(
          "EXTRACTION_SOURCE_MISSING",
          "The source card is not available on the board.",
        );
      const board = currentBoardDraft();
      const source = {
        identity: draft.identity,
        x: sourceNode.x,
        y: sourceNode.y,
        width: PAGE_FLOW_WIDTH,
        height: sourceNode.height,
      };
      const occupied = [
        ...(pageFlow?.nodes ?? []).map((item) => ({
          identity: item.page.identity,
          x: item.x,
          y: item.y,
          width: PAGE_FLOW_WIDTH,
          height: item.height,
        })),
        ...supplementaryProjection.cards.map((item) => ({
          identity: item.resource.identity,
          x: item.x,
          y: item.y,
          width: item.width,
          height: item.height,
        })),
      ];
      const position = extractionPlacement(
        source,
        occupied,
        board.frames,
        board.positions[draft.identity]?.parentFrameId ?? null,
      );
      if (!position)
        throw new ApplicationError(
          "EXTRACTION_NO_SPACE",
          "No free position was found for the component card.",
        );
      const componentIdentity = `component:${id}`;
      const result = await createBlueprintComponentAndExtract(
        snapshot.handle,
        {
          kind: "component",
          id,
          name,
          children: plan.moved,
          ...(statePlan.states.length ? { states: statePlan.states } : {}),
        },
        {
          identity: draft.identity,
          expectedFingerprint: draft.fingerprint,
          patch: {
            children: extractedChildren,
            ...(Array.isArray(draft.value.interactions)
              ? { interactions: plan.interactions }
              : {}),
          },
        },
        {
          ...board,
          positions: { ...board.positions, [componentIdentity]: position },
        },
        boardRead.fingerprint,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      if (result.stagedOperation?.status !== "complete") {
        if (result.stagedOperation)
          await inspectStagedOperation(result.stagedOperation.id, 0);
        refreshNotice =
          "Extraction is incomplete. Finish or restore the staged operation.";
        return;
      }
      const updated = result.snapshot.resources.find(
        (item) => item.identity === draft.identity,
      );
      if (updated && selectedIdentity === draft.identity) {
        draftBase = {
          identity: draft.identity,
          fingerprint: updated.fingerprint,
          value: updated.value,
        };
        retainActiveResourceDraft();
      }
      await refreshBoard(snapshot.handle);
      closeExtraction();
      focusBoardResource(componentIdentity);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:extract" });
    } finally {
      extractionSaving = false;
    }
  }

  function openVariantEditor(identity: string, rowId: string): void {
    const source = snapshot?.resources.find(
      (item) =>
        item.identity === identity &&
        (item.kind === "page" || item.kind === "component"),
    );
    const base = draftBase?.identity === identity ? draftBase : source;
    const ownerKind =
      source?.kind ??
      (identity.startsWith("component:") ? "component" : "page");
    const children = base
      ? base.value[compositionField(ownerKind, base.value)]
      : undefined;
    const row = isBlueprintCompositionTree(children)
      ? compositionElementById(children, rowId)
      : null;
    const component = row && compositionComponentIdentity(row);
    if (
      !base ||
      !row ||
      !component ||
      (row.variantId !== undefined && typeof row.variantId !== "string") ||
      !snapshot?.resources.some(
        (item) => item.identity === component && item.kind === "component",
      )
    ) {
      error = classifyError(
        new ApplicationError(
          "COMPONENT_MISSING",
          "The component definition or variant reference is missing or invalid.",
        ),
        { source: "vault:variant" },
      );
      return;
    }
    variantEditor = {
      identity,
      rowId,
      fingerprint: base.fingerprint,
      value: base.value,
      component,
      variantId: typeof row.variantId === "string" ? row.variantId : "",
      visibilityCondition:
        typeof row.visibilityCondition === "string"
          ? row.visibilityCondition
          : "",
    };
    error = null;
  }

  function closeVariantEditor(): void {
    const editor = variantEditor;
    variantEditor = null;
    if (editor)
      void tick().then(() =>
        document
          .getElementById(
            `board-row-menu-${encodeURIComponent(editor.identity)}-${encodeURIComponent(editor.rowId)}`,
          )
          ?.focus(),
      );
  }

  async function saveVariantEditor(): Promise<void> {
    if (!snapshot || !variantEditor || variantSaving) return;
    const editor = variantEditor;
    const ownerKind = editor.identity.startsWith("component:")
      ? "component"
      : "page";
    const field = compositionField(ownerKind, editor.value);
    const children = editor.value[field];
    if (!isBlueprintCompositionTree(children)) return;
    const row = compositionElementById(children, editor.rowId);
    if (!row || compositionComponentIdentity(row) !== editor.component) return;
    const component = snapshot.resources.find(
      (item) => item.identity === editor.component && item.kind === "component",
    );
    if (
      !component ||
      (editor.variantId &&
        editor.variantId !== row.variantId &&
        !componentVariantOptions(component.value.variants).some(
          (item) => item.id === editor.variantId,
        ))
    ) {
      error = classifyError(
        new ApplicationError(
          "VARIANT_MISSING",
          "The selected variant is no longer available.",
        ),
        { source: "vault:variant" },
      );
      return;
    }
    variantSaving = true;
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        editor.identity,
        editor.fingerprint,
        {
          [field]: updateBlueprintCompositionElement(
            children,
            editor.rowId,
            (item) =>
              setCompositionVisibilityCondition(
                setCompositionVariant(item, editor.variantId),
                editor.visibilityCondition,
              ),
          ),
        },
        editor.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      const refreshed = result.snapshot.resources.find(
        (item) => item.identity === editor.identity,
      );
      if (refreshed && selectedIdentity === editor.identity) {
        draftBase = {
          identity: editor.identity,
          fingerprint: refreshed.fingerprint,
          value: refreshed.value,
        };
        retainActiveResourceDraft();
      }
      closeVariantEditor();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:variant" });
    } finally {
      variantSaving = false;
    }
  }

  function openOverrideEditor(
    identity: string,
    rowId: string,
    category: "prop" | "slot" | "state" = "prop",
  ): void {
    const source = snapshot?.resources.find(
      (item) =>
        item.identity === identity &&
        (item.kind === "page" || item.kind === "component"),
    );
    const base = draftBase?.identity === identity ? draftBase : source;
    const ownerKind =
      source?.kind ??
      (identity.startsWith("component:") ? "component" : "page");
    const children = base
      ? base.value[compositionField(ownerKind, base.value)]
      : undefined;
    const row = isBlueprintCompositionTree(children)
      ? compositionElementById(children, rowId)
      : null;
    const component = row && compositionComponentIdentity(row);
    const definition = snapshot?.resources.find(
      (item) => item.identity === component && item.kind === "component",
    );
    if (
      !base ||
      !row ||
      !component ||
      !definition ||
      !(category === "prop"
        ? setComponentPropOverride(row, "", undefined)
        : category === "slot"
          ? setComponentSlotOverride(row, "", undefined)
          : setComponentStateBinding(row, "", undefined))
    ) {
      error = classifyError(
        new ApplicationError(
          "COMPONENT_MISSING",
          "The component definition or its overrides are missing or invalid.",
        ),
        { source: "vault:override" },
      );
      return;
    }
    const prop =
      (category === "prop"
        ? componentPropOptions(definition.value.props)
        : category === "slot"
          ? componentSlotOptions(definition.value.slots)
          : componentStateOptions(definition.value.states))[0]?.name ?? "";
    const props = ((category === "prop"
      ? row.props
      : category === "slot"
        ? row.slots
        : row.stateBindings) ?? {}) as Record<string, unknown>;
    overrideEditor = {
      identity,
      rowId,
      fingerprint: base.fingerprint,
      value: base.value,
      component,
      category,
      prop,
      text: Object.hasOwn(props, prop) ? JSON.stringify(props[prop]) : "",
      reset: !Object.hasOwn(props, prop),
    };
    error = null;
  }

  function selectOverrideProp(prop: string): boolean {
    if (!overrideEditor) return false;
    const children = overrideEditor.value.children;
    const row = isBlueprintCompositionTree(children)
      ? compositionElementById(children, overrideEditor.rowId)
      : null;
    const sourceOverrides =
      overrideEditor.category === "prop"
        ? row?.props
        : overrideEditor.category === "slot"
          ? row?.slots
          : row?.stateBindings;
    const props =
      sourceOverrides &&
      typeof sourceOverrides === "object" &&
      !Array.isArray(sourceOverrides)
        ? (sourceOverrides as Record<string, unknown>)
        : {};
    const hadOverride = Object.hasOwn(props, overrideEditor.prop);
    const originalText = hadOverride
      ? JSON.stringify(props[overrideEditor.prop])
      : "";
    if (
      (overrideEditor.reset === hadOverride ||
        (!overrideEditor.reset && overrideEditor.text !== originalText)) &&
      !window.confirm("Discard the unsaved override for this selection?")
    )
      return false;
    overrideEditor = {
      ...overrideEditor,
      prop,
      text: Object.hasOwn(props, prop) ? JSON.stringify(props[prop]) : "",
      reset: !Object.hasOwn(props, prop),
    };
    return true;
  }

  function closeOverrideEditor(): void {
    const editor = overrideEditor;
    overrideEditor = null;
    if (editor)
      void tick().then(() =>
        document
          .getElementById(
            `board-row-menu-${encodeURIComponent(editor.identity)}-${encodeURIComponent(editor.rowId)}`,
          )
          ?.focus(),
      );
  }

  async function saveOverrideEditor(): Promise<void> {
    if (!snapshot || !overrideEditor || overrideSaving) return;
    const editor = overrideEditor;
    const ownerKind = editor.identity.startsWith("component:")
      ? "component"
      : "page";
    const field = compositionField(ownerKind, editor.value);
    const children = editor.value[field];
    const row = isBlueprintCompositionTree(children)
      ? compositionElementById(children, editor.rowId)
      : null;
    const component = snapshot.resources.find(
      (item) => item.identity === editor.component && item.kind === "component",
    );
    if (
      !row ||
      compositionComponentIdentity(row) !== editor.component ||
      !component ||
      !(
        editor.category === "prop"
          ? componentPropOptions(component.value.props)
          : editor.category === "slot"
            ? componentSlotOptions(component.value.slots)
            : componentStateOptions(component.value.states)
      ).some((item) => item.name === editor.prop)
    ) {
      error = classifyError(
        new ApplicationError(
          "PROP_MISSING",
          "The component occurrence or declaration changed.",
        ),
        { source: "vault:override" },
      );
      return;
    }
    try {
      const value: unknown = editor.reset ? undefined : JSON.parse(editor.text);
      if (
        editor.category === "state" &&
        value !== undefined &&
        !componentStateOptions(editor.value.states).some(
          (item) => item.name === value,
        )
      )
        throw new Error("Choose a declared page state.");
      const updated =
        editor.category === "prop"
          ? setComponentPropOverride(row, editor.prop, value)
          : editor.category === "slot"
            ? setComponentSlotOverride(row, editor.prop, value)
            : setComponentStateBinding(row, editor.prop, value);
      if (!updated || !isBlueprintCompositionTree(children)) return;
      overrideSaving = true;
      error = null;
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        editor.identity,
        editor.fingerprint,
        {
          [field]: updateBlueprintCompositionElement(
            children,
            editor.rowId,
            () => updated,
          ),
        },
        editor.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      const refreshed = result.snapshot.resources.find(
        (item) => item.identity === editor.identity,
      );
      if (refreshed && selectedIdentity === editor.identity) {
        draftBase = {
          identity: editor.identity,
          fingerprint: refreshed.fingerprint,
          value: refreshed.value,
        };
        retainActiveResourceDraft();
      }
      closeOverrideEditor();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:override" });
    } finally {
      overrideSaving = false;
    }
  }

  function openBoardElement(
    identity: string,
    parentId: string | null = null,
  ): void {
    if (
      !snapshot?.resources.some(
        (item) =>
          item.identity === identity &&
          (item.kind === "page" || item.kind === "component"),
      )
    )
      return;
    selectedIdentity = identity;
    boardElementTarget = identity;
    boardElementParent = parentId;
    boardElementKind = "div";
    boardElementName = "";
    boardElementComponent = "";
    boardElementAsset = "";
    boardElementQuery = "";
    error = null;
    void tick().then(() => boardElementInput?.focus());
  }

  function addComponentToPage(
    pageIdentity: string,
    componentIdentity: string,
    parentId: string | null = null,
  ): void {
    const page = snapshot?.resources.find(
      (item) =>
        item.identity === pageIdentity &&
        (item.kind === "page" || item.kind === "component"),
    );
    const choice = componentChoice(componentIdentity);
    const component = choice?.component;
    if (
      !page ||
      !component ||
      page.identity === component.identity ||
      boardElementSaving
    )
      return;
    selectedIdentity = pageIdentity;
    boardElementTarget = pageIdentity;
    boardElementParent = parentId;
    boardElementKind = "component";
    boardElementName = choice.name;
    boardElementComponent = choice.key;
    boardElementQuery = "";
    void createBoardElement();
  }

  async function createBoardElement(): Promise<void> {
    if (
      !snapshot ||
      !boardElementTarget ||
      !boardElementName.trim() ||
      boardElementSaving
    )
      return;
    const identity = boardElementTarget;
    const source = snapshot.resources.find(
      (item) =>
        item.identity === identity &&
        (item.kind === "page" || item.kind === "component"),
    );
    if (!source) return;
    const base = draftBase?.identity === identity ? draftBase : source;
    const field = compositionField(source.kind, base.value);
    const existingChildren = base.value[field] ?? [];
    if (!isBlueprintCompositionTree(existingChildren)) {
      error = classifyError(
        new ApplicationError(
          "COMPOSITION_INVALID",
          "The composition contains invalid rows. Repair it in Advanced JSON before editing.",
        ),
        { source: "vault:create-board-element" },
      );
      return;
    }
    const children = existingChildren;
    if (
      boardElementParent &&
      !compositionElementById(children, boardElementParent)
    ) {
      error = classifyError(
        new ApplicationError(
          "ELEMENT_NOT_FOUND",
          "The parent element is no longer available.",
        ),
        { source: "vault:create-board-element" },
      );
      return;
    }
    primitiveCounter += 1;
    const type = boardElementKind;
    const choice =
      type === "component" ? componentChoice(boardElementComponent) : null;
    const component = choice?.component ?? null;
    const asset = ["image", "svg"].includes(type)
      ? assetResources.find((item) => item.identity === boardElementAsset)
      : null;
    if (
      (type === "component" && !component) ||
      (["image", "svg"].includes(type) && !asset) ||
      !filterBoardElementKinds("").some(([value]) => value === type)
    )
      return;
    const element: Record<string, unknown> = component
      ? {
          id: `instance-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`,
          name: boardElementName.trim(),
          component: { kind: "component", id: component.id },
          props: {},
          ...(choice?.variantId ? { variantId: choice.variantId } : {}),
        }
      : {
          id: `${type}-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`,
          type,
          props: ["image", "svg"].includes(type)
            ? { alt: boardElementName.trim() }
            : { text: boardElementName.trim() },
          ...(asset ? { asset: { kind: "asset", id: asset.id } } : {}),
        };
    if (
      [
        "div",
        "section",
        "group",
        "collection",
        "container",
        "stack",
        "row",
        "grid",
        "split",
        "scrollArea",
        "form",
        "card",
        "list",
        "table",
        "header",
        "navigation",
        "bottomNavigation",
        "tabs",
        "breadcrumbs",
        "modal",
        "drawer",
        "popover",
        "tooltip",
      ].includes(type)
    )
      element.children = [];
    if (type === "collection")
      element.itemTemplate = {
        id: `${String(element.id)}-item`,
        name: "Item",
        children: [],
      };
    const next = addBlueprintCompositionElement(
      children,
      boardElementParent,
      element,
    );
    error = null;
    boardElementSaving = true;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        identity,
        base.fingerprint,
        { [field]: next },
        base.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      if (boardElementParent)
        expandedBoardRows = {
          ...expandedBoardRows,
          [JSON.stringify([identity, boardElementParent])]: true,
        };
      if (boardElementParent) scheduleSessionSave();
      boardElementTarget = "";
      boardElementName = "";
      const updated = result.snapshot.resources.find(
        (item) => item.identity === identity,
      );
      if (updated && selectedIdentity === identity) {
        draftBase = {
          identity,
          fingerprint: updated.fingerprint,
          value: updated.value,
        };
        retainActiveResourceDraft();
      }
      await tick();
      document
        .getElementById(`board-add-section-${encodeURIComponent(identity)}`)
        ?.focus();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:create-board-element" });
    } finally {
      boardElementSaving = false;
    }
  }

  function focusBoardResource(identity: string): void {
    const resource = snapshot?.resources.find(
      (item) => item.identity === identity,
    );
    if (!resource) return;
    let parent = boardRead?.board.positions[identity]?.parentFrameId;
    const nextCollapsed = { ...collapsedFrames };
    const seen = new Set<string>();
    while (parent && !seen.has(parent)) {
      seen.add(parent);
      delete nextCollapsed[parent];
      parent = boardFrames.find((frame) => frame.id === parent)?.parentFrameId;
    }
    collapsedFrames = nextCollapsed;
    scheduleSessionSave();
    if (atlasScope !== "overview") navigateAtlasScope("overview");
    selectAtlasResource(identity);
    const page = pageFlow?.nodes.find(
      (item) => item.page.identity === identity,
    );
    const card = supplementaryProjection.cards.find(
      (item) => item.resource.identity === identity,
    );
    if (page)
      centerGraphOn(page.x + PAGE_FLOW_WIDTH / 2, page.y + page.height / 2);
    else if (card)
      centerGraphOn(card.x + card.width / 2, card.y + card.height / 2);
  }

  async function focusBoardRow(identity: string, rowId: string): Promise<void> {
    const resource = snapshot?.resources.find(
      (item) => item.identity === identity,
    );
    const row =
      resource && boardSearchRows(resource).find((item) => item.id === rowId);
    if (!resource || !row) return;
    expandedBoardRows = {
      ...expandedBoardRows,
      ...Object.fromEntries(
        row.ancestors.map((id) => [JSON.stringify([identity, id]), true]),
      ),
    };
    if (graphZoom < 0.5)
      setGraphZoom(0.7, {
        x: graphViewportSize.width / 2,
        y: graphViewportSize.height / 2,
      });
    focusBoardResource(identity);
    const page = pageFlow?.nodes.find(
      (item) => item.page.identity === identity,
    );
    const visibleRow = page?.rows.find((item) => item.id === rowId);
    if (page && visibleRow)
      centerGraphOn(page.x + PAGE_FLOW_WIDTH / 2, page.y + visibleRow.y);
    scheduleSessionSave();
    await tick();
    document
      .getElementById(
        `board-row-${encodeURIComponent(identity)}-${encodeURIComponent(rowId)}`,
      )
      ?.focus();
  }

  function navigateResource(identity: string): void {
    const resource = snapshot?.resources.find(
      (item) => item.identity === identity,
    );
    if (!resource) return;
    if (resource.kind !== "page") {
      focusBoardResource(identity);
      return;
    }
    const scope =
      resource.kind === "page"
        ? "composition"
        : scopeForResourceKind(resource.kind);
    if (identity === selectedIdentity && scope === atlasScope) {
      inspectorOpen = true;
      return;
    }
    rememberAtlasLocation();
    atlasBackHistory = [
      ...atlasBackHistory,
      { scope: atlasScope, identity: selectedIdentity },
    ].slice(-40);
    atlasForwardHistory = [];
    atlasScope = scope;
    selectedCollectionId =
      scope === "overview" || scope === "settings"
        ? ""
        : scope === "composition"
          ? "pages"
          : scope;
    const tabScope = scope === "composition" ? "pages" : scope;
    if (
      tabScope !== "overview" &&
      tabScope !== "settings" &&
      !atlasScopeTabs.includes(tabScope)
    ) {
      atlasScopeTabs = [...atlasScopeTabs, tabScope].slice(-12);
    }
    graphLens =
      scope === "overview" || scope === "settings"
        ? "overview"
        : scope === "composition" || scope === "layouts"
          ? "composition"
          : scope;
    inspectorOpen = true;
    if (
      (resource.kind === "page" || resource.kind === "component") &&
      !openResourceTabs.includes(identity)
    ) {
      openResourceTabs = [...openResourceTabs, identity].slice(-16);
    }
    activateResource(identity);
    scheduleSessionSave();
  }

  function updateResourceListViewport(event: Event): void {
    const element = event.currentTarget;
    if (!(element instanceof HTMLDivElement)) return;
    resourceListScrollTop = element.scrollTop;
    resourceListViewportHeight = element.clientHeight;
  }

  function resetResourceListScroll(): void {
    if (resourceListElement) resourceListElement.scrollTop = 0;
    resourceListScrollTop = 0;
  }

  function revealResourceInList(identity: string): void {
    const element = resourceListElement;
    const index = resources.findIndex(
      (resource) => resource.identity === identity,
    );
    if (!element || index < 0) return;
    const top = index * resourceRowHeight;
    const bottom = top + resourceRowHeight;
    if (top < element.scrollTop) element.scrollTop = top;
    else if (bottom > element.scrollTop + element.clientHeight) {
      element.scrollTop = bottom - element.clientHeight;
    }
    resourceListScrollTop = element.scrollTop;
  }

  function moveResourceListFocus(event: KeyboardEvent, identity: string): void {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const index = resources.findIndex(
      (resource) => resource.identity === identity,
    );
    const next = resources[index + (event.key === "ArrowDown" ? 1 : -1)];
    if (!next) return;
    event.preventDefault();
    focusBoardResource(next.identity);
    requestAnimationFrame(() => {
      document
        .getElementById(`vault-resource-${encodeURIComponent(next.identity)}`)
        ?.focus();
    });
  }

  function rememberCurrentViewport(): void {
    rememberAtlasLocation();
  }

  function activateResource(identity: string): void {
    selectedIdentity = identity;
    const viewport = resourceViewports[identity];
    graphZoom = viewport?.zoom ?? 1;
    graphPanX = viewport?.panX ?? 0;
    graphPanY = viewport?.panY ?? 0;
  }

  function closeResourceTab(identity: string): void {
    const nextTabs = openResourceTabs.filter((tab) => tab !== identity);
    openResourceTabs = nextTabs;
    if (selectedIdentity === identity) {
      rememberCurrentViewport();
      const next = nextTabs.at(-1) ?? "";
      if (next) navigateResource(next);
      else {
        selectedIdentity = "";
        inspectorOpen = false;
      }
    }
    scheduleSessionSave();
  }

  function navigateBack(): void {
    if (atlasBackHistory.length > 0) {
      const previous = atlasBackHistory.at(-1)!;
      atlasBackHistory = atlasBackHistory.slice(0, -1);
      atlasForwardHistory = [
        ...atlasForwardHistory,
        { scope: atlasScope, identity: selectedIdentity },
      ].slice(-40);
      rememberAtlasLocation();
      restoreAtlasLocation(previous);
      return;
    }
    while (navigationHistory.length > 0) {
      const previous = navigationHistory.at(-1) ?? "";
      navigationHistory = navigationHistory.slice(0, -1);
      if (
        snapshot?.resources.some((resource) => resource.identity === previous)
      ) {
        rememberCurrentViewport();
        activateResource(previous);
        if (!openResourceTabs.includes(previous)) {
          openResourceTabs = [...openResourceTabs, previous].slice(-16);
        }
        scheduleSessionSave();
        return;
      }
    }
  }

  function navigateForward(): void {
    if (atlasForwardHistory.length === 0) return;
    const next = atlasForwardHistory.at(-1)!;
    atlasForwardHistory = atlasForwardHistory.slice(0, -1);
    atlasBackHistory = [
      ...atlasBackHistory,
      { scope: atlasScope, identity: selectedIdentity },
    ].slice(-40);
    rememberAtlasLocation();
    restoreAtlasLocation(next);
  }

  async function openSelectedDirectory(): Promise<void> {
    error = null;
    preview = null;
    loading = true;
    boardPresentationReady = false;
    autoBoardPositions = {};
    expandedBoardRows = {};
    try {
      const path = await pickBlueprintVaultDirectory();
      if (!path) return;
      snapshot = await openBlueprintVault(path);
      selectedIdentity = "";
      inspectorOpen = false;
      atlasScope = "overview";
      atlasBackHistory = [];
      atlasForwardHistory = [];
      atlasScopeTabs = ["overview"];
      selectedCollectionId = "";
      openResourceTabs = [];
      resourceViewports = {};
      await restoreVaultPresentation(snapshot.handle);
      startWatching(snapshot.handle);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:open" });
    } finally {
      loading = false;
    }
  }

  async function prepareNewVault(): Promise<void> {
    error = null;
    preview = null;
    if (!name.trim() || !id) return;
    loading = true;
    try {
      const path = await pickBlueprintVaultDirectory();
      if (!path) return;
      const manifest: BlueprintVaultManifest = {
        format: "graphite.blueprint",
        version: 1,
        id,
        name: name.trim(),
        platforms: [],
      };
      preview = await previewBlueprintVaultInitialization(path, manifest);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:preview-create" });
    } finally {
      loading = false;
    }
  }

  async function createVault(): Promise<void> {
    if (!preview || preview.existingFiles.length > 0) return;
    if (
      !window.confirm(
        `Create ${preview.filesToCreate.join(", ")} in ${preview.rootPath}?`,
      )
    )
      return;
    loading = true;
    boardPresentationReady = false;
    autoBoardPositions = {};
    expandedBoardRows = {};
    error = null;
    try {
      snapshot = await initializeBlueprintVault(
        preview.rootPath,
        preview.manifest,
      );
      preview = null;
      selectedIdentity = "";
      await restoreVaultPresentation(snapshot.handle);
      startWatching(snapshot.handle);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:create" });
    } finally {
      loading = false;
    }
  }

  async function createSkillResource(
    skillName: string,
  ): Promise<string | null> {
    if (!snapshot || !skillName.trim()) return null;
    const trimmed = skillName.trim();
    const stem =
      trimmed
        .toLowerCase()
        .replace(/[^a-z0-9._-]+/g, "-")
        .replace(/^-+|-+$/g, "")
        .slice(0, 64) || "skill";
    const existing = new Set(snapshot.resources.map((r) => r.id));
    let id = `skill-${stem}`;
    for (let i = 2; existing.has(id); i += 1) {
      id = `skill-${stem}-${i}`;
    }
    error = null;
    try {
      const result = await createBlueprintResource(snapshot.handle, {
        kind: "documentation",
        id,
        name: trimmed,
        category: "skill",
        content: `# ${trimmed}\n\n## Rules\n- Describe the rules and conventions for this skill.\n`,
      });
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return null;
      }
      return result.identity;
    } catch (cause) {
      error = classifyError(cause, { source: "vault:skill-create" });
      return null;
    }
  }

  async function saveSkillResource(
    skill: BlueprintResource,
    patch: Record<string, unknown>,
  ): Promise<BlueprintResource | null> {
    if (!snapshot) return null;
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        skill.identity,
        skill.fingerprint,
        patch,
        skill.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return null;
      }
      return (
        snapshot.resources.find(
          (resource) => resource.identity === skill.identity,
        ) ?? null
      );
    } catch (cause) {
      error = classifyError(cause, { source: "vault:skill-save" });
      return null;
    }
  }

  async function saveResourcePatch(
    patch: Readonly<Record<string, unknown>>,
  ): Promise<void> {
    if (!snapshot || !selected) return;
    error = null;
    try {
      const base =
        draftBase?.identity === selected.identity ? draftBase : selected;
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        selected.identity,
        base.fingerprint,
        patch,
        base.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      if (!result.conflict) {
        const updatedBase = result.snapshot.resources.find(
          (resource) => resource.identity === selected.identity,
        );
        if (updatedBase) {
          draftBase = {
            identity: updatedBase.identity,
            fingerprint: updatedBase.fingerprint,
            value: updatedBase.value,
          };
          retainActiveResourceDraft();
        }
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:edit-resource" });
    }
  }

  async function deleteSelectedResource(
    identity = selectedIdentity,
  ): Promise<void> {
    if (!snapshot || !identity) return;
    const target = snapshot.resources.find(
      (resource) => resource.identity === identity,
    );
    if (
      !target ||
      target.stale ||
      RESOURCE_REGISTRY.get(target.kind)?.editable !== true
    )
      return;
    const referrers = snapshot.reverseReferences[target.identity] ?? [];
    const warning = referrers.length
      ? `\n\n${referrers.length} resource(s) reference it. Those references will remain and show diagnostics.`
      : "";
    if (
      !window.confirm(
        `Delete ${target.kind} “${target.name}”? Undo is available until this vault is closed.${warning}`,
      )
    )
      return;
    error = null;
    try {
      snapshot = await deleteBlueprintResource(
        snapshot.handle,
        target.identity,
        target.fingerprint,
      );
      selectedIdentity = snapshot.resources[0]?.identity ?? "";
      draftBase = null;
      scheduleSessionSave();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:delete-resource" });
    }
  }

  function canDeleteResource(identity: string): boolean {
    const resource = snapshot?.resources.find(
      (item) => item.identity === identity,
    );
    return (
      !!resource &&
      !resource.stale &&
      RESOURCE_REGISTRY.get(resource.kind)?.editable === true &&
      snapshot?.entry !== identity
    );
  }

  async function runResourceHistory(direction: "undo" | "redo"): Promise<void> {
    if (!snapshot) return;
    if (!(await flushBoardSave())) return;
    error = null;
    try {
      const result =
        direction === "undo"
          ? await undoBlueprintResourceEdit(snapshot.handle)
          : await redoBlueprintResourceEdit(snapshot.handle);
      snapshot = result.snapshot;
      reconcileSessionResources();
      await refreshBoard(snapshot.handle);
      scheduleSessionSave();
      if (result.conflict) {
        refreshNotice = "History edit conflicted with an external file change.";
      }
    } catch (cause) {
      error = classifyError(cause, { source: `vault:${direction}` });
    }
  }

  async function createResource(): Promise<void> {
    if (!snapshot || !newResourceName.trim() || !newResourceId) return;
    const boardPoint = newResourceBoardPoint;
    error = null;
    try {
      if (boardPoint && !(await flushBoardSave())) return;
      if (!snapshot) return;
      const kind = newResourceKind === "overlay" ? "page" : newResourceKind;
      const resource: Record<string, unknown> = {
        kind,
        id: newResourceId,
        name: newResourceName.trim(),
      };
      if (kind === "page" || kind === "component") resource.children = [];
      if (kind === "token") resource.value = "";
      if (kind === "theme") resource.tokens = {};
      if (newResourceKind === "overlay") resource.presentation = "overlay";
      else if (newResourceKind === "page" && newResourceRoute.trim())
        resource.route = `/${newResourceRoute.trim().replace(/^\/+/, "")}`;
      const result = await createBlueprintResource(snapshot.handle, resource);
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      if (result.stagedOperation?.status !== "complete") {
        if (result.stagedOperation)
          await inspectStagedOperation(result.stagedOperation.id, 0);
        refreshNotice =
          "Creation is incomplete. Finish or restore the staged operation.";
        return;
      }
      rememberCurrentViewport();
      const created = result.snapshot.resources.find(
        (resource) => resource.identity === result.identity,
      );
      if (created) {
        if (boardPoint) {
          const width =
            created.kind === "page"
              ? PAGE_FLOW_WIDTH
              : supplementaryCardWidth(created.kind);
          const height =
            created.kind === "page"
              ? 180
              : supplementaryCardHeight(created.kind);
          const x = boardPoint.x - width / 2;
          const y = boardPoint.y - height / 2;
          const parentFrameId = containingBoardFrame(
            boardRead?.board.frames ?? [],
            boardPoint.x,
            boardPoint.y,
          );
          layoutPositions = {
            ...layoutPositions,
            [result.identity]: { x, y },
          };
          boardRead = {
            ...(boardRead ?? {
              fingerprint: null,
              fromLegacy: false,
              board: { version: 1, positions: {}, frames: [] },
            }),
            board: {
              ...(boardRead?.board ?? {
                version: 1,
                positions: {},
                frames: [],
              }),
              positions: {
                ...(boardRead?.board.positions ?? {}),
                [result.identity]: { x, y, parentFrameId },
              },
            },
          };
          scheduleBoardSave();
          if (!(await flushBoardSave())) return;
        } else if (
          atlasScope === scopeForResourceKind(created.kind) &&
          atlasScope !== "pages"
        ) {
          selectAtlasResource(result.identity);
        } else {
          rememberCurrentViewport();
          atlasScope = "overview";
          selectedCollectionId = "";
          graphLens = "overview";
          selectAtlasResource(result.identity);
          await tick();
          focusBoardResource(result.identity);
        }
      }
      if (!openResourceTabs.includes(result.identity)) {
        openResourceTabs = [...openResourceTabs, result.identity].slice(-16);
      }
      scheduleSessionSave();
      newResourceName = "";
      newResourceRoute = "";
      newComponentPurpose = "";
      quickCreateOpen = false;
      if (created?.kind === "page") {
        await tick();
        document
          .getElementById(
            `board-add-section-${encodeURIComponent(created.identity)}`,
          )
          ?.focus();
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:create-resource" });
    }
  }

  async function compareConflict(conflictId: string): Promise<void> {
    if (!snapshot) return;
    error = null;
    try {
      conflictReview = await inspectBlueprintConflict(
        snapshot.handle,
        conflictId,
      );
      mergeChoices = {};
      if (
        conflictReview.baseResource &&
        conflictReview.externalResource &&
        conflictReview.intendedResource
      ) {
        mergeText = JSON.stringify(
          mergeBlueprintResourceJson(
            conflictReview.baseResource,
            conflictReview.externalResource,
            conflictReview.intendedResource,
          ).merged,
          null,
          2,
        );
      } else {
        mergeText = conflictReview.intendedResource
          ? JSON.stringify(conflictReview.intendedResource, null, 2)
          : conflictReview.intendedContent;
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:compare-conflict" });
    }
  }

  function chooseConflictMerge(
    path: string,
    choice: BlueprintMergeChoice,
  ): void {
    const nextChoices = { ...mergeChoices, [path]: choice };
    mergeChoices = nextChoices;
    if (
      !conflictReview?.baseResource ||
      !conflictReview.externalResource ||
      !conflictReview.intendedResource
    )
      return;
    mergeText = JSON.stringify(
      mergeBlueprintResourceJson(
        conflictReview.baseResource,
        conflictReview.externalResource,
        conflictReview.intendedResource,
        nextChoices,
      ).merged,
      null,
      2,
    );
  }

  async function resolveConflict(
    resolution: "reload" | "merge",
  ): Promise<void> {
    if (!snapshot || !conflictReview) return;
    const identity = conflictReview.identity;
    error = null;
    try {
      let mergedResource: Readonly<Record<string, unknown>> | undefined;
      if (resolution === "merge") {
        const parsed: unknown = JSON.parse(mergeText);
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
          throw new Error("Merged resource must be a JSON object.");
        }
        mergedResource = parsed as Record<string, unknown>;
      }
      const result = await resolveBlueprintConflict(
        snapshot.handle,
        conflictReview.id,
        resolution,
        mergedResource,
      );
      snapshot = result.snapshot;
      if (!result.conflict) {
        if (identity === "board:layout") {
          boardDirty = false;
          boardBlocked = false;
          await refreshBoard(snapshot.handle);
        }
        const updatedBase = result.snapshot.resources.find(
          (resource) => resource.identity === identity,
        );
        if (extraction?.identity === identity) {
          const children = updatedBase?.value.children;
          const row = isBlueprintCompositionTree(children)
            ? compositionElementById(children, extraction.rowId)
            : null;
          if (
            updatedBase &&
            row &&
            (extraction.mode === "template"
              ? row.type === "collection" && readCollectionDraft(row)
              : extraction.rowIds.length > 1 ||
                ["div", "section", "group"].includes(String(row.type)))
          )
            extraction = {
              ...extraction,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
            };
          else
            error = classifyError(
              new ApplicationError(
                "EXTRACTION_SOURCE_CHANGED",
                "The selected source row was removed or changed.",
              ),
              { source: "vault:extract" },
            );
        }
        if (overrideEditor?.identity === identity) {
          const children = updatedBase?.value.children;
          const row = isBlueprintCompositionTree(children)
            ? compositionElementById(children, overrideEditor.rowId)
            : null;
          if (
            updatedBase &&
            row &&
            compositionComponentIdentity(row) === overrideEditor.component &&
            (overrideEditor.category === "prop"
              ? setComponentPropOverride(row, "", undefined)
              : overrideEditor.category === "slot"
                ? setComponentSlotOverride(row, "", undefined)
                : setComponentStateBinding(row, "", undefined))
          )
            overrideEditor = {
              ...overrideEditor,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
            };
          else
            error = classifyError(
              new ApplicationError(
                "COMPONENT_CHANGED",
                "The component occurrence was removed or changed. Review the override before closing.",
              ),
              { source: "vault:override" },
            );
        }
        if (variantEditor?.identity === identity) {
          const children = updatedBase?.value.children;
          const row = isBlueprintCompositionTree(children)
            ? compositionElementById(children, variantEditor.rowId)
            : null;
          if (
            updatedBase &&
            row &&
            compositionComponentIdentity(row) === variantEditor.component
          ) {
            variantEditor = {
              ...variantEditor,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
            };
          } else {
            error = classifyError(
              new ApplicationError(
                "COMPONENT_CHANGED",
                "The component occurrence was removed or changed. Review the selection before closing.",
              ),
              { source: "vault:variant" },
            );
          }
        }
        if (collectionEditor?.identity === identity) {
          const field = updatedBase
            ? compositionField(updatedBase.kind, updatedBase.value)
            : collectionEditor.field;
          const children = updatedBase?.value[field];
          const row = isBlueprintCompositionTree(children)
            ? compositionElementById(children, collectionEditor.rowId)
            : null;
          if (updatedBase && row && readCollectionDraft(row)) {
            collectionEditor = {
              ...collectionEditor,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
              row,
              field,
            };
          } else {
            error = classifyError(
              new ApplicationError(
                "COLLECTION_CHANGED",
                "The collection was removed or changed to an unsupported format. Copy your draft before closing the editor.",
              ),
              { source: "vault:collection" },
            );
          }
        }
        if (updatedBase) {
          if (connectionPicker?.source === identity)
            connectionPicker = {
              ...connectionPicker,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
            };
          const key = resourceEditorDraftKey(result.snapshot, identity);
          if (selected?.identity === identity) {
            draftBase = {
              identity: updatedBase.identity,
              fingerprint: updatedBase.fingerprint,
              value: updatedBase.value,
            };
            retainActiveResourceDraft();
          } else {
            const storedDraft = restoreBlueprintResourceDraft(
              resourceDrafts,
              key,
            );
            if (storedDraft) {
              resourceDrafts = retainBlueprintResourceDraft(
                resourceDrafts,
                key,
                {
                  ...storedDraft,
                  fingerprint: updatedBase.fingerprint,
                  value: updatedBase.value,
                },
              );
            }
          }
        }
        refreshNotice =
          resolution === "reload"
            ? "Source reloaded; unsaved editor drafts were retained for review."
            : "Merged source saved; other unsaved editor drafts were retained.";
      }
      conflictReview = null;
      if (result.conflict) await compareConflict(result.conflict.id);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:resolve-conflict" });
    }
  }

  async function inspectStagedOperation(
    operationId: string,
    fileIndex = 0,
  ): Promise<void> {
    if (!snapshot) return;
    error = null;
    try {
      stagedReview = await inspectBlueprintStagedOperation(
        snapshot.handle,
        operationId,
        fileIndex,
      );
    } catch (cause) {
      error = classifyError(cause, {
        source: "vault:inspect-staged-operation",
      });
    }
  }

  async function resolveStagedOperation(
    resolution: "finish" | "restore",
  ): Promise<void> {
    if (!snapshot || !stagedReview) return;
    const operationId = stagedReview.operation.id;
    const fileIndex = stagedReview.selectedFile.index;
    error = null;
    try {
      const result = await resolveBlueprintStagedOperation(
        snapshot.handle,
        operationId,
        resolution,
      );
      snapshot = result.snapshot;
      reconcileSessionResources();
      await refreshBoard(snapshot.handle);
      scheduleSessionSave();
      if (result.conflict) {
        conflictReview = await inspectBlueprintConflict(
          snapshot.handle,
          result.conflict.id,
        );
        mergeText = conflictReview.intendedContent;
      }
      if (result.stagedOperation?.status === "partial") {
        await inspectStagedOperation(operationId, fileIndex);
      } else {
        stagedReview = null;
      }
    } catch (cause) {
      error = classifyError(cause, {
        source: "vault:resolve-staged-operation",
      });
    }
  }

  async function saveResourceName(): Promise<void> {
    if (!selected || draftName.trim() === selected.name) return;
    await saveResourcePatch({ name: draftName.trim() });
  }

  function typedResourceReferenceIdentity(value: unknown): string {
    if (!value || typeof value !== "object") return "";
    const reference = value as Record<string, unknown>;
    return typeof reference.kind === "string" &&
      typeof reference.id === "string"
      ? `${reference.kind}:${reference.id}`
      : "";
  }

  async function saveRelationshipFields(): Promise<void> {
    if (!selected || selected.kind !== "relationship") return;
    const patch = buildBlueprintRelationshipPatch(
      relationshipFromDraft,
      relationshipToDraft,
      relationshipTypeDraft,
    );
    if (!patch) {
      error = classifyError(
        new ApplicationError(
          "INVALID_RELATIONSHIP",
          "Choose valid source and destination resources.",
        ),
        { source: "vault:relationship" },
      );
      return;
    }
    await saveResourcePatch({ ...patch });
  }

  async function saveGenericResourceFields(): Promise<void> {
    const fields = parseBlueprintResourceFieldsDraft(
      genericResourceFieldsDraft,
    );
    if (!selected || !genericResourceEditor || !fields) {
      error = classifyError(
        new ApplicationError(
          "INVALID_RESOURCE_FIELDS",
          "Enter a JSON object of resource fields; kind, id, and name are edited separately.",
        ),
        { source: "vault:resource-fields" },
      );
      return;
    }
    await saveResourcePatch(fields);
  }

  async function previewAsset(): Promise<void> {
    if (!snapshot || !selected || selected.kind !== "asset") return;
    assetLoading = true;
    error = null;
    try {
      const asset = await readBlueprintAsset(
        snapshot.handle,
        selected.identity,
      );
      const data = Uint8Array.from(atob(asset.contentBase64), (char) =>
        char.charCodeAt(0),
      );
      let url: string;
      if (asset.mimeType === "image/svg+xml") {
        const source = new TextDecoder().decode(data);
        const safe = sanitizeSvgMarkup(source);
        url = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(safe)}`;
      } else {
        url = `data:${asset.mimeType};base64,${asset.contentBase64}`;
      }
      assetPreview = {
        url,
        mimeType: asset.mimeType,
        path: asset.relativePath,
      };
    } catch (cause) {
      error = classifyError(cause, { source: "vault:preview-asset" });
    } finally {
      assetLoading = false;
    }
  }

  async function replaceAsset(): Promise<void> {
    if (!snapshot || !selected || selected.kind !== "asset") return;
    error = null;
    try {
      const current = await readBlueprintAsset(
        snapshot.handle,
        selected.identity,
      );
      const updated = await replaceBlueprintAsset(
        snapshot.handle,
        selected.identity,
        current.fingerprint,
      );
      if (!updated) return;
      snapshot = updated;
      assetPreview = null;
      await previewAsset();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:replace-asset" });
    }
  }

  function beginGraphPan(event: PointerEvent): void {
    if (
      ["design", "assets", "components", "composition"].includes(atlasScope)
    ) {
      return;
    }
    const isMiddleMouse = event.button === 1;
    const isLeftMouse = event.button === 0;
    if (!isMiddleMouse && !isLeftMouse) return;

    const target = event.target as HTMLElement;
    const clickedInteractiveControl = Boolean(
      target.closest("button, input, select, a"),
    );
    if (clickedInteractiveControl) return;

    const panModeActive = canvasTool === "pan" || spacePanning || isMiddleMouse;
    const clickedNodeOrContent = Boolean(
      target.closest(".graph-node, .atlas-collection-card, .schematic-element"),
    );
    if (!panModeActive || clickedNodeOrContent) return;

    if (isMiddleMouse) event.preventDefault();
    graphDrag = {
      pointerId: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      panX: graphPanX,
      panY: graphPanY,
    };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function openConnectionPicker(
    sourceIdentity: string,
    elementId: string,
    label: string,
    proposedTarget = "",
    position?: { x: number; y: number },
    createOnly = false,
    instancePath?: readonly string[],
  ): void {
    const source = snapshot?.resources.find(
      (item) => item.identity === sourceIdentity && item.kind === "page",
    );
    if (!source) return;
    const base = draftBase?.identity === sourceIdentity ? draftBase : source;
    const targets = pageResources.filter(
      (item) => item.identity !== sourceIdentity,
    );
    const currentTarget = pageConnectionTarget(base.value, elementId);
    const preferred = proposedTarget || currentTarget;
    const target = targets.some((item) => item.identity === preferred)
      ? preferred!
      : (targets[0]?.identity ?? "");
    connectionPicker = {
      source: sourceIdentity,
      element: elementId,
      label,
      target,
      fingerprint: base.fingerprint,
      value: base.value,
      position: position ?? {
        x: (graphViewportSize.width / 2 - graphPanX) / graphZoom,
        y: (graphViewportSize.height / 2 - graphPanY) / graphZoom,
      },
      createOnly,
      ...(instancePath ? { instancePath } : {}),
    };
    connectionQuery = "";
    connectionCreateKind = "";
    connectionCreateName = label;
    error = null;
    void tick().then(() => connectionInput?.focus());
  }

  function setConnectionTarget(identity: string): void {
    if (connectionPicker)
      connectionPicker = { ...connectionPicker, target: identity };
  }

  function startConnectionCreation(kind: "page" | "overlay"): void {
    connectionCreateKind = kind;
    error = null;
    void tick().then(() => {
      connectionCreateInput?.focus();
      connectionCreateInput?.select();
    });
  }

  async function createConnectionDestination(): Promise<void> {
    if (
      !snapshot ||
      !connectionPicker ||
      !connectionCreateKind ||
      !connectionCreateName.trim() ||
      !connectionCreateId ||
      connectionSaving
    )
      return;
    const picker = connectionPicker;
    const plan = connectionCreatePlan;
    const createId = connectionCreateId;
    const createKind = connectionCreateKind;
    const createName = connectionCreateName.trim();
    if (!plan || !("patch" in plan)) return;
    connectionSaving = true;
    error = null;
    try {
      if (!(await flushBoardSave()) || !snapshot || !boardRead) return;
      const identity = `page:${createId}`;
      const board = currentBoardDraft();
      const parentFrameId = containingBoardFrame(
        board.frames,
        picker.position.x + PAGE_FLOW_WIDTH / 2,
        picker.position.y + 50,
      );
      const intendedBoard = {
        ...board,
        positions: {
          ...board.positions,
          [identity]: {
            x: picker.position.x,
            y: picker.position.y,
            parentFrameId,
          },
        },
      };
      const resource: Record<string, unknown> = {
        kind: "page",
        id: createId,
        name: createName,
        children: [],
      };
      if (createKind === "overlay") resource.presentation = "overlay";
      const result = await createBlueprintPageAndConnect(
        snapshot.handle,
        resource,
        {
          identity: picker.source,
          expectedFingerprint: picker.fingerprint,
          patch: plan.patch,
        },
        intendedBoard,
        boardRead.fingerprint,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      if (result.stagedOperation?.status !== "complete") {
        if (result.stagedOperation)
          await inspectStagedOperation(result.stagedOperation.id, 0);
        refreshNotice =
          "The connection is incomplete. Finish or restore the staged operation.";
        return;
      }
      await refreshBoard(snapshot.handle);
      connectionPicker = null;
      connectionCreateKind = "";
      focusBoardResource(identity);
      await tick();
      document
        .getElementById(`board-add-section-${encodeURIComponent(identity)}`)
        ?.focus();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:connect" });
    } finally {
      connectionSaving = false;
    }
  }

  function closeConnectionPicker(): void {
    const picker = connectionPicker;
    connectionPicker = null;
    if (picker)
      void tick().then(() =>
        document
          .getElementById(
            `board-port-${encodeURIComponent(picker.source)}-${encodeURIComponent(picker.element)}`,
          )
          ?.focus(),
      );
  }

  async function resetInstanceConnection(): Promise<void> {
    if (
      !snapshot ||
      !connectionPicker?.instancePath ||
      connectionSaving ||
      connectionResetPlan?.status !== "replace"
    )
      return;
    const picker = connectionPicker;
    connectionSaving = true;
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        picker.source,
        picker.fingerprint,
        connectionResetPlan.patch,
        picker.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        await compareConflict(result.conflict.id);
        return;
      }
      const updated = result.snapshot.resources.find(
        (item) => item.identity === picker.source,
      );
      if (updated && selectedIdentity === picker.source) {
        draftBase = {
          identity: picker.source,
          fingerprint: updated.fingerprint,
          value: updated.value,
        };
        retainActiveResourceDraft();
      }
      closeConnectionPicker();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:connect" });
    } finally {
      connectionSaving = false;
    }
  }

  async function connectPageElement(
    sourceIdentity: string,
    elementId: string,
    targetIdentity: string,
    label = "Action",
    approved = false,
  ): Promise<void> {
    if (!snapshot || sourceIdentity === targetIdentity || connectionSaving)
      return;
    const source = snapshot.resources.find(
      (item) => item.identity === sourceIdentity && item.kind === "page",
    );
    const target = snapshot.resources.find(
      (item) => item.identity === targetIdentity && item.kind === "page",
    );
    if (!source || !target) return;
    const picker =
      connectionPicker?.source === sourceIdentity &&
      connectionPicker.element === elementId
        ? connectionPicker
        : null;
    const base =
      picker ?? (draftBase?.identity === sourceIdentity ? draftBase : source);
    const destination = {
      id: target.id,
      overlay: target.value.presentation === "overlay",
    };
    const plan = picker?.instancePath
      ? buildInstanceConnectionPatch(
          base.value,
          picker.instancePath,
          destination,
        )
      : buildPageConnectionPatch(base.value, elementId, destination);
    if (!approved && plan.status !== "new") {
      openConnectionPicker(sourceIdentity, elementId, label, targetIdentity);
      return;
    }
    if (!("patch" in plan)) {
      error = classifyError(
        new ApplicationError(
          "INTERACTION_COMPLEX",
          "This action has multiple or non-navigation behaviors. Edit its interaction in the inspector.",
        ),
        { source: "vault:connect" },
      );
      return;
    }
    connectionSaving = true;
    error = null;
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        source.identity,
        base.fingerprint,
        plan.patch,
        base.value,
      );
      snapshot = result.snapshot;
      if (result.conflict) {
        if (!connectionPicker)
          openConnectionPicker(
            sourceIdentity,
            elementId,
            label,
            targetIdentity,
          );
        refreshNotice =
          "The page changed externally. Review the conflict before connecting.";
        await compareConflict(result.conflict.id);
        return;
      }
      const updated = result.snapshot.resources.find(
        (item) => item.identity === sourceIdentity,
      );
      if (updated && selectedIdentity === sourceIdentity) {
        draftBase = {
          identity: sourceIdentity,
          fingerprint: updated.fingerprint,
          value: updated.value,
        };
        retainActiveResourceDraft();
      }
      connectionPicker = null;
      await tick();
      document
        .getElementById(
          `board-port-${encodeURIComponent(sourceIdentity)}-${encodeURIComponent(elementId)}`,
        )
        ?.focus();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:connect" });
    } finally {
      connectionSaving = false;
    }
  }

  function moveGraphPan(event: PointerEvent): void {
    if (!graphDrag || graphDrag.pointerId !== event.pointerId) return;
    graphPanX = graphDrag.panX + event.clientX - graphDrag.x;
    graphPanY = graphDrag.panY + event.clientY - graphDrag.y;
  }

  function panGraphWithWheel(event: WheelEvent): void {
    if (["design", "assets", "components", "composition"].includes(atlasScope))
      return;
    if ((event.target as Element).closest("input, select, textarea")) return;
    event.preventDefault();
    const bounds = graphViewportElement?.getBoundingClientRect();
    const anchor = bounds
      ? { x: event.clientX - bounds.left, y: event.clientY - bounds.top }
      : { x: graphViewportSize.width / 2, y: graphViewportSize.height / 2 };
    const next = applyWheelGesture(
      { zoom: graphZoom, panX: graphPanX, panY: graphPanY },
      {
        deltaX: event.deltaX,
        deltaY: event.deltaY,
        deltaMode: event.deltaMode,
        ctrlKey: event.ctrlKey,
        metaKey: event.metaKey,
        shiftKey: event.shiftKey,
        viewportHeight: graphViewportSize.height,
        anchor,
      },
    );
    graphZoom = next.zoom;
    graphPanX = next.panX;
    graphPanY = next.panY;
    scheduleSessionSave();
  }

  function endGraphPan(): void {
    if (!graphDrag) return;
    graphDrag = null;
    scheduleSessionSave();
  }

  function viewportCenterAnchor(): { x: number; y: number } {
    return {
      x: graphViewportSize.width / 2,
      y: graphViewportSize.height / 2,
    };
  }

  function zoomGraphOut(): void {
    setGraphZoom(stepZoomLevel(graphZoom, "out"), viewportCenterAnchor());
  }

  function zoomGraphIn(): void {
    setGraphZoom(stepZoomLevel(graphZoom, "in"), viewportCenterAnchor());
  }

  function setGraphZoomPreset(zoom: number): void {
    setGraphZoom(zoom, viewportCenterAnchor());
  }

  function setGraphZoom(zoom: number, anchor: { x: number; y: number }): void {
    const result = zoomBoardAt(
      { zoom: graphZoom, panX: graphPanX, panY: graphPanY },
      zoom,
      anchor,
    );
    graphZoom = result.zoom;
    graphPanX = result.panX;
    graphPanY = result.panY;
    scheduleSessionSave();
  }

  function resetGraphViewport(): void {
    fitPageNodes([
      ...(pageFlow?.nodes ?? []),
      ...(atlasScope === "overview" ? supplementaryProjection.cards : []),
    ]);
  }

  function fitPageNodes(
    nodes: readonly { x: number; y: number; height: number; width?: number }[],
    persist = true,
  ): void {
    if (nodes.length) {
      let left = Infinity;
      let top = Infinity;
      let right = -Infinity;
      let bottom = -Infinity;
      for (const node of nodes) {
        left = Math.min(left, node.x);
        top = Math.min(top, node.y);
        right = Math.max(right, node.x + (node.width ?? PAGE_FLOW_WIDTH));
        bottom = Math.max(bottom, node.y + node.height);
      }
      const width = Math.max(1, graphViewportSize.width - 120);
      const height = Math.max(1, graphViewportSize.height - 190);
      const fit = Math.min(
        1.5,
        width / (right - left),
        height / (bottom - top),
      );
      graphZoom = fit;
      graphPanX =
        60 + (width - (right - left) * graphZoom) / 2 - left * graphZoom;
      graphPanY =
        110 + (height - (bottom - top) * graphZoom) / 2 - top * graphZoom;
      if (persist) scheduleSessionSave();
      return;
    }
    graphZoom = 1;
    graphPanX = 0;
    graphPanY = 0;
    if (persist) scheduleSessionSave();
  }

  function fitGraphSelection(): void {
    const identities = new Set(
      groupSelection.length ? groupSelection : [selectedIdentity],
    );
    fitPageNodes([
      ...(pageFlow?.nodes.filter((node) =>
        identities.has(node.page.identity),
      ) ?? []),
      ...supplementaryProjection.cards.filter((card) =>
        identities.has(card.resource.identity),
      ),
    ]);
  }

  function resetGraphZoom(): void {
    graphZoom = 1;
    scheduleSessionSave();
  }

  function centerGraphOn(x: number, y: number): void {
    graphPanX = graphViewportSize.width / 2 - x * graphZoom;
    graphPanY = graphViewportSize.height / 2 - y * graphZoom;
    scheduleSessionSave();
  }

  function centerGraphOnEntry(): void {
    const entry = pageFlow?.nodes.find(
      (node) => node.page.identity === pageFlow.entry,
    );
    if (entry)
      centerGraphOn(entry.x + PAGE_FLOW_WIDTH / 2, entry.y + entry.height / 2);
  }

  function setCanvasTool(tool: typeof canvasTool): void {
    canvasTool = tool;
    groupSelectMode = tool === "group";
    if (tool === "insert") openQuickCreate("page");
    if (tool === "note") void addCanvasNote();
  }

  async function addCanvasNote(): Promise<void> {
    let target = selected?.kind === "page" ? selected.identity : "";
    if (!target && pageFlow?.entry) target = pageFlow.entry;
    if (!target) target = pageFlow?.nodes[0]?.page.identity ?? "";
    if (!target) return;
    navigateResource(target);
    newPrimitiveKind = "text";
    newPrimitiveText = "Note";
    await tick();
    await addPagePrimitive();
    canvasTool = "select";
  }

  const canArrangeBoard = $derived(
    atlasScope === "overview" &&
      !!boardRead &&
      !boardBlocked &&
      !arrangingBoard &&
      !graphNodeDrag &&
      !frameDrag &&
      !frameResize &&
      (pageFlow?.nodes.length ?? 0) +
        supplementaryProjection.cards.length +
        boardFrames.length >
        1,
  );

  async function previewBoardArrangement(): Promise<boolean> {
    if (!canArrangeBoard || arrangement || !snapshot) return false;
    const handle = snapshot.handle;
    arrangingBoard = true;
    try {
      if (
        !(await flushBoardSave()) ||
        !boardRead ||
        snapshot?.handle !== handle ||
        atlasScope !== "overview" ||
        !pageFlow ||
        graphNodeDrag ||
        frameDrag ||
        frameResize
      )
        return false;
      const source = currentBoardDraft();
      const flow = pageFlow;
      const { cards, wires } = projectArrangementInputs(
        flow,
        supplementaryProjection.cards,
        snapshot.resources,
      );
      const board = arrangeAtlasBoard(
        source,
        cards,
        wires,
        flow.entry,
        graphViewportSize.width / Math.max(1, graphViewportSize.height),
      );
      if (!board) {
        refreshNotice =
          "The arranged board would exceed the canvas size limit.";
        return false;
      }
      arrangement = {
        board,
        handle,
        revision: snapshot.revision,
        fingerprint: boardRead.fingerprint,
        camera: { zoom: graphZoom, panX: graphPanX, panY: graphPanY },
      };
      fitPageNodes(
        [
          ...cards
            .filter(
              (card) =>
                !collapsedAncestor(
                  board.frames,
                  board.positions[card.identity]?.parentFrameId,
                  collapsedFrames,
                ),
            )
            .map((card) => ({ ...card, ...board.positions[card.identity] })),
          ...board.frames.filter(
            (frame) =>
              !collapsedAncestor(
                board.frames,
                frame.parentFrameId,
                collapsedFrames,
              ),
          ),
        ],
        false,
      );
      return true;
    } catch (cause) {
      error = classifyError(cause, { source: "vault:preview-auto-arrange" });
      return false;
    } finally {
      arrangingBoard = false;
    }
  }

  function cancelBoardArrangement(): void {
    if (!arrangement || arrangingBoard) return;
    const camera = arrangement.camera;
    arrangement = null;
    graphZoom = camera.zoom;
    graphPanX = camera.panX;
    graphPanY = camera.panY;
  }

  async function applyBoardArrangement(): Promise<void> {
    const preview = arrangement;
    if (!preview || arrangingBoard) return;
    if (
      snapshot?.handle !== preview.handle ||
      snapshot.revision !== preview.revision ||
      boardRead?.fingerprint !== preview.fingerprint ||
      boardDirty ||
      boardBlocked
    ) {
      cancelBoardArrangement();
      refreshNotice = "The vault changed. Preview Auto Arrange again.";
      return;
    }
    arrangingBoard = true;
    error = null;
    try {
      const result = await commitBlueprintBoardArrangement(
        preview.handle,
        preview.board,
        preview.fingerprint,
      );
      if (snapshot?.handle !== preview.handle) return;
      if (result.snapshot.revision >= snapshot.revision)
        snapshot = result.snapshot;
      if (result.stagedOperation?.status === "complete") {
        await refreshBoard(preview.handle);
        arrangement = null;
        scheduleSessionSave();
        refreshNotice =
          "Board arranged. Use Undo to restore the previous layout.";
      } else {
        arrangement = null;
        graphZoom = preview.camera.zoom;
        graphPanX = preview.camera.panX;
        graphPanY = preview.camera.panY;
        if (result.conflict) {
          boardBlocked = true;
          await compareConflict(result.conflict.id);
        } else if (result.stagedOperation) {
          await inspectStagedOperation(result.stagedOperation.id, 0);
        }
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:auto-arrange" });
      arrangement = null;
      graphZoom = preview.camera.zoom;
      graphPanX = preview.camera.panX;
      graphPanY = preview.camera.panY;
      await refreshBoard(preview.handle);
    } finally {
      arrangingBoard = false;
    }
  }

  function arrangeSelection(): void {
    if (boardBlocked || groupSelection.length < 2) return;
    const items = [
      ...(pageFlow?.nodes ?? []).map((node) => ({
        identity: node.page.identity,
        x: node.x,
        y: node.y,
        width: PAGE_FLOW_WIDTH,
        height: node.height,
      })),
      ...supplementaryProjection.cards.map((card) => ({
        identity: card.resource.identity,
        x: card.x,
        y: card.y,
        width: card.width,
        height: card.height,
      })),
    ].filter((item) => groupSelection.includes(item.identity));
    if (items.length !== groupSelection.length) return;
    layoutPositions = { ...layoutPositions, ...arrangeBoardItems(items) };
    scheduleBoardSave();
  }

  function alignPageSelection(axis: "left" | "top"): void {
    if (boardBlocked) return;
    const selectedNodes =
      pageFlow?.nodes.filter((node) =>
        groupSelection.includes(node.page.identity),
      ) ?? [];
    if (selectedNodes.length < 2) return;
    const target =
      axis === "left"
        ? Math.min(...selectedNodes.map((node) => node.x))
        : Math.min(...selectedNodes.map((node) => node.y));
    layoutPositions = {
      ...layoutPositions,
      ...Object.fromEntries(
        selectedNodes.map((node) => [
          node.page.identity,
          {
            x: axis === "left" ? target : node.x,
            y: axis === "top" ? target : node.y,
          },
        ]),
      ),
    };
    scheduleBoardSave();
  }

  function distributePageSelection(): void {
    if (boardBlocked) return;
    const selectedNodes = [
      ...(pageFlow?.nodes.filter((node) =>
        groupSelection.includes(node.page.identity),
      ) ?? []),
    ].sort((a, b) => a.x - b.x);
    if (selectedNodes.length < 3) return;
    const left = selectedNodes[0]!.x;
    const right = selectedNodes.at(-1)!.x;
    const step = (right - left) / (selectedNodes.length - 1);
    layoutPositions = {
      ...layoutPositions,
      ...Object.fromEntries(
        selectedNodes.map((node, index) => [
          node.page.identity,
          {
            x: left + step * index,
            y: node.y,
          },
        ]),
      ),
    };
    scheduleBoardSave();
  }

  function toggleGraphFocus(): void {
    graphFocus = !graphFocus;
  }

  function toggleGroupSelectionMode(): void {
    groupSelectMode = !groupSelectMode;
  }

  function activateGraphNode(identity: string, event: MouseEvent): void {
    if (suppressGraphNodeClick) {
      suppressGraphNodeClick = false;
      return;
    }
    if (event.shiftKey || groupSelectMode) {
      if (
        !groupSelection.length &&
        selectedIdentity &&
        selectedIdentity !== identity
      )
        groupSelection = [selectedIdentity];
      toggleGroupSelection(identity);
    } else if (event.detail > 1) {
      groupSelection = [];
      navigateResource(identity);
    } else {
      groupSelection = [];
      selectAtlasResource(identity);
    }
  }

  function handleGraphNodeKeydown(
    identity: string,
    event: KeyboardEvent,
  ): void {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    if (event.shiftKey || groupSelectMode) {
      if (
        !groupSelection.length &&
        selectedIdentity &&
        selectedIdentity !== identity
      )
        groupSelection = [selectedIdentity];
      toggleGroupSelection(identity);
    } else if (event.key === "Enter") navigateResource(identity);
    else selectAtlasResource(identity);
  }

  function dismissCommandPaletteBackdrop(event: MouseEvent): void {
    if (event.target === event.currentTarget) closeCommandPalette();
  }

  function closeCommandPalette(): void {
    commandPaletteOpen = false;
    const opener = commandOpener;
    commandOpener = null;
    if (opener?.isConnected) requestAnimationFrame(() => opener.focus());
  }

  function dismissConflictReview(): void {
    conflictReview = null;
  }

  function dismissStagedReview(): void {
    stagedReview = null;
  }

  async function savePageChildren(
    children: readonly Record<string, unknown>[],
  ): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return;
    const field = compositionField(selected.kind, selected.value);
    const existing = selected.value[field];
    if (existing !== undefined && !isBlueprintCompositionTree(existing)) {
      error = classifyError(
        new ApplicationError(
          "COMPOSITION_INVALID",
          "The composition contains invalid rows. Repair it in Advanced JSON before editing.",
        ),
        { source: "vault:board-row" },
      );
      return;
    }
    await saveResourcePatch({ [field]: children });
  }

  async function savePageCompositionDraft(): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return;
    try {
      const parsed: unknown = JSON.parse(compositionDraft);
      if (
        !Array.isArray(parsed) ||
        parsed.some(
          (item) => !item || typeof item !== "object" || Array.isArray(item),
        )
      ) {
        throw new Error(
          "Page composition must be an array of element objects.",
        );
      }
      await savePageChildren(parsed as Record<string, unknown>[]);
      error = null;
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-composition" });
    }
  }

  async function savePageInteractions(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    try {
      const parsed: unknown = JSON.parse(interactionsDraft);
      if (
        !Array.isArray(parsed) ||
        parsed.some(
          (item) => !item || typeof item !== "object" || Array.isArray(item),
        )
      ) {
        throw new Error(
          "Interactions must be an array of declarative interaction objects.",
        );
      }
      await saveResourcePatch({ interactions: parsed });
      error = null;
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-interactions" });
    }
  }

  async function patchPageInteraction(
    index: number,
    update: (interaction: Record<string, unknown>) => Record<string, unknown>,
  ): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    const interactions = updateBlueprintInteraction(
      pageInteractions,
      index,
      update,
    );
    await saveResourcePatch({ interactions });
  }

  async function patchInteractionAction(
    index: number,
    update: (action: Record<string, unknown>) => Record<string, unknown>,
  ): Promise<void> {
    await patchPageInteraction(index, (interaction) =>
      updateBlueprintInteractionAction(interaction, update),
    );
  }

  async function addPageInteraction(): Promise<void> {
    if (!selected || selected.kind !== "page" || !newInteractionSource) return;
    const destination = pageResources.find(
      (resource) => resource.identity === newInteractionTarget,
    );
    const action: Record<string, unknown> =
      newInteractionAction === "navigate"
        ? {
            type: "navigate",
            target: destination
              ? { kind: "page", id: destination.id }
              : { kind: "page", id: "" },
          }
        : newInteractionAction === "notify"
          ? { type: "notify", message: "" }
          : newInteractionAction === "request"
            ? {
                type: "request",
                operation: {
                  kind: "endpoint",
                  id:
                    endpointResources.find(
                      (resource) => resource.identity === newInteractionTarget,
                    )?.id ?? "",
                },
              }
            : { type: "setState", state: "default" };
    await saveResourcePatch({
      interactions: [
        ...pageInteractions,
        {
          id: `interaction-${Date.now().toString(36)}`,
          source: newInteractionSource,
          event: newInteractionEvent,
          action,
        },
      ],
    });
  }

  async function deletePageInteraction(index: number): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    await saveResourcePatch({
      interactions: removeBlueprintInteraction(pageInteractions, index),
    });
  }

  async function savePageStates(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    const parsed: unknown = JSON.parse(pageStatesDraft || "[]");
    if (!Array.isArray(parsed))
      throw new TypeError("Page states must be a JSON array.");
    await saveResourcePatch({ states: parsed });
  }

  async function savePageDetails(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    const route = pageRouteDraft.trim();
    await saveResourcePatch({
      ...(selected.value.presentation === "overlay"
        ? {}
        : { route: route ? `/${route.replace(/^\/+/, "")}` : "" }),
      purpose: pagePurposeDraft.trim(),
      access: pageAccessDraft,
    });
  }

  async function setEntryPage(identity: string): Promise<void> {
    if (!snapshot || !pageResources.some((page) => page.identity === identity))
      return;
    const handle = snapshot.handle;
    try {
      snapshot = await setBlueprintEntryPage(handle, identity);
      centerGraphOnEntry();
    } catch (cause) {
      error = classifyError(cause, { source: "vault:set-entry-page" });
    }
  }

  async function savePageRequires(requires: readonly string[]): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    await saveResourcePatch({
      requires: requires.map((item) => item.trim()).filter(Boolean),
    });
  }

  async function savePageRequirements(
    requirements: readonly string[],
  ): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    await saveResourcePatch({
      requirements: requirements.map((item) => item.trim()).filter(Boolean),
    });
  }

  async function saveComponentOverviewField(
    field: "category" | "description",
    value: string,
  ): Promise<void> {
    if (!selected || selected.kind !== "component") return;
    const normalized = value.trim();
    if (normalized === String(selected.value[field] ?? "")) return;
    await saveResourcePatch({ [field]: normalized });
  }

  async function savePrompts(): Promise<void> {
    if (!selected || !["page", "component"].includes(selected.kind)) return;
    const prompts = promptsDraft
      .split("\n")
      .map((prompt) => prompt.trim())
      .filter(Boolean);
    await saveResourcePatch({ prompts });
  }

  async function updateSelectedPagesAccess(access: string): Promise<void> {
    if (!snapshot || groupSelection.length < 2) return;
    const patches = groupSelection.flatMap((identity) => {
      const page = snapshot?.resources.find(
        (resource) =>
          resource.identity === identity && resource.kind === "page",
      );
      return page
        ? [
            {
              identity: page.identity,
              expectedFingerprint: page.fingerprint,
              patch: { access },
            },
          ]
        : [];
    });
    if (patches.length < 2) return;
    error = null;
    try {
      const result = await applyBlueprintResourcePatches(
        snapshot.handle,
        patches,
      );
      snapshot = result.snapshot;
      if (result.conflict)
        refreshNotice =
          "A selected page changed externally. Review the staged edit.";
    } catch (cause) {
      error = classifyError(cause, { source: "vault:bulk-page-access" });
    }
  }

  async function addPagePrimitive(): Promise<string | undefined> {
    if (!selected || selected.kind !== "component") return undefined;
    const element = createPagePrimitive();
    await savePageChildren(
      addBlueprintCompositionElement(pageChildren, null, element),
    );
    newPrimitiveText = "";
    return String(element.id);
  }

  function createPagePrimitive(): Record<string, unknown> {
    primitiveCounter += 1;
    const type = newPrimitiveKind;
    const text = newPrimitiveText.trim() || type;
    const element: Record<string, unknown> = {
      id: `${type}-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`,
      type,
      props: { text: type === "back" ? "Back" : text },
    };
    if (type === "back") element.action = { type: "back" };
    if (
      [
        "div",
        "section",
        "container",
        "stack",
        "row",
        "grid",
        "split",
        "scrollArea",
        "form",
        "card",
        "list",
        "collection",
        "table",
        "header",
        "navigation",
        "bottomNavigation",
        "tabs",
        "breadcrumbs",
        "modal",
        "drawer",
        "popover",
        "tooltip",
      ].includes(type)
    ) {
      element.children = [];
    }
    return element;
  }

  async function saveTokenValue(): Promise<void> {
    if (!selected || selected.kind !== "token") return;
    const original =
      draftBase?.identity === selected.identity
        ? draftBase.value
        : selected.value;
    try {
      const patch =
        original.alias != null
          ? {
              alias: {
                kind: "token",
                id: tokenValueDraft.trim().replace(/^token:/, ""),
              },
            }
          : {
              value: parseDesignTokenValue(tokenValueDraft, original.value),
            };
      await saveResourcePatch(patch);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-token" });
    }
  }

  async function saveThemeTokens(): Promise<void> {
    if (!selected || selected.kind !== "theme") return;
    error = null;
    try {
      const parsed: unknown = JSON.parse(themeTokensDraft);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("Theme overrides must be a JSON object.");
      }
      await saveResourcePatch({ tokens: parsed as Record<string, unknown> });
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-theme" });
    }
  }

  async function updateThemeToken(
    themeIdentity: string,
    key: string,
    value: string,
  ): Promise<void> {
    const theme = snapshot?.resources.find(
      (resource) =>
        resource.identity === themeIdentity && resource.kind === "theme",
    );
    if (!theme || selectedIdentity !== themeIdentity) return;
    const tokens =
      theme.value.tokens &&
      typeof theme.value.tokens === "object" &&
      !Array.isArray(theme.value.tokens)
        ? (theme.value.tokens as Record<string, unknown>)
        : {};
    const trimmed = value.trim();
    try {
      const previous = tokens[key];
      const alias =
        previous &&
        typeof previous === "object" &&
        "kind" in previous &&
        previous.kind === "token";
      const next = trimmed.startsWith("token:")
        ? { kind: "token", id: trimmed.slice(6) }
        : parseDesignTokenValue(value, alias ? undefined : previous);
      await saveResourcePatch({ tokens: { ...tokens, [key]: next } });
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-theme" });
    }
  }

  async function saveAssetMetadata(): Promise<void> {
    if (!selected || selected.kind !== "asset") return;
    await saveResourcePatch({
      path: assetPathDraft.trim(),
      tags: assetTagsDraft
        .split(",")
        .map((tag) => tag.trim())
        .filter(Boolean),
      license: assetLicenseDraft.trim(),
      attribution: assetAttributionDraft.trim(),
      description: assetDescriptionDraft.trim(),
    });
  }

  async function addComponentProp(): Promise<void> {
    if (!selected || selected.kind !== "component" || !componentPropName.trim())
      return;
    const props =
      selected.value.props && typeof selected.value.props === "object"
        ? (selected.value.props as Record<string, unknown>)
        : {};
    await saveResourcePatch({
      props: {
        ...props,
        [componentPropName.trim()]: {
          type: componentPropType,
          required: componentPropRequired,
        },
      },
    });
    componentPropName = "";
    componentPropType = "string";
    componentPropRequired = false;
  }

  async function addComponentNamedItem(
    field: "variants" | "states",
    name: string,
  ): Promise<void> {
    if (!selected || selected.kind !== "component" || !name.trim()) return;
    const items = Array.isArray(selected.value[field])
      ? (selected.value[field] as unknown[])
      : [];
    if (
      items.some((item) => {
        const label =
          typeof item === "string"
            ? item
            : item && typeof item === "object" && !Array.isArray(item)
              ? (item as Record<string, unknown>).name
              : null;
        return (
          typeof label === "string" &&
          label.toLowerCase() === name.trim().toLowerCase()
        );
      })
    )
      return;
    if (field === "variants") {
      const used = new Set(
        componentVariantOptions(items).map((item) => item.id),
      );
      const stem =
        name
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9._-]+/g, "-")
          .replace(/^-+|-+$/g, "")
          .slice(0, 80) || "variant";
      let id = stem;
      for (let suffix = 2; used.has(id); suffix++) id = `${stem}-${suffix}`;
      await saveResourcePatch({
        variants: [...items, { id, name: name.trim(), edits: [] }],
      });
    } else await saveResourcePatch({ [field]: [...items, name.trim()] });
  }

  async function setComponentToken(
    name: string,
    identity: string,
  ): Promise<void> {
    if (!selected || selected.kind !== "component" || !name.trim()) return;
    const token = snapshot?.resources.find(
      (resource) => resource.identity === identity && resource.kind === "token",
    );
    if (!token) return;
    const tokens =
      selected.value.tokens &&
      typeof selected.value.tokens === "object" &&
      !Array.isArray(selected.value.tokens)
        ? (selected.value.tokens as Record<string, unknown>)
        : {};
    await saveResourcePatch({
      tokens: { ...tokens, [name.trim()]: { kind: "token", id: token.id } },
    });
  }

  async function removeComponentToken(name: string): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !selected.value.tokens ||
      typeof selected.value.tokens !== "object" ||
      Array.isArray(selected.value.tokens)
    )
      return;
    const tokens = { ...(selected.value.tokens as Record<string, unknown>) };
    delete tokens[name];
    await saveResourcePatch({ tokens });
  }

  async function removeComponentNamedItem(
    field: "variants" | "states",
    index: number,
  ): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value[field])
    )
      return;
    if (field === "variants") {
      if (!snapshot) return;
      const item = (selected.value.variants as unknown[])[index];
      const variantId =
        typeof item === "string"
          ? item
          : item &&
              typeof item === "object" &&
              !Array.isArray(item) &&
              typeof (item as Record<string, unknown>).id === "string"
            ? (item as Record<string, string>).id
            : null;
      if (!variantId) return;
      const uses = snapshot.resources
        .map((resource) => ({
          resource,
          result: replaceComponentVariantReferences(
            resource.value,
            selected!.id,
            variantId,
            "",
          ),
        }))
        .filter((item) => item.result.count > 0);
      const count = uses.reduce((sum, item) => sum + item.result.count, 0);
      let replacement = "";
      if (count) {
        const choices = componentVariantOptions(selected.value.variants).filter(
          (option) => option.id !== variantId,
        );
        const answer = window.prompt(
          `This variant is used by ${count} instance${count === 1 ? "" : "s"}. Enter Base or a replacement variant ID: ${choices.map((option) => option.id).join(", ")}`,
          "Base",
        );
        if (answer === null) return;
        replacement =
          answer.trim().toLowerCase() === "base" ? "" : answer.trim();
        if (
          replacement &&
          !choices.some((option) => option.id === replacement)
        ) {
          error = classifyError(
            new ApplicationError(
              "VARIANT_MISSING",
              "Choose Base or an existing replacement variant ID.",
            ),
            { source: "vault:variant" },
          );
          return;
        }
      } else if (!window.confirm("Delete this variant?")) return;
      const patches = snapshot.resources.flatMap((resource) => {
        const changed = replaceComponentVariantReferences(
          resource.value,
          selected!.id,
          variantId,
          replacement,
        );
        const value = changed.value as Readonly<Record<string, unknown>>;
        const patch: Record<string, unknown> = {};
        if (changed.count)
          for (const key of ["children", "composition", "variants"])
            if (value[key] !== resource.value[key]) patch[key] = value[key];
        if (resource.identity === selected!.identity)
          patch.variants = (
            Array.isArray(value.variants)
              ? value.variants
              : (selected!.value.variants as unknown[])
          ).filter((_, itemIndex) => itemIndex !== index);
        return Object.keys(patch).length
          ? [
              {
                identity: resource.identity,
                expectedFingerprint: resource.fingerprint,
                patch,
              },
            ]
          : [];
      });
      try {
        const result = await applyBlueprintResourcePatches(
          snapshot.handle,
          patches,
        );
        snapshot = result.snapshot;
        if (result.conflict) await compareConflict(result.conflict.id);
        else {
          const refreshed = result.snapshot.resources.find(
            (resource) => resource.identity === selected?.identity,
          );
          if (refreshed) {
            draftBase = {
              identity: refreshed.identity,
              fingerprint: refreshed.fingerprint,
              value: refreshed.value,
            };
            retainActiveResourceDraft();
          }
        }
      } catch (cause) {
        error = classifyError(cause, { source: "vault:variant" });
      }
      return;
    }
    await saveResourcePatch({
      [field]: selected.value[field].filter(
        (_, itemIndex) => itemIndex !== index,
      ),
    });
  }

  async function renameComponentNamedItem(
    field: "variants" | "states",
    index: number,
    name: string,
  ): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value[field]) ||
      !name.trim()
    )
      return;
    const items = [...selected.value[field]];
    const old = items[index];
    if (typeof old === "string")
      items[index] =
        field === "variants"
          ? { id: old, name: name.trim(), edits: [] }
          : name.trim();
    else if (old && typeof old === "object" && !Array.isArray(old))
      items[index] = { ...old, name: name.trim() };
    else return;
    await saveResourcePatch({ [field]: items });
  }

  function selectedVariantEdits(): readonly unknown[] | null {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value.variants)
    )
      return null;
    const item = selected.value.variants[variantEditIndex];
    if (typeof item === "string") return [];
    if (!item || typeof item !== "object" || Array.isArray(item)) return null;
    const edits = (item as Record<string, unknown>).edits;
    return edits === undefined ? [] : Array.isArray(edits) ? edits : null;
  }

  function variantOutline(): {
    id: string;
    depth: number;
    label: string;
    kind: string;
  }[] {
    if (!selected || selected.kind !== "component") return [];
    const base =
      selected.value[compositionField(selected.kind, selected.value)] ?? [];
    const edits = selectedVariantEdits();
    return isBlueprintCompositionTree(base) && edits
      ? collectionTemplateRows(resolveComponentVariant(base, edits).children)
      : [];
  }

  async function appendVariantEdit(): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value.variants)
    )
      return;
    const edits = selectedVariantEdits();
    if (!edits || !variantOutline().some((row) => row.id === variantEditTarget))
      return;
    if (variantEditKind !== "hide" && !variantEditValue.trim()) return;
    const variants = [...selected.value.variants];
    const item = variants[variantEditIndex];
    const variant =
      typeof item === "string"
        ? { id: item, name: item }
        : item && typeof item === "object" && !Array.isArray(item)
          ? (item as Record<string, unknown>)
          : null;
    if (!variant) return;
    let edit: Record<string, unknown>;
    if (variantEditKind === "insertAfter") {
      const used = new Set<string>();
      const collect = (value: unknown): void => {
        if (Array.isArray(value)) {
          value.forEach(collect);
          return;
        }
        if (!value || typeof value !== "object") return;
        const row = value as Record<string, unknown>;
        if (typeof row.id === "string") used.add(row.id);
        for (const key of [
          "children",
          "composition",
          "itemTemplate",
          "variants",
          "edits",
          "row",
        ])
          collect(row[key]);
      };
      collect(selected.value);
      let id: string;
      do {
        primitiveCounter++;
        id = `variant-row-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`;
      } while (used.has(id));
      edit = {
        type: "insertAfter",
        target: variantEditTarget,
        row: { id, type: "text", props: { text: variantEditValue.trim() } },
      };
    } else if (variantEditKind === "props") {
      try {
        const props: unknown = JSON.parse(variantEditValue);
        if (!props || typeof props !== "object" || Array.isArray(props))
          throw new Error("Prop overrides must be a JSON object.");
        edit = { type: "update", target: variantEditTarget, props };
      } catch (cause) {
        error = classifyError(cause, { source: "vault:variant" });
        return;
      }
    } else if (variantEditKind === "action") {
      if (variantEditValue === "none") {
        edit = { type: "action", target: variantEditTarget, action: null };
      } else {
        const page = pageResources.find(
          (resource) => resource.identity === variantEditValue,
        );
        if (!page) return;
        edit = {
          type: "action",
          target: variantEditTarget,
          action: {
            type: page.value.presentation === "overlay" ? "open" : "navigate",
            target: { kind: "page", id: page.id },
          },
        };
      }
    } else
      edit = {
        type: variantEditKind,
        target: variantEditTarget,
        ...(variantEditKind === "update"
          ? { label: variantEditValue.trim() }
          : {}),
      };
    variants[variantEditIndex] = { ...variant, edits: [...edits, edit] };
    await saveResourcePatch({ variants });
  }

  async function resetVariantEdit(index: number): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value.variants)
    )
      return;
    const edits = selectedVariantEdits();
    const item = selected.value.variants[variantEditIndex];
    if (
      !edits ||
      index < 0 ||
      index >= edits.length ||
      !item ||
      typeof item !== "object" ||
      Array.isArray(item)
    )
      return;
    const variants = [...selected.value.variants];
    variants[variantEditIndex] = {
      ...item,
      edits: edits.filter((_, itemIndex) => itemIndex !== index),
    };
    await saveResourcePatch({ variants });
  }

  async function duplicateComponentNamedItem(
    field: "variants" | "states",
    index: number,
  ): Promise<void> {
    if (
      !selected ||
      selected.kind !== "component" ||
      !Array.isArray(selected.value[field])
    )
      return;
    const items = [...selected.value[field]];
    const old = items[index];
    if (
      field === "variants" &&
      old &&
      typeof old === "object" &&
      !Array.isArray(old) &&
      Array.isArray((old as Record<string, unknown>).edits) &&
      ((old as Record<string, unknown>).edits as unknown[]).length
    ) {
      error = classifyError(
        new ApplicationError(
          "VARIANT_DUPLICATE_UNSUPPORTED",
          "Variants with edits cannot yet be duplicated safely.",
        ),
        { source: "vault:variant" },
      );
      return;
    }
    const copy =
      typeof old === "string"
        ? old + " copy"
        : old && typeof old === "object" && !Array.isArray(old)
          ? {
              ...old,
              id: `copy-${Date.now().toString(36)}`,
              name:
                String((old as Record<string, unknown>).name ?? "Variant") +
                " copy",
            }
          : null;
    if (!copy) return;
    items.splice(index + 1, 0, copy);
    await saveResourcePatch({ [field]: items });
  }

  async function updateComponentProp(
    propName: string,
    field: "type" | "required",
    value: string | boolean,
  ): Promise<void> {
    if (!selected || selected.kind !== "component") return;
    const props =
      selected.value.props && typeof selected.value.props === "object"
        ? (selected.value.props as Record<string, unknown>)
        : {};
    const current = props[propName];
    const contract =
      current && typeof current === "object" && !Array.isArray(current)
        ? (current as Record<string, unknown>)
        : {};
    await saveResourcePatch({
      props: {
        ...props,
        [propName]: { ...contract, [field]: value },
      },
    });
  }

  function componentPropContractObject(
    contract: unknown,
  ): Record<string, unknown> {
    return contract && typeof contract === "object" && !Array.isArray(contract)
      ? (contract as Record<string, unknown>)
      : {};
  }

  async function saveComponentFields(): Promise<void> {
    if (!selected || selected.kind !== "component") return;
    error = null;
    try {
      const parsed: unknown = JSON.parse(componentFieldsDraft);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("Component contract fields must be a JSON object.");
      }
      const fields = parsed as Record<string, unknown>;
      const allowed = new Set([
        "props",
        "children",
        "slots",
        "variants",
        "sizes",
        "states",
        "events",
        "tokens",
        "assets",
        "accessibility",
        "implementation",
        "description",
      ]);
      for (const [key, value] of Object.entries(fields)) {
        if (!allowed.has(key)) {
          throw new Error(`Unsupported component contract field: ${key}.`);
        }
        if (
          [
            "children",
            "slots",
            "variants",
            "sizes",
            "states",
            "events",
            "tokens",
            "assets",
          ].includes(key) &&
          !Array.isArray(value)
        ) {
          throw new Error(`${key} must be a JSON array.`);
        }
        if (
          ["props", "accessibility", "implementation"].includes(key) &&
          (!value || typeof value !== "object" || Array.isArray(value))
        ) {
          throw new Error(`${key} must be a JSON object.`);
        }
        if (key === "description" && typeof value !== "string") {
          throw new Error("description must be text.");
        }
      }
      if (Object.keys(fields).length === 0) {
        throw new Error(
          "Add at least one component contract field before saving.",
        );
      }
      await saveResourcePatch(fields);
    } catch (cause) {
      error = classifyError(cause, { source: "vault:save-component-fields" });
    }
  }

  async function addComponentInstance(
    identity = newComponentTarget,
  ): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component") ||
      !identity
    )
      return;
    const choice = componentChoice(identity);
    const component = choice?.component;
    if (!component || component.identity === selected.identity) return;
    await savePageChildren([
      ...pageChildren,
      {
        id: `instance-${Date.now().toString(36)}`,
        component: { kind: "component", id: component.id },
        props: {},
        ...(choice.variantId ? { variantId: choice.variantId } : {}),
      },
    ]);
  }

  async function editChildText(childId: string, text: string): Promise<void> {
    const children = updateBlueprintCompositionElement(
      pageChildren,
      childId,
      (child) => {
        const props =
          child.props && typeof child.props === "object"
            ? (child.props as Record<string, unknown>)
            : {};
        const key = ["image", "svg"].includes(String(child.type))
          ? "alt"
          : "label" in props
            ? "label"
            : "text";
        return { ...child, props: { ...props, [key]: text } };
      },
    );
    await savePageChildren(children);
  }

  function compositionElementById(
    items: readonly Record<string, unknown>[],
    id: string,
  ): Record<string, unknown> | null {
    for (const item of items) {
      if (item.id === id) return item;
      const nested = Array.isArray(item.children)
        ? item.children.filter(
            (child): child is Record<string, unknown> =>
              Boolean(child) &&
              typeof child === "object" &&
              !Array.isArray(child),
          )
        : [];
      const found = compositionElementById(nested, id);
      if (found) return found;
    }
    return null;
  }

  function subtreeElementIds(element: Record<string, unknown>): Set<string> {
    const ids = new Set<string>();
    if (typeof element.id === "string") ids.add(element.id);
    const nested = Array.isArray(element.children)
      ? element.children.filter(
          (child): child is Record<string, unknown> =>
            Boolean(child) &&
            typeof child === "object" &&
            !Array.isArray(child),
        )
      : [];
    for (const child of nested) {
      for (const id of subtreeElementIds(child)) ids.add(id);
    }
    if (
      element.itemTemplate &&
      typeof element.itemTemplate === "object" &&
      !Array.isArray(element.itemTemplate)
    ) {
      for (const id of subtreeElementIds(
        element.itemTemplate as Record<string, unknown>,
      ))
        ids.add(id);
    }
    return ids;
  }

  async function changePageComposition(
    childId: string,
    operation: BlueprintCompositionOperation,
  ): Promise<void> {
    const children = moveBlueprintCompositionElement(
      pageChildren,
      childId,
      operation,
    );
    if (operation !== "remove") {
      await savePageChildren(children);
      return;
    }
    const removedElement = compositionElementById(pageChildren, childId);
    if (!removedElement || !selected) return;
    const removedIds = subtreeElementIds(removedElement);
    const sourceInteractions = Array.isArray(selected.value.interactions)
      ? selected.value.interactions
      : [];
    const isRemovedSource = (item: unknown) => {
      if (!item || typeof item !== "object" || Array.isArray(item))
        return false;
      const interaction = item as Record<string, unknown>;
      return (
        (typeof interaction.source === "string" &&
          removedIds.has(interaction.source)) ||
        (Array.isArray(interaction.sourcePath) &&
          typeof interaction.sourcePath[0] === "string" &&
          removedIds.has(interaction.sourcePath[0]))
      );
    };
    const affected = sourceInteractions.filter(isRemovedSource).length;
    if (
      affected > 0 &&
      !window.confirm(
        `Delete this element and remove ${affected} associated interaction${affected === 1 ? "" : "s"}?`,
      )
    )
      return;
    const interactions = Array.isArray(selected.value.interactions)
      ? sourceInteractions.filter(
          (interaction) => !isRemovedSource(interaction),
        )
      : [];
    const field = compositionField(selected.kind, selected.value);
    if (
      selected.value[field] !== undefined &&
      !isBlueprintCompositionTree(selected.value[field])
    )
      return;
    await saveResourcePatch({
      [field]: children,
      ...(Array.isArray(selected.value.interactions) ? { interactions } : {}),
    });
  }

  async function duplicatePagePrimitive(childId: string): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return;
    const interactions = Array.isArray(selected.value.interactions)
      ? selected.value.interactions
      : [];
    const copied = duplicateBlueprintCompositionElement(
      pageChildren,
      interactions,
      childId,
    );
    if (!copied) {
      error = classifyError(
        new ApplicationError(
          "COMPOSITION_INVALID",
          "This element cannot be duplicated because its IDs are incomplete or repeated.",
        ),
        { source: "vault:composition-duplicate" },
      );
      return;
    }
    const field = compositionField(selected.kind, selected.value);
    await saveResourcePatch({
      [field]: copied.children,
      ...(Array.isArray(selected.value.interactions)
        ? { interactions: copied.interactions }
        : {}),
    });
  }

  async function reorderPageComposition(
    sourceId: string,
    targetId: string,
  ): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component") ||
      sourceId === targetId
    )
      return;
    const reorder = (
      items: readonly Record<string, unknown>[],
    ): Record<string, unknown>[] | null => {
      const sourceIndex = items.findIndex((item) => item.id === sourceId);
      const targetIndex = items.findIndex((item) => item.id === targetId);
      if (sourceIndex !== -1 && targetIndex !== -1) {
        const result = [...items];
        const [source] = result.splice(sourceIndex, 1);
        if (!source) return null;
        const nextTargetIndex = result.findIndex(
          (item) => item.id === targetId,
        );
        result.splice(
          nextTargetIndex + (sourceIndex < targetIndex ? 1 : 0),
          0,
          source,
        );
        return result;
      }
      for (let index = 0; index < items.length; index += 1) {
        const item = items[index];
        if (!item || !Array.isArray(item.children)) continue;
        const nested = item.children.filter(
          (child): child is Record<string, unknown> =>
            Boolean(child) &&
            typeof child === "object" &&
            !Array.isArray(child),
        );
        const reordered = reorder(nested);
        if (reordered)
          return items.map((entry, entryIndex) =>
            entryIndex === index ? { ...entry, children: reordered } : entry,
          );
      }
      return null;
    };
    const children = reorder(pageChildren);
    if (children) await savePageChildren(children);
  }

  async function addNestedPagePrimitive(parentId: string): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return;
    const element = createPagePrimitive();
    const children = addBlueprintCompositionElement(
      pageChildren,
      parentId,
      element,
    );
    if (children.length > 0) await savePageChildren(children);
    newPrimitiveText = "";
  }

  function childText(child: Record<string, unknown>): string {
    const props =
      child.props && typeof child.props === "object"
        ? (child.props as Record<string, unknown>)
        : {};
    const value = props.label ?? props.text ?? props.alt;
    return typeof value === "string" ? value : "";
  }

  function childDestination(child: Record<string, unknown>): string {
    const action =
      child.action && typeof child.action === "object"
        ? (child.action as Record<string, unknown>)
        : {};
    const target =
      action.target && typeof action.target === "object"
        ? (action.target as Record<string, unknown>)
        : {};
    return target.kind === "page" && typeof target.id === "string"
      ? `page:${target.id}`
      : "";
  }

  function previewKind(type: string): string {
    const knownKinds = new Set([
      "h1",
      "h2",
      "h3",
      "h4",
      "h5",
      "h6",
      "heading",
      "paragraph",
      "text",
      "caption",
      "label",
      "richText",
      "button",
      "back",
      "iconButton",
      "menuItem",
      "link",
      "image",
      "svg",
      "icon",
      "textInput",
      "search",
      "textarea",
      "select",
      "checkbox",
      "radio",
      "switch",
      "slider",
      "card",
      "list",
      "table",
      "avatar",
      "badge",
      "div",
      "section",
      "container",
      "stack",
      "row",
      "grid",
      "split",
      "scrollArea",
      "form",
      "collection",
      "header",
      "navigation",
      "bottomNavigation",
      "tabs",
      "breadcrumbs",
      "modal",
      "drawer",
      "popover",
      "tooltip",
      "loading",
      "empty",
      "error",
      "notification",
      "progress",
    ]);
    return knownKinds.has(type) ? type : "unsupported";
  }

  function formatStructure(
    items: readonly Record<string, unknown>[],
    depth = 0,
  ): string {
    return items
      .map((item) => {
        const type = String(
          item.type ?? (item.component ? "component instance" : "element"),
        );
        const props =
          item.props && typeof item.props === "object"
            ? (item.props as Record<string, unknown>)
            : {};
        const label = String(
          props.text ?? props.label ?? props.title ?? item.id ?? "",
        );
        const line = `${"  ".repeat(depth)}• ${type}${label ? `: ${label}` : ""}`;
        const children = Array.isArray(item.children)
          ? item.children.filter(
              (child): child is Record<string, unknown> =>
                Boolean(child) &&
                typeof child === "object" &&
                !Array.isArray(child),
            )
          : [];
        return [line, formatStructure(children, depth + 1)]
          .filter(Boolean)
          .join("\n");
      })
      .join("\n");
  }

  async function changeChildDestination(
    childId: string,
    destinationIdentity: string,
  ): Promise<void> {
    const destination = pageResources.find(
      (resource) => resource.identity === destinationIdentity,
    );
    if (!destination || !selected) return;
    const children = updateBlueprintCompositionElement(
      pageChildren,
      childId,
      (child) => {
        return {
          ...child,
          action: {
            type: "navigate",
            target: { kind: "page", id: destination.id },
          },
        };
      },
    );
    const interactions = Array.isArray(selected.value.interactions)
      ? (selected.value.interactions as Record<string, unknown>[]).map(
          (interaction) => {
            if (interaction.source !== childId) return interaction;
            return {
              ...interaction,
              action: {
                type: "navigate",
                target: { kind: "page", id: destination.id },
              },
            };
          },
        )
      : [];
    const field = compositionField(selected.kind, selected.value);
    if (
      selected.value[field] !== undefined &&
      !isBlueprintCompositionTree(selected.value[field])
    )
      return;
    await saveResourcePatch({
      [field]: children,
      ...(Array.isArray(selected.value.interactions) ? { interactions } : {}),
    });
  }

  async function addNavigationButton(): Promise<void> {
    if (
      !selected ||
      selected.kind !== "page" ||
      !newButtonLabel.trim() ||
      !newButtonTarget
    )
      return;
    const destination = pageResources.find(
      (resource) => resource.identity === newButtonTarget,
    );
    if (!destination) return;
    const localId = `button-${Date.now().toString(36)}`;
    const interactionId = `navigate-${Date.now().toString(36)}`;
    const children = [
      ...pageChildren,
      {
        id: localId,
        type: "button",
        props: { label: newButtonLabel.trim(), variant: "primary" },
        action: {
          type: "navigate",
          target: { kind: "page", id: destination.id },
        },
      },
    ];
    const oldInteractions = Array.isArray(selected.value.interactions)
      ? (selected.value.interactions as Record<string, unknown>[])
      : [];
    const interactions = [
      ...oldInteractions,
      {
        id: interactionId,
        source: localId,
        event: "activate",
        action: {
          type: "navigate",
          target: { kind: "page", id: destination.id },
        },
      },
    ];
    await saveResourcePatch({ children, interactions });
    newButtonLabel = "";
  }

  async function addQuickPageButton(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    primitiveCounter += 1;
    const child = {
      id: `button-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`,
      type: "button",
      props: { label: "Button", variant: "primary" },
    };
    await savePageChildren(
      addBlueprintCompositionElement(pageChildren, null, child),
    );
  }

  async function changeChildAsset(
    childId: string,
    assetIdentity: string,
  ): Promise<void> {
    if (
      !selected ||
      (selected.kind !== "page" && selected.kind !== "component")
    )
      return;
    const asset = assetResources.find(
      (resource) => resource.identity === assetIdentity,
    );
    if (!asset) return;
    const children = updateBlueprintCompositionElement(
      pageChildren,
      childId,
      (child) => {
        if (["image", "svg"].includes(String(child.type)))
          return { ...child, asset: { kind: "asset", id: asset.id } };
        const props =
          child.props && typeof child.props === "object"
            ? (child.props as Record<string, unknown>)
            : {};
        return {
          ...child,
          props: { ...props, icon: { kind: "asset", id: asset.id } },
        };
      },
    );
    await savePageChildren(children);
  }

  function startWatching(handle: string): void {
    if (pollTimer !== null) clearInterval(pollTimer);
    pollTimer = setInterval(() => void refreshVault(handle), 650);
  }

  async function restoreVaultPresentation(handle: string): Promise<void> {
    try {
      const [layout, session] = await Promise.all([
        readBlueprintLayout(handle),
        readBlueprintSession(handle),
      ]);
      layoutPositions = { ...layout.positions };
      legacyPositions = { ...layout.positions };
      savedViews = [...layout.savedViews];
      visualGroups = [...layout.visualGroups];
      boardRead = null;
      boardDirty = false;
      boardBlocked = false;
      try {
        const loaded = await readBlueprintBoard(handle);
        if (snapshot?.handle !== handle) return;
        boardRead = loaded;
        layoutPositions = { ...loaded.board.positions };
      } catch (cause) {
        error = classifyError(cause, { source: "vault:read-board" });
      }
      boardPresentationReady = true;
      graphZoom = session.zoom;
      graphPanX = session.panX;
      graphPanY = session.panY;
      resourceViewports = { ...session.resourceViewports };
      expandedBoardRows = { ...session.expandedRows };
      collapsedFrames = { ...session.collapsedFrames };
      pageNodeMode = session.boardPreferences?.pageMode ?? "structural";
      minimapOpen = session.boardPreferences?.minimap ?? false;
      boardLayers = {
        navigation: session.boardPreferences?.navigation ?? true,
        conditions: session.boardPreferences?.conditions ?? true,
        components: session.boardPreferences?.components ?? true,
        assets: session.boardPreferences?.assets ?? false,
      };
      openResourceTabs = session.openTabs.filter((identity) =>
        snapshot?.resources.some((resource) => resource.identity === identity),
      );
      await tick();
      if (
        snapshot?.handle === handle &&
        atlasScope === "overview" &&
        !session.persisted
      ) {
        const entry = snapshot.entry;
        const initial = new Set(entry ? [entry] : []);
        for (const edge of pageFlow?.edges ?? []) {
          if (edge.source === entry) initial.add(edge.target);
        }
        const nodes = pageFlow?.nodes ?? [];
        const entryNodes = nodes.filter((node) =>
          initial.has(node.page.identity),
        );
        fitPageNodes(
          entryNodes.length
            ? entryNodes
            : [...nodes, ...supplementaryProjection.cards],
        );
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:restore-presentation" });
    }
  }

  function reconcileSessionResources(): void {
    if (!snapshot) return;
    const available = new Set(
      snapshot.resources.map((resource) => resource.identity),
    );
    if (selectedIdentity && !available.has(selectedIdentity))
      selectedIdentity = "";
    openResourceTabs = openResourceTabs.filter((identity) =>
      available.has(identity),
    );
    resourceViewports = Object.fromEntries(
      Object.entries(resourceViewports).filter(([identity]) =>
        openResourceTabs.includes(identity),
      ),
    );
  }

  function scheduleSessionSave(): void {
    if (!snapshot) return;
    rememberCurrentViewport();
    if (sessionSaveTimer !== null) clearTimeout(sessionSaveTimer);
    sessionSaveTimer = setTimeout(() => {
      if (!snapshot) return;
      const available = new Set(
        snapshot.resources.map((resource) => resource.identity),
      );
      const tabs = openResourceTabs
        .filter((identity) => available.has(identity))
        .slice(-16);
      const camera = arrangement?.camera ?? {
        zoom: graphZoom,
        panX: graphPanX,
        panY: graphPanY,
      };
      void saveBlueprintSession(snapshot.handle, {
        version: 1,
        ...camera,
        selectedIdentity: available.has(selectedIdentity)
          ? selectedIdentity
          : null,
        openTabs: tabs,
        expandedRows: expandedBoardRows,
        collapsedFrames,
        boardPreferences: {
          pageMode: pageNodeMode,
          minimap: minimapOpen,
          ...boardLayers,
        },
        resourceViewports: Object.fromEntries(
          tabs.flatMap((identity) => {
            const viewport = resourceViewports[identity];
            return viewport ? [[identity, viewport]] : [];
          }),
        ),
      }).catch((cause: unknown) => {
        error = classifyError(cause, { source: "vault:save-session" });
      });
    }, 300);
  }

  function scheduleLayoutSave(): void {
    if (!snapshot) return;
    if (layoutSaveTimer !== null) clearTimeout(layoutSaveTimer);
    layoutSaveTimer = setTimeout(() => {
      if (!snapshot) return;
      void saveBlueprintLayout(snapshot.handle, {
        version: 1,
        positions: legacyPositions,
        savedViews,
        visualGroups,
      }).catch((cause: unknown) => {
        error = classifyError(cause, { source: "vault:save-layout" });
      });
    }, 300);
  }

  function scheduleBoardSave(): void {
    if (!snapshot) return;
    boardDirty = true;
    if (boardSaveTimer !== null) clearTimeout(boardSaveTimer);
    boardSaveTimer = setTimeout(() => {
      boardSaveTimer = null;
      void flushBoardSave();
    }, 300);
  }

  async function flushBoardSave(): Promise<boolean> {
    if (boardSavePromise) {
      const pending = boardSavePromise;
      const saved = await pending;
      if (boardSavePromise === pending) boardSavePromise = null;
      return saved ? flushBoardSave() : false;
    }
    if (!boardDirty) return true;
    if (boardBlocked || !snapshot) return false;
    const handle = snapshot.handle;
    const board = currentBoardDraft();
    const expectedFingerprint = boardRead?.fingerprint ?? null;
    boardDirty = false;
    const operation = (async () => {
      try {
        const result = await saveBlueprintBoard(
          handle,
          board,
          expectedFingerprint,
        );
        if (snapshot?.handle !== handle) return false;
        if (result.snapshot.revision >= snapshot.revision)
          snapshot = result.snapshot;
        if (result.conflict) {
          const hasNewerEdits = boardDirty;
          boardDirty = true;
          boardBlocked = true;
          await compareConflict(result.conflict.id);
          if (hasNewerEdits)
            mergeText = JSON.stringify(currentBoardDraft(), null, 2);
          return false;
        }
        if (!result.board) throw new Error("Board save returned no board.");
        boardRead =
          boardDirty && boardRead
            ? {
                ...boardRead,
                fingerprint: result.board.fingerprint,
                fromLegacy: false,
              }
            : result.board;
        return true;
      } catch (cause) {
        boardDirty = true;
        error = classifyError(cause, { source: "vault:save-board" });
        return false;
      }
    })();
    boardSavePromise = operation;
    const saved = await operation;
    if (boardSavePromise === operation) boardSavePromise = null;
    if (saved && boardDirty) return flushBoardSave();
    return saved;
  }

  function currentBoardDraft() {
    const prior = boardRead?.board ?? { version: 1, positions: {}, frames: [] };
    const positions = Object.fromEntries(
      Object.entries(layoutPositions).map(([identity, position]) => [
        identity,
        { ...prior.positions[identity], x: position.x, y: position.y },
      ]),
    );
    return { ...prior, positions: { ...prior.positions, ...positions } };
  }

  async function refreshBoard(handle: string): Promise<void> {
    if (
      boardDirty ||
      boardSavePromise ||
      graphNodeDrag ||
      frameDrag ||
      frameResize ||
      boardBlocked
    )
      return;
    try {
      const loaded = await readBlueprintBoard(handle);
      if (
        snapshot?.handle !== handle ||
        boardDirty ||
        boardSavePromise ||
        graphNodeDrag ||
        frameDrag ||
        frameResize
      )
        return;
      boardRead = loaded;
      layoutPositions = { ...loaded.board.positions };
    } catch (cause) {
      error = classifyError(cause, { source: "vault:read-board" });
    }
  }

  function saveNamedView(): void {
    if (!newSavedViewName.trim()) return;
    const view: BlueprintSavedView = {
      id: `view-${Date.now().toString(36)}`,
      name: newSavedViewName.trim(),
      lens: graphLens,
      focusIdentity: graphFocus ? selectedIdentity || null : null,
    };
    savedViews = [...savedViews, view].slice(-32);
    selectedSavedViewId = view.id;
    newSavedViewName = "";
    scheduleLayoutSave();
  }

  function applySavedView(viewId: string): void {
    const view = savedViews.find((item) => item.id === viewId);
    if (!view) return;
    graphLens = view.lens as BlueprintGraphLens;
    graphFocus = !!view.focusIdentity;
    const lens = blueprintPaletteCommandLens(`lens:${view.lens}`);
    if (lens === "pages" || lens === "navigation") navigateAtlasScope("pages");
    else if (lens === "components") navigateAtlasScope("components");
    else if (lens === "design" || lens === "tokens")
      navigateAtlasScope("design");
    else if (lens === "assets") navigateAtlasScope("assets");
    else if (lens === "data") navigateAtlasScope("data");
    else if (lens === "behavior") navigateAtlasScope("behavior");
    else if (lens === "documentation" || lens === "requirements")
      navigateAtlasScope("documentation");
    if (view.focusIdentity) navigateResource(view.focusIdentity);
  }

  function toggleGroupSelection(identity: string): void {
    groupSelection = groupSelection.includes(identity)
      ? groupSelection.filter((item) => item !== identity)
      : [...groupSelection, identity].slice(-100);
  }

  function toggleFrameCollapsed(id: string): void {
    collapsedFrames = { ...collapsedFrames, [id]: !collapsedFrames[id] };
    scheduleSessionSave();
  }

  function createVisualGroup(): void {
    if (boardBlocked || !newVisualGroupName.trim() || groupSelection.length < 1)
      return;
    const nodes = [
      ...(pageFlow?.nodes ?? []).map((node) => ({
        identity: node.page.identity,
        x: node.x,
        y: node.y,
        width: PAGE_FLOW_WIDTH,
        height: node.height,
      })),
      ...supplementaryProjection.cards.map((card) => ({
        identity: card.resource.identity,
        x: card.x,
        y: card.y,
        width: card.width,
        height: card.height,
      })),
    ].filter((node) => groupSelection.includes(node.identity));
    if (nodes.length !== groupSelection.length) return;
    const prior = boardRead ?? {
      board: { version: 1, positions: {}, frames: [] },
      fingerprint: null,
      fromLegacy: true,
    };
    const id = `frame-${Date.now().toString(36)}`;
    const left = Math.min(...nodes.map((node) => node.x)) - 24;
    const top = Math.min(...nodes.map((node) => node.y)) - 24;
    const right = Math.max(...nodes.map((node) => node.x + node.width)) + 24;
    const bottom = Math.max(...nodes.map((node) => node.y + node.height)) + 24;
    const positions = { ...prior.board.positions };
    for (const node of nodes) {
      positions[node.identity] = {
        ...positions[node.identity],
        x: node.x,
        y: node.y,
        parentFrameId: id,
      };
    }
    boardRead = {
      ...prior,
      board: {
        ...prior.board,
        positions,
        frames: [
          ...prior.board.frames,
          {
            id,
            name: newVisualGroupName.trim(),
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
          },
        ],
      },
    };
    groupSelection = [];
    newVisualGroupName = "";
    scheduleBoardSave();
  }

  function removeVisualGroup(groupId: string): void {
    if (boardBlocked || !boardRead) return;
    const parent = boardRead.board.frames.find((frame) => frame.id === groupId);
    if (!parent) return;
    const reparent = (item: { readonly parentFrameId?: string | null }) =>
      item.parentFrameId === groupId
        ? (parent.parentFrameId ?? null)
        : (item.parentFrameId ?? null);
    const positions = Object.fromEntries(
      Object.entries(boardRead.board.positions).map(([identity, position]) => [
        identity,
        { ...position, parentFrameId: reparent(position) },
      ]),
    );
    const frames = boardRead.board.frames
      .filter((frame) => frame.id !== groupId)
      .map((frame) => ({
        ...frame,
        parentFrameId: reparent(frame),
      }));
    boardRead = {
      ...boardRead,
      board: { ...boardRead.board, positions, frames },
    };
    scheduleBoardSave();
  }

  function fitFrame(id: string): void {
    if (boardBlocked || !boardRead) return;
    const sizes = Object.fromEntries([
      ...(pageFlow?.nodes ?? []).map(
        (node) =>
          [
            node.page.identity,
            { width: PAGE_FLOW_WIDTH, height: node.height },
          ] as const,
      ),
      ...supplementaryProjection.cards.map(
        (card) =>
          [
            card.resource.identity,
            { width: card.width, height: card.height },
          ] as const,
      ),
    ]);
    const fitted = fitFrameToContents(currentBoardDraft(), id, sizes);
    if (!fitted) {
      error = classifyError(
        new Error(
          "Cannot fit an empty frame or a frame containing unavailable resources.",
        ),
        { source: "vault:fit-frame" },
      );
      return;
    }
    boardRead = { ...boardRead, board: fitted };
    scheduleBoardSave();
  }

  function focusFrame(id: string): void {
    const frame = boardFrames.find((item) => item.id === id);
    if (frame) fitPageNodes([frame]);
  }

  function beginFrameResize(event: PointerEvent, id: string): void {
    const frame = boardFrames.find((item) => item.id === id);
    if (
      event.button !== 0 ||
      boardBlocked ||
      boardDirty ||
      boardSavePromise ||
      !boardRead ||
      !frame
    )
      return;
    event.stopPropagation();
    frameResize = {
      id,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      board: boardRead,
      width: frame.width,
      height: frame.height,
    };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function moveFrameResize(event: PointerEvent): void {
    if (!frameResize || frameResize.pointerId !== event.pointerId || !boardRead)
      return;
    event.stopPropagation();
    const drag = frameResize;
    const width = Math.max(
      80,
      drag.width + (event.clientX - drag.startX) / graphZoom,
    );
    const height = Math.max(
      48,
      drag.height + (event.clientY - drag.startY) / graphZoom,
    );
    boardRead = {
      ...boardRead,
      board: {
        ...drag.board.board,
        frames: drag.board.board.frames.map((frame) =>
          frame.id === drag.id ? { ...frame, width, height } : frame,
        ),
      },
    };
  }

  function endFrameResize(event: PointerEvent): void {
    if (!frameResize || frameResize.pointerId !== event.pointerId || !boardRead)
      return;
    event.stopPropagation();
    const drag = frameResize;
    frameResize = null;
    if (
      event.type === "pointercancel" ||
      (event.clientX === drag.startX && event.clientY === drag.startY)
    ) {
      boardRead = drag.board;
      return;
    }
    scheduleBoardSave();
  }

  function resizeFrameWithKeyboard(event: KeyboardEvent, id: string): void {
    const directions: Record<string, readonly [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const direction = directions[event.key];
    if (!direction || boardBlocked || !boardRead) return;
    event.preventDefault();
    event.stopPropagation();
    const amount = event.shiftKey ? 10 : 1;
    boardRead = {
      ...boardRead,
      board: {
        ...boardRead.board,
        frames: boardRead.board.frames.map((frame) =>
          frame.id === id
            ? {
                ...frame,
                width: Math.max(80, frame.width + direction[0] * amount),
                height: Math.max(48, frame.height + direction[1] * amount),
              }
            : frame,
        ),
      },
    };
    scheduleBoardSave();
  }

  function moveFrameWithKeyboard(event: KeyboardEvent, id: string): void {
    const directions: Record<string, readonly [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const direction = directions[event.key];
    if (!direction || boardBlocked || !boardRead) return;
    event.preventDefault();
    event.stopPropagation();
    const amount = event.shiftKey ? 10 : 1;
    const moved = reparentMovedFrame(
      moveFrameSubtree(
        currentBoardDraft(),
        id,
        direction[0] * amount,
        direction[1] * amount,
      ),
      id,
    );
    boardRead = { ...boardRead, board: moved };
    layoutPositions = { ...layoutPositions, ...moved.positions };
    scheduleBoardSave();
  }

  function beginFrameDrag(event: PointerEvent, id: string): void {
    if (
      event.button !== 0 ||
      boardBlocked ||
      boardDirty ||
      boardSavePromise ||
      !boardRead
    )
      return;
    event.stopPropagation();
    frameDrag = {
      id,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      board: { ...boardRead, board: currentBoardDraft() },
      positions: layoutPositions,
    };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function moveFrameDrag(event: PointerEvent): void {
    if (!frameDrag || frameDrag.pointerId !== event.pointerId || !boardRead)
      return;
    event.stopPropagation();
    const moved = moveFrameSubtree(
      frameDrag.board.board,
      frameDrag.id,
      (event.clientX - frameDrag.startX) / graphZoom,
      (event.clientY - frameDrag.startY) / graphZoom,
    );
    boardRead = { ...boardRead, board: moved };
    layoutPositions = { ...frameDrag.positions, ...moved.positions };
  }

  function endFrameDrag(event: PointerEvent): void {
    if (!frameDrag || frameDrag.pointerId !== event.pointerId || !boardRead)
      return;
    event.stopPropagation();
    const drag = frameDrag;
    frameDrag = null;
    if (
      event.type === "pointercancel" ||
      (event.clientX === drag.startX && event.clientY === drag.startY)
    ) {
      boardRead = drag.board;
      layoutPositions = drag.positions;
      return;
    }
    boardRead = {
      ...boardRead,
      board: reparentMovedFrame(boardRead.board, drag.id),
    };
    scheduleBoardSave();
  }

  function beginNodeDrag(
    event: PointerEvent,
    identity: string,
    position?: { x: number; y: number },
  ): void {
    const node = position ?? graphNodesById.get(identity);
    if (!node || event.button !== 0 || boardBlocked) return;
    event.preventDefault();
    if (event.shiftKey || groupSelectMode) {
      event.stopPropagation();
      return;
    }
    event.stopPropagation();
    const moving = groupSelection.includes(identity)
      ? groupSelection
      : [identity];
    const known = new Map<string, { readonly x: number; readonly y: number }>([
      ...graph.nodes.map((item) => [item.identity, item] as const),
      ...(pageFlow?.nodes ?? []).map(
        (item) => [item.page.identity, item] as const,
      ),
      ...supplementaryProjection.cards.map(
        (item) => [item.resource.identity, item] as const,
      ),
    ]);
    const origins = Object.fromEntries(
      moving.flatMap((id) => {
        const point = id === identity ? node : known.get(id);
        return point ? [[id, { x: point.x, y: point.y }]] : [];
      }),
    );
    if (Object.keys(origins).length !== moving.length) return;
    graphNodeDrag = {
      identity,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      origins,
      previous: layoutPositions,
    };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function moveNodeDrag(event: PointerEvent): void {
    if (!graphNodeDrag || graphNodeDrag.pointerId !== event.pointerId) return;
    event.stopPropagation();
    layoutPositions = {
      ...layoutPositions,
      ...translateBoardSelection(
        graphNodeDrag.origins,
        (event.clientX - graphNodeDrag.startX) / graphZoom,
        (event.clientY - graphNodeDrag.startY) / graphZoom,
      ),
    };
  }

  function endNodeDrag(event: PointerEvent): void {
    if (!graphNodeDrag || graphNodeDrag.pointerId !== event.pointerId) return;
    event.stopPropagation();
    const drag = graphNodeDrag;
    graphNodeDrag = null;
    if (
      event.type === "pointercancel" ||
      (event.clientX === drag.startX && event.clientY === drag.startY)
    ) {
      layoutPositions = drag.previous;
      return;
    }
    if (event.clientX !== drag.startX || event.clientY !== drag.startY) {
      suppressGraphNodeClick = true;
      setTimeout(() => {
        suppressGraphNodeClick = false;
      }, 0);
      if (!groupSelection.includes(drag.identity)) {
        groupSelection = [];
        selectAtlasResource(drag.identity);
      }
      if (boardRead) {
        const positions = { ...boardRead.board.positions };
        for (const identity of Object.keys(drag.origins)) {
          const position = layoutPositions[identity];
          const page = pageFlow?.nodes.find(
            (item) => item.page.identity === identity,
          );
          const card = supplementaryProjection.cards.find(
            (item) => item.resource.identity === identity,
          );
          const node = page
            ? { width: PAGE_FLOW_WIDTH, height: page.height }
            : card;
          if (!position || !node) continue;
          const parentFrameId = containingBoardFrame(
            boardRead.board.frames,
            position.x + node.width / 2,
            position.y + node.height / 2,
          );
          positions[identity] = {
            ...positions[identity],
            x: position.x,
            y: position.y,
            parentFrameId,
          };
        }
        boardRead = {
          ...boardRead,
          board: {
            ...boardRead.board,
            positions,
          },
        };
      }
      scheduleBoardSave();
    }
  }

  async function refreshVault(handle: string): Promise<void> {
    if (polling) return;
    polling = true;
    try {
      const batch = await pollBlueprintVaultChanges(handle);
      if (
        batch &&
        snapshot?.handle === handle &&
        batch.revision > snapshot.revision
      ) {
        snapshot = batch.snapshot;
        reconcileSessionResources();
        if (batch.changedPaths.includes("board.json"))
          await refreshBoard(handle);
        refreshNotice = `${batch.changedPaths.length} file change${batch.changedPaths.length === 1 ? "" : "s"} indexed`;
        window.setTimeout(() => (refreshNotice = ""), 2500);
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:watch" });
    } finally {
      polling = false;
    }
  }

  async function closeVault(): Promise<void> {
    retainActiveResourceDraft();
    if (boardSaveTimer !== null) {
      clearTimeout(boardSaveTimer);
      boardSaveTimer = null;
    }
    if (!(await flushBoardSave())) return;
    if (snapshot) {
      try {
        await closeBlueprintVault(snapshot.handle);
      } catch (cause) {
        error = classifyError(cause, { source: "vault:close" });
        return;
      }
    }
    if (pollTimer !== null) clearInterval(pollTimer);
    pollTimer = null;
    snapshot = null;
    selectedIdentity = "";
    atlasScope = "overview";
    atlasBackHistory = [];
    atlasForwardHistory = [];
    atlasScopeTabs = ["overview"];
    selectedCollectionId = "";
    inspectorOpen = false;
    scopeViewports = {};
    hydratedDraftKey = "";
    draftBase = null;
    openResourceTabs = [];
    resourceViewports = {};
    navigationHistory = [];
    preview = null;
    boardPresentationReady = false;
    autoBoardPositions = {};
    expandedBoardRows = {};
    boardElementTarget = "";
    connectionPicker = null;
    boardRead = null;
    boardDirty = false;
    boardBlocked = false;
  }

  onDestroy(() => {
    if (pollTimer !== null) clearInterval(pollTimer);
    if (boardSaveTimer !== null) clearTimeout(boardSaveTimer);
    const handle = snapshot?.handle;
    if (handle)
      void flushBoardSave().then((saved) => {
        if (saved) return closeBlueprintVault(handle);
      });
  });

  return {
    get snapshot() {
      return snapshot;
    },
    set snapshot(value: typeof snapshot) {
      snapshot = value;
    },
    get preview() {
      return preview;
    },
    set preview(value: typeof preview) {
      preview = value;
    },
    get name() {
      return name;
    },
    set name(value: typeof name) {
      name = value;
    },
    get id() {
      return id;
    },
    set id(value: typeof id) {
      id = value;
    },
    get selectedIdentity() {
      return selectedIdentity;
    },
    set selectedIdentity(value: typeof selectedIdentity) {
      selectedIdentity = value;
    },
    get hydratedDraftKey() {
      return hydratedDraftKey;
    },
    set hydratedDraftKey(value: typeof hydratedDraftKey) {
      hydratedDraftKey = value;
    },
    get resourceDrafts() {
      return resourceDrafts;
    },
    set resourceDrafts(value: typeof resourceDrafts) {
      resourceDrafts = value;
    },
    get draftBase() {
      return draftBase;
    },
    set draftBase(value: typeof draftBase) {
      draftBase = value;
    },
    get commandPaletteOpen() {
      return commandPaletteOpen;
    },
    set commandPaletteOpen(value: typeof commandPaletteOpen) {
      commandPaletteOpen = value;
    },
    get commandQuery() {
      return commandQuery;
    },
    set commandQuery(value: typeof commandQuery) {
      commandQuery = value;
      commandIndex = 0;
    },
    get commandIndex() {
      return commandIndex;
    },
    get commandInput() {
      return commandInput;
    },
    set commandInput(value: typeof commandInput) {
      commandInput = value;
    },
    get quickCreateOpen() {
      return quickCreateOpen;
    },
    set quickCreateOpen(value: boolean) {
      quickCreateOpen = value;
      if (!value) newResourceBoardPoint = null;
    },
    get navigationHistory() {
      return navigationHistory;
    },
    set navigationHistory(value: typeof navigationHistory) {
      navigationHistory = value;
    },
    get atlasScope() {
      return atlasScope;
    },
    set atlasScope(value: AtlasScope) {
      atlasScope = value;
    },
    get atlasBackHistory() {
      return atlasBackHistory;
    },
    get atlasForwardHistory() {
      return atlasForwardHistory;
    },
    get canNavigateBack() {
      return atlasBackHistory.length > 0 || navigationHistory.length > 0;
    },
    get canNavigateForward() {
      return atlasForwardHistory.length > 0;
    },
    get atlasScopeTabs() {
      return atlasScopeTabs;
    },
    get atlasCollections() {
      return atlasCollections;
    },
    get currentCollectionResources() {
      return currentCollectionResources;
    },
    get selectedCollectionId() {
      return selectedCollectionId;
    },
    set selectedCollectionId(value: typeof selectedCollectionId) {
      selectedCollectionId = value;
    },
    get inspectorOpen() {
      return inspectorOpen;
    },
    set inspectorOpen(value: boolean) {
      inspectorOpen = value;
    },
    get tabsRailOpen() {
      return tabsRailOpen;
    },
    set tabsRailOpen(value: boolean) {
      tabsRailOpen = value;
    },
    get graphViewportElement() {
      return graphViewportElement;
    },
    set graphViewportElement(value: HTMLDivElement | undefined) {
      graphViewportElement = value;
    },
    get openResourceTabs() {
      return openResourceTabs;
    },
    set openResourceTabs(value: typeof openResourceTabs) {
      openResourceTabs = value;
    },
    get searchInput() {
      return searchInput;
    },
    set searchInput(value: typeof searchInput) {
      searchInput = value;
    },
    get resourceListElement() {
      return resourceListElement;
    },
    set resourceListElement(value: typeof resourceListElement) {
      resourceListElement = value;
    },
    get resourceListScrollTop() {
      return resourceListScrollTop;
    },
    set resourceListScrollTop(value: typeof resourceListScrollTop) {
      resourceListScrollTop = value;
    },
    get resourceListViewportHeight() {
      return resourceListViewportHeight;
    },
    set resourceListViewportHeight(value: typeof resourceListViewportHeight) {
      resourceListViewportHeight = value;
    },
    get draftName() {
      return draftName;
    },
    set draftName(value: typeof draftName) {
      draftName = value;
    },
    get conflictReview() {
      return conflictReview;
    },
    set conflictReview(value: typeof conflictReview) {
      conflictReview = value;
    },
    get stagedReview() {
      return stagedReview;
    },
    set stagedReview(value: typeof stagedReview) {
      stagedReview = value;
    },
    get mergeText() {
      return mergeText;
    },
    set mergeText(value: typeof mergeText) {
      mergeText = value;
    },
    get mergeChoices() {
      return mergeChoices;
    },
    set mergeChoices(value: typeof mergeChoices) {
      mergeChoices = value;
    },
    get newButtonLabel() {
      return newButtonLabel;
    },
    set newButtonLabel(value: typeof newButtonLabel) {
      newButtonLabel = value;
    },
    get newButtonTarget() {
      return newButtonTarget;
    },
    set newButtonTarget(value: typeof newButtonTarget) {
      newButtonTarget = value;
    },
    get newComponentTarget() {
      return newComponentTarget;
    },
    set newComponentTarget(value: typeof newComponentTarget) {
      newComponentTarget = value;
    },
    get componentPropName() {
      return componentPropName;
    },
    set componentPropName(value: typeof componentPropName) {
      componentPropName = value;
    },
    get componentPropType() {
      return componentPropType;
    },
    set componentPropType(value: typeof componentPropType) {
      componentPropType = value;
    },
    get componentPropRequired() {
      return componentPropRequired;
    },
    set componentPropRequired(value: typeof componentPropRequired) {
      componentPropRequired = value;
    },
    get componentFieldsDraft() {
      return componentFieldsDraft;
    },
    set componentFieldsDraft(value: typeof componentFieldsDraft) {
      componentFieldsDraft = value;
    },
    get tokenValueDraft() {
      return tokenValueDraft;
    },
    set tokenValueDraft(value: typeof tokenValueDraft) {
      tokenValueDraft = value;
    },
    get themeTokensDraft() {
      return themeTokensDraft;
    },
    set themeTokensDraft(value: typeof themeTokensDraft) {
      themeTokensDraft = value;
    },
    get assetPathDraft() {
      return assetPathDraft;
    },
    set assetPathDraft(value: typeof assetPathDraft) {
      assetPathDraft = value;
    },
    get assetTagsDraft() {
      return assetTagsDraft;
    },
    set assetTagsDraft(value: typeof assetTagsDraft) {
      assetTagsDraft = value;
    },
    get assetLicenseDraft() {
      return assetLicenseDraft;
    },
    set assetLicenseDraft(value: typeof assetLicenseDraft) {
      assetLicenseDraft = value;
    },
    get assetAttributionDraft() {
      return assetAttributionDraft;
    },
    set assetAttributionDraft(value: typeof assetAttributionDraft) {
      assetAttributionDraft = value;
    },
    get assetDescriptionDraft() {
      return assetDescriptionDraft;
    },
    set assetDescriptionDraft(value: typeof assetDescriptionDraft) {
      assetDescriptionDraft = value;
    },
    get relationshipFromDraft() {
      return relationshipFromDraft;
    },
    set relationshipFromDraft(value: typeof relationshipFromDraft) {
      relationshipFromDraft = value;
    },
    get relationshipToDraft() {
      return relationshipToDraft;
    },
    set relationshipToDraft(value: typeof relationshipToDraft) {
      relationshipToDraft = value;
    },
    get relationshipTypeDraft() {
      return relationshipTypeDraft;
    },
    set relationshipTypeDraft(value: typeof relationshipTypeDraft) {
      relationshipTypeDraft = value;
    },
    get genericResourceFieldsDraft() {
      return genericResourceFieldsDraft;
    },
    set genericResourceFieldsDraft(value: typeof genericResourceFieldsDraft) {
      genericResourceFieldsDraft = value;
    },
    get pageStatesDraft() {
      return pageStatesDraft;
    },
    set pageStatesDraft(value: typeof pageStatesDraft) {
      pageStatesDraft = value;
    },
    get pageRouteDraft() {
      return pageRouteDraft;
    },
    set pageRouteDraft(value: typeof pageRouteDraft) {
      pageRouteDraft = value;
    },
    get pagePurposeDraft() {
      return pagePurposeDraft;
    },
    set pagePurposeDraft(value: typeof pagePurposeDraft) {
      pagePurposeDraft = value;
    },
    get pageAccessDraft() {
      return selectedPageAccess;
    },
    get promptsDraft() {
      return promptsDraft;
    },
    set promptsDraft(value: string) {
      promptsDraft = value;
    },
    get pageParentFrameId() {
      return selected?.kind === "page"
        ? (boardRead?.board.positions[selected.identity]?.parentFrameId ?? null)
        : null;
    },
    set pageAccessDraft(value: typeof pageAccessDraft) {
      if (
        !selected ||
        selected.kind !== "page" ||
        !boardRead?.board.positions[selected.identity]?.parentFrameId
      )
        pageAccessDraft = value;
    },
    get interactionsDraft() {
      return interactionsDraft;
    },
    set interactionsDraft(value: typeof interactionsDraft) {
      interactionsDraft = value;
    },
    get newInteractionSource() {
      return newInteractionSource;
    },
    set newInteractionSource(value: typeof newInteractionSource) {
      newInteractionSource = value;
    },
    get newInteractionEvent() {
      return newInteractionEvent;
    },
    set newInteractionEvent(value: typeof newInteractionEvent) {
      newInteractionEvent = value;
    },
    get newInteractionAction() {
      return newInteractionAction;
    },
    set newInteractionAction(value: typeof newInteractionAction) {
      newInteractionAction = value;
    },
    get newInteractionTarget() {
      return newInteractionTarget;
    },
    set newInteractionTarget(value: typeof newInteractionTarget) {
      newInteractionTarget = value;
    },
    get compositionDraft() {
      return compositionDraft;
    },
    set compositionDraft(value: typeof compositionDraft) {
      compositionDraft = value;
    },
    get newPrimitiveKind() {
      return newPrimitiveKind;
    },
    set newPrimitiveKind(value: typeof newPrimitiveKind) {
      newPrimitiveKind = value;
    },
    get newPrimitiveText() {
      return newPrimitiveText;
    },
    set newPrimitiveText(value: typeof newPrimitiveText) {
      newPrimitiveText = value;
    },
    get primitiveCounter() {
      return primitiveCounter;
    },
    set primitiveCounter(value: typeof primitiveCounter) {
      primitiveCounter = value;
    },
    get newResourceName() {
      return newResourceName;
    },
    get newResourceRoute() {
      return newResourceRoute;
    },
    set newResourceRoute(value: string) {
      newResourceRoute = value;
    },
    cancelQuickCreate,
    get quickCreateNameInput() {
      return quickCreateNameInput;
    },
    set quickCreateNameInput(value: HTMLInputElement | undefined) {
      quickCreateNameInput = value;
    },
    get newComponentCategory() {
      return newComponentCategory;
    },
    set newComponentCategory(value: string) {
      newComponentCategory = value;
    },
    get newComponentPurpose() {
      return newComponentPurpose;
    },
    set newComponentPurpose(value: string) {
      newComponentPurpose = value;
    },
    set newResourceName(value: typeof newResourceName) {
      newResourceName = value;
    },
    get newResourceKind() {
      return newResourceKind;
    },
    set newResourceKind(value: typeof newResourceKind) {
      newResourceKind = value;
    },
    get newRelationshipTarget() {
      return newRelationshipTarget;
    },
    set newRelationshipTarget(value: typeof newRelationshipTarget) {
      newRelationshipTarget = value;
    },
    get newResourceId() {
      return newResourceId;
    },
    set newResourceId(value: typeof newResourceId) {
      newResourceId = value;
    },
    get query() {
      return query;
    },
    set query(value: typeof query) {
      query = value;
    },
    get loading() {
      return loading;
    },
    set loading(value: typeof loading) {
      loading = value;
    },
    get error() {
      return error;
    },
    set error(value: typeof error) {
      error = value;
    },
    get refreshNotice() {
      return refreshNotice;
    },
    set refreshNotice(value: typeof refreshNotice) {
      refreshNotice = value;
    },
    get pollTimer() {
      return pollTimer;
    },
    set pollTimer(value: typeof pollTimer) {
      pollTimer = value;
    },
    get polling() {
      return polling;
    },
    set polling(value: typeof polling) {
      polling = value;
    },
    get spacePanning() {
      return spacePanning;
    },
    get isPanning() {
      return Boolean(graphDrag);
    },
    get minimapOpen() {
      return minimapOpen;
    },
    set minimapOpen(value: typeof minimapOpen) {
      minimapOpen = value;
      scheduleSessionSave();
    },
    get pageNodeMode() {
      return pageNodeMode;
    },
    set pageNodeMode(value: typeof pageNodeMode) {
      pageNodeMode = value;
      scheduleSessionSave();
    },
    get boardLayers() {
      return boardLayers;
    },
    set boardLayers(value: typeof boardLayers) {
      boardLayers = value;
      scheduleSessionSave();
    },
    get graphZoom() {
      return graphZoom;
    },
    set graphZoom(value: typeof graphZoom) {
      graphZoom = value;
    },
    get graphPanX() {
      return graphPanX;
    },
    set graphPanX(value: typeof graphPanX) {
      graphPanX = value;
    },
    get graphPanY() {
      return graphPanY;
    },
    set graphPanY(value: typeof graphPanY) {
      graphPanY = value;
    },
    get resourceViewports() {
      return resourceViewports;
    },
    set resourceViewports(value: typeof resourceViewports) {
      resourceViewports = value;
    },
    get assetPreview() {
      return assetPreview;
    },
    set assetPreview(value: typeof assetPreview) {
      assetPreview = value;
    },
    get assetLoading() {
      return assetLoading;
    },
    set assetLoading(value: typeof assetLoading) {
      assetLoading = value;
    },
    get graphFocus() {
      return graphFocus;
    },
    set graphFocus(value: typeof graphFocus) {
      graphFocus = value;
    },
    get graphLens() {
      return graphLens;
    },
    set graphLens(value: typeof graphLens) {
      graphLens = value;
    },
    get pageFlow() {
      return visiblePageFlow;
    },
    get allPageFlow() {
      return pageFlow;
    },
    get canvasTool() {
      return canvasTool;
    },
    get graphViewportSize() {
      return graphViewportSize;
    },
    get visibleDiagnostics() {
      return visibleDiagnostics;
    },
    set visibleDiagnostics(value: typeof visibleDiagnostics) {
      visibleDiagnostics = value;
    },
    get layoutPositions() {
      return layoutPositions;
    },
    set layoutPositions(value: typeof layoutPositions) {
      layoutPositions = value;
    },
    get savedViews() {
      return savedViews;
    },
    set savedViews(value: typeof savedViews) {
      savedViews = value;
    },
    get visualGroups() {
      return visualGroups;
    },
    set visualGroups(value: typeof visualGroups) {
      visualGroups = value;
    },
    get groupSelection() {
      return groupSelection;
    },
    set groupSelection(value: typeof groupSelection) {
      groupSelection = value;
    },
    get groupSelectMode() {
      return groupSelectMode;
    },
    set groupSelectMode(value: typeof groupSelectMode) {
      groupSelectMode = value;
    },
    get newSavedViewName() {
      return newSavedViewName;
    },
    set newSavedViewName(value: typeof newSavedViewName) {
      newSavedViewName = value;
    },
    get selectedSavedViewId() {
      return selectedSavedViewId;
    },
    set selectedSavedViewId(value: typeof selectedSavedViewId) {
      selectedSavedViewId = value;
    },
    get newVisualGroupName() {
      return newVisualGroupName;
    },
    set newVisualGroupName(value: typeof newVisualGroupName) {
      newVisualGroupName = value;
    },
    get graphNodeDrag() {
      return graphNodeDrag;
    },
    set graphNodeDrag(value: typeof graphNodeDrag) {
      graphNodeDrag = value;
    },
    get layoutSaveTimer() {
      return layoutSaveTimer;
    },
    set layoutSaveTimer(value: typeof layoutSaveTimer) {
      layoutSaveTimer = value;
    },
    get sessionSaveTimer() {
      return sessionSaveTimer;
    },
    set sessionSaveTimer(value: typeof sessionSaveTimer) {
      sessionSaveTimer = value;
    },
    get graphDrag() {
      return graphDrag;
    },
    set graphDrag(value: typeof graphDrag) {
      graphDrag = value;
    },
    get resources() {
      return resources;
    },
    get resourceRowHeight() {
      return resourceRowHeight;
    },
    get resourceListOverscan() {
      return resourceListOverscan;
    },
    get resourceListRange() {
      return resourceListRange;
    },
    get resourceListStart() {
      return resourceListStart;
    },
    get resourceListEnd() {
      return resourceListEnd;
    },
    get visibleResources() {
      return visibleResources;
    },
    get commandResults() {
      return commandResults;
    },
    get inspectorReferenceGroups() {
      return inspectorReferenceGroups;
    },
    get selected() {
      return selected;
    },
    get draftSourceChanged() {
      return draftSourceChanged;
    },
    get conflictMerge() {
      return conflictMerge;
    },
    get unresolvedMergePaths() {
      return unresolvedMergePaths;
    },
    get openTabs() {
      return openTabs;
    },
    get breadcrumbs() {
      return breadcrumbs;
    },
    get pageChildren() {
      return pageChildren;
    },
    get pageInteractions() {
      return pageInteractions;
    },
    get pageInteractionSources() {
      return pageInteractionSources;
    },
    get pageDetailsDirty() {
      return pageDetailsDirty;
    },
    get pageResources() {
      return pageResources;
    },
    get endpointResources() {
      return endpointResources;
    },
    get componentResources() {
      return componentResources;
    },
    get componentChoices() {
      return componentChoices;
    },
    get assetResources() {
      return assetResources;
    },
    get relationshipTargets() {
      return relationshipTargets;
    },
    get selectedEditable() {
      return selectedEditable;
    },
    get genericResourceEditor() {
      return genericResourceEditor;
    },
    get graph() {
      return graph;
    },
    get graphNodesById() {
      return graphNodesById;
    },
    get lensGraph() {
      return lensGraph;
    },
    get graphTransform() {
      return graphTransform;
    },
    get focusedGraph() {
      return focusedGraph;
    },
    get visibleGraph() {
      return visibleGraph;
    },
    get visibleGraphNodes() {
      return visibleGraphNodes;
    },
    get visibleGraphEdges() {
      return visibleGraphEdges;
    },
    get visualGroupBounds() {
      return visualGroupBounds;
    },
    get boardFrames() {
      return boardFrames;
    },
    get visibleBoardFrames() {
      return boardFrames.filter(
        (frame) =>
          !collapsedAncestor(boardFrames, frame.parentFrameId, collapsedFrames),
      );
    },
    get collapsedFrames() {
      return collapsedFrames;
    },
    toggleFrameCollapsed,
    get boardElementTarget() {
      return boardElementTarget;
    },
    set boardElementTarget(value: string) {
      boardElementTarget = value;
    },
    get boardElementParent() {
      return boardElementParent;
    },
    get boardElementKind() {
      return boardElementKind;
    },
    set boardElementKind(value: string) {
      boardElementKind = value;
    },
    get boardElementName() {
      return boardElementName;
    },
    set boardElementName(value: string) {
      boardElementName = value;
    },
    get boardElementComponent() {
      return boardElementComponent;
    },
    set boardElementComponent(value: string) {
      boardElementComponent = value;
    },
    get boardElementAsset() {
      return boardElementAsset;
    },
    set boardElementAsset(value: string) {
      boardElementAsset = value;
    },
    get boardElementQuery() {
      return boardElementQuery;
    },
    set boardElementQuery(value: string) {
      boardElementQuery = value;
      const options = filterBoardElementKinds(value);
      if (!options.some(([kind]) => kind === boardElementKind))
        boardElementKind = options[0]?.[0] ?? "";
    },
    get boardElementOptions() {
      return boardElementOptions;
    },
    get boardElementSaving() {
      return boardElementSaving;
    },
    get boardElementInput() {
      return boardElementInput;
    },
    get connectionPicker() {
      return connectionPicker;
    },
    get collectionEditor() {
      return collectionEditor;
    },
    get extraction() {
      return extraction;
    },
    get extractionSaving() {
      return extractionSaving;
    },
    get extractionInput() {
      return extractionInput;
    },
    set extractionInput(value: HTMLInputElement | undefined) {
      extractionInput = value;
    },
    get variantEditor() {
      return variantEditor;
    },
    get variantEditIndex() {
      return variantEditIndex;
    },
    set variantEditIndex(value: number) {
      variantEditIndex = value;
      variantEditTarget = "";
    },
    get variantEditTarget() {
      return variantEditTarget;
    },
    set variantEditTarget(value: string) {
      variantEditTarget = value;
    },
    get variantEditKind() {
      return variantEditKind;
    },
    set variantEditKind(
      value: "update" | "props" | "action" | "hide" | "insertAfter",
    ) {
      variantEditKind = value;
    },
    get variantEditValue() {
      return variantEditValue;
    },
    set variantEditValue(value: string) {
      variantEditValue = value;
    },
    get variantEditRows() {
      return variantOutline();
    },
    get variantEdits() {
      return selectedVariantEdits();
    },
    get variantUnresolved() {
      if (!selected || selected.kind !== "component") return [];
      const base =
        selected.value[compositionField(selected.kind, selected.value)] ?? [];
      const edits = selectedVariantEdits();
      return isBlueprintCompositionTree(base) && edits
        ? resolveComponentVariant(base, edits).unresolved
        : [-1];
    },
    get overrideEditor() {
      return overrideEditor;
    },
    get overrideSaving() {
      return overrideSaving;
    },
    get overrideOptions() {
      const component = snapshot?.resources.find(
        (item) =>
          item.identity === overrideEditor?.component &&
          item.kind === "component",
      );
      return overrideEditor?.category === "slot"
        ? componentSlotOptions(component?.value.slots)
        : overrideEditor?.category === "state"
          ? componentStateOptions(component?.value.states)
          : componentPropOptions(component?.value.props);
    },
    get overridePageStates() {
      return componentStateOptions(overrideEditor?.value.states);
    },
    get variantSaving() {
      return variantSaving;
    },
    get variantOptions() {
      const component = snapshot?.resources.find(
        (item) =>
          item.identity === variantEditor?.component &&
          item.kind === "component",
      );
      return componentVariantOptions(component?.value.variants);
    },
    get collectionSaving() {
      return collectionSaving;
    },
    get collectionTemplateRows() {
      return collectionTemplateRows(
        collectionEditor?.draft.templateChildren ?? [],
      );
    },
    get collectionDepth() {
      return collectionParents.length;
    },
    get collectionTemplateKind() {
      return collectionTemplateKind;
    },
    set collectionTemplateKind(value: string) {
      collectionTemplateKind = value;
    },
    get collectionTemplateName() {
      return collectionTemplateName;
    },
    set collectionTemplateName(value: string) {
      collectionTemplateName = value;
    },
    get collectionTemplateComponent() {
      return collectionTemplateComponent;
    },
    set collectionTemplateComponent(value: string) {
      collectionTemplateComponent = value;
    },
    get collectionTemplateAsset() {
      return collectionTemplateAsset;
    },
    set collectionTemplateAsset(value: string) {
      collectionTemplateAsset = value;
    },
    get collectionInput() {
      return collectionInput;
    },
    set collectionInput(value: HTMLInputElement | undefined) {
      collectionInput = value;
    },
    get collectionModels() {
      return (snapshot?.resources ?? []).filter(
        (item) => item.kind === "model",
      );
    },
    get collectionStateOptions() {
      const states = collectionEditor?.value.states;
      return Array.isArray(states)
        ? states.flatMap((state) => {
            if (typeof state === "string") return [{ id: state, name: state }];
            if (!state || typeof state !== "object" || Array.isArray(state))
              return [];
            const value = state as Record<string, unknown>;
            const id =
              typeof value.id === "string"
                ? value.id
                : typeof value.name === "string"
                  ? value.name
                  : "";
            return id
              ? [{ id, name: typeof value.name === "string" ? value.name : id }]
              : [];
          })
        : [];
    },
    get collectionHasLoading() {
      return collectionEditor
        ? collectionHasState(collectionEditor.row, "loading")
        : false;
    },
    get collectionHasEmpty() {
      return collectionEditor
        ? collectionHasState(collectionEditor.row, "empty")
        : false;
    },
    set connectionPicker(value: typeof connectionPicker) {
      connectionPicker = value;
    },
    get connectionQuery() {
      return connectionQuery;
    },
    set connectionQuery(value: string) {
      connectionQuery = value;
    },
    get connectionTargets() {
      return connectionTargets;
    },
    get connectionPlan() {
      return connectionPlan;
    },
    get connectionResetPlan() {
      return connectionResetPlan;
    },
    get connectionCreateKind() {
      return connectionCreateKind;
    },
    set connectionCreateKind(value: typeof connectionCreateKind) {
      connectionCreateKind = value;
    },
    get connectionCreateName() {
      return connectionCreateName;
    },
    set connectionCreateName(value: string) {
      connectionCreateName = value;
    },
    get connectionCreateId() {
      return connectionCreateId;
    },
    get connectionCreatePlan() {
      return connectionCreatePlan;
    },
    get connectionCreateInput() {
      return connectionCreateInput;
    },
    set connectionCreateInput(value: HTMLInputElement | undefined) {
      connectionCreateInput = value;
    },
    get connectionSaving() {
      return connectionSaving;
    },
    get connectionInput() {
      return connectionInput;
    },
    set connectionInput(value: HTMLInputElement | undefined) {
      connectionInput = value;
    },
    set boardElementInput(value: HTMLInputElement | undefined) {
      boardElementInput = value;
    },
    get supplementaryCards() {
      return supplementaryCards;
    },
    captureResourceEditorDraft,
    restoreResourceEditorDraft,
    resourceEditorDraftKey,
    retainActiveResourceDraft,
    runCommand,
    openQuickCreate,
    navigateResource,
    focusBoardResource,
    toggleBoardRow,
    editBoardRow,
    copyBoardCompositionRow,
    pasteBoardCompositionRow,
    openCollectionEditor,
    closeCollectionEditor,
    saveCollectionEditor,
    addCollectionTemplateElement,
    openBoardComponentDefinition,
    openExtraction,
    closeExtraction,
    saveExtraction,
    openVariantEditor,
    openOverrideEditor,
    closeOverrideEditor,
    selectOverrideProp,
    saveOverrideEditor,
    closeVariantEditor,
    saveVariantEditor,
    openNestedCollection,
    cancelNestedCollection,
    editCollectionTemplateElement,
    renameCollectionTemplateElement,
    openBoardElement,
    addComponentToPage,
    createBoardElement,
    updateResourceListViewport,
    resetResourceListScroll,
    revealResourceInList,
    moveResourceListFocus,
    rememberCurrentViewport,
    activateResource,
    closeResourceTab,
    navigateBack,
    navigateForward,
    enterAtlasCollection,
    navigateAtlasScope,
    openSelectedDirectory,
    prepareNewVault,
    createVault,
    saveResourcePatch,
    deleteSelectedResource,
    canDeleteResource,
    runResourceHistory,
    createResource,
    compareConflict,
    chooseConflictMerge,
    resolveConflict,
    inspectStagedOperation,
    resolveStagedOperation,
    saveResourceName,
    typedResourceReferenceIdentity,
    saveRelationshipFields,
    saveGenericResourceFields,
    previewAsset,
    replaceAsset,
    beginGraphPan,
    connectPageElement,
    openConnectionPicker,
    setConnectionTarget,
    startConnectionCreation,
    createConnectionDestination,
    closeConnectionPicker,
    resetInstanceConnection,
    panGraphWithWheel,
    moveGraphPan,
    endGraphPan,
    zoomGraphOut,
    zoomGraphIn,
    setGraphZoomPreset,
    resetGraphViewport,
    fitGraphSelection,
    resetGraphZoom,
    centerGraphOnEntry,
    centerGraphOn,
    setCanvasTool,
    alignPageSelection,
    distributePageSelection,
    arrangeSelection,
    get canArrangeBoard() {
      return canArrangeBoard;
    },
    get arrangementOpen() {
      return arrangement !== null;
    },
    get arrangingBoard() {
      return arrangingBoard;
    },
    previewBoardArrangement,
    cancelBoardArrangement,
    applyBoardArrangement,
    toggleGraphFocus,
    toggleGroupSelectionMode,
    activateGraphNode,
    handleGraphNodeKeydown,
    dismissCommandPaletteBackdrop,
    dismissConflictReview,
    dismissStagedReview,
    savePageChildren,
    savePageCompositionDraft,
    savePageInteractions,
    patchPageInteraction,
    patchInteractionAction,
    addPageInteraction,
    deletePageInteraction,
    savePageStates,
    createSkillResource,
    saveSkillResource,
    savePageDetails,
    setEntryPage,
    savePrompts,
    savePageRequires,
    savePageRequirements,
    updateSelectedPagesAccess,
    addPagePrimitive,
    createPagePrimitive,
    saveTokenValue,
    saveThemeTokens,
    updateThemeToken,
    saveAssetMetadata,
    addComponentProp,
    updateComponentProp,
    addComponentNamedItem,
    setComponentToken,
    removeComponentToken,
    removeComponentNamedItem,
    renameComponentNamedItem,
    appendVariantEdit,
    resetVariantEdit,
    duplicateComponentNamedItem,
    componentPropContractObject,
    saveComponentFields,
    saveComponentOverviewField,
    addComponentInstance,
    editChildText,
    compositionElementById,
    subtreeElementIds,
    changePageComposition,
    duplicatePagePrimitive,
    reorderPageComposition,
    addNestedPagePrimitive,
    childText,
    childDestination,
    previewKind,
    formatStructure,
    changeChildDestination,
    addNavigationButton,
    addQuickPageButton,
    changeChildAsset,
    startWatching,
    restoreVaultPresentation,
    scheduleSessionSave,
    scheduleLayoutSave,
    saveNamedView,
    applySavedView,
    toggleGroupSelection,
    createVisualGroup,
    removeVisualGroup,
    beginNodeDrag,
    beginFrameDrag,
    moveFrameWithKeyboard,
    fitFrame,
    focusFrame,
    beginFrameResize,
    moveFrameResize,
    endFrameResize,
    resizeFrameWithKeyboard,
    moveFrameDrag,
    endFrameDrag,
    moveNodeDrag,
    endNodeDrag,
    refreshVault,
    closeVault,
  };
}
