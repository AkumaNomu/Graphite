<script lang="ts">
  import {
    DESIGN_GROUPS,
    designGroup,
    resolveDesignToken,
  } from "../../lib/atlas-vault/designSystemCore.ts";
  import "../../styles/atlas-utilities.css";
  import { PAGE_FLOW_WIDTH } from "../../lib/atlas-vault/pageFlowCore.ts";
  import ErrorState from "../../components/ErrorState.svelte";
  import Icon from "../../components/Icon.svelte";
  import AtlasAssetCard from "./components/AtlasAssetCard.svelte";
  import {
    blueprintInteractionAction,
    blueprintInteractionOperationId,
    blueprintInteractionTargetId,
  } from "../../lib/atlas-vault/interactionCore.ts";
  import type { BlueprintMergeChoice } from "../../lib/atlas-vault/conflictMergeCore.ts";
  import {
    atlasNodeDescription,
    safeCssColor,
    tokenSwatchValue,
  } from "../../lib/atlas-vault/atlasPresentationCore.ts";
  import { createBlueprintWorkspaceController } from "./blueprintWorkspace.svelte.ts";

  const controller = createBlueprintWorkspaceController();
  let bulkPageAccess = $state("public");
  let contextMenu = $state<{
    readonly x: number;
    readonly y: number;
    readonly identity: string | null;
  } | null>(null);
  let minimapOpen = $state(false);
  let assetLoading = $derived(controller.assetLoading);
  let assetPreview = $derived(controller.assetPreview);
  let atlasScope = $derived(controller.atlasScope);
  let breadcrumbs = $derived(controller.breadcrumbs);
  let canNavigateBack = $derived(controller.canNavigateBack);
  let canNavigateForward = $derived(controller.canNavigateForward);
  let commandPaletteOpen = $derived(controller.commandPaletteOpen);
  let quickCreateOpen = $derived(controller.quickCreateOpen);
  let commandResults = $derived(controller.commandResults);
  let componentPropName = $derived(controller.componentPropName);
  let componentResources = $derived(controller.componentResources);
  let conflictMerge = $derived(controller.conflictMerge);
  let conflictReview = $derived(controller.conflictReview);
  let draftName = $derived(controller.draftName);
  let draftSourceChanged = $derived(controller.draftSourceChanged);
  let endpointResources = $derived(controller.endpointResources);
  let error = $derived(controller.error);
  let genericResourceEditor = $derived(controller.genericResourceEditor);
  let graphFocus = $derived(controller.graphFocus);
  let graphNodesById = $derived(controller.graphNodesById);
  let graphTransform = $derived(controller.graphTransform);
  let graphViewportSize = $derived(controller.graphViewportSize);
  let graphPanX = $derived(controller.graphPanX);
  let graphPanY = $derived(controller.graphPanY);
  let graphZoom = $derived(controller.graphZoom);
  let canvasTool = $derived(controller.canvasTool);
  let groupSelectMode = $derived(controller.groupSelectMode);
  let groupSelection = $derived(controller.groupSelection);
  let id = $derived(controller.id);
  let loading = $derived(controller.loading);
  let mergeChoices = $derived(controller.mergeChoices);
  let name = $derived(controller.name);
  let navigationHistory = $derived(controller.navigationHistory);
  let newButtonLabel = $derived(controller.newButtonLabel);
  let newButtonTarget = $derived(controller.newButtonTarget);
  let newInteractionAction = $derived(controller.newInteractionAction);
  let newInteractionSource = $derived(controller.newInteractionSource);
  let newInteractionTarget = $derived(controller.newInteractionTarget);
  let newResourceId = $derived(controller.newResourceId);
  let newResourceName = $derived(controller.newResourceName);
  let newSavedViewName = $derived(controller.newSavedViewName);
  let newVisualGroupName = $derived(controller.newVisualGroupName);
  let openTabs = $derived(controller.openTabs);
  let pageChildren = $derived(controller.pageChildren);
  let pageDetailsDirty = $derived(controller.pageDetailsDirty);
  let pageInteractionSources = $derived(controller.pageInteractionSources);
  let pageInteractions = $derived(controller.pageInteractions);
  let pageResources = $derived(controller.pageResources);
  let pageRouteDraft = $derived(controller.pageRouteDraft);
  let preview = $derived(controller.preview);
  let refreshNotice = $derived(controller.refreshNotice);
  let relationshipFromDraft = $derived(controller.relationshipFromDraft);
  let relationshipTargets = $derived(controller.relationshipTargets);
  let relationshipToDraft = $derived(controller.relationshipToDraft);
  let resourceListEnd = $derived(controller.resourceListEnd);
  let resourceListStart = $derived(controller.resourceListStart);
  let resourceRowHeight = $derived(controller.resourceRowHeight);
  let resources = $derived(controller.resources);
  let savedViews = $derived(controller.savedViews);
  let selected = $derived(controller.selected);
  let selectedEditable = $derived(controller.selectedEditable);
  let selectedIdentity = $derived(controller.selectedIdentity);
  const pageFlow = $derived(controller.pageFlow);
  const allPageFlow = $derived(controller.allPageFlow);
  const minimapBounds = $derived.by(() => {
    const nodes = allPageFlow?.nodes ?? [];
    if (!nodes.length) return null;
    const left = Math.min(...nodes.map((node) => node.x));
    const top = Math.min(...nodes.map((node) => node.y));
    const right = Math.max(...nodes.map((node) => node.x + PAGE_FLOW_WIDTH));
    const bottom = Math.max(...nodes.map((node) => node.y + node.height));
    return {
      nodes,
      left,
      top,
      width: Math.max(1, right - left),
      height: Math.max(1, bottom - top),
    };
  });
  const selectedPageNode = $derived(
    pageFlow?.nodes.find((node) => node.page.identity === selectedIdentity),
  );
  let inspectorOpen = $derived(controller.inspectorOpen);
  let tabsRailOpen = $derived(controller.tabsRailOpen);
  let selectedSavedViewId = $derived(controller.selectedSavedViewId);
  let snapshot = $derived(controller.snapshot);
  let stagedReview = $derived(controller.stagedReview);
  let unresolvedMergePaths = $derived(controller.unresolvedMergePaths);
  let visibleDiagnostics = $derived(controller.visibleDiagnostics);
  let visibleGraphEdges = $derived(controller.visibleGraphEdges);
  let visibleGraphNodes = $derived(controller.visibleGraphNodes);
  let visibleResources = $derived(controller.visibleResources);
  let currentCollectionResources = $derived(
    controller.currentCollectionResources,
  );
  let visualGroupBounds = $derived(controller.visualGroupBounds);
  let visualGroups = $derived(controller.visualGroups);
  const addComponentProp = controller.addComponentProp;
  const addNavigationButton = controller.addNavigationButton;
  const addQuickPageButton = controller.addQuickPageButton;
  const addNestedPagePrimitive = controller.addNestedPagePrimitive;
  const addPageInteraction = controller.addPageInteraction;
  const addPagePrimitive = controller.addPagePrimitive;
  const alignPageSelection = controller.alignPageSelection;
  const applySavedView = controller.applySavedView;
  const beginGraphPan = controller.beginGraphPan;
  const beginNodeDrag = controller.beginNodeDrag;
  const changeChildDestination = controller.changeChildDestination;
  const changePageComposition = controller.changePageComposition;
  const childDestination = controller.childDestination;
  const childText = controller.childText;
  const chooseConflictMerge = controller.chooseConflictMerge;
  const closeResourceTab = controller.closeResourceTab;
  const closeVault = controller.closeVault;
  const compareConflict = controller.compareConflict;
  const componentPropContractObject = controller.componentPropContractObject;
  const createResource = controller.createResource;
  const createVault = controller.createVault;
  const createVisualGroup = controller.createVisualGroup;
  const distributePageSelection = controller.distributePageSelection;
  const deletePageInteraction = controller.deletePageInteraction;
  const editChildText = controller.editChildText;
  const endNodeDrag = controller.endNodeDrag;
  const formatStructure = controller.formatStructure;
  const inspectStagedOperation = controller.inspectStagedOperation;
  const moveGraphPan = controller.moveGraphPan;
  const moveNodeDrag = controller.moveNodeDrag;
  const moveResourceListFocus = controller.moveResourceListFocus;
  const navigateBack = controller.navigateBack;
  const navigateForward = controller.navigateForward;
  const navigateAtlasScope = controller.navigateAtlasScope;
  const navigateResource = controller.navigateResource;
  const openSelectedDirectory = controller.openSelectedDirectory;
  const patchInteractionAction = controller.patchInteractionAction;
  const patchPageInteraction = controller.patchPageInteraction;
  const prepareNewVault = controller.prepareNewVault;
  const previewAsset = controller.previewAsset;
  const previewKind = controller.previewKind;
  const removeVisualGroup = controller.removeVisualGroup;
  const replaceAsset = controller.replaceAsset;
  const resetResourceListScroll = controller.resetResourceListScroll;
  const resolveConflict = controller.resolveConflict;
  const resolveStagedOperation = controller.resolveStagedOperation;
  const runCommand = controller.runCommand;
  const runResourceHistory = controller.runResourceHistory;
  const saveAssetMetadata = controller.saveAssetMetadata;
  const saveComponentFields = controller.saveComponentFields;
  const saveGenericResourceFields = controller.saveGenericResourceFields;
  const saveNamedView = controller.saveNamedView;
  const savePageCompositionDraft = controller.savePageCompositionDraft;
  const savePageDetails = controller.savePageDetails;
  const updateSelectedPagesAccess = controller.updateSelectedPagesAccess;
  const savePageInteractions = controller.savePageInteractions;
  const savePageStates = controller.savePageStates;
  const saveRelationshipFields = controller.saveRelationshipFields;
  const saveResourceName = controller.saveResourceName;
  const saveThemeTokens = controller.saveThemeTokens;
  const saveTokenValue = controller.saveTokenValue;
  const updateComponentProp = controller.updateComponentProp;
  const updateResourceListViewport = controller.updateResourceListViewport;
  let connectionDrag = $state<{
    source: string;
    element: string;
    x1: number;
    y1: number;
    x2: number;
    y2: number;
    pointerId: number;
  } | null>(null);
  function beginConnection(
    event: PointerEvent,
    source: string,
    element: string,
    x: number,
    y: number,
  ) {
    if (event.button !== 0) return;
    event.stopPropagation();
    connectionDrag = {
      source,
      element,
      x1: x,
      y1: y,
      x2: x,
      y2: y,
      pointerId: event.pointerId,
    };
    (event.currentTarget as SVGElement).setPointerCapture(event.pointerId);
  }
  function moveConnection(event: PointerEvent) {
    if (!connectionDrag || connectionDrag.pointerId !== event.pointerId) return;
    const svg = (event.currentTarget as SVGElement).ownerSVGElement;
    if (!svg) return;
    const point = svg.createSVGPoint();
    point.x = event.clientX;
    point.y = event.clientY;
    const matrix = svg.getScreenCTM();
    if (!matrix) return;
    const local = point.matrixTransform(matrix.inverse());
    connectionDrag.x2 = (local.x - controller.graphPanX) / graphZoom;
    connectionDrag.y2 = (local.y - controller.graphPanY) / graphZoom;
  }
  function endConnection(event: PointerEvent) {
    if (!connectionDrag || connectionDrag.pointerId !== event.pointerId) return;
    event.stopPropagation();
    const drag = connectionDrag;
    connectionDrag = null;
    if (event.type === "pointercancel") return;
    const target = document
      .elementFromPoint(event.clientX, event.clientY)
      ?.closest("[data-resource-identity]")
      ?.getAttribute("data-resource-identity");
    if (target)
      void controller.connectPageElement(drag.source, drag.element, target);
  }
  function jumpMinimap(event: MouseEvent) {
    if (!minimapBounds) return;
    const bounds = (
      event.currentTarget as SVGSVGElement
    ).getBoundingClientRect();
    const x =
      minimapBounds.left +
      ((event.clientX - bounds.left) / bounds.width) * minimapBounds.width;
    const y =
      minimapBounds.top +
      ((event.clientY - bounds.top) / bounds.height) * minimapBounds.height;
    controller.centerGraphOn(x, y);
  }
  function centerMinimapWithKeyboard(event: KeyboardEvent) {
    if (!minimapBounds || (event.key !== "Enter" && event.key !== " ")) return;
    event.preventDefault();
    controller.centerGraphOn(
      minimapBounds.left + minimapBounds.width / 2,
      minimapBounds.top + minimapBounds.height / 2,
    );
  }
  function addSelectedPageElement() {
    if (selected?.kind !== "page") return;
    controller.newPrimitiveKind = "heading";
    controller.newPrimitiveText = "New element";
    void addPagePrimitive();
  }
  function groupSelectedPages() {
    if (!newVisualGroupName.trim())
      controller.newVisualGroupName = `Group ${visualGroups.length + 1}`;
    createVisualGroup();
    controller.setCanvasTool("select");
  }

  let diagnosticsOpen = $state(false);
  let selectedTheme = $state("");
  let documentScroll = $state<Record<string, number>>({});

  function restoreDocumentScroll(node: HTMLElement, scope: string) {
    if (["design", "assets", "components"].includes(scope))
      node.scrollTop = documentScroll[scope] ?? 0;
  }

  function handleCanvasDoubleClick(event: MouseEvent): void {
    const target = event.target as HTMLElement | null;
    if (
      target?.closest(
        ".graph-node, .schematic-element, button, input, select, a",
      )
    ) {
      return;
    }
    if (atlasScope === "composition") void addQuickPageButton();
    else controller.openQuickCreate();
  }

  function handleCanvasContextMenu(event: MouseEvent): void {
    event.preventDefault();
    const target = event.target as HTMLElement | null;
    const node = target?.closest<SVGGElement>("[data-resource-identity]");
    const identity = node?.dataset.resourceIdentity;
    contextMenu = {
      x: event.clientX,
      y: event.clientY,
      identity: identity ?? null,
    };
  }

  function dismissTransientOverlays(event: KeyboardEvent): void {
    if (event.key !== "Escape") return;
    contextMenu = null;
    if (quickCreateOpen) controller.quickCreateOpen = false;
  }

  function themeEntries(
    resource: (typeof resources)[number],
  ): [string, unknown][] {
    const tokens = resource.value.tokens;
    if (!tokens || typeof tokens !== "object" || Array.isArray(tokens)) {
      return [];
    }
    return Object.entries(tokens as Record<string, unknown>);
  }

  function displayTokenValue(value: unknown): string {
    if (value && typeof value === "object") {
      const reference = value as Record<string, unknown>;
      if (typeof reference.id === "string") {
        return `${String(reference.kind ?? "token")}:${reference.id}`;
      }
    }
    return String(value ?? "Not set");
  }

  const designTokenMap = $derived(
    new Map(
      resources
        .filter((resource) => resource.kind === "token")
        .map((resource) => [resource.identity, resource]),
    ),
  );
</script>

<svelte:window onkeydown={dismissTransientOverlays} />

{#snippet editCompositionRows(items: Record<string, unknown>[], depth: number)}
  {#each items as child, index (`${String(child.id ?? index)}-${depth}-${index}-edit`)}
    {@const childId = typeof child.id === "string" ? child.id : ""}
    {@const nestedChildren = Array.isArray(child.children)
      ? child.children.filter(
          (nested): nested is Record<string, unknown> =>
            Boolean(nested) &&
            typeof nested === "object" &&
            !Array.isArray(nested),
        )
      : []}
    {@const componentRef = child.component as
      { kind?: string; id?: string } | undefined}
    <div
      class="composition-row schematic-element"
      style={`--composition-depth: ${Math.min(depth, 6)}`}
    >
      <span class="ordinal">{String(index + 1).padStart(2, "0")}</span>
      <span class="primitive-kind"
        >{String(
          child.type ?? (child.component ? "component" : "element"),
        )}</span
      >
      {#if componentRef?.kind === "component" && typeof componentRef.id === "string"}
        <span class="reference-pill">
          {componentResources.find((item) => item.id === componentRef.id)
            ?.name ?? componentRef.id}
        </span>
      {:else}
        <input
          class="primitive-text"
          aria-label={`Edit ${childText(child) || childId || "element"}`}
          value={childText(child)}
          placeholder={childId || "Unnamed element"}
          onchange={(event) =>
            childId && void editChildText(childId, event.currentTarget.value)}
          disabled={!childId ||
            child.component !== undefined ||
            child.type === "collection"}
        />
      {/if}
      {#if child.type === "button" || child.type === "iconButton" || child.type === "link"}
        <select
          aria-label={`Button destination for ${childId || "element"}`}
          value={childDestination(child)}
          onchange={(event) =>
            childId &&
            void changeChildDestination(childId, event.currentTarget.value)}
          disabled={!childId}
        >
          <option value="" disabled>Choose destination</option>
          {#each pageResources as destination (destination.identity)}<option
              value={destination.identity}>{destination.name}</option
            >{/each}
        </select>
      {/if}
      {#if childDestination(child)}
        <button
          type="button"
          class="reference-pill"
          onclick={() => navigateResource(childDestination(child))}
          >Open destination</button
        >
      {/if}
      <div class="composition-controls">
        <button
          type="button"
          class="order-button"
          aria-label="Move element up"
          disabled={!childId || index === 0}
          onclick={() => childId && void changePageComposition(childId, "up")}
          >↑</button
        >
        <button
          type="button"
          class="order-button"
          aria-label="Move element down"
          disabled={!childId || index === items.length - 1}
          onclick={() => childId && void changePageComposition(childId, "down")}
          >↓</button
        >
        <button
          type="button"
          class="order-button"
          aria-label="Nest under previous element"
          disabled={!childId || index === 0}
          onclick={() =>
            childId && void changePageComposition(childId, "indent")}>↳</button
        >
        <button
          type="button"
          class="order-button"
          aria-label="Move element out one level"
          disabled={!childId || depth === 0}
          onclick={() =>
            childId && void changePageComposition(childId, "outdent")}>↰</button
        >
        <button
          type="button"
          class="order-button"
          aria-label="Add nested element"
          disabled={!childId}
          onclick={() => childId && void addNestedPagePrimitive(childId)}
          >+</button
        >
        <button
          type="button"
          class="order-button remove-element"
          aria-label={`Remove ${childId || "element"}`}
          disabled={!childId}
          onclick={() =>
            childId && void changePageComposition(childId, "remove")}>×</button
        >
      </div>
    </div>
    {#if nestedChildren.length > 0}
      <div class="composition-nested">
        {@render editCompositionRows(nestedChildren, depth + 1)}
      </div>
    {/if}
  {/each}
{/snippet}

<section class="blueprint-workspace" aria-label="Blueprint workspace">
  <header class="topbar">
    <div class="brand">
      <span class="brand-mark">G</span><span>Graphite</span>
    </div>
    {#if snapshot}
      <div class="vault-title">
        <span>{snapshot.name}</span><small>{snapshot.rootPath}</small>
      </div>
      <div class="top-actions">
        <span class="revision">r{snapshot.revision}</span>
        <button
          type="button"
          class="quiet-button"
          disabled={!snapshot.canUndo}
          onclick={() => void runResourceHistory("undo")}>Undo</button
        >
        <button
          type="button"
          class="quiet-button"
          disabled={!snapshot.canRedo}
          onclick={() => void runResourceHistory("redo")}>Redo</button
        >
        <button
          type="button"
          class="quiet-button"
          onclick={() => void closeVault()}>Close vault</button
        >
      </div>
    {:else}
      <span class="top-context">Atlas · Blueprint vault</span>
      <span class="top-context">Ctrl+K</span>
    {/if}
  </header>

  {#if error}
    <div class="error-banner">
      <ErrorState {error} title="Vault operation failed" />
    </div>
  {/if}

  {#if loading}
    <div class="loading-state" role="status">Opening blueprint vault…</div>
  {:else if snapshot}
    <div class="workspace">
      <aside class="resource-rail" aria-label="Vault resources">
        <div class="rail-heading">
          <span>Pages</span><span class="count">{pageResources.length}</span>
        </div>
        <label class="search-field">
          <Icon name="search" size={14} />
          <input
            bind:this={controller.searchInput}
            bind:value={controller.query}
            oninput={resetResourceListScroll}
            placeholder="Search pages"
            aria-label="Search pages"
          />
        </label>
        <form
          class="new-resource-form"
          onsubmit={(event) => {
            event.preventDefault();
            void createResource();
          }}
        >
          <input
            bind:value={controller.newResourceName}
            aria-label="New resource name"
            placeholder="Create resource"
            maxlength="120"
          />
          <button
            type="submit"
            aria-label="Create resource"
            disabled={!newResourceName.trim() || !newResourceId}>+</button
          >
        </form>
        {#if openTabs.length > 0}
          <div
            class="vertical-resource-tabs"
            role="tablist"
            tabindex="-1"
            aria-orientation="vertical"
            aria-label="Open resource tabs"
          >
            {#each openTabs as resource (resource.identity)}
              <div class="vertical-resource-tab">
                <button
                  type="button"
                  role="tab"
                  aria-selected={selectedIdentity === resource.identity}
                  class:active={selectedIdentity === resource.identity}
                  onclick={() => navigateResource(resource.identity)}
                  >{resource.name}</button
                >
                <button
                  type="button"
                  class="close-resource-tab"
                  aria-label={`Close ${resource.name} tab`}
                  onclick={() => closeResourceTab(resource.identity)}>×</button
                >
              </div>
            {/each}
          </div>
        {/if}
        <div
          bind:this={controller.resourceListElement}
          class="resource-list"
          role="list"
          aria-label="Indexed resources"
          onscroll={updateResourceListViewport}
        >
          {#if resources.length === 0}
            <p class="empty-filter">No resources match.</p>
          {:else}
            <div
              class="resource-list-spacer"
              style:height={`${resourceListStart * resourceRowHeight}px`}
              aria-hidden="true"
            ></div>
            {#each visibleResources as resource (resource.identity)}
              <div
                class="resource-list-item"
                aria-posinset={resources.indexOf(resource) + 1}
                aria-setsize={resources.length}
                role="listitem"
              >
                <button
                  id={`vault-resource-${encodeURIComponent(resource.identity)}`}
                  type="button"
                  class:selected={selectedIdentity === resource.identity}
                  class="resource-row"
                  onclick={() => navigateResource(resource.identity)}
                  onkeydown={(event) =>
                    moveResourceListFocus(event, resource.identity)}
                >
                  <span class="kind-chip"
                    >{resource.kind.slice(0, 2).toUpperCase()}</span
                  >
                  <span class="row-copy"
                    ><strong>{resource.name}</strong><small
                      >{resource.kind}:{resource.id}</small
                    ></span
                  >
                  {#if resource.stale}<span
                      class="stale-dot"
                      title="Last valid version; source file is invalid"
                    ></span>{/if}
                </button>
              </div>
            {/each}
            <div
              class="resource-list-spacer"
              style:height={`${(resources.length - resourceListEnd) * resourceRowHeight}px`}
              aria-hidden="true"
            ></div>
          {/if}
        </div>
        <div class="rail-footer">{snapshot.diagnostics.length} diagnostics</div>
      </aside>

      <main class="overview">
        <div
          class="empty-page-sidebar empty-page-sidebar-left"
          aria-hidden="true"
        ></div>
        <div
          class="empty-page-sidebar empty-page-sidebar-right"
          aria-hidden="true"
        ></div>
        <nav class="atlas-navigation" aria-label="Atlas navigation">
          <div class="atlas-breadcrumbs">
            <button
              type="button"
              class="atlas-history-button"
              aria-label="Go back"
              title="Back"
              disabled={!canNavigateBack}
              onclick={navigateBack}
              ><Icon name="chevron-right" size={16} /></button
            >
            <button
              type="button"
              class="atlas-history-button"
              aria-label="Go forward"
              title="Forward"
              disabled={!canNavigateForward}
              onclick={navigateForward}
              ><Icon name="chevron-right" size={16} /></button
            >
            {#each breadcrumbs as crumb, index (crumb.identity)}
              <span class="crumb-separator" aria-hidden="true">/</span>
              <button
                type="button"
                class="atlas-crumb"
                class:current={index === breadcrumbs.length - 1}
                onclick={() => {
                  if (crumb.identity.startsWith("scope:")) {
                    navigateAtlasScope(
                      crumb.identity.slice(6) as typeof atlasScope,
                    );
                  } else {
                    navigateResource(crumb.identity);
                  }
                }}>{crumb.name}</button
              >
            {/each}
          </div>
          <div class="atlas-board-heading">
            <Icon name="layers" size={22} />
            <span>Atlas board</span>
          </div>
          <div class="atlas-scope-controls" aria-label="Atlas views">
            {#each [{ id: "overview", label: "Pages", icon: "canvas" }, { id: "components", label: "Components", icon: "entity" }] as const as view (view.id)}
              {@const active =
                atlasScope === view.id ||
                (view.id === "overview" &&
                  (atlasScope === "pages" || atlasScope === "composition"))}
              <button
                type="button"
                aria-current={active ? "page" : undefined}
                class="tw:inline-flex tw:h-8 tw:shrink-0 tw:cursor-pointer tw:items-center tw:justify-center tw:gap-2 tw:rounded-md tw:border-0 tw:bg-transparent tw:px-3 tw:text-sm tw:font-medium tw:whitespace-nowrap tw:text-board-muted tw:transition-colors tw:hover:bg-board-raised tw:hover:text-board-text tw:aria-[current=page]:bg-board-selected tw:aria-[current=page]:text-board-text"
                onclick={() => navigateAtlasScope(view.id)}
                ><Icon name={view.icon} size={15} />{view.label}</button
              >
            {/each}
          </div>
          <button
            type="button"
            class="atlas-page-route"
            aria-label="Return to Pages at /pages"
            title="Return to Pages"
            onclick={() => navigateAtlasScope("overview")}
          >
            <span>Pages</span><code>/pages</code>
          </button>
          <div class="atlas-navigation-actions">
            <span class="revision">r{snapshot.revision}</span>
            <button
              type="button"
              class="atlas-action-button"
              title="Undo (Ctrl+Z)"
              aria-label="Undo"
              disabled={!snapshot.canUndo}
              onclick={() => void runResourceHistory("undo")}
              ><Icon name="undo" size={16} /></button
            >
            <button
              type="button"
              class="atlas-action-button"
              title="Redo (Ctrl+Shift+Z)"
              aria-label="Redo"
              disabled={!snapshot.canRedo}
              onclick={() => void runResourceHistory("redo")}
              ><Icon name="redo" size={16} /></button
            >
            <button
              type="button"
              class="atlas-action-button command-trigger"
              title="Search or run a command (Ctrl+K)"
              onclick={() => {
                controller.commandPaletteOpen = true;
                controller.commandQuery = "";
              }}
              ><Icon name="search" size={15} /><span class="command-label"
                >Search or run a command</span
              ><kbd>Ctrl K</kbd></button
            >
            <button
              type="button"
              class="atlas-issue-indicator"
              class:has-issues={snapshot.diagnostics.length > 0}
              aria-expanded={diagnosticsOpen}
              aria-label={`${snapshot.diagnostics.length} diagnostics`}
              onclick={() => (diagnosticsOpen = !diagnosticsOpen)}
            >
              <span class="issue-dot" aria-hidden="true"></span>
              {snapshot.diagnostics.length}
            </button>
            <button
              type="button"
              class="atlas-action-button"
              title="Close vault"
              onclick={() => void closeVault()}>Close</button
            >
          </div>
        </nav>

        <aside
          class="atlas-tab-rail"
          class:open={tabsRailOpen}
          aria-label="Open Atlas tabs"
          onmouseenter={() => (controller.tabsRailOpen = true)}
          onmouseleave={() => (controller.tabsRailOpen = false)}
        >
          <button
            type="button"
            class="atlas-rail-toggle"
            aria-label={tabsRailOpen ? "Hide tabs" : "Show tabs"}
            aria-expanded={tabsRailOpen}
            onclick={() => (controller.tabsRailOpen = !tabsRailOpen)}
            ><Icon
              name={tabsRailOpen ? "chevron-down" : "chevron-right"}
              size={15}
            /></button
          >
          <div class="atlas-project-label">
            <span class="atlas-project-icon"
              ><Icon name="layers" size={18} /></span
            >
            <strong>{snapshot.name}</strong>
          </div>
          <div class="atlas-tab-list" role="tablist" aria-label="Atlas views">
            <button
              type="button"
              role="tab"
              aria-selected={atlasScope !== "components"}
              class:active={atlasScope !== "components"}
              onclick={() => navigateAtlasScope("overview")}
              ><Icon name="atlas" size={16} />Atlas</button
            >
            <button
              type="button"
              role="tab"
              aria-selected={atlasScope === "components"}
              class:active={atlasScope === "components"}
              onclick={() => navigateAtlasScope("components")}
              ><Icon name="entity" size={16} />Components</button
            >
            {#each openTabs.filter((resource) => resource.kind === "page") as resource (resource.identity)}
              <div class="atlas-open-tab">
                <button
                  type="button"
                  role="tab"
                  aria-selected={selectedIdentity === resource.identity}
                  class:active={selectedIdentity === resource.identity}
                  title={`${resource.kind}: ${resource.name}`}
                  onclick={() => navigateResource(resource.identity)}
                  >{resource.name}</button
                >
                <button
                  type="button"
                  class="atlas-tab-close"
                  aria-label={`Close ${resource.name}`}
                  onclick={() => closeResourceTab(resource.identity)}
                  ><Icon name="close" size={14} /></button
                >
              </div>
            {/each}
          </div>
          <section class="atlas-saved-views" aria-label="Saved views">
            <details>
              <summary>Saved views <Icon name="plus" size={15} /></summary>
              <form
                onsubmit={(event) => {
                  event.preventDefault();
                  saveNamedView();
                }}
              >
                <input
                  aria-label="New saved view name"
                  placeholder="Name this view"
                  bind:value={controller.newSavedViewName}
                  maxlength="80"
                />
                <button
                  type="submit"
                  class="quiet-button"
                  disabled={!newSavedViewName.trim()}>Save</button
                >
              </form>
            </details>
            {#each savedViews as view (view.id)}
              <button
                type="button"
                class="saved-view-item"
                class:current={selectedSavedViewId === view.id}
                onclick={() => {
                  controller.selectedSavedViewId = view.id;
                  applySavedView(view.id);
                }}
              >
                <Icon name="pin" size={14} />{view.name}
              </button>
            {/each}
          </section>
        </aside>

        <div class="overview-heading">
          <div>
            <nav class="breadcrumbs" aria-label="Navigation history">
              <button
                type="button"
                class="quiet-button"
                disabled={navigationHistory.length === 0}
                onclick={navigateBack}>← Back</button
              >
              {#each breadcrumbs as crumb, index (crumb.identity)}
                <button
                  type="button"
                  class:current={index === breadcrumbs.length - 1}
                  class="breadcrumb"
                  onclick={() => navigateResource(crumb.identity)}
                  >{crumb.name}</button
                >
                {#if index < breadcrumbs.length - 1}<span aria-hidden="true"
                    >/</span
                  >{/if}
              {/each}
            </nav>
            <p class="eyebrow">PROJECT OVERVIEW</p>
            <h1>{snapshot.name}</h1>
            <p class="muted">{pageResources.length} pages</p>
          </div>
          {#if refreshNotice}<span class="refresh-notice" role="status"
              >{refreshNotice}</span
            >{/if}
        </div>
        <section class="graph-panel" aria-label="Atlas resource graph">
          <div class="graph-toolbar">
            <div>
              <p class="eyebrow">ATLAS GRAPH</p>
              <strong>Vault relationships</strong><small
                >Derived from typed references in project files</small
              >
            </div>
            <div class="graph-controls">
              <button
                type="button"
                class="quiet-button"
                aria-label="Zoom out"
                onclick={controller.zoomGraphOut}
                ><Icon name="zoom-out" size={16} /></button
              >
              <span>{Math.round(graphZoom * 100)}%</span>
              <button
                type="button"
                class="quiet-button"
                aria-label="Zoom in"
                onclick={controller.zoomGraphIn}
                ><Icon name="zoom-in" size={16} /></button
              >
              <button
                type="button"
                class="quiet-button"
                onclick={controller.resetGraphViewport}>Reset view</button
              >
              <button
                type="button"
                class="quiet-button"
                aria-pressed={graphFocus}
                onclick={controller.toggleGraphFocus}
                >{graphFocus ? "Show all" : "Focus selection"}</button
              >
            </div>
            <div class="graph-presentation-controls">
              <label
                >Saved view<select
                  bind:value={controller.selectedSavedViewId}
                  aria-label="Saved graph view"
                  onchange={() => applySavedView(selectedSavedViewId)}
                >
                  <option value="">Choose a saved view</option>
                  {#each savedViews as view (view.id)}
                    <option value={view.id}>{view.name}</option>
                  {/each}
                </select></label
              >
              <input
                bind:value={controller.newSavedViewName}
                aria-label="New saved view name"
                placeholder="Name this view"
                maxlength="100"
              />
              <button
                type="button"
                class="quiet-button"
                disabled={!newSavedViewName.trim()}
                onclick={saveNamedView}>Save view</button
              >
              <span class="group-hint"
                >Select multiple graph nodes to make a visual group.</span
              >
              <button
                type="button"
                class="quiet-button"
                aria-pressed={groupSelectMode}
                onclick={controller.toggleGroupSelectionMode}
                >{groupSelectMode ? "Selecting nodes…" : "Select nodes"}</button
              >
              <input
                bind:value={controller.newVisualGroupName}
                aria-label="New visual group name"
                placeholder="Group name"
                maxlength="100"
              />
              <button
                type="button"
                class="quiet-button"
                disabled={groupSelection.length < 2 ||
                  !newVisualGroupName.trim()}
                onclick={createVisualGroup}
                >Group {groupSelection.length}</button
              >
              {#each visualGroups as group (group.id)}
                <button
                  type="button"
                  class="group-chip"
                  title={`Remove visual group ${group.name}`}
                  onclick={() => removeVisualGroup(group.id)}
                  >{group.name} ×</button
                >
              {/each}
            </div>
          </div>
          <div
            class="graph-viewport"
            class:pan-active={canvasTool === "pan"}
            class:connect-active={canvasTool === "connect"}
            role="region"
            aria-label={atlasScope === "overview"
              ? "Application flow"
              : atlasScope === "composition"
                ? "Page composition"
                : `${atlasScope} canvas`}
            bind:this={controller.graphViewportElement}
            ondblclick={handleCanvasDoubleClick}
            oncontextmenu={handleCanvasContextMenu}
            onwheel={controller.panGraphWithWheel}
            onpointerdown={beginGraphPan}
            onpointermove={moveGraphPan}
            onpointerup={controller.endGraphPan}
            onpointercancel={controller.endGraphPan}
          >
            {#if !["design", "assets", "components", "composition"].includes(atlasScope)}
              <svg
                viewBox={`0 0 ${graphViewportSize.width} ${graphViewportSize.height}`}
                preserveAspectRatio="xMinYMin meet"
                role="group"
                aria-label="Contextual resource relationships"
              >
                <defs>
                  <marker
                    id="page-flow-arrow"
                    viewBox="0 0 10 10"
                    refX="8"
                    refY="5"
                    markerWidth="7"
                    markerHeight="7"
                    orient="auto-start-reverse"
                  >
                    <path d="M0 0L10 5 0 10Z" fill="#bcb1b1" />
                  </marker>
                </defs>
                <g transform={graphTransform}>
                  {#if pageFlow}
                    {#each pageFlow.edges as edge (edge.id)}
                      <path
                        class="page-flow-wire"
                        class:conditional={edge.conditional}
                        d={edge.path}
                        marker-end="url(#page-flow-arrow)"
                      >
                        <title
                          >{edge.label}{edge.conditional
                            ? " · Conditional"
                            : ""}</title
                        >
                      </path>
                    {/each}
                    {#if connectionDrag}
                      <line
                        class="page-flow-wire connection-preview"
                        x1={connectionDrag.x1}
                        y1={connectionDrag.y1}
                        x2={connectionDrag.x2}
                        y2={connectionDrag.y2}
                      />
                    {/if}
                    {#each pageFlow.nodes as node (node.page.identity)}
                      <g
                        class="page-flow-node graph-node"
                        class:active={selectedIdentity === node.page.identity}
                        class:entry={pageFlow.entry === node.page.identity}
                        class:group-selected={groupSelection.includes(
                          node.page.identity,
                        )}
                        data-resource-identity={node.page.identity}
                        transform={"translate(" + node.x + " " + node.y + ")"}
                        role="button"
                        tabindex="0"
                        aria-label={node.page.name +
                          " · " +
                          String(node.page.value.route ?? "") +
                          ". Enter opens page."}
                        onclick={(event) =>
                          controller.activateGraphNode(
                            node.page.identity,
                            event,
                          )}
                        onkeydown={(event) =>
                          controller.handleGraphNodeKeydown(
                            node.page.identity,
                            event,
                          )}
                        onpointerdown={(event) =>
                          beginNodeDrag(event, node.page.identity, node)}
                        onpointermove={moveNodeDrag}
                        onpointerup={endNodeDrag}
                        onpointercancel={endNodeDrag}
                      >
                        <rect
                          class="page-flow-card"
                          width={PAGE_FLOW_WIDTH}
                          height={node.height}
                          rx="12"
                        />
                        <rect
                          class="page-flow-icon-tile"
                          x="15"
                          y="15"
                          width="30"
                          height="30"
                          rx="7"
                        />
                        <path
                          class="page-flow-icon"
                          d="M24 22h8l5 5v12H24z M32 22v6h5"
                        />
                        <text class="page-flow-title" x="56" y="28"
                          >{node.page.name.slice(0, 24)}</text
                        >
                        <text class="page-flow-route" x="56" y="47"
                          >{String(node.page.value.route ?? "").slice(
                            0,
                            27,
                          )}</text
                        >
                        {#if node.page.stale}
                          <circle
                            class="page-flow-warning"
                            cx={PAGE_FLOW_WIDTH - 15}
                            cy="19"
                            r="4"><title>Last valid version</title></circle
                          >
                        {/if}
                        {#if graphZoom >= 0.5}
                          <path
                            class="page-flow-divider"
                            d={"M 15 59 H " + (PAGE_FLOW_WIDTH - 15)}
                          />
                          {#each node.rows as row, index (row.id + ":" + index)}
                            {#if row.destinations.length}
                              <rect
                                class="page-flow-action"
                                x="14"
                                y={row.y - 13}
                                width={PAGE_FLOW_WIDTH - 28}
                                height="26"
                                rx="6"
                              />
                              <path
                                class="page-flow-action-icon"
                                d={"M 24 " + (row.y - 5) + " l 8 5 -8 5 z"}
                              />
                              <circle
                                class="page-flow-port"
                                cx={PAGE_FLOW_WIDTH - 2}
                                cy={row.y}
                                r="5"
                              />
                            {:else}
                              <path
                                class="page-flow-icon"
                                d={"M 24 " +
                                  (row.y - 4) +
                                  " h 10 m -10 4 h 10 m -10 4 h 7"}
                              />
                            {/if}
                            {#if canvasTool === "connect" && !row.destinations.length && ["button", "iconButton", "link", "menuItem"].includes(row.kind)}
                              <circle
                                class="page-flow-port connection-handle"
                                role="button"
                                tabindex="0"
                                aria-label={`Connect ${row.label} to the selected page`}
                                onkeydown={(event) => {
                                  if (
                                    (event.key === "Enter" ||
                                      event.key === " ") &&
                                    selectedIdentity &&
                                    selectedIdentity !== node.page.identity
                                  ) {
                                    event.preventDefault();
                                    event.stopPropagation();
                                    void controller.connectPageElement(
                                      node.page.identity,
                                      row.id,
                                      selectedIdentity,
                                    );
                                  }
                                }}
                                cx={PAGE_FLOW_WIDTH - 2}
                                cy={row.y}
                                r="7"
                                onpointerdown={(event) =>
                                  beginConnection(
                                    event,
                                    node.page.identity,
                                    row.id,
                                    node.x + PAGE_FLOW_WIDTH - 2,
                                    node.y + row.y,
                                  )}
                                onpointermove={moveConnection}
                                onpointerup={endConnection}
                                onpointercancel={endConnection}
                              />
                            {/if}
                            <text class="page-flow-label" x="44" y={row.y + 5}
                              >{row.label.length > 26
                                ? row.label.slice(0, 25) + "…"
                                : row.label}</text
                            >
                          {/each}
                        {/if}
                      </g>
                    {/each}
                  {:else}
                    {#each visualGroupBounds as group (group.id)}
                      <rect
                        class="visual-group-box"
                        x={group.x}
                        y={group.y}
                        width={group.width}
                        height={group.height}
                        rx="14"
                      />
                      <text
                        class="visual-group-label"
                        x={group.x + 10}
                        y={group.y + 16}>{group.name}</text
                      >
                    {/each}
                    {#each visibleGraphEdges as edge (edge.id)}
                      {@const from = graphNodesById.get(edge.source)}
                      {@const to = graphNodesById.get(edge.target)}
                      {#if from && to}
                        {@const x1 = from.x + 94}
                        {@const y1 = from.y + 34}
                        {@const x2 = to.x + 94}
                        {@const y2 = to.y + 34}
                        {#if edge.kind === "derived"}
                          <path
                            class="graph-edge derived"
                            d={`M ${x1} ${y1} Q ${(x1 + x2) / 2} ${(y1 + y2) / 2 - 28} ${x2} ${y2}`}
                          >
                            <title>{edge.label ?? "Derived relationship"}</title
                            >
                          </path>
                        {:else}
                          <line
                            class="graph-edge"
                            class:aggregated={edge.kind === "aggregated"}
                            {x1}
                            {y1}
                            {x2}
                            {y2}
                          >
                            <title>
                              {edge.kind === "aggregated"
                                ? `${edge.referenceCount} ${edge.origin === "relationship" ? "explicit relationships" : "typed references"} aggregated`
                                : "Direct typed reference"}
                            </title>
                          </line>
                        {/if}
                        {#if edge.label && graphZoom >= 0.7}
                          <text
                            class="graph-edge-label"
                            x={(x1 + x2) / 2}
                            y={(y1 + y2) / 2 - 18}>{edge.label}</text
                          >
                        {/if}
                        {#if edge.referenceCount > 1}
                          <text
                            class="graph-edge-count"
                            x={(x1 + x2) / 2}
                            y={(y1 + y2) / 2 - 5}>{edge.referenceCount}</text
                          >
                        {/if}
                      {/if}
                    {/each}
                    {#each visibleGraphNodes as node (node.identity)}
                      {@const nodeResource = snapshot.resources.find(
                        (resource) => resource.identity === node.identity,
                      )}
                      {@const tokenSwatch = tokenSwatchValue(nodeResource)}
                      <g
                        class:active={selectedIdentity === node.identity}
                        class:group-selected={groupSelection.includes(
                          node.identity,
                        )}
                        class="graph-node"
                        data-resource-identity={node.identity}
                        transform={`translate(${node.x} ${node.y})`}
                        role="button"
                        tabindex="0"
                        aria-label={`${node.kind}: ${node.name}. Enter opens; Shift+Enter selects for grouping.`}
                        onclick={(event) =>
                          controller.activateGraphNode(node.identity, event)}
                        onkeydown={(event) =>
                          controller.handleGraphNodeKeydown(
                            node.identity,
                            event,
                          )}
                        onpointerdown={(event) =>
                          beginNodeDrag(event, node.identity)}
                        onpointermove={moveNodeDrag}
                        onpointerup={endNodeDrag}
                        onpointercancel={endNodeDrag}
                      >
                        <rect width="188" height="68" rx="9" />
                        <text class="graph-kind" x="13" y="20"
                          >{node.kind.toUpperCase()}</text
                        >
                        {#if graphZoom >= 0.4}<text
                            class="graph-name"
                            x="13"
                            y="41">{node.name.slice(0, 23)}</text
                          >{/if}
                        {#if graphZoom >= 0.7}<text
                            class="graph-id"
                            x="13"
                            y="56"
                            >{atlasNodeDescription(
                              node,
                              snapshot.resources.find(
                                (resource) =>
                                  resource.identity === node.identity,
                              ),
                            ).slice(0, 32)}</text
                          >{/if}
                        <circle class="graph-degree" cx="170" cy="17" r="9" />
                        <text class="graph-degree-label" x="170" y="20"
                          >{node.degree}</text
                        >
                        {#if tokenSwatch}
                          <rect
                            class="token-node-swatch"
                            x="151"
                            y="28"
                            width="24"
                            height="24"
                            rx="5"
                            fill={tokenSwatch}
                          />
                        {/if}
                      </g>
                    {/each}
                  {/if}
                </g>
              </svg>
            {/if}
            {#key atlasScope}
              <div
                use:restoreDocumentScroll={atlasScope}
                onscroll={(event) => {
                  if (["design", "assets", "components"].includes(atlasScope))
                    documentScroll[atlasScope] = event.currentTarget.scrollTop;
                }}
                class="atlas-content-layer"
                class:document-layer={[
                  "design",
                  "assets",
                  "components",
                ].includes(atlasScope)}
                style:transform={["design", "assets", "components"].includes(
                  atlasScope,
                )
                  ? "none"
                  : "translate(" +
                    controller.graphPanX +
                    "px, " +
                    controller.graphPanY +
                    "px) scale(" +
                    graphZoom +
                    ")"}
              >
                {#if pageFlow}
                  {#if !pageFlow.pageCount}<p class="flow-empty">
                      Double-click the canvas to add a page.
                    </p>{/if}
                {:else if atlasScope === "composition" && selected}
                  <div class="composition-canvas">
                    <div class="composition-canvas-heading">
                      <span class="composition-route"
                        >{String(selected.value.route ?? "Route not set")}</span
                      >
                      <h1>{selected.name}</h1>
                      <p>
                        {String(selected.value.purpose ?? "Page composition")}
                      </p>
                      {#if Array.isArray(selected.value.states) && selected.value.states.length > 0}
                        <div
                          class="composition-states"
                          aria-label="Page states"
                        >
                          {#each selected.value.states as state, stateIndex (`${String((state as Record<string, unknown>)?.id ?? stateIndex)}`)}
                            <span
                              >{String(
                                (state as Record<string, unknown>)?.name ??
                                  (state as Record<string, unknown>)?.id ??
                                  "Unnamed state",
                              )}</span
                            >
                          {/each}
                        </div>
                      {/if}
                    </div>
                    <div
                      class="composition-schematic"
                      aria-label="Ordered page elements"
                    >
                      {#if pageChildren.length === 0}
                        <p class="composition-placeholder">
                          This page has no elements yet.
                        </p>
                      {:else}
                        {#key selected.identity}
                          {@render editCompositionRows(pageChildren, 0)}
                        {/key}
                      {/if}
                      <button
                        type="button"
                        class="composition-add"
                        onclick={() => void addQuickPageButton()}
                        >+ Add button</button
                      >
                    </div>
                  </div>
                {:else if atlasScope === "assets"}
                  <div class="asset-document" aria-label="Asset collection">
                    <div class="design-heading">
                      <div>
                        <h1>Assets</h1>
                        <p>Project assets</p>
                      </div>
                    </div>
                    {#each ["Logos", "Icons", "Images", "Illustrations", "Fonts", "Other resources"] as group (group)}
                      {@const assets = currentCollectionResources.filter(
                        (asset) => {
                          const type = String(
                            asset.value.type ?? "",
                          ).toLowerCase();
                          const tags = Array.isArray(asset.value.tags)
                            ? asset.value.tags.map(String)
                            : [];
                          const category = type.includes("logo")
                            ? "Logos"
                            : type.includes("icon")
                              ? "Icons"
                              : type.includes("font")
                                ? "Fonts"
                                : type.includes("illustration") ||
                                    tags.includes("illustration")
                                  ? "Illustrations"
                                  : type.includes("image")
                                    ? "Images"
                                    : "Other resources";
                          return category === group;
                        },
                      )}
                      {#if assets.length}
                        <section class="design-section">
                          <h2>{group}</h2>
                          <div class="asset-category-grid">
                            {#each assets as asset (asset.identity)}
                              <AtlasAssetCard
                                handle={snapshot.handle}
                                identity={asset.identity}
                                name={asset.name}
                                path={String(
                                  asset.value.path ?? "Asset path not set",
                                )}
                                assetType={String(asset.value.type ?? "asset")}
                                selected={selectedIdentity === asset.identity}
                                onOpen={navigateResource}
                              />
                            {/each}
                          </div>
                        </section>
                      {/if}
                    {/each}
                    {#if !currentCollectionResources.length}<p
                        class="atlas-empty-scope"
                      >
                        No assets in this vault yet.
                      </p>{/if}
                  </div>
                {:else if atlasScope === "components"}
                  <section class="atlas-empty-scope" aria-label="Components">
                    <h1>Components</h1>
                    <p>This space is ready for components.</p>
                  </section>
                {:else if atlasScope === "design"}
                  <div class="design-document" aria-label="Design system">
                    <div class="design-heading">
                      <div>
                        <h1>Design system</h1>
                        <p>Tokens and themes</p>
                      </div>
                      <button
                        type="button"
                        class="quiet-button"
                        onclick={() => controller.openQuickCreate("token")}
                        ><Icon name="plus" size={15} /> Add token</button
                      >
                    </div>
                    {#each DESIGN_GROUPS as group (group)}
                      {@const tokens = currentCollectionResources.filter(
                        (resource) =>
                          resource.kind === "token" &&
                          designGroup(resource) === group,
                      )}
                      {#if tokens.length}
                        <section class="design-section">
                          <h2>{group}</h2>
                          {#if group.includes("colors")}
                            <div class="palette-list">
                              {#each tokens as token (token.identity)}
                                {@const resolved = resolveDesignToken(
                                  token,
                                  designTokenMap,
                                )}
                                {@const color = safeCssColor(resolved.value)}
                                <button
                                  type="button"
                                  class="palette-item"
                                  class:selected={selectedIdentity ===
                                    token.identity}
                                  onclick={() => {
                                    controller.selectedIdentity =
                                      token.identity;
                                    controller.inspectorOpen = true;
                                  }}
                                >
                                  <span
                                    class="palette-swatch"
                                    style:background={color ?? "transparent"}
                                  ></span>
                                  <strong>{token.name}</strong>
                                  <small
                                    >{resolved.error ??
                                      displayTokenValue(resolved.value)}</small
                                  >
                                  {#if resolved.alias}<small
                                      >→ {resolved.alias}</small
                                    >{/if}
                                </button>
                              {/each}
                            </div>
                          {:else}
                            <div class="design-rows">
                              {#each tokens as token (token.identity)}
                                {@const resolved = resolveDesignToken(
                                  token,
                                  designTokenMap,
                                )}
                                <button
                                  type="button"
                                  class="design-row"
                                  class:selected={selectedIdentity ===
                                    token.identity}
                                  onclick={() => {
                                    controller.selectedIdentity =
                                      token.identity;
                                    controller.inspectorOpen = true;
                                  }}
                                >
                                  <strong>{token.name}</strong>
                                  {#if group === "Typography"}
                                    <span
                                      class="type-sample"
                                      style:font-family={Array.isArray(
                                        resolved.value,
                                      )
                                        ? resolved.value.join(", ")
                                        : String(
                                            resolved.value ?? "sans-serif",
                                          )}>Ag</span
                                    >
                                  {:else if group === "Border radii"}
                                    <span
                                      class="radius-sample"
                                      style:border-radius={typeof resolved.value ===
                                        "string" &&
                                      /^\d+(\.\d+)?(px|rem|em|%)$/.test(
                                        resolved.value,
                                      )
                                        ? resolved.value
                                        : "0"}
                                    ></span>
                                  {:else if group === "Spacing" || group === "Sizing"}
                                    <span
                                      class="dimension-sample"
                                      style:width={typeof resolved.value ===
                                        "string" &&
                                      /^\d+(\.\d+)?(px|rem|em)$/.test(
                                        resolved.value,
                                      )
                                        ? resolved.value
                                        : "0"}
                                    ></span>
                                  {/if}
                                  <span
                                    >{resolved.alias
                                      ? "→ " + resolved.alias
                                      : String(
                                          token.value.type ?? "Value",
                                        )}</span
                                  >
                                  <span
                                    >{resolved.error ??
                                      (Array.isArray(resolved.value)
                                        ? resolved.value.join(", ")
                                        : displayTokenValue(
                                            resolved.value,
                                          ))}</span
                                  >
                                </button>
                              {/each}
                            </div>
                          {/if}
                        </section>
                      {/if}
                    {/each}
                    {#if currentCollectionResources.some((resource) => resource.kind === "theme")}
                      <section class="design-section">
                        <h2>Themes</h2>
                        <label class="theme-selector"
                          >Theme <select bind:value={selectedTheme}>
                            <option value="">Choose a theme</option>
                            {#each currentCollectionResources.filter((resource) => resource.kind === "theme") as theme (theme.identity)}
                              <option value={theme.identity}
                                >{theme.name}</option
                              >
                            {/each}
                          </select></label
                        >
                        {#each currentCollectionResources.filter((resource) => resource.identity === selectedTheme && resource.kind === "theme") as theme (theme.identity)}
                          <div class="design-rows">
                            {#each themeEntries(theme) as [key, value] (key)}
                              <div class="design-row">
                                <strong>{key}</strong>
                                {#if selectedIdentity === theme.identity}
                                  <input
                                    aria-label={`${theme.name} ${key} override`}
                                    value={displayTokenValue(value)}
                                    onchange={(event) =>
                                      void controller.updateThemeToken(
                                        theme.identity,
                                        key,
                                        event.currentTarget.value,
                                      )}
                                  />
                                {:else}
                                  <span>{displayTokenValue(value)}</span>
                                  <button
                                    type="button"
                                    class="quiet-button"
                                    onclick={() => {
                                      controller.selectedIdentity =
                                        theme.identity;
                                      controller.inspectorOpen = true;
                                    }}>Edit theme</button
                                  >
                                {/if}
                              </div>
                            {/each}
                          </div>
                        {/each}
                      </section>
                    {/if}
                  </div>
                {:else if currentCollectionResources.length === 0}
                  <div class="atlas-empty-scope">
                    <span>{atlasScope}</span>
                    <p>No resources in this view yet.</p>
                  </div>
                {/if}
              </div>
            {/key}
          </div>
          <p class="graph-caption">
            Lines show direct references. Moving and zooming the canvas changes
            only this view.
          </p>
        </section>
        {#if minimapOpen && minimapBounds && pageFlow}
          <div class="minimap-panel" aria-label="Page map overview">
            <div class="minimap-heading">
              <strong>Overview</strong><button
                type="button"
                aria-label="Hide minimap"
                onclick={() => (minimapOpen = false)}>×</button
              >
            </div>
            <svg
              viewBox="0 0 180 112"
              role="button"
              tabindex="0"
              aria-label="Click to navigate the page map"
              onclick={jumpMinimap}
              onkeydown={centerMinimapWithKeyboard}
            >
              {#each minimapBounds.nodes as node (node.page.identity)}
                <rect
                  class="minimap-page"
                  class:selected={selectedIdentity === node.page.identity}
                  x={8 +
                    ((node.x - minimapBounds.left) / minimapBounds.width) * 164}
                  y={8 +
                    ((node.y - minimapBounds.top) / minimapBounds.height) * 96}
                  width={Math.max(
                    3,
                    (PAGE_FLOW_WIDTH / minimapBounds.width) * 164,
                  )}
                  height={Math.max(
                    2,
                    (node.height / minimapBounds.height) * 96,
                  )}
                  rx="2"
                />
              {/each}
              <rect
                class="minimap-viewport"
                x={8 +
                  ((-graphPanX / graphZoom - minimapBounds.left) /
                    minimapBounds.width) *
                    164}
                y={8 +
                  ((-graphPanY / graphZoom - minimapBounds.top) /
                    minimapBounds.height) *
                    96}
                width={Math.max(
                  4,
                  (graphViewportSize.width / graphZoom / minimapBounds.width) *
                    164,
                )}
                height={Math.max(
                  4,
                  (graphViewportSize.height /
                    graphZoom /
                    minimapBounds.height) *
                    96,
                )}
              />
            </svg>
          </div>
        {/if}
        {#if selectedPageNode && selected?.kind === "page" && !groupSelection.length}
          <div
            class="contextual-selection-toolbar"
            style:left={`${Math.max(12, graphPanX + (selectedPageNode.x + 12) * graphZoom)}px`}
            style:top={`${Math.max(58, 52 + graphPanY + (selectedPageNode.y + selectedPageNode.height) * graphZoom + 8)}px`}
            aria-label="Selected page actions"
          >
            <strong>{selected.name}</strong><span
              >{String(selected.value.route ?? "Route not set")}</span
            >
            <button
              type="button"
              onclick={() => navigateResource(selected.identity)}
              >Open page</button
            >
            <button type="button" onclick={addSelectedPageElement}
              >+ Add element</button
            >
          </div>
        {/if}
        {#if groupSelection.length > 1}
          <div
            class="multiselection-toolbar"
            aria-label="Selected pages actions"
          >
            <strong>{groupSelection.length} pages</strong>
            <button type="button" onclick={() => alignPageSelection("left")}
              >Align left</button
            >
            <button type="button" onclick={() => alignPageSelection("top")}
              >Align top</button
            >
            <button
              type="button"
              disabled={groupSelection.length < 3}
              onclick={distributePageSelection}>Distribute</button
            >
            <button type="button" onclick={groupSelectedPages}>Group</button>
            <label class="bulk-page-access"
              >Access<select
                bind:value={bulkPageAccess}
                aria-label="Bulk page access"
              >
                <option value="public">Public</option><option value="private"
                  >Private</option
                >
              </select></label
            >
            <button
              type="button"
              onclick={() => void updateSelectedPagesAccess(bulkPageAccess)}
              >Apply</button
            >
          </div>
        {/if}
        {#if atlasScope !== "components"}
          <div
            class="atlas-edit-tools"
            role="toolbar"
            aria-label="Canvas tools"
          >
            {#each [{ id: "select", label: "Select", shortcut: "V", icon: "select" }, { id: "pan", label: "Pan", shortcut: "H / Space", icon: "pan" }, { id: "connect", label: "Connect", shortcut: "C", icon: "connect" }, { id: "insert", label: "Insert", shortcut: "A", icon: "plus" }, { id: "group", label: "Group", shortcut: "G", icon: "group" }, { id: "note", label: "Note", shortcut: "N", icon: "text" }] as const as tool (tool.id)}
              <button
                type="button"
                aria-label={`${tool.label}, ${tool.shortcut}`}
                aria-describedby={`canvas-tool-${tool.id}-tooltip`}
                aria-pressed={canvasTool === tool.id}
                onclick={() => controller.setCanvasTool(tool.id)}
              >
                <Icon name={tool.icon} size={17} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id={`canvas-tool-${tool.id}-tooltip`}
                >
                  {tool.label}<kbd>{tool.shortcut}</kbd>
                </span>
              </button>
            {/each}
            <button
              type="button"
              aria-label="Undo"
              aria-describedby="canvas-tool-undo-tooltip"
              disabled={!snapshot.canUndo}
              onclick={() => void runResourceHistory("undo")}
              ><Icon name="undo" size={18} /><span
                class="canvas-tool-tooltip"
                role="tooltip"
                id="canvas-tool-undo-tooltip">Undo<kbd>Ctrl+Z</kbd></span
              ></button
            >
            <button
              type="button"
              aria-label="Redo"
              aria-describedby="canvas-tool-redo-tooltip"
              disabled={!snapshot.canRedo}
              onclick={() => void runResourceHistory("redo")}
              ><Icon name="redo" size={18} /><span
                class="canvas-tool-tooltip"
                role="tooltip"
                id="canvas-tool-redo-tooltip">Redo<kbd>Ctrl+Shift+Z</kbd></span
              ></button
            >
          </div>
        {/if}
        {#if !["design", "assets", "components", "composition"].includes(atlasScope)}
          <div
            class="atlas-canvas-tools"
            role="toolbar"
            aria-label="Zoom controls"
          >
            <button
              type="button"
              aria-label="Zoom out"
              title="Zoom out"
              onclick={controller.zoomGraphOut}
              ><Icon name="zoom-out" size={16} /></button
            >
            <button
              type="button"
              title="Fit all pages"
              aria-label="Fit all pages"
              onclick={controller.resetGraphViewport}
              ><Icon name="fit" size={15} /></button
            >
            <button
              type="button"
              title="Fit selection"
              aria-label="Fit selection"
              disabled={!selectedIdentity && groupSelection.length === 0}
              onclick={controller.fitGraphSelection}
              ><Icon name="select" size={15} /></button
            >
            <button
              type="button"
              title="Reset zoom"
              aria-label="Reset zoom"
              onclick={controller.resetGraphZoom}
              >{Math.round(graphZoom * 100)}%</button
            >
            <button
              type="button"
              title="Center on entry page"
              aria-label="Center on entry page"
              onclick={controller.centerGraphOnEntry}>Entry</button
            >
            <button
              type="button"
              title="Toggle minimap"
              aria-label="Toggle minimap"
              aria-pressed={minimapOpen}
              onclick={() => (minimapOpen = !minimapOpen)}
              ><Icon name="grid" size={15} /></button
            >
            <button
              type="button"
              aria-label="Zoom in"
              title="Zoom in"
              onclick={controller.zoomGraphIn}
              ><Icon name="zoom-in" size={16} /></button
            >
          </div>
        {/if}
        {#each snapshot.conflicts as pendingConflict (pendingConflict.id)}
          <div class="conflict-banner" role="alert">
            <strong>External edit conflict · {pendingConflict.identity}</strong>
            <span
              >Both versions are preserved under {pendingConflict.recoveryDirectory}/.</span
            >
            <button
              type="button"
              class="quiet-button"
              onclick={() => void compareConflict(pendingConflict.id)}
              >Compare versions</button
            >
          </div>
        {/each}
        {#if stagedReview}
          <section
            class="conflict-review staged-review"
            aria-label="Review staged multi-file edit"
          >
            <div class="composition-heading">
              <div>
                <p class="eyebrow">
                  RECOVERY · {stagedReview.operation.status.toUpperCase()}
                </p>
                <h3>Review staged multi-file edit</h3>
                <p>
                  Choose a file to compare Graphite’s saved before and intended
                  versions with the current vault file.
                </p>
              </div>
              <button
                type="button"
                class="quiet-button"
                onclick={controller.dismissStagedReview}>Close</button
              >
            </div>
            {#if stagedReview.files.length > 1}
              <label class="staged-file-select"
                >File
                <select
                  value={stagedReview.selectedFile.index}
                  onchange={(event) =>
                    void inspectStagedOperation(
                      stagedReview!.operation.id,
                      Number(event.currentTarget.value),
                    )}
                >
                  {#each stagedReview.files as file (file.index)}
                    <option value={file.index}
                      >{file.path} · {file.applied
                        ? "applied"
                        : "not applied"}</option
                    >
                  {/each}
                </select>
              </label>
            {/if}
            <div class="compare-grid">
              <div>
                <h4>Before</h4>
                <pre><code>{stagedReview.selectedFile.beforeContent}</code
                  ></pre>
              </div>
              <div>
                <h4>Graphite intended</h4>
                <pre><code>{stagedReview.selectedFile.afterContent}</code></pre>
              </div>
              <div>
                <h4>Current source</h4>
                <pre><code
                    >{stagedReview.selectedFile.currentContent ??
                      "Source file was deleted."}</code
                  ></pre>
              </div>
            </div>
            <div class="conflict-actions">
              <button
                type="button"
                class="quiet-button"
                onclick={controller.dismissStagedReview}>Cancel review</button
              >
              <button
                type="button"
                class="quiet-button"
                onclick={() => void resolveStagedOperation("restore")}
                >Restore applied files</button
              >
              <button
                type="button"
                class="primary-button compact"
                onclick={() => void resolveStagedOperation("finish")}
                >Finish intended edits</button
              >
            </div>
          </section>
        {/if}
        {#if conflictReview}
          <section
            class="conflict-review"
            aria-label="Compare and resolve conflict"
          >
            <div class="composition-heading">
              <div>
                <p class="eyebrow">CONFLICT · {conflictReview.identity}</p>
                <h3>Review source versions</h3>
              </div>
              <button
                type="button"
                class="quiet-button"
                onclick={controller.dismissConflictReview}>Cancel</button
              >
            </div>
            <div class="compare-grid">
              {#if conflictReview.baseResource}
                <div>
                  <h4>Base resource</h4>
                  <pre><code
                      >{JSON.stringify(
                        conflictReview.baseResource,
                        null,
                        2,
                      )}</code
                    ></pre>
                </div>
              {/if}
              <div>
                <h4>External version</h4>
                <pre><code>{conflictReview.externalContent}</code></pre>
              </div>
              <div>
                <h4>Graphite intended edit</h4>
                <pre><code>{conflictReview.intendedContent}</code></pre>
              </div>
              <div>
                <h4>Current source</h4>
                <pre><code
                    >{conflictReview.currentContent ||
                      "Source file was deleted."}</code
                  ></pre>
              </div>
            </div>
            {#if conflictMerge}
              <div class="merge-summary" role="status">
                <strong
                  >Non-overlapping changes are combined automatically.</strong
                >
                <span
                  >Arrays remain whole-field choices; Graphite does not guess
                  how concurrent list edits should be combined.</span
                >
              </div>
              {#if conflictMerge.conflicts.length > 0}
                <div
                  class="merge-conflicts"
                  aria-label="Resolve overlapping fields"
                >
                  <h4>Choose a value for each overlapping field</h4>
                  {#each conflictMerge.conflicts as path (path)}
                    <label
                      >{path}<select
                        aria-label={`Conflict choice for ${path}`}
                        value={mergeChoices[path] ?? ""}
                        onchange={(event) =>
                          event.currentTarget.value &&
                          chooseConflictMerge(
                            path,
                            event.currentTarget.value as BlueprintMergeChoice,
                          )}
                      >
                        <option value="">Choose a version</option>
                        <option value="external">Keep external</option>
                        <option value="intended">Keep Graphite edit</option>
                      </select></label
                    >
                  {/each}
                  {#if unresolvedMergePaths.length > 0}<p class="muted">
                      Choose a version for all {unresolvedMergePaths.length} unresolved
                      field(s) before saving the merge.
                    </p>{/if}
                </div>
              {/if}
            {:else}
              <p class="muted">
                A base resource version is unavailable for automatic merging.
                Review both source versions and edit the resource JSON
                explicitly.
              </p>
            {/if}
            <label class="merge-label"
              >Merged resource JSON<textarea
                bind:value={controller.mergeText}
                spellcheck="false"
              ></textarea></label
            >
            <div class="conflict-actions">
              <button
                type="button"
                class="quiet-button"
                onclick={controller.dismissConflictReview}>Cancel review</button
              >
              <button
                type="button"
                class="quiet-button"
                onclick={() => void resolveConflict("reload")}
                >Reload current source</button
              >
              <button
                type="button"
                class="primary-button compact"
                disabled={Boolean(conflictMerge && unresolvedMergePaths.length)}
                onclick={() => void resolveConflict("merge")}
                >Save merged resource</button
              >
            </div>
          </section>
        {/if}
        {#if diagnosticsOpen && snapshot.diagnostics.length > 0}
          <section class="diagnostics" aria-label="Vault diagnostics">
            <h2>Needs attention <span>{snapshot.diagnostics.length}</span></h2>
            <button
              type="button"
              class="diagnostics-close"
              aria-label="Close diagnostics"
              onclick={() => (diagnosticsOpen = false)}>×</button
            >
            {#each visibleDiagnostics as diagnostic, index (`${diagnostic.code}-${diagnostic.relativePath}-${index}`)}
              <button
                type="button"
                class="diagnostic-row"
                onclick={() =>
                  diagnostic.recoveryId
                    ? void inspectStagedOperation(diagnostic.recoveryId)
                    : diagnostic.resourceIdentity &&
                      navigateResource(diagnostic.resourceIdentity)}
              >
                <span class="diagnostic-code"
                  >{diagnostic.code.replaceAll("_", " ")}</span
                >
                <span>{diagnostic.message}</span><small
                  >{diagnostic.relativePath}</small
                >
                {#if diagnostic.recoveryId}<span class="recovery-action"
                    >Review staged edit</span
                  >{/if}
              </button>
            {/each}
          </section>
        {/if}
        {#if selected && inspectorOpen}
          <article class="resource-detail" aria-label="Resource inspector">
            <div class="detail-heading">
              <div class="inspector-title">
                <span class="atlas-project-icon"
                  ><Icon name="canvas" size={17} /></span
                >
                <h2>{selected.name}</h2>
                <span class="inspector-kind">{selected.kind}</span>
              </div>
              {#if !selectedEditable}<span class="stale-label"
                  >READ ONLY · UNSUPPORTED KIND</span
                >{/if}
              {#if selected.stale}<span class="stale-label">STALE SOURCE</span
                >{/if}
              <button
                type="button"
                class="inspector-close"
                aria-label="Close inspector"
                onclick={() => (controller.inspectorOpen = false)}
                ><Icon name="close" size={16} /></button
              >
            </div>
            {#if draftSourceChanged}
              <p class="draft-source-warning" role="alert">
                The source changed externally. Your editor draft is retained
                from the earlier version; saving will open conflict review.
              </p>
            {/if}
            <p class="source-path">{selected.relativePath}</p>
            <div class="rename-row">
              <label for="resource-name">Resource name</label>
              <input
                id="resource-name"
                bind:value={controller.draftName}
                maxlength="120"
                readonly={!selectedEditable}
              />
              <button
                type="button"
                class="quiet-button"
                disabled={!selectedEditable ||
                  !draftName.trim() ||
                  draftName.trim() === selected.name}
                onclick={() => void saveResourceName()}>Save title</button
              >
            </div>
            {#if selected.kind === "page"}
              <section class="page-meta-form" aria-label="Page details">
                <label>
                  Route
                  <input
                    bind:value={controller.pageRouteDraft}
                    aria-label="Page route"
                    placeholder="/route"
                    maxlength="180"
                  />
                </label>
                <label>
                  Purpose
                  <textarea
                    bind:value={controller.pagePurposeDraft}
                    aria-label="Page purpose"
                    placeholder="What this page is for"
                    rows="2"
                    maxlength="500"
                  ></textarea>
                </label>
                <label>
                  Access
                  <select
                    bind:value={controller.pageAccessDraft}
                    aria-label="Page access"
                  >
                    <option value="public">Public</option>
                    <option value="authenticated">Authenticated</option>
                    <option value="restricted">Restricted</option>
                  </select>
                </label>
                <button
                  type="button"
                  class="quiet-button"
                  disabled={!pageRouteDraft.trim() || !pageDetailsDirty}
                  onclick={() => void savePageDetails()}
                  >Save page details</button
                >
              </section>
              {#snippet renderPrimitive(
                item: Record<string, unknown>,
                depth: number,
              )}
                {@const primitiveType = String(
                  item.type ?? (item.component ? "component" : "element"),
                )}
                {@const props =
                  item.props && typeof item.props === "object"
                    ? (item.props as Record<string, unknown>)
                    : {}}
                {@const label = String(
                  props.text ?? props.label ?? props.title ?? item.id ?? "",
                )}
                {@const component =
                  item.component && typeof item.component === "object"
                    ? (item.component as Record<string, unknown>)
                    : null}
                {@const nested = Array.isArray(item.children)
                  ? item.children.filter(
                      (child): child is Record<string, unknown> =>
                        Boolean(child) &&
                        typeof child === "object" &&
                        !Array.isArray(child),
                    )
                  : []}
                <div
                  class={`preview-node preview-${previewKind(primitiveType)}`}
                  style={`--preview-depth: ${Math.min(depth, 6)}`}
                >
                  {#if primitiveType === "heading"}
                    <h4>{label || "Heading"}</h4>
                  {:else if ["paragraph", "text", "richText"].includes(primitiveType)}
                    <p>{label || "Text content"}</p>
                  {:else if ["caption", "label"].includes(primitiveType)}
                    <p class="preview-caption">{label || primitiveType}</p>
                  {:else if ["button", "iconButton", "menuItem"].includes(primitiveType)}
                    <button type="button" disabled>{label || "Button"}</button>
                  {:else if primitiveType === "link"}
                    <span class="preview-link">↗ {label || "Link"}</span>
                  {:else if primitiveType === "image" || primitiveType === "icon"}
                    <div class="preview-asset">
                      <span aria-hidden="true">▧</span>
                      <span
                        >{label ||
                          String(
                            props.asset ?? props.src ?? "Asset reference",
                          )}</span
                      >
                    </div>
                  {:else if component}
                    <div class="preview-component">
                      <span>Component instance</span>
                      <strong
                        >{String(component.id ?? "Unknown component")}</strong
                      >
                    </div>
                  {:else if primitiveType === "collection"}
                    <div class="preview-collection">
                      <span>Collection</span>
                      <strong>{label || "Data-driven items"}</strong>
                      <small>Data source is described, never requested.</small>
                    </div>
                  {:else if ["textInput", "search", "textarea"].includes(primitiveType)}
                    <label class="preview-form-control">
                      <span>{label || primitiveType}</span>
                      {#if primitiveType === "textarea"}
                        <textarea disabled placeholder="Text area" rows="2"
                        ></textarea>
                      {:else}
                        <input disabled placeholder={label || "Input value"} />
                      {/if}
                    </label>
                  {:else if ["select", "checkbox", "radio", "switch", "slider"].includes(primitiveType)}
                    <div class="preview-form-control">
                      <span>{label || primitiveType}</span>
                      {#if primitiveType === "select"}
                        <select disabled
                          ><option>Choose an option</option></select
                        >
                      {:else if primitiveType === "slider"}
                        <input
                          type="range"
                          disabled
                          aria-label={label || "Slider"}
                        />
                      {:else}
                        <label class="preview-choice">
                          <input
                            type={primitiveType === "switch"
                              ? "checkbox"
                              : primitiveType}
                            disabled
                          />
                          <span>{String(props.option ?? "Option")}</span>
                        </label>
                      {/if}
                    </div>
                  {:else if primitiveType === "avatar"}
                    <div
                      class="preview-avatar"
                      aria-label={label || "Avatar placeholder"}
                    >
                      {label.slice(0, 1).toUpperCase() || "A"}
                    </div>
                  {:else if primitiveType === "badge"}
                    <span class="preview-badge">{label || "Badge"}</span>
                  {:else if previewKind(primitiveType) === "unsupported"}
                    <div class="preview-unsupported">
                      <span>Unsupported primitive · structural fallback</span>
                      <strong>{label || primitiveType}</strong>
                    </div>
                  {:else}
                    <div class="preview-container-heading">
                      <span>{primitiveType}</span>
                      {#if label}<strong>{label}</strong>{/if}
                      {#if ["loading", "empty", "error", "notification", "progress"].includes(primitiveType)}
                        <small
                          >{primitiveType === "loading"
                            ? "Loading state"
                            : primitiveType === "error"
                              ? "Error state"
                              : primitiveType === "empty"
                                ? "Empty state"
                                : primitiveType === "progress"
                                  ? "Progress state"
                                  : "Notification state"}</small
                        >
                      {/if}
                    </div>
                  {/if}
                  {#if nested.length > 0}
                    <div
                      class={`preview-children preview-children-${previewKind(primitiveType)}`}
                    >
                      {#each nested as nestedItem, nestedIndex (`${String(nestedItem.id ?? nestedIndex)}-${depth}`)}
                        {@render renderPrimitive(nestedItem, depth + 1)}
                      {/each}
                    </div>
                  {/if}
                </div>
              {/snippet}
              <section class="composition" aria-label="Page composition">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">PAGE COMPOSITION</p>
                    <h3>Elements <span>{pageChildren.length}</span></h3>
                  </div>
                  <span class="composition-note"
                    >Order is stored in the page file</span
                  >
                </div>
                <form
                  class="add-button-form"
                  onsubmit={(event) => {
                    event.preventDefault();
                    void addPagePrimitive();
                  }}
                >
                  <select
                    bind:value={controller.newPrimitiveKind}
                    aria-label="Primitive kind"
                  >
                    <optgroup label="Layout">
                      <option value="stack">Stack</option>
                      <option value="row">Row</option>
                      <option value="grid">Grid</option>
                      <option value="section">Section</option>
                      <option value="container">Container</option>
                      <option value="split">Split</option>
                      <option value="scrollArea">Scroll area</option>
                    </optgroup>
                    <optgroup label="Text">
                      <option value="heading">Heading</option>
                      <option value="paragraph">Paragraph</option>
                      <option value="caption">Caption</option>
                      <option value="label">Label</option>
                      <option value="richText">Rich text</option>
                    </optgroup>
                    <optgroup label="Actions">
                      <option value="button">Button</option>
                      <option value="iconButton">Icon button</option>
                      <option value="link">Link</option>
                      <option value="menuItem">Menu item</option>
                    </optgroup>
                    <optgroup label="Forms">
                      <option value="textInput">Text input</option>
                      <option value="search">Search</option>
                      <option value="textarea">Textarea</option>
                      <option value="select">Select</option>
                      <option value="checkbox">Checkbox</option>
                      <option value="radio">Radio</option>
                      <option value="switch">Switch</option>
                      <option value="slider">Slider</option>
                      <option value="form">Form</option>
                    </optgroup>
                    <optgroup label="Content">
                      <option value="card">Card</option>
                      <option value="list">List</option>
                      <option value="collection">Collection</option>
                      <option value="table">Table</option>
                      <option value="image">Image</option>
                      <option value="avatar">Avatar</option>
                      <option value="badge">Badge</option>
                    </optgroup>
                    <optgroup label="Navigation">
                      <option value="header">Header</option>
                      <option value="navigation">Navigation</option>
                      <option value="bottomNavigation">Bottom navigation</option
                      >
                      <option value="tabs">Tabs</option>
                      <option value="breadcrumbs">Breadcrumbs</option>
                    </optgroup>
                    <optgroup label="Overlays and states">
                      <option value="modal">Modal</option>
                      <option value="drawer">Drawer</option>
                      <option value="popover">Popover</option>
                      <option value="tooltip">Tooltip</option>
                      <option value="loading">Loading</option>
                      <option value="empty">Empty</option>
                      <option value="error">Error</option>
                      <option value="notification">Notification</option>
                      <option value="progress">Progress</option>
                    </optgroup>
                  </select>
                  <input
                    bind:value={controller.newPrimitiveText}
                    aria-label="Primitive text"
                    placeholder="Text or label"
                    maxlength="160"
                  />
                  <button type="submit" class="quiet-button">Add element</button
                  >
                </form>
                <div
                  class="page-structural-preview"
                  aria-label="Page structural preview"
                >
                  <div class="composition-heading">
                    <div>
                      <p class="eyebrow">SAFE PREVIEW</p>
                      <h3>Page structure</h3>
                    </div>
                    <span class="composition-note"
                      >Actions and data sources stay inert</span
                    >
                  </div>
                  {#if pageChildren.length > 0}
                    <div class="preview-root">
                      {#each pageChildren as item, itemIndex (`${selected.identity}-${String(item.id ?? itemIndex)}-preview`)}
                        {@render renderPrimitive(item, 0)}
                      {/each}
                    </div>
                  {:else}
                    <p class="composition-empty">
                      Add elements to see the page outline.
                    </p>
                  {/if}
                </div>
                {#if pageChildren.length === 0}<p class="composition-empty">
                    This page has no elements yet.
                  </p>{/if}
                <form
                  class="add-button-form"
                  onsubmit={(event) => {
                    event.preventDefault();
                    void addNavigationButton();
                  }}
                >
                  <input
                    bind:value={controller.newButtonLabel}
                    aria-label="New button label"
                    placeholder="Button label"
                    maxlength="120"
                  />
                  <select
                    bind:value={controller.newButtonTarget}
                    aria-label="New button destination"
                  >
                    {#each pageResources as destination (destination.identity)}<option
                        value={destination.identity}>{destination.name}</option
                      >{/each}
                  </select>
                  <button
                    type="submit"
                    class="quiet-button"
                    disabled={!newButtonLabel.trim() || !newButtonTarget}
                    >Add navigation button</button
                  >
                </form>
                <details class="page-advanced">
                  <summary>Nested structure and actions</summary>
                  <p class="muted">
                    Edit nested primitive objects and declarative actions.
                    Graphite previews structure only and never runs actions.
                  </p>
                  <label
                    >Ordered composition JSON<textarea
                      class="theme-overrides"
                      bind:value={controller.compositionDraft}
                      spellcheck="false"
                    ></textarea></label
                  >
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void savePageCompositionDraft()}
                    >Save composition JSON</button
                  >
                  <h4>Structural preview</h4>
                  <pre class="structure-preview">{formatStructure(
                      pageChildren,
                    ) || "(empty page)"}</pre>
                  <label
                    >Page states, comma separated<input
                      bind:value={controller.pageStatesDraft}
                      aria-label="Page states"
                      placeholder="default, loading, empty, error"
                    /></label
                  >
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void savePageStates()}>Save states</button
                  >
                  <h4>Interaction outline</h4>
                  <p class="muted">
                    Actions are declarative descriptions. Graphite displays them
                    and never runs requests or project code.
                  </p>
                  {#each pageInteractions as interaction, interactionIndex (`${selected.identity}-interaction-${interactionIndex}`)}
                    {@const action = blueprintInteractionAction(interaction)}
                    {@const targetId =
                      blueprintInteractionTargetId(interaction)}
                    <div class="interaction-row">
                      <strong
                        >{String(
                          interaction.id ??
                            `Interaction ${interactionIndex + 1}`,
                        )}</strong
                      >
                      <label
                        >Source<select
                          aria-label="Interaction source"
                          value={String(interaction.source ?? "")}
                          onchange={(event) =>
                            void patchPageInteraction(
                              interactionIndex,
                              (item) => ({
                                ...item,
                                source: event.currentTarget.value,
                              }),
                            )}
                        >
                          {#if !pageInteractionSources.some((source) => source.id === interaction.source)}<option
                              value={String(interaction.source ?? "")}
                              >{String(
                                interaction.source ?? "Unresolved source",
                              )}</option
                            >{/if}
                          {#each pageInteractionSources as source (source.id)}<option
                              value={source.id}>{source.label}</option
                            >{/each}
                        </select></label
                      >
                      <label
                        >Event<select
                          aria-label="Interaction event"
                          value={String(interaction.event ?? "activate")}
                          onchange={(event) =>
                            void patchPageInteraction(
                              interactionIndex,
                              (item) => ({
                                ...item,
                                event: event.currentTarget.value,
                              }),
                            )}
                        >
                          {#each ["activate", "submit", "change", "input", "select", "open", "close", "focus", "blur"] as eventName (eventName)}<option
                              value={eventName}>{eventName}</option
                            >{/each}
                        </select></label
                      >
                      <label
                        >Action<select
                          aria-label="Interaction action type"
                          value={String(action.type ?? "unsupported")}
                          onchange={(event) =>
                            void patchInteractionAction(
                              interactionIndex,
                              (current) => ({
                                ...current,
                                type: event.currentTarget.value,
                              }),
                            )}
                        >
                          {#if !["navigate", "notify", "setState", "request", "submit", "open", "close", "toggle", "validate", "branch", "sequence", "external"].includes(String(action.type))}<option
                              value={String(action.type ?? "unsupported")}
                              >{String(action.type ?? "Unsupported")}</option
                            >{/if}
                          {#each ["navigate", "notify", "setState", "request", "submit", "open", "close", "toggle", "validate", "branch", "sequence", "external"] as actionType (actionType)}<option
                              value={actionType}>{actionType}</option
                            >{/each}
                        </select></label
                      >
                      {#if action.type === "navigate"}
                        <label
                          >Destination<select
                            aria-label="Navigation destination"
                            value={pageResources.find(
                              (resource) => resource.id === targetId,
                            )?.identity ?? ""}
                            onchange={(event) => {
                              const destination = pageResources.find(
                                (resource) =>
                                  resource.identity ===
                                  event.currentTarget.value,
                              );
                              void patchInteractionAction(
                                interactionIndex,
                                (current) => ({
                                  ...current,
                                  target: destination
                                    ? {
                                        ...(current.target &&
                                        typeof current.target === "object" &&
                                        !Array.isArray(current.target)
                                          ? (current.target as Record<
                                              string,
                                              unknown
                                            >)
                                          : {}),
                                        kind: "page",
                                        id: destination.id,
                                      }
                                    : {
                                        ...(current.target &&
                                        typeof current.target === "object" &&
                                        !Array.isArray(current.target)
                                          ? (current.target as Record<
                                              string,
                                              unknown
                                            >)
                                          : {}),
                                        kind: "page",
                                        id: "",
                                      },
                                }),
                              );
                            }}
                          >
                            <option value="">Choose a page</option>
                            {#each pageResources as destination (destination.identity)}<option
                                value={destination.identity}
                                >{destination.name}</option
                              >{/each}
                          </select></label
                        >
                      {:else if action.type === "request"}
                        <label
                          >Endpoint<select
                            aria-label="Interaction endpoint"
                            value={endpointResources.find(
                              (resource) =>
                                resource.id ===
                                blueprintInteractionOperationId(interaction),
                            )?.identity ?? ""}
                            onchange={(event) => {
                              const endpoint = endpointResources.find(
                                (resource) =>
                                  resource.identity ===
                                  event.currentTarget.value,
                              );
                              void patchInteractionAction(
                                interactionIndex,
                                (current) => ({
                                  ...current,
                                  operation: endpoint
                                    ? {
                                        ...(current.operation &&
                                        typeof current.operation === "object" &&
                                        !Array.isArray(current.operation)
                                          ? (current.operation as Record<
                                              string,
                                              unknown
                                            >)
                                          : {}),
                                        kind: "endpoint",
                                        id: endpoint.id,
                                      }
                                    : {
                                        ...(current.operation &&
                                        typeof current.operation === "object" &&
                                        !Array.isArray(current.operation)
                                          ? (current.operation as Record<
                                              string,
                                              unknown
                                            >)
                                          : {}),
                                        kind: "endpoint",
                                        id: "",
                                      },
                                }),
                              );
                            }}
                          >
                            <option value="">Choose an endpoint</option>
                            {#each endpointResources as endpoint (endpoint.identity)}<option
                                value={endpoint.identity}
                                >{endpoint.name}</option
                              >{/each}
                          </select></label
                        >
                      {:else if action.type === "notify"}
                        <label
                          >Message<input
                            aria-label="Notification message"
                            value={String(action.message ?? "")}
                            onchange={(event) =>
                              void patchInteractionAction(
                                interactionIndex,
                                (current) => ({
                                  ...current,
                                  message: event.currentTarget.value,
                                }),
                              )}
                          /></label
                        >
                      {:else if action.type === "setState"}
                        <label
                          >State<input
                            aria-label="State to set"
                            value={String(action.state ?? "")}
                            onchange={(event) =>
                              void patchInteractionAction(
                                interactionIndex,
                                (current) => ({
                                  ...current,
                                  state: event.currentTarget.value,
                                }),
                              )}
                          /></label
                        >
                      {:else}
                        <span class="muted"
                          >{String(action.type ?? "Unsupported")} action; edit payload
                          in advanced JSON.</span
                        >
                      {/if}
                      <button
                        type="button"
                        class="quiet-button"
                        aria-label="Remove interaction"
                        onclick={() =>
                          void deletePageInteraction(interactionIndex)}
                        >Remove</button
                      >
                    </div>
                  {/each}
                  {#if pageInteractionSources.length > 0}
                    <div class="interaction-create">
                      <label
                        >New interaction source<select
                          bind:value={controller.newInteractionSource}
                          aria-label="New interaction source"
                        >
                          <option value="">Choose an element</option>
                          {#each pageInteractionSources as source (source.id)}<option
                              value={source.id}>{source.label}</option
                            >{/each}
                        </select></label
                      >
                      <label
                        >Event<select
                          bind:value={controller.newInteractionEvent}
                          aria-label="New interaction event"
                        >
                          {#each ["activate", "submit", "change", "open", "close"] as eventName (eventName)}<option
                              value={eventName}>{eventName}</option
                            >{/each}
                        </select></label
                      >
                      <label
                        >Action<select
                          bind:value={controller.newInteractionAction}
                          aria-label="New interaction action"
                        >
                          {#each ["navigate", "request", "notify", "setState"] as actionType (actionType)}<option
                              value={actionType}>{actionType}</option
                            >{/each}
                        </select></label
                      >
                      {#if newInteractionAction === "navigate"}<label
                          >Destination<select
                            bind:value={controller.newInteractionTarget}
                            aria-label="New interaction destination"
                          >
                            <option value="">Choose a page</option>
                            {#each pageResources as destination (destination.identity)}<option
                                value={destination.identity}
                                >{destination.name}</option
                              >{/each}
                          </select></label
                        >{/if}
                      {#if newInteractionAction === "request"}<label
                          >Endpoint<select
                            bind:value={controller.newInteractionTarget}
                            aria-label="New interaction endpoint"
                          >
                            <option value="">Choose an endpoint</option>
                            {#each endpointResources as endpoint (endpoint.identity)}<option
                                value={endpoint.identity}
                                >{endpoint.name}</option
                              >{/each}
                          </select></label
                        >{/if}
                      <button
                        type="button"
                        class="quiet-button"
                        disabled={!newInteractionSource ||
                          (newInteractionAction === "navigate" &&
                            !newInteractionTarget) ||
                          (newInteractionAction === "request" &&
                            !newInteractionTarget)}
                        onclick={() => void addPageInteraction()}
                        >Add interaction</button
                      >
                    </div>
                  {/if}
                  <label
                    >Declarative interactions JSON<textarea
                      class="theme-overrides"
                      bind:value={controller.interactionsDraft}
                      spellcheck="false"
                    ></textarea></label
                  >
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void savePageInteractions()}
                    >Save interactions</button
                  >
                </details>
              </section>
            {/if}
            {#if selected.kind === "component"}
              <section class="composition" aria-label="Component contract">
                <details open>
                  <summary>Structure <span>{pageChildren.length}</span></summary
                  >
                  {@render editCompositionRows(pageChildren, 0)}
                  <form
                    class="add-component-form"
                    onsubmit={(event) => {
                      event.preventDefault();
                      void addPagePrimitive();
                    }}
                  >
                    <select
                      bind:value={controller.newPrimitiveKind}
                      aria-label="Element type"
                    >
                      <option value="link">Navigation item</option><option
                        value="button">Button</option
                      ><option value="text">Text</option><option value="image"
                        >Image</option
                      ><option value="section">Section</option><option
                        value="slot">Content slot</option
                      >
                    </select>
                    <input
                      bind:value={controller.newPrimitiveText}
                      aria-label="Element name"
                      placeholder="Element name"
                    />
                    <button type="submit" class="quiet-button"
                      ><Icon name="plus" size={15} /> Add element</button
                    >
                  </form>
                </details>
                {#each ["variants", "states"] as field (field)}
                  {@const items = Array.isArray(selected.value[field])
                    ? (selected.value[field] as unknown[])
                    : []}
                  <details>
                    <summary
                      >{field === "variants" ? "Variants" : "States"}
                      <span>{items.length}</span></summary
                    >
                    {#each items as item, index (index)}
                      <div class="semantic-item">
                        <input
                          aria-label={`Rename ${field === "variants" ? "variant" : "state"}`}
                          value={typeof item === "string"
                            ? item
                            : String(
                                (item as Record<string, unknown>)?.name ??
                                  (item as Record<string, unknown>)?.id ??
                                  "Unnamed",
                              )}
                          onchange={(event) =>
                            void controller.renameComponentNamedItem(
                              field as "variants" | "states",
                              index,
                              event.currentTarget.value,
                            )}
                        />
                        <button
                          type="button"
                          class="order-button"
                          aria-label={`Duplicate ${field === "variants" ? "variant" : "state"}`}
                          onclick={() =>
                            void controller.duplicateComponentNamedItem(
                              field as "variants" | "states",
                              index,
                            )}><Icon name="copy" size={15} /></button
                        >
                        <button
                          type="button"
                          class="order-button"
                          aria-label={`Remove ${field === "variants" ? "variant" : "state"}`}
                          onclick={() =>
                            void controller.removeComponentNamedItem(
                              field as "variants" | "states",
                              index,
                            )}><Icon name="trash" size={15} /></button
                        >
                      </div>
                    {/each}
                    <form
                      class="semantic-add"
                      onsubmit={(event) => {
                        event.preventDefault();
                        const form = event.currentTarget;
                        const input = form.elements.namedItem(
                          "name",
                        ) as HTMLInputElement;
                        const name = input.value;
                        if (name.trim()) {
                          void controller.addComponentNamedItem(
                            field as "variants" | "states",
                            name,
                          );
                          input.value = "";
                        }
                      }}
                    >
                      <input
                        name="name"
                        aria-label={`New ${field === "variants" ? "variant" : "state"} name`}
                        placeholder="Name"
                        required
                      />
                      <button type="submit" class="quiet-button"
                        ><Icon name="plus" size={15} /> Add</button
                      >
                    </form>
                  </details>
                {/each}
                <details>
                  <summary>Design tokens</summary>
                  {#if selected.value.tokens && typeof selected.value.tokens === "object" && !Array.isArray(selected.value.tokens)}
                    {#each Object.entries(selected.value.tokens as Record<string, unknown>) as [name, reference] (name)}
                      {@const tokenId =
                        reference && typeof reference === "object"
                          ? (reference as Record<string, unknown>).id
                          : undefined}
                      {@const token = snapshot.resources.find(
                        (resource) =>
                          resource.kind === "token" && resource.id === tokenId,
                      )}
                      <div class="semantic-item">
                        <span>{name}</span>
                        <button
                          type="button"
                          class="reference-pill"
                          disabled={!token}
                          onclick={() =>
                            token && navigateResource(token.identity)}
                          >{token?.name ??
                            String(tokenId ?? "Missing token")}</button
                        >
                        <button
                          type="button"
                          class="order-button"
                          aria-label={`Remove ${name} token`}
                          onclick={() =>
                            void controller.removeComponentToken(name)}
                          ><Icon name="trash" size={15} /></button
                        >
                      </div>
                    {/each}
                  {/if}
                  <form
                    class="semantic-add"
                    onsubmit={(event) => {
                      event.preventDefault();
                      const form = event.currentTarget;
                      const name = form.elements.namedItem(
                        "role",
                      ) as HTMLInputElement;
                      const token = form.elements.namedItem(
                        "token",
                      ) as HTMLSelectElement;
                      if (name.value.trim() && token.value)
                        void controller.setComponentToken(
                          name.value,
                          token.value,
                        );
                    }}
                  >
                    <input
                      name="role"
                      aria-label="Token purpose"
                      placeholder="Purpose"
                      required
                    />
                    <select name="token" aria-label="Design token" required>
                      <option value="">Choose token</option>
                      {#each resources.filter((resource) => resource.kind === "token") as token (token.identity)}
                        <option value={token.identity}>{token.name}</option>
                      {/each}
                    </select>
                    <button type="submit" class="quiet-button"
                      ><Icon name="plus" size={15} /><span>Add</span></button
                    >
                  </form>
                </details>
                <details>
                  <summary>Properties</summary>
                  {#if selected.value.props && typeof selected.value.props === "object"}
                    {#each Object.entries(selected.value.props as Record<string, unknown>) as [propName, contract] (propName)}<div
                        class="contract-prop"
                      >
                        <strong>{propName}</strong>
                        <label
                          >Type<select
                            aria-label={`${propName} property type`}
                            value={String(
                              componentPropContractObject(contract).type ?? "",
                            )}
                            onchange={(event) =>
                              void updateComponentProp(
                                propName,
                                "type",
                                event.currentTarget.value,
                              )}
                          >
                            <option value="string">String</option>
                            <option value="number">Number</option>
                            <option value="integer">Integer</option>
                            <option value="boolean">Boolean</option>
                            <option value="object">Object</option>
                            <option value="array">Array</option>
                            <option value="assetReference"
                              >Asset reference</option
                            >
                            <option value="tokenReference"
                              >Token reference</option
                            >
                            <option value="pageReference">Page reference</option
                            >
                            <option value="endpointReference"
                              >Endpoint reference</option
                            >
                          </select></label
                        >
                        <label class="contract-required"
                          ><input
                            type="checkbox"
                            checked={componentPropContractObject(contract)
                              .required === true}
                            aria-label={`${propName} required`}
                            onchange={(event) =>
                              void updateComponentProp(
                                propName,
                                "required",
                                event.currentTarget.checked,
                              )}
                          />Required</label
                        >
                      </div>{/each}
                  {/if}
                  <form
                    class="add-component-form"
                    onsubmit={(event) => {
                      event.preventDefault();
                      void addComponentProp();
                    }}
                  >
                    <input
                      bind:value={controller.componentPropName}
                      aria-label="New component property"
                      placeholder="Property name"
                      maxlength="80"
                    />
                    <select
                      bind:value={controller.componentPropType}
                      aria-label="New property type"
                    >
                      <option value="string">String</option>
                      <option value="number">Number</option>
                      <option value="integer">Integer</option>
                      <option value="boolean">Boolean</option>
                      <option value="object">Object</option>
                      <option value="array">Array</option>
                      <option value="assetReference">Asset reference</option>
                      <option value="tokenReference">Token reference</option>
                      <option value="pageReference">Page reference</option>
                      <option value="endpointReference"
                        >Endpoint reference</option
                      >
                    </select>
                    <label class="contract-required"
                      ><input
                        type="checkbox"
                        bind:checked={controller.componentPropRequired}
                      />Required</label
                    >
                    <button
                      type="submit"
                      class="quiet-button"
                      disabled={!componentPropName.trim()}>Add property</button
                    >
                  </form>
                </details>
                <details class="component-fields-editor">
                  <summary>Advanced source editing</summary>
                  <p>
                    JSON fields are merged into the resource. Unknown component
                    metadata stays intact.
                  </p>
                  <textarea
                    class="theme-overrides"
                    bind:value={controller.componentFieldsDraft}
                    spellcheck="false"
                    aria-label="Advanced component contract fields JSON"
                  ></textarea>
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void saveComponentFields()}
                    >Save component contract</button
                  >
                </details>
              </section>
            {/if}
            {#if selected.kind === "token"}
              <section class="asset-section" aria-label="Design token editor">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">DESIGN TOKEN</p>
                    <h3>{String(selected.value.type ?? "value")}</h3>
                  </div>
                </div>
                <label class="token-value-label"
                  >Token value or alias<input
                    bind:value={controller.tokenValueDraft}
                    aria-label="Token value or alias"
                  /></label
                >
                <button
                  type="button"
                  class="quiet-button"
                  onclick={() => void saveTokenValue()}>Save token</button
                >
              </section>
            {/if}
            {#if selected.kind === "theme"}
              <section class="asset-section" aria-label="Theme token overrides">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">THEME</p>
                    <h3>Token overrides</h3>
                  </div>
                </div>
                <textarea
                  class="theme-overrides"
                  bind:value={controller.themeTokensDraft}
                  spellcheck="false"
                  aria-label="Theme token override JSON"
                ></textarea>
                <button
                  type="button"
                  class="quiet-button"
                  onclick={() => void saveThemeTokens()}
                  >Save theme overrides</button
                >
              </section>
            {/if}
            {#if selected.kind === "relationship"}
              <section
                class="composition"
                aria-label="Typed relationship editor"
              >
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">CANONICAL RELATIONSHIP</p>
                    <h3>Connection</h3>
                  </div>
                </div>
                <p class="muted">
                  This resource stores the relationship once; Atlas derives its
                  graph edge from these endpoints.
                </p>
                <label>
                  From
                  <select
                    bind:value={controller.relationshipFromDraft}
                    aria-label="Relationship source"
                  >
                    {#if relationshipFromDraft && !relationshipTargets.some((resource) => resource.identity === relationshipFromDraft)}
                      <option value={relationshipFromDraft}
                        >Missing · {relationshipFromDraft}</option
                      >
                    {/if}
                    {#each relationshipTargets as target (target.identity)}
                      <option value={target.identity}
                        >{target.name} · {target.identity}</option
                      >
                    {/each}
                  </select>
                </label>
                <label>
                  To
                  <select
                    bind:value={controller.relationshipToDraft}
                    aria-label="Relationship destination"
                  >
                    {#if relationshipToDraft && !relationshipTargets.some((resource) => resource.identity === relationshipToDraft)}
                      <option value={relationshipToDraft}
                        >Missing · {relationshipToDraft}</option
                      >
                    {/if}
                    {#each relationshipTargets as target (target.identity)}
                      <option value={target.identity}
                        >{target.name} · {target.identity}</option
                      >
                    {/each}
                  </select>
                </label>
                <label>
                  Relationship type
                  <input
                    bind:value={controller.relationshipTypeDraft}
                    aria-label="Relationship type"
                    maxlength="80"
                    placeholder="uses, navigatesTo, dependsOn"
                  />
                </label>
                <button
                  type="button"
                  class="quiet-button"
                  disabled={!relationshipFromDraft || !relationshipToDraft}
                  onclick={() => void saveRelationshipFields()}
                  >Save relationship</button
                >
              </section>
            {/if}
            {#if selected.kind === "asset"}
              <section class="asset-section" aria-label="Asset preview">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">ASSET</p>
                    <h3>Safe preview</h3>
                  </div>
                  <button
                    type="button"
                    class="quiet-button"
                    disabled={assetLoading}
                    onclick={() => void previewAsset()}
                    >{assetLoading ? "Loading…" : "Load preview"}</button
                  >
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void replaceAsset()}>Replace asset</button
                  >
                </div>
                <div
                  class="asset-metadata-editor"
                  aria-label="Asset metadata editor"
                >
                  <label
                    >Vault-relative path<input
                      bind:value={controller.assetPathDraft}
                      aria-label="Asset vault-relative path"
                    /></label
                  >
                  <label
                    >Tags, comma separated<input
                      bind:value={controller.assetTagsDraft}
                      aria-label="Asset tags"
                    /></label
                  >
                  <label
                    >License<input
                      bind:value={controller.assetLicenseDraft}
                      aria-label="Asset license"
                    /></label
                  >
                  <label
                    >Attribution<input
                      bind:value={controller.assetAttributionDraft}
                      aria-label="Asset attribution"
                    /></label
                  >
                  <label
                    >Description<textarea
                      bind:value={controller.assetDescriptionDraft}
                      aria-label="Asset description"
                    ></textarea></label
                  >
                  <button
                    type="button"
                    class="quiet-button"
                    onclick={() => void saveAssetMetadata()}
                    >Save metadata</button
                  >
                </div>
                {#if assetPreview}<p class="source-path">{assetPreview.path}</p>
                  <img
                    class="asset-preview"
                    src={assetPreview.url}
                    alt={selected.name}
                  />{/if}
              </section>
            {/if}
            {#if genericResourceEditor}
              <section class="composition" aria-label="Resource field editor">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">RESOURCE FIELDS</p>
                    <h3>{selected.kind} specification</h3>
                  </div>
                </div>
                <p class="muted">
                  Edit kind-specific fields as JSON. Identity and name stay
                  above; fields omitted here are preserved on save.
                </p>
                <label>
                  Resource fields JSON
                  <textarea
                    class="theme-overrides"
                    bind:value={controller.genericResourceFieldsDraft}
                    spellcheck="false"
                    aria-label="Resource fields JSON"
                  ></textarea>
                </label>
                <button
                  type="button"
                  class="quiet-button"
                  onclick={() => void saveGenericResourceFields()}
                  >Save resource fields</button
                >
              </section>
            {/if}
            {#each controller.inspectorReferenceGroups as [label, links] (label)}
              <details class="inspector-links" open>
                <summary>{label}<span>{links.length}</span></summary>
                {#each links as link (link.identity)}
                  <button
                    type="button"
                    class="reference-pill"
                    title={link.identity}
                    onclick={() => navigateResource(link.identity)}
                    >{link.name}</button
                  >
                {/each}
              </details>
            {/each}
            {#if (snapshot.reverseReferences[selected.identity]?.length ?? 0) > 0}
              <div class="references">
                <h3>{selected.kind === "asset" ? "Used by" : "Used in"}</h3>
                {#each snapshot.reverseReferences[selected.identity] ?? [] as identity (identity)}<button
                    type="button"
                    class="reference-pill"
                    onclick={() => navigateResource(identity)}
                    >{identity}</button
                  >{/each}
              </div>
            {/if}
            <details class="resource-source-details">
              <summary>View source JSON</summary>
              <pre><code>{JSON.stringify(selected.value, null, 2)}</code></pre>
            </details>
          </article>
        {:else}
          <div class="welcome-empty">
            <span class="empty-mark">G</span>
            <h2>Vault indexed</h2>
            <p>
              Select a resource to inspect its source and typed connections.
            </p>
          </div>
        {/if}
      </main>
    </div>
  {:else}
    <main class="start-page">
      <div class="start-card">
        <span class="hero-mark">G</span>
        <p class="eyebrow">ATLAS · BLUEPRINT WORKSPACE</p>
        <h1>Open a project vault</h1>
        <p class="intro">
          Choose any project folder. Graphite discovers its blueprint resources
          from ordinary files and keeps the semantic graph rebuildable from the
          vault.
        </p>
        <button
          type="button"
          class="primary-button"
          onclick={() => void openSelectedDirectory()}
          ><Icon name="folder-open" size={16} />Open existing vault</button
        >
        <div class="divider"><span>or initialize a vault</span></div>
        <label class="form-label"
          >Project name<input
            bind:value={controller.name}
            maxlength="120"
            placeholder="Polebook"
          /></label
        >
        <label class="form-label"
          >Vault ID<input value={id} readonly placeholder="polebook" /></label
        >
        <button
          type="button"
          class="secondary-button"
          disabled={!name.trim() || !id}
          onclick={() => void prepareNewVault()}
          >Choose folder and preview files</button
        >
        {#if preview}
          <div class="preview-card">
            <strong>Files to create</strong><code
              >{preview.filesToCreate.join("\n")}</code
            ><small>{preview.rootPath}</small>
            {#if preview.existingFiles.length > 0}
              <p class="blocked">
                Cannot initialize: target already exists: {preview.existingFiles.join(
                  ", ",
                )}
              </p>
            {:else}
              <button
                type="button"
                class="primary-button compact"
                onclick={() => void createVault()}>Create vault</button
              >
            {/if}
          </div>
        {/if}
        <p class="privacy-note">
          Files stay on your device. Atlas reads structured project files; it
          does not execute project code or call endpoints.
        </p>
      </div>
    </main>
  {/if}
  {#if commandPaletteOpen && snapshot}
    <div
      class="command-backdrop"
      role="presentation"
      onclick={controller.dismissCommandPaletteBackdrop}
    >
      <dialog
        open
        class="command-palette"
        aria-modal="true"
        aria-label="Search resources and commands"
      >
        <input
          bind:this={controller.commandInput}
          bind:value={controller.commandQuery}
          aria-label="Search resources and commands"
          placeholder="Search resources or run a command…"
        />
        <div class="command-results" role="listbox" aria-label="Results">
          {#each commandResults as result (result.id)}
            <button
              type="button"
              role="option"
              aria-selected="false"
              onclick={() => runCommand(result.id)}
            >
              <span>{result.label}</span><small>{result.detail}</small>
            </button>
          {:else}
            <p>No matching resources or commands</p>
          {/each}
        </div>
        <footer><kbd>Enter</kbd> open or run <kbd>Esc</kbd> close</footer>
      </dialog>
    </div>
  {/if}
  {#if contextMenu && snapshot}
    <button
      type="button"
      class="context-menu-dismiss"
      aria-label="Close contextual menu"
      onclick={() => (contextMenu = null)}
    ></button>
    <div
      class="atlas-context-menu"
      role="menu"
      aria-label={contextMenu.identity ? "Resource actions" : "Canvas actions"}
      style:left={`${Math.max(8, Math.min(contextMenu.x, window.innerWidth - 220))}px`}
      style:top={`${Math.max(8, Math.min(contextMenu.y, window.innerHeight - 180))}px`}
    >
      {#if contextMenu.identity}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const identity = contextMenu?.identity;
            contextMenu = null;
            if (identity) navigateResource(identity);
          }}>Open focused view</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const identity = contextMenu?.identity;
            contextMenu = null;
            if (!identity) return;
            controller.selectedIdentity = identity;
            controller.inspectorOpen = true;
            requestAnimationFrame(() =>
              document.getElementById("resource-name")?.focus(),
            );
          }}>Rename resource</button
        >
        {#if snapshot.resources.find((item) => item.identity === contextMenu?.identity)?.kind === "page"}
          <button
            type="button"
            role="menuitem"
            onclick={() => {
              contextMenu = null;
              void addQuickPageButton();
            }}>Add button to page</button
          >
        {/if}
      {:else}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            contextMenu = null;
            controller.openQuickCreate();
          }}>Create {atlasScope === "pages" ? "page" : "resource"}</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            contextMenu = null;
            controller.openQuickCreate("component");
          }}>Create component</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            contextMenu = null;
            controller.openQuickCreate("token");
          }}>Create design token</button
        >
      {/if}
    </div>
  {/if}
  {#if quickCreateOpen && snapshot}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog"
        aria-label="Create blueprint resource"
        onsubmit={(event) => {
          event.preventDefault();
          void createResource();
        }}
      >
        <div class="quick-create-heading">
          <div>
            <span class="eyebrow">NEW RESOURCE</span>
            <h2>Create in {snapshot.name}</h2>
          </div>
          <button
            type="button"
            class="inspector-close"
            aria-label="Cancel resource creation"
            onclick={() => (controller.quickCreateOpen = false)}>×</button
          >
        </div>
        <label>
          Name
          <input
            bind:value={controller.newResourceName}
            maxlength="120"
            placeholder="Give this resource a name"
          />
        </label>
        <p class="quick-create-path">
          ID · {newResourceId || "created from name"}
        </p>
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            onclick={() => (controller.quickCreateOpen = false)}>Cancel</button
          >
          <button
            type="submit"
            class="primary-button compact"
            disabled={!newResourceName.trim() || !newResourceId}>Create</button
          >
        </div>
      </form>
    </div>
  {/if}
</section>

<style>
  .blueprint-workspace {
    width: 100%;
    height: 100%;
    min-height: 0;
    background: var(--color-bg-canvas, #000);
    color: var(--color-text-primary, #f2f2f2);
    display: flex;
    flex-direction: column;
    font:
      14px/1.45 "Segoe UI",
      sans-serif;
  }
  .command-backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: min(15vh, 120px) 16px 16px;
    background: rgb(0 0 0 / 62%);
  }
  .command-palette {
    margin: 0;
    width: min(620px, 100%);
    overflow: hidden;
    border: 1px solid #393939;
    border-radius: 10px;
    background: #151515;
    box-shadow: 0 24px 80px rgb(0 0 0 / 55%);
  }
  .command-palette > input {
    width: 100%;
    padding: 16px 18px;
    border: 0;
    border-bottom: 1px solid #303030;
    outline: none;
    background: transparent;
    color: inherit;
    font: inherit;
  }
  .command-results {
    max-height: min(55vh, 440px);
    overflow: auto;
    padding: 6px;
  }
  .command-results button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .command-results button:hover,
  .command-results button:focus-visible {
    outline: none;
    background: #292929;
  }
  .command-results small,
  .command-results p,
  .command-palette footer {
    color: #a0a0a0;
  }
  .command-results p {
    padding: 8px 12px;
  }
  .command-palette footer {
    padding: 9px 14px;
    border-top: 1px solid #303030;
    font-size: 11px;
  }
  .command-palette kbd {
    margin-inline: 4px;
    padding: 2px 5px;
    border: 1px solid #444;
    border-radius: 4px;
    color: #ddd;
  }
  .topbar {
    height: 48px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 28px;
    padding: 0 22px;
    border-bottom: 1px solid #252525;
    background: #0d0d0d;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 13px;
    font-weight: 650;
  }
  .brand-mark,
  .hero-mark,
  .empty-mark {
    display: grid;
    place-items: center;
    background: #b42335;
    color: #fff;
    font-weight: 700;
  }
  .brand-mark {
    width: 23px;
    height: 23px;
    border-radius: 7px;
    font-size: 13px;
  }
  .top-context,
  .revision {
    color: #8c8c8c;
    font-size: 12px;
  }
  .vault-title {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
    flex: 1;
  }
  .vault-title span {
    font-weight: 600;
  }
  .vault-title small {
    color: #737373;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .top-actions {
    margin-left: auto;
    display: flex;
    gap: 14px;
    align-items: center;
  }
  .quiet-button,
  .secondary-button {
    border: 1px solid #343434;
    background: #151515;
    color: #ccc;
    border-radius: 7px;
    padding: 7px 11px;
    cursor: pointer;
  }
  .quiet-button:hover,
  .secondary-button:hover {
    border-color: #555;
    color: #fff;
  }
  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 270px minmax(0, 1fr);
  }
  .resource-rail {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 17px 12px 10px;
    border-right: 1px solid #232323;
    background: #0b0b0b;
  }
  .rail-heading {
    display: flex;
    justify-content: space-between;
    padding: 0 8px 12px;
    font-size: 12px;
    font-weight: 650;
  }
  .count {
    color: #777;
  }
  .search-field {
    height: 34px;
    border: 1px solid #292929;
    border-radius: 7px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 9px;
    color: #797979;
    margin: 0 3px 13px;
  }
  .search-field input,
  .form-label input {
    background: transparent;
    border: 0;
    outline: 0;
    color: #eee;
    min-width: 0;
    width: 100%;
    font: inherit;
  }
  .new-resource-form {
    display: grid;
    grid-template-columns: auto 1fr 30px;
    gap: 5px;
    margin: 0 3px 10px;
  }
  .new-resource-form select,
  .new-resource-form input {
    min-width: 0;
    height: 31px;
    border: 1px solid #292929;
    border-radius: 6px;
    background: #121212;
    color: #ccc;
    font: inherit;
    font-size: 10px;
    padding: 0 6px;
  }
  .new-resource-form button {
    border: 1px solid #583139;
    border-radius: 6px;
    background: #241417;
    color: #e9b9c0;
    cursor: pointer;
  }
  .new-resource-form button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .vertical-resource-tabs {
    display: grid;
    gap: 3px;
    max-height: 150px;
    overflow: auto;
    padding: 0 2px 10px;
    margin: 0 0 8px;
    border-bottom: 1px solid #242424;
  }
  .resource-list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 2px;
    overscroll-behavior: contain;
  }
  .resource-list-spacer {
    pointer-events: none;
  }
  .resource-list-item {
    height: 48px;
  }
  .vertical-resource-tab {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 4px;
  }
  .vertical-resource-tab [role="tab"] {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    padding: 7px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: #999;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .vertical-resource-tab [role="tab"].active {
    background: #211517;
    color: #eee;
    box-shadow: inset 2px 0 #b42335;
  }
  .close-resource-tab {
    border: 0;
    background: transparent;
    color: #777;
    cursor: pointer;
  }
  .resource-row {
    width: 100%;
    height: 48px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 9px;
    text-align: left;
    padding: 8px 7px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: #ddd;
    cursor: pointer;
  }
  .resource-row:hover,
  .resource-row.selected {
    background: #181818;
  }
  .resource-row.selected {
    box-shadow: inset 2px 0 #b42335;
  }
  .kind-chip {
    flex: none;
    width: 25px;
    height: 25px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    background: #171717;
    color: #b9b9b9;
    font-size: 9px;
    font-weight: 700;
  }
  .row-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .row-copy strong {
    font-size: 12px;
    font-weight: 550;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-copy small {
    color: #777;
    font-size: 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stale-dot {
    width: 7px;
    height: 7px;
    margin-left: auto;
    border-radius: 50%;
    background: #e0a044;
  }
  .rail-footer {
    margin-top: auto;
    padding: 12px 8px 3px;
    color: #797979;
    font-size: 11px;
    border-top: 1px solid #242424;
  }
  .overview {
    overflow: auto;
    padding: 34px clamp(24px, 5vw, 78px) 60px;
    max-width: 1280px;
    width: 100%;
    margin: 0 auto;
  }
  .overview-heading {
    display: flex;
    align-items: end;
    justify-content: space-between;
    margin-bottom: 27px;
  }
  .eyebrow {
    margin: 0 0 8px;
    color: #a9616b;
    font-size: 10px;
    letter-spacing: 0.11em;
    font-weight: 700;
  }
  .overview h1,
  .start-card h1 {
    font-size: 30px;
    line-height: 1.15;
    letter-spacing: -0.035em;
    margin: 0 0 8px;
  }
  .muted,
  .intro {
    color: #909090;
  }
  .muted {
    margin: 0;
  }
  .refresh-notice {
    font-size: 11px;
    color: #91bf9c;
  }
  .graph-panel {
    border: 1px solid #292929;
    border-radius: 10px;
    background: #0d0d0d;
    margin-bottom: 24px;
    overflow: hidden;
  }
  .graph-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 14px 17px;
    border-bottom: 1px solid #242424;
  }
  .graph-toolbar > div:first-child {
    display: grid;
    gap: 3px;
  }
  .graph-toolbar .eyebrow {
    margin-bottom: 1px;
  }
  .graph-toolbar strong {
    font-size: 13px;
  }
  .graph-toolbar small,
  .graph-controls span,
  .graph-caption {
    color: #777;
    font-size: 10px;
  }
  .graph-controls {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .graph-presentation-controls {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
  }
  .graph-presentation-controls label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #777;
    font-size: 10px;
  }
  .graph-presentation-controls input,
  .graph-presentation-controls select {
    height: 30px;
    max-width: 170px;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #141414;
    color: #ddd;
    padding: 0 7px;
    font: inherit;
  }
  .group-hint {
    color: #777;
    font-size: 10px;
  }
  .group-chip {
    border: 1px solid #554582;
    border-radius: 999px;
    background: #211b30;
    color: #c5b4ff;
    padding: 5px 9px;
    font-size: 10px;
    cursor: pointer;
  }
  .graph-lens-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #777;
    font-size: 10px;
  }
  .graph-lens-label select {
    height: 30px;
    max-width: 150px;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #141414;
    color: #ddd;
    padding: 0 7px;
    font: inherit;
  }
  .graph-viewport {
    height: 340px;
    overflow: hidden;
    background-color: #0a0a0a;
    background-image: radial-gradient(#292929 0.7px, transparent 0.7px);
    background-size: 18px 18px;
    cursor: grab;
    touch-action: none;
  }
  .graph-viewport:active {
    cursor: grabbing;
  }
  .graph-viewport svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  .graph-edge {
    stroke: #6c4a4f;
    stroke-width: 2;
    opacity: 0.75;
  }
  .graph-edge.derived {
    fill: none;
    stroke: #a890ff;
    stroke-dasharray: 6 5;
  }
  .graph-edge.aggregated {
    stroke: #d5965d;
    stroke-dasharray: 2 3;
    stroke-width: 3;
  }
  .graph-edge-count {
    fill: #f2c28f;
    font-size: 10px;
    paint-order: stroke;
    stroke: #0a0a0a;
    stroke-width: 4px;
    text-anchor: middle;
    pointer-events: none;
  }
  .graph-edge-label {
    fill: #d8c8ff;
    font-size: 10px;
    paint-order: stroke;
    stroke: #0a0a0a;
    stroke-width: 4px;
    text-anchor: middle;
    pointer-events: none;
  }
  .visual-group-box {
    fill: #32284c22;
    stroke: #8068aa;
    stroke-width: 1.5;
    stroke-dasharray: 6 4;
    pointer-events: none;
  }
  .visual-group-label {
    fill: #c5b4ff;
    font: 600 10px system-ui;
    pointer-events: none;
  }
  .graph-node {
    cursor: pointer;
  }
  .graph-node:focus-visible rect {
    stroke: #f2d18b;
    stroke-width: 3;
  }
  .graph-node rect {
    fill: #161616;
    stroke: #383838;
    stroke-width: 1.5;
  }
  .graph-node:hover rect,
  .graph-node.active rect {
    stroke: #b42335;
    fill: #211517;
  }
  .graph-node.group-selected rect {
    stroke: #d5965d;
    stroke-width: 2.5;
  }
  .graph-kind {
    fill: #bd777f;
    font: 700 9px system-ui;
    letter-spacing: 1px;
  }
  .graph-name {
    fill: #eee;
    font: 600 12px system-ui;
  }
  .graph-id {
    fill: #777;
    font: 9px system-ui;
  }
  .graph-degree {
    fill: #292929;
  }
  .graph-degree-label {
    fill: #ccc;
    font: 9px system-ui;
    text-anchor: middle;
  }
  .graph-caption {
    margin: 0;
    padding: 8px 14px 10px;
  }
  .asset-section {
    margin: 20px 0;
    padding: 14px;
    border: 1px solid #282828;
    border-radius: 8px;
  }
  .asset-preview {
    display: block;
    max-width: min(100%, 540px);
    max-height: 360px;
    object-fit: contain;
    margin: 12px auto 0;
    background: #171717;
    border-radius: 6px;
  }
  .asset-metadata-editor {
    display: grid;
    gap: 8px;
    margin: 12px 0;
  }
  .asset-metadata-editor label {
    display: grid;
    gap: 4px;
    color: #aaa;
    font-size: 10px;
  }
  .asset-metadata-editor input,
  .asset-metadata-editor textarea {
    min-width: 0;
    padding: 7px 8px;
    border: 1px solid #303030;
    border-radius: 6px;
    color: #ddd;
    background: #131313;
    font: inherit;
    font-size: 11px;
  }
  .asset-metadata-editor textarea {
    min-height: 60px;
    resize: vertical;
  }

  .theme-overrides {
    width: 100%;
    min-height: 9rem;
    padding: 0.75rem;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    color: var(--color-text-primary);
    background: var(--color-bg-elevated);
    font: 0.78rem/1.5 var(--font-mono);
    resize: vertical;
  }
  .page-advanced {
    display: grid;
    gap: 9px;
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid #282828;
    color: #bcbcbc;
    font-size: 11px;
  }
  .page-advanced summary,
  .page-advanced h4 {
    color: #e2e2e2;
    font-weight: 600;
    cursor: pointer;
  }
  .page-advanced .muted {
    margin: 0;
  }
  .interaction-row,
  .interaction-create {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px;
    padding: 10px;
    border: 1px solid #292929;
    border-radius: 7px;
    background: #111;
  }
  .interaction-row strong {
    flex-basis: 100%;
    color: #e2e2e2;
  }
  .interaction-row label,
  .interaction-create label {
    display: grid;
    min-width: 130px;
    flex: 1 1 130px;
    gap: 4px;
    color: #aaa;
    font-size: 10px;
  }
  .interaction-row select,
  .interaction-create select {
    min-width: 0;
    padding: 6px;
    border: 1px solid #303030;
    border-radius: 5px;
    color: #ddd;
    background: #171717;
    font: inherit;
    font-size: 11px;
  }
  .structure-preview {
    max-height: 240px;
    overflow: auto;
    padding: 10px;
    border-radius: 6px;
    background: #101010;
    color: #bdbdbd;
    white-space: pre-wrap;
  }
  .page-structural-preview {
    margin-top: 14px;
    padding-top: 13px;
    border-top: 1px solid #202020;
  }
  .page-structural-preview .composition-heading {
    margin-bottom: 9px;
  }
  .preview-root {
    display: grid;
    gap: 8px;
    max-height: 440px;
    overflow: auto;
    padding: 12px;
    border: 1px solid #292929;
    border-radius: 8px;
    background:
      radial-gradient(ellipse at top, rgb(48 48 48 / 28%), transparent 70%),
      #101010;
  }
  .preview-node {
    min-width: 0;
    color: #ddd;
    font-size: 11px;
  }
  .preview-node h4,
  .preview-node p {
    margin: 0;
  }
  .preview-heading h4 {
    color: #f0f0f0;
    font-size: 18px;
    letter-spacing: -0.02em;
  }
  .preview-paragraph p,
  .preview-text p {
    color: #a7a7a7;
    line-height: 1.55;
  }
  .preview-caption {
    color: #858585;
    font-size: 9px;
  }
  .preview-button button {
    min-height: 28px;
    padding: 5px 12px;
    border: 1px solid #4f70b8;
    border-radius: 6px;
    background: #294b91;
    color: white;
    font: inherit;
    opacity: 0.9;
  }
  .preview-button button:disabled {
    cursor: default;
  }
  .preview-link {
    color: #8ab7ff;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .preview-asset,
  .preview-component,
  .preview-collection,
  .preview-unsupported,
  .preview-container-heading {
    display: grid;
    gap: 4px;
  }
  .preview-asset {
    grid-template-columns: 28px minmax(0, 1fr);
    align-items: center;
    min-height: 58px;
    padding: 8px;
    border: 1px dashed #444;
    border-radius: 6px;
    color: #aaa;
  }
  .preview-asset > span:first-child {
    display: grid;
    width: 25px;
    height: 25px;
    place-items: center;
    border-radius: 5px;
    background: #242424;
    color: #b8c6df;
    font-size: 17px;
  }
  .preview-component,
  .preview-collection,
  .preview-unsupported {
    padding: 8px;
    border: 1px solid #383838;
    border-radius: 6px;
    background: #171717;
  }
  .preview-component > span,
  .preview-collection > span,
  .preview-unsupported > span,
  .preview-collection small {
    color: #888;
    font-size: 9px;
  }
  .preview-unsupported {
    border-style: dashed;
  }
  .preview-unsupported > span {
    color: #d1a866;
  }
  .preview-container-heading {
    grid-template-columns: auto minmax(0, 1fr);
    align-items: baseline;
    color: #888;
    font: 9px var(--font-mono);
    text-transform: uppercase;
  }
  .preview-container-heading strong {
    overflow: hidden;
    color: #bbb;
    font: 11px var(--font-sans);
    text-overflow: ellipsis;
    text-transform: none;
  }
  .preview-form-control {
    display: grid;
    gap: 5px;
    max-width: 320px;
    color: #aaa;
    font-size: 9px;
  }
  .preview-form-control > input,
  .preview-form-control > textarea,
  .preview-form-control > select {
    width: 100%;
    min-height: 28px;
    border: 1px solid #393939;
    border-radius: 5px;
    padding: 5px 8px;
    background: #171717;
    color: #bbb;
    font: inherit;
  }
  .preview-form-control input:disabled,
  .preview-form-control textarea:disabled,
  .preview-form-control select:disabled {
    opacity: 0.8;
  }
  .preview-choice {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .preview-avatar {
    display: grid;
    width: 32px;
    height: 32px;
    place-items: center;
    border: 1px solid #555;
    border-radius: 50%;
    background: #252525;
    color: #ddd;
    font-weight: 600;
  }
  .preview-badge {
    width: fit-content;
    padding: 3px 7px;
    border: 1px solid #484848;
    border-radius: 99px;
    background: #222;
    color: #bbb;
    font-size: 9px;
  }
  .preview-children {
    display: grid;
    gap: 9px;
    min-width: 0;
    margin-top: 8px;
    padding: 9px;
    border-left: 1px solid #383838;
  }
  .preview-children-row {
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    align-items: start;
  }
  .preview-children-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .preview-children-section,
  .preview-children-container,
  .preview-children-stack,
  .preview-children-form,
  .preview-children-unsupported {
    border-left-color: #4a5c78;
  }
  .add-component-form {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
    margin-top: 9px;
  }
  .add-component-form > input {
    flex: 1 1 100%;
  }
  .add-component-form input,
  .add-component-form select,
  .token-value-label input {
    min-width: 0;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #131313;
    color: #ddd;
    padding: 7px 9px;
    font: inherit;
    font-size: 11px;
  }
  .contract-prop {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    gap: 8px 12px;
    padding: 8px 0;
    border-bottom: 1px solid #252525;
    font-size: 11px;
  }
  .contract-prop > strong {
    grid-column: 1 / -1;
  }
  .contract-prop > label {
    display: grid;
    gap: 4px;
    color: #aaa;
  }
  .contract-prop select {
    min-width: 0;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #131313;
    color: #ddd;
    padding: 6px;
    font: inherit;
  }
  .contract-prop .contract-required,
  .add-component-form .contract-required {
    display: flex;
    align-items: center;
    gap: 5px;
    color: #aaa;
    font-size: 11px;
  }
  .semantic-item,
  .semantic-add {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 0;
  }
  .semantic-item span,
  .semantic-add input,
  .semantic-item input {
    flex: 1;
    min-width: 0;
  }
  .semantic-add input {
    padding: 7px;
    border: 1px solid var(--color-border-strong-raw);
    border-radius: 6px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }
  .token-value-label {
    display: grid;
    gap: 7px;
    margin: 8px 0;
    color: #aaa;
    font-size: 11px;
  }
  .diagnostics {
    border: 1px solid #412d20;
    border-radius: 9px;
    background: #18120e;
    padding: 14px;
    margin-bottom: 23px;
  }
  .diagnostics h2 {
    font-size: 13px;
    margin: 0 0 8px;
  }
  .diagnostics h2 span {
    color: #d5a65d;
    margin-left: 5px;
  }
  .diagnostic-row {
    display: grid;
    grid-template-columns: 140px 1fr;
    gap: 5px 12px;
    text-align: left;
    width: 100%;
    padding: 8px 3px;
    color: #d1c9c0;
    border: 0;
    border-top: 1px solid #30271e;
    background: none;
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .diagnostic-row small {
    grid-column: 2;
    color: #817970;
  }
  .diagnostic-code {
    text-transform: capitalize;
    color: #e0a65a;
  }
  .recovery-action {
    grid-column: 2;
    justify-self: start;
    color: #e0a65a;
    font-size: 10px;
  }
  .resource-detail {
    border: 1px solid #292929;
    background: #0d0d0d;
    border-radius: 10px;
    padding: 22px;
  }
  .detail-heading {
    display: flex;
    justify-content: space-between;
    align-items: start;
  }
  .detail-heading h2 {
    margin: 0;
    font-size: 22px;
  }
  .source-path {
    color: #777;
    font:
      11px ui-monospace,
      monospace;
    margin: 8px 0 18px;
  }
  .draft-source-warning {
    margin: 8px 0 0;
    padding: 9px 10px;
    border: 1px solid #6b4d28;
    border-radius: 6px;
    color: #f1cf98;
    background: #1a140c;
    font-size: 11px;
    line-height: 1.45;
  }
  .stale-label {
    color: #e0a044;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
  }
  .references {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 17px;
  }
  .references h3 {
    font-size: 11px;
    color: #999;
    margin: 0 3px 0 0;
  }
  .reference-pill {
    border: 1px solid #383838;
    background: #171717;
    border-radius: 20px;
    padding: 4px 9px;
    color: #ddd;
    font:
      11px ui-monospace,
      monospace;
    cursor: pointer;
  }
  .reference-pill:hover {
    border-color: #b42335;
  }
  pre {
    margin: 0;
    max-height: 55vh;
    overflow: auto;
    background: #080808;
    border-radius: 7px;
    padding: 15px;
    color: #c8c8c8;
    font:
      11px/1.65 ui-monospace,
      Consolas,
      monospace;
  }
  .welcome-empty {
    display: grid;
    place-items: center;
    text-align: center;
    min-height: 220px;
    color: #858585;
  }
  .welcome-empty h2 {
    color: #eee;
    font-size: 16px;
    margin: 13px 0 2px;
  }
  .welcome-empty p {
    font-size: 12px;
  }
  .empty-mark {
    width: 32px;
    height: 32px;
    border-radius: 10px;
  }
  .start-page {
    flex: 1;
    overflow: auto;
    display: grid;
    place-items: center;
    padding: 38px 18px;
  }
  .start-card {
    width: min(100%, 430px);
    padding: 32px;
    border: 1px solid #282828;
    border-radius: 13px;
    background: #0b0b0b;
    box-shadow: 0 20px 60px #0008;
  }
  .hero-mark {
    width: 40px;
    height: 40px;
    border-radius: 12px;
    font-size: 20px;
    margin-bottom: 22px;
  }
  .start-card h1 {
    font-size: 25px;
  }
  .intro {
    font-size: 13px;
    line-height: 1.65;
    margin: 0 0 23px;
  }
  .primary-button {
    width: 100%;
    min-height: 39px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    border: 1px solid #c33a4a;
    border-radius: 7px;
    background: #b42335;
    color: #fff;
    font-weight: 600;
    cursor: pointer;
  }
  .primary-button:hover {
    background: #ca3044;
  }
  .primary-button:disabled,
  .secondary-button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .divider {
    display: flex;
    align-items: center;
    gap: 10px;
    color: #707070;
    font-size: 10px;
    margin: 19px 0;
  }
  .divider:before,
  .divider:after {
    content: "";
    height: 1px;
    background: #252525;
    flex: 1;
  }
  .form-label {
    display: block;
    color: #a1a1a1;
    font-size: 11px;
    margin: 11px 0;
  }
  .form-label input {
    display: block;
    box-sizing: border-box;
    margin-top: 5px;
    height: 36px;
    border: 1px solid #303030;
    border-radius: 6px;
    padding: 0 10px;
    background: #101010;
    font-size: 12px;
  }
  .form-label input[readonly] {
    color: #777;
  }
  .secondary-button {
    width: 100%;
    font-size: 12px;
  }
  .preview-card {
    margin-top: 13px;
    border: 1px solid #303030;
    border-radius: 8px;
    padding: 12px;
    display: grid;
    gap: 9px;
    font-size: 11px;
  }
  .preview-card code,
  .preview-card small {
    white-space: pre-wrap;
    color: #999;
    font-family: ui-monospace, monospace;
  }
  .compact {
    min-height: 34px;
    font-size: 12px;
  }
  .blocked {
    margin: 0;
    color: #e5a453;
    line-height: 1.5;
  }
  .privacy-note {
    color: #696969;
    font-size: 10px;
    line-height: 1.5;
    margin: 18px 0 0;
  }
  .loading-state {
    flex: 1;
    display: grid;
    place-items: center;
    color: #929292;
  }
  .error-banner {
    position: absolute;
    z-index: 2;
    top: 58px;
    left: 50%;
    transform: translateX(-50%);
    width: min(600px, 90vw);
    background: #200f12;
    border: 1px solid #642530;
    border-radius: 8px;
  }
  .empty-filter {
    color: #777;
    font-size: 11px;
    padding: 7px;
  }
  .conflict-banner {
    display: grid;
    gap: 4px;
    margin: -12px 0 20px;
    border: 1px solid #803441;
    border-radius: 8px;
    background: #211014;
    padding: 12px 14px;
    color: #e8c8cc;
    font-size: 11px;
  }
  .conflict-banner strong {
    color: #fff;
    font-size: 12px;
  }
  .conflict-banner .quiet-button {
    justify-self: start;
    font-size: 11px;
  }
  .conflict-review {
    margin: -7px 0 20px;
    border: 1px solid #71313a;
    border-radius: 9px;
    background: #10090a;
    padding: 15px;
  }
  .staged-review {
    border-color: #66502d;
    background: #100e0a;
  }
  .staged-review .composition-heading p:not(.eyebrow) {
    max-width: 600px;
    color: #9b9287;
    font-size: 11px;
  }
  .staged-file-select {
    display: flex;
    align-items: center;
    gap: 10px;
    color: #aaa;
    font-size: 10px;
  }
  .staged-file-select select {
    max-width: 100%;
    border: 1px solid #35302a;
    border-radius: 5px;
    background: #0a0908;
    color: #ddd;
    padding: 6px 8px;
    font: inherit;
  }
  .compare-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 9px;
    margin-top: 12px;
  }
  .compare-grid h4 {
    color: #aaa;
    font-size: 10px;
    font-weight: 550;
    margin: 0 0 5px;
  }
  .compare-grid pre {
    max-height: 180px;
    padding: 9px;
    overflow: auto;
    font-size: 9px;
  }
  .merge-summary,
  .merge-conflicts {
    display: grid;
    gap: 7px;
    margin-top: 12px;
    padding: 10px;
    border: 1px solid #303030;
    border-radius: 7px;
    background: #111;
    color: #bdbdbd;
    font-size: 10px;
  }
  .merge-summary strong,
  .merge-conflicts h4 {
    margin: 0;
    color: #e2e2e2;
    font-size: 11px;
  }
  .merge-conflicts label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    color: #c8c8c8;
    font-family: var(--font-mono);
  }
  .merge-conflicts select {
    min-width: 170px;
    padding: 6px;
    border: 1px solid #383838;
    border-radius: 5px;
    color: #eee;
    background: #181818;
    font: 10px var(--font-sans);
  }
  .merge-conflicts .muted {
    margin: 0;
  }
  .merge-label {
    display: block;
    margin-top: 12px;
    color: #aaa;
    font-size: 10px;
  }
  .merge-label textarea {
    display: block;
    box-sizing: border-box;
    width: 100%;
    min-height: 150px;
    resize: vertical;
    margin-top: 5px;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #080808;
    padding: 10px;
    color: #ddd;
    font: 10px/1.5 var(--font-mono);
  }
  .conflict-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }
  .rename-row {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-bottom: 18px;
  }
  .rename-row label {
    color: #999;
    font-size: 11px;
    white-space: nowrap;
  }
  .rename-row input {
    flex: 1;
    min-width: 0;
    height: 32px;
    border: 1px solid #303030;
    border-radius: 6px;
    background: #101010;
    padding: 0 9px;
    color: #eee;
    font: inherit;
    font-size: 12px;
  }
  .page-meta-form {
    display: grid;
    grid-template-columns:
      minmax(90px, 1fr) minmax(140px, 1.5fr) minmax(90px, 0.8fr)
      auto;
    align-items: end;
    gap: 8px;
    margin: 12px 0 18px;
    padding: 10px;
    border: 1px solid #242424;
    border-radius: 7px;
    background: #101010;
  }
  .page-meta-form > label {
    display: grid;
    gap: 5px;
    min-width: 0;
    color: #858585;
    font-size: 9px;
  }
  .page-meta-form input,
  .page-meta-form textarea,
  .page-meta-form select {
    width: 100%;
    min-width: 0;
    min-height: 29px;
    border: 1px solid #303030;
    border-radius: 5px;
    padding: 5px 7px;
    background: #151515;
    color: #ddd;
    font: 11px var(--font-sans);
  }
  .page-meta-form textarea {
    resize: vertical;
  }
  .quiet-button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .composition {
    margin: 21px 0;
    border: 1px solid #292929;
    border-radius: 9px;
    background: #0b0b0b;
    padding: 15px;
  }
  .composition-heading,
  .composition-heading h3 {
    display: flex;
    align-items: center;
  }
  .composition-heading {
    justify-content: space-between;
    margin-bottom: 10px;
  }
  .composition-heading .eyebrow {
    margin-bottom: 4px;
  }
  .composition-heading h3 {
    gap: 7px;
    margin: 0;
    font-size: 13px;
  }
  .composition-heading h3 span,
  .composition-note {
    color: #777;
    font-size: 10px;
    font-weight: 400;
  }
  .composition-row {
    display: grid;
    grid-template-columns: 27px 74px minmax(90px, 1fr) minmax(90px, 145px) auto;
    align-items: center;
    gap: 7px;
    min-height: 39px;
    border-top: 1px solid #202020;
    padding-left: calc(var(--composition-depth, 0) * 13px);
  }
  .composition-nested {
    border-left: 1px solid #353535;
    margin-left: 13px;
  }
  .composition-controls {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 3px;
  }
  .ordinal,
  .primitive-kind {
    color: #777;
    font: 10px var(--font-mono);
  }
  .primitive-kind {
    color: #aaa;
  }
  .primitive-text,
  .composition-row select,
  .add-button-form input,
  .add-button-form select {
    min-width: 0;
    height: 29px;
    border: 1px solid #303030;
    border-radius: 5px;
    background: #101010;
    padding: 0 7px;
    color: #ddd;
    font: 11px var(--font-sans);
  }
  .primitive-text:disabled {
    color: #888;
  }
  .order-button {
    min-width: 23px;
    height: 25px;
    border: 1px solid #303030;
    border-radius: 5px;
    background: #151515;
    color: #ccc;
    cursor: pointer;
  }
  .order-button:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .order-button.remove-element {
    color: #dd8790;
  }
  .composition-empty {
    color: #777;
    font-size: 11px;
  }
  .add-button-form {
    display: grid;
    grid-template-columns: minmax(90px, 1fr) minmax(100px, 170px) auto;
    gap: 7px;
    margin-top: 11px;
  }
  @media (max-width: 850px) {
    .page-meta-form {
      grid-template-columns: 1fr 1fr;
    }
    .page-meta-form > label:nth-child(2) {
      grid-column: 1 / -1;
    }
    .composition-row {
      grid-template-columns: 23px 65px minmax(70px, 1fr) auto;
    }
    .composition-row select {
      grid-column: 3 / -1;
      grid-row: 2;
    }
    .composition-controls {
      grid-column: 2 / -1;
      justify-content: flex-start;
    }
    .add-button-form {
      grid-template-columns: 1fr 1fr;
    }
    .add-button-form button {
      grid-column: 1 / -1;
    }
  }
  @media (max-width: 700px) {
    .graph-toolbar {
      align-items: flex-start;
      flex-direction: column;
    }
    .graph-controls {
      flex-wrap: wrap;
    }
    .graph-viewport {
      height: 260px;
    }
    .workspace {
      grid-template-columns: 190px minmax(0, 1fr);
    }
    .overview {
      padding: 25px 18px;
    }
    .vault-title small {
      display: none;
    }
    .topbar {
      padding: 0 12px;
      gap: 12px;
    }
    .resource-rail {
      padding-inline: 7px;
    }
  }
  .blueprint-workspace
    :is(
      button,
      input,
      select,
      textarea,
      [role="button"],
      [role="option"]
    ):focus-visible {
    outline: 2px solid #e35a68;
    outline-offset: 2px;
  }

  /* Atlas owns the entire feature area; navigation overlays the canvas. */
  .blueprint-workspace {
    position: relative;
    overflow: hidden;
  }
  .topbar,
  .resource-rail,
  .overview-heading,
  .graph-toolbar,
  .graph-caption {
    display: none;
  }
  .workspace {
    position: absolute;
    inset: 0;
    display: block;
    overflow: hidden;
  }
  .overview {
    position: absolute;
    inset: 0;
    width: auto;
    max-width: none;
    height: 100%;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  .graph-panel {
    position: absolute;
    inset: 0;
    margin: 0;
    border: 0;
    border-radius: 0;
    background: #000;
  }
  .graph-viewport {
    position: absolute;
    inset: 0;
    width: 100%;
    height: auto;
    overflow: hidden;
    background-color: #000;
    background-image: radial-gradient(#242424 0.65px, transparent 0.65px);
    background-size: 20px 20px;
    cursor: grab;
    touch-action: none;
  }
  .graph-viewport svg {
    width: 100%;
    height: 100%;
  }
  .atlas-navigation {
    position: absolute;
    z-index: 25;
    top: 10px;
    left: 16px;
    right: 16px;
    display: flex;
    min-height: 36px;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    pointer-events: none;
  }
  .atlas-breadcrumbs,
  .atlas-navigation-actions {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    pointer-events: auto;
  }
  .atlas-breadcrumbs {
    padding: 4px 7px;
    border: 1px solid #292929;
    border-radius: 8px;
    background: rgb(13 13 13 / 92%);
    box-shadow: 0 5px 18px rgb(0 0 0 / 28%);
  }
  .atlas-history-button,
  .atlas-crumb,
  .atlas-action-button,
  .atlas-issue-indicator {
    min-height: 29px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: #c8c8c8;
    cursor: pointer;
  }
  .atlas-history-button {
    width: 30px;
    font-size: 16px;
  }
  .atlas-history-button:disabled,
  .atlas-action-button:disabled {
    opacity: 0.38;
    cursor: default;
  }
  .atlas-crumb {
    max-width: 220px;
    padding: 0 7px;
    overflow: hidden;
    color: #aaa;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }
  .atlas-crumb.current {
    color: #f0f0f0;
    font-weight: 600;
  }
  .atlas-page-route {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 29px;
    padding: 0 9px;
    border: 1px solid #292929;
    border-radius: 6px;
    background: #141414;
    color: #ededed;
    cursor: pointer;
    font-size: 12px;
  }
  .atlas-page-route:hover {
    border-color: #574044;
    background: #211719;
  }
  .atlas-page-route code {
    color: #929292;
    font: 11px var(--font-mono);
  }
  .crumb-separator {
    color: #555;
    font-size: 12px;
  }
  .atlas-history-button:hover,
  .atlas-crumb:hover,
  .atlas-action-button:hover,
  .atlas-issue-indicator:hover {
    border-color: #393939;
    background: #1a1a1a;
    color: #fff;
  }
  .atlas-navigation-actions {
    padding: 4px 6px;
    border: 1px solid #292929;
    border-radius: 8px;
    background: rgb(13 13 13 / 92%);
    box-shadow: 0 5px 18px rgb(0 0 0 / 28%);
  }
  .atlas-navigation-actions .revision {
    padding: 0 5px;
    font: 10px var(--font-mono);
  }
  .atlas-action-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 8px;
    font-size: 12px;
  }
  .command-trigger {
    border-color: #353535;
    background: #171717;
    color: #ddd;
    font: 11px var(--font-mono);
  }
  .atlas-issue-indicator {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    color: #8e8e8e;
    font: 11px var(--font-mono);
  }
  .atlas-issue-indicator.has-issues {
    color: #efbd79;
  }
  .issue-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #555;
  }
  .has-issues .issue-dot {
    background: #d3954f;
  }
  .atlas-tab-rail {
    position: absolute;
    z-index: 35;
    top: 61px;
    bottom: 12px;
    left: 0;
    width: 218px;
    display: flex;
    transform: translateX(calc(-100% + 14px));
    transition: transform 150ms ease-out;
    border: 1px solid #2a2a2a;
    border-left: 0;
    border-radius: 0 10px 10px 0;
    background: rgb(14 14 14 / 96%);
    box-shadow: 8px 10px 35px rgb(0 0 0 / 30%);
  }
  .atlas-tab-rail:hover,
  .atlas-tab-rail:focus-within,
  .atlas-tab-rail.open {
    transform: translateX(0);
  }
  .atlas-rail-toggle {
    position: absolute;
    top: 10px;
    right: -1px;
    width: 18px;
    height: 36px;
    border: 1px solid #353535;
    border-right: 0;
    border-radius: 7px 0 0 7px;
    background: #171717;
    color: #aaa;
    cursor: pointer;
  }
  .atlas-tab-list {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow: auto;
    padding: 10px 26px 10px 9px;
  }
  .atlas-tab-list [role="tab"] {
    width: 100%;
    min-height: 34px;
    flex: none;
    overflow: hidden;
    padding: 7px 9px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: #a5a5a5;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .atlas-tab-list [role="tab"].active {
    border-color: #4c292e;
    background: #211416;
    color: #f1dddd;
  }
  .atlas-open-tab {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .atlas-open-tab [role="tab"] {
    flex: 1;
    min-width: 0;
  }
  .atlas-tab-close {
    display: grid;
    place-items: center;
    flex: 0 0 26px;
    height: 26px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .atlas-tab-close:hover {
    background: var(--color-bg-subtle);
    color: var(--color-text-primary);
  }
  .atlas-scope-controls {
    display: flex;
    gap: 3px;
    pointer-events: auto;
    border-bottom: 1px solid #292323;
  }
  .graph-node .page-flow-card {
    fill: #151313;
    stroke: #433a3a;
    stroke-width: 1.25;
  }
  .graph-node.entry .page-flow-card,
  .graph-node.active .page-flow-card,
  .graph-node:focus-visible .page-flow-card {
    stroke: #ce6171;
    stroke-width: 1.8;
  }
  .graph-node .page-flow-icon-tile,
  .graph-node .page-flow-action {
    fill: #301a1e;
    stroke: none;
  }
  .page-flow-icon,
  .page-flow-action-icon {
    fill: none;
    stroke: #b8aaaa;
    stroke-width: 1.3;
  }
  .page-flow-action-icon {
    stroke: #e88b99;
  }
  .graph-node .page-flow-title {
    fill: #f6eded;
    font-size: 19px;
    font-weight: 650;
  }
  .graph-node .page-flow-route {
    fill: #c0b3b3;
    font-size: 13px;
  }
  .graph-node .page-flow-label {
    fill: #eee5e5;
    font-size: 14px;
  }
  .page-flow-divider {
    stroke: #382e2e;
  }
  .page-flow-wire {
    fill: none;
    stroke: #bcb1b1;
    stroke-width: 1.8;
  }
  .page-flow-wire.conditional {
    stroke-dasharray: 6 4;
  }
  .page-flow-port {
    fill: #91424f;
    stroke: #ffc3cc;
    stroke-width: 1.5;
  }
  .page-flow-warning {
    fill: #e2a55f;
  }
  .flow-empty {
    margin: 110px 48px;
    color: #c0b3b3;
  }
  .atlas-content-layer {
    position: absolute;
    inset: 0;
    transform-origin: 0 0;
    pointer-events: none;
  }
  .component-document {
    max-width: 1200px;
    padding: 26px 32px 100px;
  }
  .component-list-row {
    display: grid;
    grid-template-columns: minmax(130px, 1fr) repeat(4, auto);
    gap: 18px;
    align-items: center;
    width: 100%;
    padding: 14px 8px;
    border: 0;
    border-bottom: 1px solid #302c2c;
    color: var(--color-text-secondary);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .component-list-row strong,
  .component-list-row small {
    display: block;
    overflow-wrap: anywhere;
  }
  .component-list-row strong {
    color: var(--color-text-primary);
    font-size: 14px;
  }
  .component-list-row small {
    margin-top: 4px;
    font-size: 12px;
  }
  .component-list-row:hover,
  .component-list-row.selected {
    background: #211719;
  }
  .theme-selector {
    display: flex;
    gap: 12px;
    align-items: center;
  }
  @media (max-width: 800px) {
    .component-list-row {
      grid-template-columns: 1fr 1fr;
      gap: 8px;
    }
    .design-row {
      grid-template-columns: 1fr;
      gap: 4px;
    }
  }
  .asset-document {
    max-width: 1200px;
    padding: 26px 32px 100px;
  }
  .asset-category-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 14px;
  }
  .design-document {
    max-width: 1120px;
    padding: 26px 32px 100px;
  }
  .design-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .design-heading h1 {
    font-size: 24px;
  }
  .design-heading p {
    color: var(--color-text-secondary);
    font-size: 13px;
  }
  .design-section {
    margin-top: 34px;
  }
  .design-section h2 {
    font-size: 16px;
    margin: 0 0 14px;
  }
  .palette-list {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .palette-item {
    width: 132px;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    color: var(--color-text-primary);
    cursor: pointer;
  }
  .palette-swatch {
    display: block;
    height: 70px;
    border-radius: 7px;
    border: 1px solid #454040;
    margin-bottom: 8px;
  }
  .palette-item strong,
  .palette-item small {
    display: block;
    overflow-wrap: anywhere;
  }
  .palette-item small {
    color: var(--color-text-secondary);
    margin-top: 3px;
  }
  .design-row {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) minmax(100px, 1fr) minmax(
        100px,
        1fr
      );
    gap: 12px;
    width: 100%;
    padding: 12px 8px;
    border: 0;
    border-bottom: 1px solid #302c2c;
    background: transparent;
    color: var(--color-text-secondary);
    text-align: left;
    cursor: pointer;
  }
  .design-row strong {
    color: var(--color-text-primary);
  }
  .type-sample {
    color: var(--color-text-primary);
    font-size: 22px;
  }
  .radius-sample {
    display: block;
    width: 42px;
    height: 28px;
    background: #b95a69;
  }
  .dimension-sample {
    display: block;
    min-width: 2px;
    max-width: 120px;
    height: 12px;
    background: #b95a69;
    border-radius: 2px;
  }
  .design-row span {
    overflow-wrap: anywhere;
  }
  .design-row:hover,
  .design-row.selected {
    background: #211719;
  }
  .overview .atlas-navigation,
  .overview .atlas-tab-rail,
  .overview .resource-detail {
    display: none;
  }
  .overview {
    --board-header: 0px;
    --board-sidebar: 0px;
    --board-inspector: 0px;
  }
  .empty-page-sidebar {
    position: absolute;
    z-index: 20;
    top: 0;
    bottom: 0;
    width: 160px;
    background: var(--color-bg-surface);
    border-color: var(--color-border-subtle-raw);
    pointer-events: none;
  }
  .empty-page-sidebar-left {
    left: 0;
    border-right: 1px solid;
  }
  .empty-page-sidebar-right {
    right: 0;
    border-left: 1px solid;
  }
  @media (min-width: 800px) {
    .overview {
      --board-sidebar: 190px;
      --board-inspector: 250px;
    }
    .empty-page-sidebar-left {
      width: var(--board-sidebar);
    }
    .empty-page-sidebar-right {
      width: var(--board-inspector);
    }
  }
  @media (max-width: 799px) {
    .empty-page-sidebar {
      display: none;
    }
  }
  .connection-handle {
    cursor: crosshair;
  }
  .connection-preview {
    pointer-events: none;
    stroke-dasharray: 5 4;
  }
  .atlas-content-layer.document-layer {
    inset: 112px 0 0;
    overflow: auto;
    overscroll-behavior: contain;
    pointer-events: auto;
  }
  .document-layer .atlas-asset-grid,
  .document-layer .atlas-component-grid,
  .document-layer .atlas-design-board {
    position: static;
    width: 100%;
    padding: 24px 32px 90px;
    overflow: visible;
  }
  .atlas-content-layer :global(:is(button, input, select, a)) {
    pointer-events: auto;
  }
  .atlas-asset-grid {
    position: absolute;
    inset: 76px 48px 62px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(174px, 1fr));
    align-content: start;
    align-items: start;
    gap: 14px;
    padding: 18px 4px;
    overscroll-behavior: contain;
  }
  .atlas-component-grid,
  .atlas-design-board {
    position: absolute;
    inset: 78px 48px 62px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    align-content: start;
    align-items: start;
    gap: 14px;
    padding: 18px 4px;
    overscroll-behavior: contain;
  }
  .atlas-component-card,
  .atlas-theme-card,
  .atlas-token-card {
    min-width: 0;
    display: grid;
    align-content: start;
    gap: 9px;
    padding: 15px;
    border: 1px solid #2d2d2d;
    border-radius: 10px;
    background: #111;
    color: #eee;
    text-align: left;
    cursor: pointer;
    transition:
      border-color 120ms ease-out,
      background-color 120ms ease-out;
  }
  .atlas-component-card:hover,
  .atlas-component-card.selected,
  .atlas-theme-card:hover,
  .atlas-theme-card.selected,
  .atlas-token-card:hover,
  .atlas-token-card.selected {
    border-color: #674047;
    background: #171314;
  }
  .component-category {
    color: #c3858e;
    font: 9px var(--font-mono);
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .component-card-name {
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .component-mini-preview {
    min-height: 100px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    padding: 10px;
    border: 1px solid #303030;
    border-radius: 7px;
    background: #090909;
  }
  .component-mini-preview > span {
    min-width: 0;
    overflow: hidden;
    padding: 5px 7px;
    border: 1px solid #282828;
    border-radius: 5px;
    background: #151515;
    color: #c8c8c8;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 10px;
  }
  .component-mini-preview > .component-placeholder {
    align-self: center;
    border-color: transparent;
    background: transparent;
    color: #777;
  }
  .component-meta,
  .component-usage {
    color: #888;
    font-size: 10px;
  }
  .component-usage {
    color: #aaa;
  }
  .atlas-theme-card {
    min-height: 215px;
  }
  .theme-swatches {
    display: flex;
    align-items: center;
    gap: 5px;
    margin: 2px 0;
  }
  .theme-swatch {
    width: 22px;
    height: 22px;
    border: 1px solid #444;
    border-radius: 6px;
    background: #b42335;
  }
  .theme-swatch-1 {
    background: #151515;
  }
  .theme-swatch-2 {
    background: #e7e2dc;
  }
  .theme-swatch-3 {
    background: #d5a45b;
  }
  .theme-swatch-4 {
    background: #5d7580;
  }
  .theme-mappings {
    display: grid;
    gap: 4px;
  }
  .theme-mappings span {
    min-width: 0;
    display: flex;
    justify-content: space-between;
    gap: 8px;
    color: #888;
    font-size: 9px;
  }
  .theme-component-preview {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: auto;
    padding-top: 6px;
    color: #ddd;
    font-size: 12px;
  }
  .theme-button-preview {
    display: inline-flex;
    align-items: center;
    min-height: 24px;
    padding: 0 9px;
    border: 1px solid #555;
    border-radius: 5px;
    background: #303030;
    color: #eee;
    font-size: 10px;
  }
  .composition-states {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 12px;
  }
  .composition-states span {
    padding: 4px 7px;
    border: 1px solid #343434;
    border-radius: 999px;
    color: #b6b6b6;
    font-size: 10px;
  }
  .atlas-token-card {
    min-height: 138px;
    grid-template-columns: 52px minmax(0, 1fr);
    align-items: center;
    gap: 3px 11px;
  }
  .design-token-swatch,
  .design-token-measure {
    grid-row: span 2;
    width: 48px;
    height: 48px;
    display: grid;
    place-items: center;
    border: 1px solid #383838;
    border-radius: 9px;
  }
  .design-token-measure {
    width: auto;
    min-width: 48px;
    max-width: 110px;
    height: 36px;
    padding: 0 6px;
    border: 0;
    border-bottom: 2px solid #a7606a;
    border-radius: 0;
    color: #e3c2c6;
    text-align: center;
    font: 10px var(--font-mono);
  }
  .composition-canvas {
    position: absolute;
    inset: 78px 0 0;
    padding: 48px 24px 64px;
  }
  .composition-canvas-heading,
  .composition-schematic {
    width: min(760px, 100%);
    margin: 0 auto;
  }
  .composition-canvas-heading {
    margin-bottom: 24px;
  }
  .composition-route {
    color: #cf8a94;
    font: 12px var(--font-mono);
  }
  .composition-canvas-heading h1 {
    margin: 8px 0 4px;
    font-size: clamp(26px, 4vw, 40px);
    letter-spacing: -0.04em;
  }
  .composition-canvas-heading p {
    max-width: 600px;
    color: #999;
    font-size: 13px;
  }
  .composition-schematic {
    display: grid;
    gap: 8px;
    padding: 18px;
    border: 1px solid #292929;
    border-radius: 12px;
    background: #0d0d0d;
  }
  .schematic-element {
    flex-wrap: wrap;
    min-height: 46px;
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 9px 14px;
    border: 1px solid #2f2f2f;
    border-radius: 8px;
    background: #141414;
  }
  .schematic-element .primitive-text {
    flex: 1 1 130px;
  }
  .schematic-element .composition-controls {
    margin-left: auto;
  }
  .composition-insert {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .composition-placeholder,
  .atlas-empty-scope {
    color: #8b8b8b;
  }
  .composition-add {
    min-height: 44px;
    border: 1px dashed #474747;
    border-radius: 8px;
    background: transparent;
    color: #bbb;
    cursor: pointer;
  }
  .composition-add:hover {
    border-color: #87434d;
    color: #f0c4ca;
  }
  .token-node-swatch {
    stroke: #aaa;
    stroke-opacity: 0.2;
    stroke-width: 1;
  }
  .welcome-empty {
    display: none;
  }
  .resource-source-details {
    margin-top: 16px;
    border-top: 1px solid #292929;
    color: #aaa;
  }
  .resource-source-details summary {
    padding: 12px 0;
    cursor: pointer;
    font-size: 12px;
  }
  .resource-source-details pre {
    max-height: 360px;
    overflow: auto;
  }
  .context-menu-dismiss {
    position: fixed;
    z-index: 51;
    inset: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .atlas-context-menu {
    position: fixed;
    z-index: 52;
    width: 212px;
    display: grid;
    gap: 3px;
    padding: 6px;
    border: 1px solid #383838;
    border-radius: 9px;
    background: #151515;
    box-shadow: 0 12px 36px rgb(0 0 0 / 55%);
  }
  .atlas-context-menu button {
    min-height: 36px;
    padding: 0 10px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: #ddd;
    text-align: left;
    cursor: pointer;
  }
  .atlas-context-menu button:hover,
  .atlas-context-menu button:focus-visible {
    outline: none;
    background: #292929;
    color: #fff;
  }
  .quick-create-backdrop {
    position: fixed;
    z-index: 60;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 18px;
    background: rgb(0 0 0 / 58%);
  }
  .quick-create-dialog {
    width: min(440px, 100%);
    display: grid;
    gap: 15px;
    padding: 22px;
    border: 1px solid #3a3a3a;
    border-radius: 12px;
    background: #111;
    box-shadow: 0 24px 80px rgb(0 0 0 / 60%);
  }
  .quick-create-heading {
    display: flex;
    align-items: start;
    justify-content: space-between;
  }
  .quick-create-heading .eyebrow {
    margin-bottom: 5px;
  }
  .quick-create-heading h2 {
    font-size: 19px;
  }
  .quick-create-dialog label {
    display: grid;
    gap: 6px;
    color: #aaa;
    font-size: 11px;
  }
  .quick-create-dialog input,
  .quick-create-dialog select {
    width: 100%;
    height: 38px;
    padding: 0 10px;
    border: 1px solid #383838;
    border-radius: 6px;
    background: #171717;
    color: #eee;
    font: inherit;
    font-size: 13px;
  }
  .quick-create-path {
    color: #777;
    font: 11px var(--font-mono);
  }
  .quick-create-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .atlas-empty-scope {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    text-align: center;
  }
  .atlas-empty-scope span {
    display: block;
    margin-bottom: 8px;
    color: #eee;
    font-size: 18px;
    text-transform: capitalize;
  }
  .atlas-canvas-tools {
    position: absolute;
    z-index: 25;
    right: 18px;
    bottom: 17px;
    display: flex;
    min-height: 38px;
    align-items: center;
    gap: 5px;
    padding: 4px 6px;
    border: 1px solid #303030;
    border-radius: 9px;
    background: rgb(15 15 15 / 94%);
    box-shadow: 0 8px 25px rgb(0 0 0 / 34%);
  }
  .atlas-canvas-tools button {
    min-width: 30px;
    height: 29px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: #ccc;
    cursor: pointer;
  }
  .atlas-canvas-tools button:hover {
    border-color: #393939;
    background: #202020;
    color: #fff;
  }
  .atlas-canvas-tools button:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .atlas-canvas-tools span {
    min-width: 40px;
    color: #aaa;
    text-align: center;
    font: 10px var(--font-mono);
  }
  .tools-divider {
    width: 1px;
    height: 20px;
    min-width: 1px !important;
    background: #3a3a3a;
  }
  .resource-detail {
    position: absolute;
    z-index: 30;
    top: 58px;
    right: 16px;
    bottom: 16px;
    width: min(440px, calc(100% - 32px));
    overflow: auto;
    overscroll-behavior: contain;
    border-color: #363636;
    border-radius: 12px;
    background: rgb(15 15 15 / 98%);
    padding: 18px;
    box-shadow: 0 16px 45px rgb(0 0 0 / 50%);
  }
  .inspector-close,
  .diagnostics-close {
    width: 30px;
    height: 30px;
    flex: none;
    border: 1px solid #373737;
    border-radius: 6px;
    background: #171717;
    color: #ccc;
    font-size: 18px;
    cursor: pointer;
  }
  .diagnostics {
    position: absolute;
    z-index: 40;
    top: 60px;
    right: 16px;
    width: min(500px, calc(100% - 32px));
    max-height: min(65vh, 560px);
    overflow: auto;
    overscroll-behavior: contain;
    padding: 18px;
    border: 1px solid #393939;
    border-radius: 11px;
    background: #111;
    box-shadow: 0 16px 45px rgb(0 0 0 / 55%);
  }
  .diagnostics-close {
    position: absolute;
    top: 10px;
    right: 10px;
  }
  .conflict-banner {
    position: absolute;
    z-index: 38;
    top: 57px;
    left: 50%;
    width: min(760px, calc(100% - 32px));
    transform: translateX(-50%);
  }
  .conflict-review,
  .staged-review {
    position: absolute;
    z-index: 55;
    inset: 56px 16px 16px;
    max-height: none;
    overflow: auto;
    background: #101010;
    box-shadow: 0 20px 60px rgb(0 0 0 / 70%);
  }
  .error-banner {
    position: absolute;
    z-index: 60;
    top: 12px;
    left: 50%;
    width: min(640px, calc(100% - 32px));
    transform: translateX(-50%);
  }
  .overview {
    --board-sidebar: 0px;
    --board-inspector: 0px;
    --board-header: 52px;
    --board-surface: var(--color-bg-surface);
    --board-edge: #302b2b;
    --board-selection: #392426;
    color: var(--color-text-primary);
  }
  .overview .atlas-navigation {
    inset: 0 0 auto;
    height: var(--board-header);
    padding: 0 16px;
    border-bottom: 1px solid var(--board-edge);
    background: var(--board-surface);
    pointer-events: auto;
  }
  .atlas-navigation .atlas-breadcrumbs {
    padding: 0;
    border: 0;
    background: transparent;
  }
  .atlas-board-heading,
  .atlas-scope-controls {
    position: absolute;
    left: calc(var(--board-sidebar) + 22px);
  }
  .atlas-board-heading {
    top: calc(var(--board-header) + 15px);
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--color-text-primary);
    font-size: 21px;
    font-weight: var(--weight-semibold);
    pointer-events: none;
  }
  .atlas-scope-controls {
    top: calc(var(--board-header) + 51px);
    display: flex;
    gap: 3px;
    max-width: calc(
      100% - var(--board-sidebar) - var(--board-inspector) - 36px
    );
    overflow-x: auto;
    padding: 4px;
    border: 1px solid var(--board-edge);
    border-radius: 10px;
    background: var(--board-surface);
    scrollbar-width: thin;
  }
  .saved-view-item:hover {
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }
  .atlas-tab-list [role="tab"].active,
  .saved-view-item.current {
    background: var(--board-selection);
    color: var(--color-text-primary);
  }
  .command-trigger {
    gap: 9px;
    padding-inline: 10px;
    border-radius: 999px;
    background: var(--color-bg-elevated);
  }
  .command-trigger kbd {
    padding: 2px 5px;
    border-radius: 4px;
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
    font: 11px var(--font-mono);
  }
  .overview .graph-panel {
    inset: var(--board-header) var(--board-inspector) 0 var(--board-sidebar);
  }
  .graph-viewport {
    background-image: radial-gradient(#292425 0.7px, transparent 0.7px);
    background-size: 17px 17px;
  }
  .atlas-tab-rail {
    top: var(--board-header);
    bottom: 0;
    flex-direction: column;
    overflow-y: auto;
    border-color: var(--board-edge);
    background: var(--board-surface);
    box-shadow: none;
  }
  .atlas-project-label,
  .inspector-title {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 10px;
  }
  .atlas-project-label {
    padding: 15px 18px 8px 14px;
  }
  .atlas-project-label strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
  }
  .atlas-project-icon {
    display: grid;
    flex: 0 0 32px;
    height: 32px;
    place-items: center;
    border-radius: 8px;
    background: var(--board-selection);
    color: #e58f99;
  }
  .atlas-tab-list {
    flex: 0 0 auto;
    max-height: 44%;
    padding: 10px 14px;
  }
  .atlas-tab-list [role="tab"],
  .saved-view-item {
    display: flex;
    align-items: center;
    gap: 9px;
    padding-left: 10px;
  }
  .atlas-saved-views {
    margin: 0 14px;
    padding-top: 14px;
    border-top: 1px solid var(--board-edge);
    font-size: 13px;
  }
  .atlas-saved-views summary {
    display: flex;
    justify-content: space-between;
    padding: 5px 7px 9px;
    cursor: pointer;
    font-weight: var(--weight-semibold);
  }
  .atlas-saved-views form {
    display: grid;
    gap: 5px;
    padding: 4px 0 9px;
  }
  .atlas-saved-views input {
    min-width: 0;
    padding: 6px 8px;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
  }
  .saved-view-item {
    width: 100%;
    min-height: 33px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--color-text-secondary);
    text-align: left;
    cursor: pointer;
  }
  .resource-detail {
    top: var(--board-header);
    right: 0;
    bottom: 0;
    width: min(340px, calc(100% - 24px));
    border-color: var(--board-edge);
    border-radius: 12px 0 0 0;
    background: var(--board-surface);
    box-shadow: none;
  }
  .inspector-title h2 {
    overflow-wrap: anywhere;
    font-size: 19px;
  }
  .inspector-kind {
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
    font-size: 11px;
    text-transform: capitalize;
  }
  .resource-detail .source-path {
    padding-bottom: 13px;
    border-bottom: 1px solid var(--board-edge);
    color: var(--color-text-secondary);
  }
  .resource-detail .page-meta-form {
    grid-template-columns: minmax(0, 1fr);
    padding: 12px 0;
    border: 0;
    border-bottom: 1px solid var(--board-edge);
    border-radius: 0;
    background: transparent;
  }
  .resource-detail .page-meta-form > label {
    grid-column: auto;
  }
  .inspector-links {
    padding: 12px 0;
    border-bottom: 1px solid var(--board-edge);
  }
  .inspector-links summary {
    margin-bottom: 6px;
    color: var(--color-text-primary);
    font-size: 13px;
    cursor: pointer;
  }
  .inspector-links summary span {
    margin-inline-start: 7px;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--color-bg-subtle);
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .inspector-links .reference-pill {
    border-radius: 999px;
    background: var(--color-bg-elevated);
  }
  .overview .atlas-canvas-tools,
  .overview .atlas-edit-tools {
    position: absolute;
    z-index: 25;
    bottom: 17px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px;
    border: 1px solid var(--board-edge);
    border-radius: 9px;
    background: var(--board-surface);
    box-shadow: none;
  }
  .overview .atlas-canvas-tools {
    right: calc(var(--board-inspector) + 18px);
    left: auto;
    transform: none;
  }
  .overview .atlas-edit-tools {
    left: calc((100% + var(--board-sidebar) - var(--board-inspector)) / 2);
    transform: translateX(-50%);
  }
  .atlas-edit-tools button {
    position: relative;
    display: grid;
    width: 34px;
    height: 32px;
    place-items: center;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .atlas-edit-tools .canvas-tool-tooltip {
    position: absolute;
    z-index: 40;
    left: 50%;
    bottom: calc(100% + 9px);
    display: flex;
    align-items: center;
    gap: 10px;
    width: max-content;
    padding: 6px 9px;
    border: 1px solid #383838;
    border-radius: 6px;
    background: #171717;
    color: #f2f2f2;
    box-shadow: 0 6px 18px rgb(0 0 0 / 35%);
    font-size: 11px;
    opacity: 0;
    pointer-events: none;
    transform: translate(-50%, 3px);
    transition:
      opacity 100ms ease-out,
      transform 100ms ease-out;
  }
  .atlas-edit-tools button:hover .canvas-tool-tooltip,
  .atlas-edit-tools button:focus-visible .canvas-tool-tooltip {
    opacity: 1;
    transform: translate(-50%, 0);
  }
  .atlas-edit-tools .canvas-tool-tooltip kbd {
    color: #a2a2a2;
    font: 10px var(--font-mono);
    white-space: nowrap;
  }
  .atlas-edit-tools button:nth-last-child(-n + 2) {
    width: 32px;
    padding: 0;
  }
  .atlas-canvas-tools button {
    min-width: 32px;
    padding: 0 7px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .atlas-canvas-tools button:hover:not(:disabled),
  .atlas-canvas-tools button[aria-pressed="true"] {
    background: var(--board-selection);
    color: var(--color-text-primary);
  }
  .contextual-selection-toolbar,
  .multiselection-toolbar,
  .minimap-panel {
    position: absolute;
    z-index: 28;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px;
    border: 1px solid var(--board-edge);
    border-radius: 9px;
    background: rgb(15 15 15 / 96%);
    box-shadow: 0 8px 24px rgb(0 0 0 / 35%);
  }
  .contextual-selection-toolbar strong,
  .multiselection-toolbar strong {
    padding: 0 6px;
    font-size: 11px;
  }
  .contextual-selection-toolbar > span {
    color: var(--color-text-secondary);
    font: 10px var(--font-mono);
  }
  .contextual-selection-toolbar button,
  .multiselection-toolbar button {
    min-height: 28px;
    padding: 0 8px;
    border: 1px solid #343434;
    border-radius: 6px;
    background: #191919;
    color: var(--color-text-primary);
    cursor: pointer;
    white-space: nowrap;
    font-size: 11px;
  }
  .contextual-selection-toolbar button:hover,
  .multiselection-toolbar button:hover:not(:disabled) {
    border-color: #69454b;
    background: #25191b;
  }
  .bulk-page-access {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--color-text-secondary);
    font-size: 10px;
  }
  .bulk-page-access select {
    min-height: 28px;
    border: 1px solid #343434;
    border-radius: 6px;
    background: #191919;
    color: var(--color-text-primary);
    font: inherit;
  }
  .multiselection-toolbar {
    top: calc(var(--board-header) + 12px);
    left: 50%;
    transform: translateX(-50%);
  }
  .minimap-panel {
    right: 18px;
    bottom: 64px;
    width: 196px;
    display: block;
    padding: 8px;
  }
  .minimap-heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    color: var(--color-text-secondary);
    font-size: 10px;
  }
  .minimap-heading button {
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  .minimap-panel svg {
    display: block;
    width: 100%;
    height: 112px;
    margin-top: 5px;
    border-radius: 5px;
    background: #080808;
    cursor: crosshair;
  }
  .minimap-page {
    fill: #444;
    stroke: #686868;
    stroke-width: 0.8;
  }
  .minimap-page.selected {
    fill: #773843;
    stroke: #e04455;
  }
  .minimap-viewport {
    fill: rgb(224 68 85 / 8%);
    stroke: #e04455;
    stroke-width: 1.4;
  }
  .graph-viewport.pan-active {
    cursor: grabbing;
  }
  .graph-viewport.connect-active {
    cursor: crosshair;
  }
  .atlas-edit-tools button:hover:not(:disabled),
  .atlas-edit-tools button[aria-pressed="true"] {
    background: var(--board-selection);
    color: var(--color-text-primary);
  }
  .atlas-edit-tools button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .graph-node .page-flow-card {
    fill: #131112;
    stroke: #413839;
  }
  .graph-node.active .page-flow-card {
    fill: #241719;
    stroke: #ee7784;
  }
  .page-flow-wire {
    stroke: #d2c9ca;
  }
  @media (max-width: 800px) {
    .command-trigger .command-label {
      display: none;
    }
    .atlas-navigation {
      left: 8px;
      right: 8px;
      gap: 6px;
    }
    .atlas-navigation-actions {
      gap: 2px;
    }
    .atlas-navigation-actions .revision,
    .atlas-action-button:not(.command-trigger) {
      display: none;
    }
    .composition-canvas {
      padding-inline: 16px;
    }
  }
</style>
