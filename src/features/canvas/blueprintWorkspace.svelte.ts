import {
  PAGE_FLOW_WIDTH,
  projectPageFlow,
} from "../../lib/atlas-vault/pageFlowCore.ts";
import { onDestroy, onMount, tick, untrack } from "svelte";
import { RESOURCE_REGISTRY } from "../../lib/atlas-vault/contract.ts";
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
} from "../../lib/atlas-vault/commandPaletteCore.ts";
import { computeResourceListRange } from "../../lib/atlas-vault/resourceListCore.ts";
import {
  addBlueprintCompositionElement,
  moveBlueprintCompositionElement,
  updateBlueprintCompositionElement,
  type BlueprintCompositionOperation,
} from "../../lib/atlas-vault/compositionCore.ts";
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
  inspectBlueprintConflict,
  initializeBlueprintVault,
  openBlueprintVault,
  pickBlueprintVaultDirectory,
  pollBlueprintVaultChanges,
  previewBlueprintVaultInitialization,
  readBlueprintAsset,
  replaceBlueprintAsset,
  readBlueprintLayout,
  readBlueprintSession,
  resolveBlueprintConflict,
  inspectBlueprintStagedOperation,
  resolveBlueprintStagedOperation,
  undoBlueprintResourceEdit,
  redoBlueprintResourceEdit,
  saveBlueprintLayout,
  saveBlueprintSession,
  type BlueprintConflictReview,
  type BlueprintStagedOperationReview,
  type BlueprintSavedView,
  type BlueprintVisualGroup,
  type BlueprintVaultInitPreview,
  type BlueprintVaultManifest,
  type BlueprintVaultSnapshot,
} from "../../lib/ipc/vault.ts";

export function createBlueprintWorkspaceController() {
  type AtlasLocation = {
    readonly scope: AtlasScope;
    readonly identity: string;
  };

  type ResourceEditorDraft = {
    draftName: string;
    pageRouteDraft: string;
    pagePurposeDraft: string;
    pageAccessDraft: string;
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
  let commandInput: HTMLInputElement | undefined = $state();
  let quickCreateOpen = $state(false);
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
  let pageAccessDraft = $state("public");
  let interactionsDraft = $state("[]");
  let newInteractionSource = $state("");
  let newInteractionEvent = $state("activate");
  let newInteractionAction = $state("navigate");
  let newInteractionTarget = $state("");
  let compositionDraft = $state("[]");
  let newPrimitiveKind = $state("heading");
  let newPrimitiveText = $state("");
  let primitiveCounter = 0;
  let newResourceName = $state("");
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
  let graphLens = $state<BlueprintGraphLens>("overview");
  let graphViewportSize = $state({ width: 1200, height: 720 });
  let graphViewportElement: HTMLDivElement | undefined = $state();
  const atlasCollections = $derived(
    deriveAtlasCollections(snapshot?.resources ?? []),
  );
  const currentCollectionResources = $derived(
    atlasScope !== "overview" && atlasScope !== "composition"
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
  let savedViews = $state<BlueprintSavedView[]>([]);
  let visualGroups = $state<BlueprintVisualGroup[]>([]);
  let groupSelection = $state<string[]>([]);
  let groupSelectMode = $state(false);
  let newSavedViewName = $state("");
  let selectedSavedViewId = $state("");
  let newVisualGroupName = $state("");
  let graphNodeDrag: {
    readonly identity: string;
    readonly pointerId: number;
    readonly startX: number;
    readonly startY: number;
    readonly x: number;
    readonly y: number;
  } | null = null;
  let layoutSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let sessionSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let graphDrag: {
    readonly pointerId: number;
    readonly x: number;
    readonly y: number;
    readonly panX: number;
    readonly panY: number;
  } | null = null;

  const resources = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return [...(snapshot?.resources ?? [])]
      .filter((resource) => resource.kind === "page")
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
      (snapshot?.resources ?? []).filter(
        (resource) => resource.kind === "page",
      ),
      commandQuery,
    ).filter(
      (result) =>
        result.id.startsWith("resource:page:") ||
        [
          "create:page",
          "focus",
          "lens:overview",
          "lens:pages",
          "lens:navigation",
          "lens:composition",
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
                ATLAS_COLLECTIONS.find((item) => item.id === atlasScope)
                  ?.name ?? atlasScope,
            },
            ...(selected ? [selected] : []),
          ],
  );
  const pageChildren = $derived.by(() =>
    (selected?.kind === "page" || selected?.kind === "component") &&
    Array.isArray(selected.value.children)
      ? (selected.value.children as Record<string, unknown>[])
      : [],
  );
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
        pageAccessDraft !== String(selected.value.access ?? "public")),
  );
  const pageResources = $derived(
    (snapshot?.resources ?? []).filter((resource) => resource.kind === "page"),
  );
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
      nodes: projected.nodes.map((node) => ({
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
          layoutPositions,
        )
      : null,
  );
  const lensGraph = $derived(
    projectAtlasScopeGraph(graph, atlasScope, snapshot?.resources ?? []),
  );
  const visiblePageFlow = $derived.by(() => {
    if (!pageFlow) return null;
    const neighborhood =
      graphFocus && selectedIdentity ? new Set([selectedIdentity]) : null;
    if (neighborhood) {
      for (const edge of pageFlow.edges) {
        if (edge.source === selectedIdentity) neighborhood.add(edge.target);
        if (edge.target === selectedIdentity) neighborhood.add(edge.source);
      }
    }
    const nodes = pageFlow.nodes.filter(
      (node) =>
        (!neighborhood || neighborhood.has(node.page.identity)) &&
        node.x * graphZoom + graphPanX < graphViewportSize.width + 100 &&
        (node.x + PAGE_FLOW_WIDTH) * graphZoom + graphPanX > -100 &&
        node.y * graphZoom + graphPanY < graphViewportSize.height + 100 &&
        (node.y + node.height) * graphZoom + graphPanY > -100,
    );
    const visible = new Set(nodes.map((node) => node.page.identity));
    const edges = pageFlow.edges.filter(
      (edge) =>
        (!neighborhood ||
          (neighborhood.has(edge.source) && neighborhood.has(edge.target))) &&
        (visible.has(edge.source) || visible.has(edge.target)),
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
    if (
      !componentResources.some(
        (resource) => resource.identity === newComponentTarget,
      )
    ) {
      newComponentTarget = componentResources[0]?.identity ?? "";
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
      const tokenValue = selected.value.value ?? selected.value.alias ?? "";
      tokenValueDraft =
        tokenValue && typeof tokenValue === "object" && "id" in tokenValue
          ? String((tokenValue as { id?: unknown }).id ?? "")
          : typeof tokenValue === "string"
            ? tokenValue
            : JSON.stringify(tokenValue);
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
      pageAccessDraft = String(selected.value.access ?? "public");
      pageStatesDraft = Array.isArray(selected.value.states)
        ? selected.value.states.map(String).join(", ")
        : "";
      interactionsDraft = JSON.stringify(
        selected.value.interactions ?? [],
        null,
        2,
      );
      compositionDraft = JSON.stringify(selected.value.children ?? [], null, 2);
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
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (snapshot) {
          commandPaletteOpen = true;
          commandQuery = "";
          requestAnimationFrame(() => commandInput?.focus());
        } else {
          searchInput?.focus();
          searchInput?.select();
        }
      } else if (commandPaletteOpen && event.key === "Escape") {
        event.preventDefault();
        commandPaletteOpen = false;
      } else if (commandPaletteOpen && event.key === "Enter") {
        event.preventDefault();
        const first = commandResults[0];
        if (first) runCommand(first.id);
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
        const toolKeys: Readonly<Record<string, typeof canvasTool>> = {
          v: "select",
          h: "pan",
          " ": "pan",
          c: "connect",
          a: "insert",
          g: "group",
          n: "note",
        };
        const tool = toolKeys[event.key.toLowerCase()];
        if (tool && snapshot && atlasScope !== "components") {
          event.preventDefault();
          setCanvasTool(tool);
        }
      }
    };
    window.addEventListener("keydown", handleShortcut);
    return () => window.removeEventListener("keydown", handleShortcut);
  });

  function runCommand(id: string): void {
    const lens = blueprintPaletteCommandLens(id);
    commandPaletteOpen = false;
    if (id.startsWith("create:")) {
      openQuickCreate(id.slice("create:".length));
    } else if (id.startsWith("resource:")) {
      navigateResource(id.slice("resource:".length));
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

  function openQuickCreate(requestedKind?: string): void {
    if (!snapshot) return;
    newResourceKind = requestedKind === "page" ? requestedKind : "page";
    newResourceName = "";
    quickCreateOpen = true;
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
      location.scope === "overview"
        ? ""
        : location.scope === "composition"
          ? "pages"
          : location.scope;
    graphLens =
      location.scope === "overview"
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
    if (location.scope !== "overview" && location.scope !== "composition") {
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
      scope !== "components"
    )
      return;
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

  function navigateResource(identity: string): void {
    const resource = snapshot?.resources.find(
      (item) => item.identity === identity,
    );
    if (!resource) return;
    if (resource.kind === "component") {
      navigateAtlasScope("components");
      return;
    }
    if (resource.kind !== "page") return;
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
      scope === "overview" ? "" : scope === "composition" ? "pages" : scope;
    const tabScope = scope === "composition" ? "pages" : scope;
    if (tabScope !== "overview" && !atlasScopeTabs.includes(tabScope)) {
      atlasScopeTabs = [...atlasScopeTabs, tabScope].slice(-12);
    }
    graphLens =
      scope === "overview"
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
    navigateResource(next.identity);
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

  async function runResourceHistory(direction: "undo" | "redo"): Promise<void> {
    if (!snapshot) return;
    error = null;
    try {
      const result =
        direction === "undo"
          ? await undoBlueprintResourceEdit(snapshot.handle)
          : await redoBlueprintResourceEdit(snapshot.handle);
      snapshot = result.snapshot;
      if (result.conflict) {
        refreshNotice = "History edit conflicted with an external file change.";
      }
    } catch (cause) {
      error = classifyError(cause, { source: `vault:${direction}` });
    }
  }

  async function createResource(): Promise<void> {
    if (!snapshot || !newResourceName.trim() || !newResourceId) return;
    error = null;
    try {
      const resource: Record<string, unknown> = {
        kind: "page",
        id: newResourceId,
        name: newResourceName.trim(),
        children: [],
      };
      const result = await createBlueprintResource(snapshot.handle, resource);
      snapshot = result.snapshot;
      rememberCurrentViewport();
      const created = result.snapshot.resources.find(
        (resource) => resource.identity === result.identity,
      );
      if (created) {
        const scope =
          created.kind === "page"
            ? "composition"
            : scopeForResourceKind(created.kind);
        atlasScope = scope;
        selectedCollectionId =
          scope === "overview" ? "" : scope === "composition" ? "pages" : scope;
        graphLens =
          scope === "overview"
            ? "overview"
            : scope === "composition" || scope === "layouts"
              ? "composition"
              : scope;
        inspectorOpen = true;
        activateResource(result.identity);
      }
      if (!openResourceTabs.includes(result.identity)) {
        openResourceTabs = [...openResourceTabs, result.identity].slice(-16);
      }
      scheduleSessionSave();
      newResourceName = "";
      newComponentPurpose = "";
      quickCreateOpen = false;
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
        const updatedBase = result.snapshot.resources.find(
          (resource) => resource.identity === identity,
        );
        if (updatedBase) {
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
    const clickedNode = Boolean(
      (event.target as HTMLElement).closest(".graph-node"),
    );
    if (
      ["design", "assets", "components", "composition"].includes(atlasScope) ||
      event.button !== 0 ||
      (clickedNode && canvasTool !== "pan") ||
      (event.target as HTMLElement).closest(
        ".atlas-collection-card, .schematic-element, button, input, select, a",
      )
    ) {
      return;
    }
    graphDrag = {
      pointerId: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      panX: graphPanX,
      panY: graphPanY,
    };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  async function connectPageElement(
    sourceIdentity: string,
    elementId: string,
    targetIdentity: string,
  ): Promise<void> {
    if (!snapshot || sourceIdentity === targetIdentity) return;
    const source = snapshot.resources.find(
      (item) => item.identity === sourceIdentity && item.kind === "page",
    );
    const target = snapshot.resources.find(
      (item) => item.identity === targetIdentity && item.kind === "page",
    );
    if (!source || !target || !Array.isArray(source.value.children)) return;
    const children = source.value.children as Record<string, unknown>[];
    const element = compositionElementById(children, elementId);
    if (!element || element.action !== undefined) return;
    const interactions = Array.isArray(source.value.interactions)
      ? (source.value.interactions as Record<string, unknown>[])
      : [];
    if (interactions.some((item) => item.source === elementId)) {
      error = classifyError(
        new ApplicationError(
          "INTERACTION_EXISTS",
          "This element already has an interaction. Edit it in the page inspector.",
        ),
        { source: "vault:connect" },
      );
      return;
    }
    const nextChildren = updateBlueprintCompositionElement(
      children,
      elementId,
      (item) => ({
        ...item,
        action: { type: "navigate", target: { kind: "page", id: target.id } },
      }),
    );
    try {
      const result = await applyBlueprintResourcePatch(
        snapshot.handle,
        source.identity,
        source.fingerprint,
        { children: nextChildren },
        source.value,
      );
      snapshot = result.snapshot;
      if (result.conflict)
        refreshNotice =
          "The page changed externally. Review the conflict before connecting.";
    } catch (cause) {
      error = classifyError(cause, { source: "vault:connect" });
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
    const unit =
      event.deltaMode === 1
        ? 16
        : event.deltaMode === 2
          ? graphViewportSize.height
          : 1;
    graphPanX -= event.deltaX * unit;
    graphPanY -= event.deltaY * unit;
    scheduleSessionSave();
  }

  function endGraphPan(): void {
    if (!graphDrag) return;
    graphDrag = null;
    scheduleSessionSave();
  }

  function zoomGraphOut(): void {
    graphZoom = Math.max(0.1, graphZoom - 0.1);
    scheduleSessionSave();
  }

  function zoomGraphIn(): void {
    graphZoom = Math.min(1.6, graphZoom + 0.1);
    scheduleSessionSave();
  }

  function resetGraphViewport(): void {
    fitPageNodes(pageFlow?.nodes ?? []);
  }

  function fitPageNodes(
    nodes: readonly { x: number; y: number; height: number }[],
  ): void {
    if (nodes.length) {
      let left = Infinity;
      let top = Infinity;
      let right = -Infinity;
      let bottom = -Infinity;
      for (const node of nodes) {
        left = Math.min(left, node.x);
        top = Math.min(top, node.y);
        right = Math.max(right, node.x + PAGE_FLOW_WIDTH);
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
      scheduleSessionSave();
      return;
    }
    graphZoom = 1;
    graphPanX = 0;
    graphPanY = 0;
    scheduleSessionSave();
  }

  function fitGraphSelection(): void {
    const identities = new Set(
      groupSelection.length ? groupSelection : [selectedIdentity],
    );
    fitPageNodes(
      pageFlow?.nodes.filter((node) => identities.has(node.page.identity)) ??
        [],
    );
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

  function alignPageSelection(axis: "left" | "top"): void {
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
    scheduleLayoutSave();
  }

  function distributePageSelection(): void {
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
    scheduleLayoutSave();
  }

  function toggleGraphFocus(): void {
    graphFocus = !graphFocus;
  }

  function toggleGroupSelectionMode(): void {
    groupSelectMode = !groupSelectMode;
  }

  function activateGraphNode(identity: string, event: MouseEvent): void {
    if (event.shiftKey || groupSelectMode) {
      toggleGroupSelection(identity);
    } else if (event.detail > 1) {
      navigateResource(identity);
    } else {
      selectAtlasResource(identity);
    }
  }

  function handleGraphNodeKeydown(
    identity: string,
    event: KeyboardEvent,
  ): void {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    if (event.shiftKey || groupSelectMode) toggleGroupSelection(identity);
    else if (event.key === "Enter") navigateResource(identity);
    else selectAtlasResource(identity);
  }

  function dismissCommandPaletteBackdrop(event: MouseEvent): void {
    if (event.target === event.currentTarget) commandPaletteOpen = false;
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
    await saveResourcePatch({ children });
  }

  async function savePageCompositionDraft(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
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
    const states = pageStatesDraft
      .split(",")
      .map((state) => state.trim())
      .filter(Boolean);
    await saveResourcePatch({ states });
  }

  async function savePageDetails(): Promise<void> {
    if (!selected || selected.kind !== "page" || !pageRouteDraft.trim()) return;
    await saveResourcePatch({
      route: pageRouteDraft.trim(),
      purpose: pagePurposeDraft.trim(),
      access: pageAccessDraft,
    });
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

  async function addPagePrimitive(): Promise<void> {
    if (!selected || selected.kind !== "page") return;
    await savePageChildren(
      addBlueprintCompositionElement(pageChildren, null, createPagePrimitive()),
    );
    newPrimitiveText = "";
  }

  function createPagePrimitive(): Record<string, unknown> {
    primitiveCounter += 1;
    const type = newPrimitiveKind;
    const text = newPrimitiveText.trim() || type;
    const element: Record<string, unknown> = {
      id: `${type}-${Date.now().toString(36)}-${primitiveCounter.toString(36)}`,
      type,
      props: { text },
    };
    if (
      [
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
    const patch =
      selected.value.alias !== undefined
        ? {
            alias: {
              kind: "token",
              id: tokenValueDraft.trim().replace(/^token:/, ""),
            },
          }
        : { value: parseTokenDraft(tokenValueDraft) };
    await saveResourcePatch(patch);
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
    const next = trimmed.startsWith("token:")
      ? { kind: "token", id: trimmed.slice(6) }
      : value;
    await saveResourcePatch({ tokens: { ...tokens, [key]: next } });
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

  function parseTokenDraft(text: string): unknown {
    const trimmed = text.trim();
    if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
      try {
        return JSON.parse(trimmed) as unknown;
      } catch {
        return text;
      }
    }
    return text;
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
      items.some(
        (item) =>
          typeof item === "string" &&
          item.toLowerCase() === name.trim().toLowerCase(),
      )
    )
      return;
    await saveResourcePatch({ [field]: [...items, name.trim()] });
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
    if (typeof old === "string") items[index] = name.trim();
    else if (old && typeof old === "object" && !Array.isArray(old))
      items[index] = { ...old, name: name.trim() };
    else return;
    await saveResourcePatch({ [field]: items });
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
    if (!selected || selected.kind !== "page" || !identity) return;
    const component = componentResources.find(
      (resource) => resource.identity === newComponentTarget,
    );
    if (!component) return;
    await savePageChildren([
      ...pageChildren,
      {
        id: `instance-${Date.now().toString(36)}`,
        component: { kind: "component", id: component.id },
        props: {},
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
        const key = "label" in props ? "label" : "text";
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
    const interactions = Array.isArray(selected.value.interactions)
      ? (selected.value.interactions as Record<string, unknown>[]).filter(
          (interaction) =>
            typeof interaction.source !== "string" ||
            !removedIds.has(interaction.source),
        )
      : [];
    await saveResourcePatch({ children, interactions });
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
    const value = props.label ?? props.text;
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
      "heading",
      "paragraph",
      "text",
      "caption",
      "label",
      "richText",
      "button",
      "iconButton",
      "menuItem",
      "link",
      "image",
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
    await saveResourcePatch({ children, interactions });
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
      savedViews = [...layout.savedViews];
      visualGroups = [...layout.visualGroups];
      graphZoom = session.zoom;
      graphPanX = session.panX;
      graphPanY = session.panY;
      resourceViewports = { ...session.resourceViewports };
      openResourceTabs = session.openTabs.filter((identity) =>
        snapshot?.resources.some((resource) => resource.identity === identity),
      );
      await tick();
      if (snapshot?.handle === handle && atlasScope === "overview") {
        resetGraphViewport();
      }
    } catch (cause) {
      error = classifyError(cause, { source: "vault:restore-presentation" });
    }
  }

  function scheduleSessionSave(): void {
    if (!snapshot) return;
    rememberCurrentViewport();
    if (sessionSaveTimer !== null) clearTimeout(sessionSaveTimer);
    sessionSaveTimer = setTimeout(() => {
      if (!snapshot) return;
      void saveBlueprintSession(snapshot.handle, {
        version: 1,
        zoom: graphZoom,
        panX: graphPanX,
        panY: graphPanY,
        selectedIdentity: selectedIdentity || null,
        openTabs: openResourceTabs.slice(-16),
        resourceViewports: Object.fromEntries(
          openResourceTabs.slice(-16).flatMap((identity) => {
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
        positions: layoutPositions,
        savedViews,
        visualGroups,
      }).catch((cause: unknown) => {
        error = classifyError(cause, { source: "vault:save-layout" });
      });
    }, 300);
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
    scheduleLayoutSave();
  }

  function toggleGroupSelection(identity: string): void {
    groupSelection = groupSelection.includes(identity)
      ? groupSelection.filter((item) => item !== identity)
      : [...groupSelection, identity].slice(-100);
  }

  function createVisualGroup(): void {
    if (!newVisualGroupName.trim() || groupSelection.length < 2) return;
    const group: BlueprintVisualGroup = {
      id: `group-${Date.now().toString(36)}`,
      name: newVisualGroupName.trim(),
      members: groupSelection,
    };
    visualGroups = [...visualGroups, group].slice(-64);
    groupSelection = [];
    newVisualGroupName = "";
    scheduleLayoutSave();
  }

  function removeVisualGroup(groupId: string): void {
    visualGroups = visualGroups.filter((group) => group.id !== groupId);
    scheduleLayoutSave();
  }

  function beginNodeDrag(
    event: PointerEvent,
    identity: string,
    position?: { x: number; y: number },
  ): void {
    const node = position ?? graphNodesById.get(identity);
    if (!node || event.button !== 0) return;
    if (event.shiftKey || groupSelectMode) {
      event.stopPropagation();
      return;
    }
    event.stopPropagation();
    graphNodeDrag = {
      identity,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      x: node.x,
      y: node.y,
    };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function moveNodeDrag(event: PointerEvent): void {
    if (!graphNodeDrag || graphNodeDrag.pointerId !== event.pointerId) return;
    event.stopPropagation();
    layoutPositions = {
      ...layoutPositions,
      [graphNodeDrag.identity]: {
        x: graphNodeDrag.x + (event.clientX - graphNodeDrag.startX) / graphZoom,
        y: graphNodeDrag.y + (event.clientY - graphNodeDrag.startY) / graphZoom,
      },
    };
  }

  function endNodeDrag(event: PointerEvent): void {
    if (!graphNodeDrag || graphNodeDrag.pointerId !== event.pointerId) return;
    event.stopPropagation();
    graphNodeDrag = null;
    scheduleLayoutSave();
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
  }

  onDestroy(() => {
    if (pollTimer !== null) clearInterval(pollTimer);
    if (snapshot) void closeBlueprintVault(snapshot.handle);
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
      return pageAccessDraft;
    },
    set pageAccessDraft(value: typeof pageAccessDraft) {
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
    captureResourceEditorDraft,
    restoreResourceEditorDraft,
    resourceEditorDraftKey,
    retainActiveResourceDraft,
    runCommand,
    openQuickCreate,
    navigateResource,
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
    panGraphWithWheel,
    moveGraphPan,
    endGraphPan,
    zoomGraphOut,
    zoomGraphIn,
    resetGraphViewport,
    fitGraphSelection,
    resetGraphZoom,
    centerGraphOnEntry,
    centerGraphOn,
    setCanvasTool,
    alignPageSelection,
    distributePageSelection,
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
    savePageDetails,
    updateSelectedPagesAccess,
    addPagePrimitive,
    createPagePrimitive,
    saveTokenValue,
    saveThemeTokens,
    updateThemeToken,
    saveAssetMetadata,
    parseTokenDraft,
    addComponentProp,
    updateComponentProp,
    addComponentNamedItem,
    setComponentToken,
    removeComponentToken,
    removeComponentNamedItem,
    renameComponentNamedItem,
    duplicateComponentNamedItem,
    componentPropContractObject,
    saveComponentFields,
    addComponentInstance,
    editChildText,
    compositionElementById,
    subtreeElementIds,
    changePageComposition,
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
    moveNodeDrag,
    endNodeDrag,
    refreshVault,
    closeVault,
  };
}
