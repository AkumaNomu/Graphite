<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import {
    designGroup,
    groupDesignTokens,
    resolveDesignToken,
  } from "../../lib/atlas-vault/designSystemCore.ts";
  import "../../styles/atlas-utilities.css";
  import {
    dependencyWire,
    wirePath,
  } from "../../lib/atlas-vault/boardWireCore.ts";
  import { PAGE_FLOW_WIDTH } from "../../lib/atlas-vault/pageFlowCore.ts";
  import {
    BOARD_ELEMENT_KINDS,
    compositionTreeKeyAction,
    type VisibleCompositionRow,
  } from "../../lib/atlas-vault/compositionCore.ts";
  import Icon from "../../components/Icon.svelte";
  import AtlasAssetCard from "./components/AtlasAssetCard.svelte";
  import PageRouteStatesInspector from "./components/PageRouteStatesInspector.svelte";
  import FlowInspector from "./components/FlowInspector.svelte";
  import FlowCanvasOverlay from "./components/FlowCanvasOverlay.svelte";
  import SkillsView from "./components/SkillsView.svelte";
  import {
    componentVariantUseSites,
    dataUseSites,
    resourceDataDependencies,
  } from "../../lib/atlas-vault/behaviorCore.ts";
  import { blueprintInteractionAction } from "../../lib/atlas-vault/interactionCore.ts";
  import type { BlueprintMergeChoice } from "../../lib/atlas-vault/conflictMergeCore.ts";
  import {
    atlasNodeDescription,
    safeCssColor,
    tokenSwatchValue,
  } from "../../lib/atlas-vault/atlasPresentationCore.ts";
  import {
    derivePageNavigation,
    diagnosticSeverity,
  } from "../../lib/atlas-vault/pageSpecCore.ts";
  import { ZOOM_PRESETS } from "../../lib/atlas-vault/boardViewportCore.ts";
  import { createBlueprintWorkspaceController } from "./blueprintWorkspace.svelte.ts";

  interface Props { active?: boolean }
  let { active = true }: Props = $props();
  const controller = createBlueprintWorkspaceController(() => active);
  const componentDragType = "application/x-graphite-component";
  let componentDropTarget = $state("");
  let statesJsonHighlight = $state<HTMLPreElement | null>(null);
  let compositionJsonHighlight = $state<HTMLPreElement | null>(null);
  let interactionsJsonHighlight = $state<HTMLPreElement | null>(null);
  let componentDragInProgress = $state(false);
  let flowOverlayDismissedFor = $state("");
  let graphSelectionBox = $state<{
    readonly x: number;
    readonly y: number;
    readonly width: number;
    readonly height: number;
  } | null>(null);
  let graphSelectionDrag: {
    readonly pointerId: number;
    readonly startX: number;
    readonly startY: number;
    readonly currentX: number;
    readonly currentY: number;
  } | null = null;
  let componentInspectorTab = $state<
    "overview" | "relations" | "instructions" | "advanced"
  >("overview");
  let componentReturnContext = $state<{
    readonly pageIdentity: string;
    readonly pageName: string;
    readonly scrollTop: number;
    readonly tab: "overview" | "relations" | "advanced" | "instructions";
  } | null>(null);
  let bulkPageAccess = $state("public");
  let contextMenu = $state<{
    readonly x: number;
    readonly y: number;
    readonly identity: string | null;
    readonly boardPoint: { readonly x: number; readonly y: number };
  } | null>(null);
  let boardRowMenu = $state<{
    identity: string;
    rowId: string;
    label: string;
    kind: string;
    templateOwner?: string;
    x: number;
    y: number;
  } | null>(null);
  let selectedBoardRows = $state<{
    identity: string;
    ids: string[];
    templateOwner?: string;
  } | null>(null);

  function componentDropKey(pageIdentity: string, parentId?: string): string {
    return parentId ? `${pageIdentity}::${parentId}` : pageIdentity;
  }

  function promptItems(): string[] {
    return controller.promptsDraft.split("\n");
  }

  function isSvgAsset(asset: (typeof assetResources)[number]): boolean {
    return (
      String(asset.value.path ?? "")
        .toLowerCase()
        .endsWith(".svg") ||
      String(asset.value.type ?? "")
        .toLowerCase()
        .includes("svg")
    );
  }

  function isImageAsset(asset: (typeof assetResources)[number]): boolean {
    const path = String(asset.value.path ?? "").toLowerCase();
    return (
      /\.(png|jpe?g|webp|gif|svg)$/.test(path) ||
      String(asset.value.type ?? "")
        .toLowerCase()
        .startsWith("image/")
    );
  }

  function updatePrompt(index: number, value: string): void {
    const items = promptItems();
    items[index] = value;
    controller.promptsDraft = items.join("\n");
  }

  let promptSaveTimer: ReturnType<typeof setTimeout> | undefined;
  function schedulePromptSave(): void {
    if (promptSaveTimer) clearTimeout(promptSaveTimer);
    promptSaveTimer = setTimeout(() => {
      promptSaveTimer = undefined;
      void controller.savePrompts();
    }, 600);
  }
  function flushPromptSave(): void {
    if (promptSaveTimer) clearTimeout(promptSaveTimer);
    promptSaveTimer = undefined;
    void controller.savePrompts();
  }
  onDestroy(() => {
    if (promptSaveTimer) clearTimeout(promptSaveTimer);
  });

  function addPrompt(): void {
    controller.promptsDraft = `${controller.promptsDraft}\n`;
    flushPromptSave();
  }

  function removePrompt(index: number): void {
    const items = promptItems();
    items.splice(index, 1);
    controller.promptsDraft = items.join("\n");
    flushPromptSave();
  }

  function jsonParseError(value: string): string {
    try {
      JSON.parse(value);
      return "";
    } catch (error) {
      return error instanceof Error ? error.message : "Invalid JSON";
    }
  }

  function highlightJson(value: string): string {
    const escaped = value
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;");
    return escaped.replace(
      /("(?:\\.|[^"\\])*"\s*:|"(?:\\.|[^"\\])*"|-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\b(?:true|false|null)\b|[{}[\],:])/g,
      (token) => {
        const kind = token.startsWith('"')
          ? /"\s*:$/.test(token)
            ? "json-key"
            : "json-string"
          : /^(?:true|false|null)$/.test(token)
            ? "json-literal"
            : /^-?\d/.test(token)
              ? "json-number"
              : "json-punctuation";
        return `<span class="${kind}">${token}</span>`;
      },
    );
  }

  function syncJsonScroll(event: Event, highlight: HTMLElement | null): void {
    if (highlight)
      highlight.scrollTop = (
        event.currentTarget as HTMLTextAreaElement
      ).scrollTop;
  }

  function formatPageJsonDraft(
    field: "pageStatesDraft" | "compositionDraft" | "interactionsDraft",
  ): void {
    try {
      controller[field] = JSON.stringify(
        JSON.parse(controller[field]),
        null,
        2,
      );
    } catch {
      // Leave invalid input untouched so the inline error remains actionable.
    }
  }

  async function savePageAdvancedChanges(): Promise<void> {
    if (
      jsonParseError(controller.pageStatesDraft) ||
      jsonParseError(controller.compositionDraft) ||
      jsonParseError(controller.interactionsDraft)
    )
      return;
    await controller.savePageStates();
    await savePageCompositionDraft();
    await savePageInteractions();
  }

  function handleComponentDragOver(
    event: DragEvent,
    pageIdentity: string,
    parentId?: string,
  ): void {
    if (
      !componentDragInProgress &&
      !Array.from(event.dataTransfer?.types ?? []).some(
        (type) => type.toLowerCase() === componentDragType,
      )
    )
      return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    componentDropTarget = componentDropKey(pageIdentity, parentId);
  }

  function handleComponentDragLeave(
    event: DragEvent,
    pageIdentity: string,
    parentId?: string,
  ): void {
    const target = event.relatedTarget;
    if (
      target instanceof Node &&
      (event.currentTarget as Element).contains(target)
    )
      return;
    if (componentDropTarget === componentDropKey(pageIdentity, parentId))
      componentDropTarget = "";
  }

  function handleComponentDrop(
    event: DragEvent,
    pageIdentity: string,
    parentId?: string,
  ): void {
    const componentIdentity =
      event.dataTransfer?.getData(componentDragType) ??
      event.dataTransfer?.getData("text/plain") ??
      "";
    if (!componentIdentity || componentIdentity === pageIdentity) return;
    event.preventDefault();
    event.stopPropagation();
    componentDropTarget = "";
    controller.addComponentToPage(pageIdentity, componentIdentity, parentId);
  }

  function handleBoardComponentDragOver(event: DragEvent): void {
    if (
      !componentDragInProgress &&
      !Array.from(event.dataTransfer?.types ?? []).some(
        (type) => type.toLowerCase() === componentDragType,
      )
    )
      return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    const target = document
      .elementsFromPoint(event.clientX, event.clientY)
      .map((element) =>
        element.closest<SVGGElement>("[data-resource-identity]"),
      )
      .find(
        (element) =>
          element?.dataset.resourceIdentity?.startsWith("page:") ||
          element?.dataset.resourceIdentity?.startsWith("component:"),
      );
    if (target?.dataset.resourceIdentity)
      componentDropTarget = target.dataset.resourceIdentity;
  }

  function handleBoardComponentDrop(event: DragEvent): void {
    const componentIdentity =
      event.dataTransfer?.getData(componentDragType) ??
      event.dataTransfer?.getData("text/plain") ??
      "";
    if (!componentIdentity.startsWith("component:")) return;
    const target = document
      .elementsFromPoint(event.clientX, event.clientY)
      .map((element) =>
        element.closest<SVGGElement>("[data-resource-identity]"),
      )
      .find(
        (element) =>
          element?.dataset.resourceIdentity?.startsWith("page:") ||
          element?.dataset.resourceIdentity?.startsWith("component:"),
      );
    const targetIdentity = target?.dataset.resourceIdentity;
    if (!targetIdentity || targetIdentity === componentIdentity) return;
    event.preventDefault();
    event.stopPropagation();
    componentDropTarget = "";
    controller.addComponentToPage(targetIdentity, componentIdentity);
  }

  function startComponentDrag(event: DragEvent, identity: string): void {
    componentDragInProgress = true;
    controller.tabsRailOpen = true;
    if (!event.dataTransfer) return;
    event.dataTransfer.effectAllowed = "copy";
    event.dataTransfer.setData(componentDragType, identity);
    event.dataTransfer.setData("text/plain", identity);
  }

  function endComponentDrag(): void {
    componentDragInProgress = false;
    componentDropTarget = "";
    controller.tabsRailOpen = false;
  }

  function disableBrowserSuggestions(event: FocusEvent): void {
    const field = event.target;
    if (!(
      field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement
    ))
      return;
    field.setAttribute(
      "autocomplete",
      field instanceof HTMLInputElement && field.type === "password"
        ? "new-password"
        : "off",
    );
    field.setAttribute("autocorrect", "off");
    field.setAttribute("autocapitalize", "off");
    field.setAttribute("data-ms-editor", "false");
    field.setAttribute("data-form-type", "other");
    field.spellcheck = false;
  }

  function canvasPoint(event: MouseEvent): { x: number; y: number } | null {
    const viewport = controller.graphViewportElement;
    if (!viewport) return null;
    const bounds = viewport.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return null;
    const x =
      ((event.clientX - bounds.left) / bounds.width) * graphViewportSize.width;
    const y =
      ((event.clientY - bounds.top) / bounds.height) * graphViewportSize.height;
    return { x: (x - graphPanX) / graphZoom, y: (y - graphPanY) / graphZoom };
  }

  function beginGraphSelection(event: PointerEvent): void {
    if (canvasTool !== "select" || event.button !== 0) return;
    const target = event.target;
    if (
      target instanceof Element &&
      target.closest(
        "button, input, select, a, .graph-node, .visual-group-header, .visual-group-resize, .atlas-collection-card, .schematic-element",
      )
    )
      return;
    const point = canvasPoint(event);
    if (!point) return;
    event.preventDefault();
    controller.groupSelection = [];
    controller.selectedIdentity = "";
    controller.inspectorOpen = false;
    graphSelectionDrag = {
      pointerId: event.pointerId,
      startX: point.x,
      startY: point.y,
      currentX: point.x,
      currentY: point.y,
    };
    controller.graphViewportElement?.setPointerCapture(event.pointerId);
  }

  function moveGraphSelection(event: PointerEvent): void {
    if (graphSelectionDrag?.pointerId !== event.pointerId) return;
    const point = canvasPoint(event);
    if (!point) return;
    graphSelectionDrag = {
      ...graphSelectionDrag,
      currentX: point.x,
      currentY: point.y,
    };
    const { startX, startY, currentX, currentY } = graphSelectionDrag;
    graphSelectionBox = {
      x: Math.min(startX, currentX),
      y: Math.min(startY, currentY),
      width: Math.abs(currentX - startX),
      height: Math.abs(currentY - startY),
    };
    const left = Math.min(startX, currentX);
    const right = Math.max(startX, currentX);
    const top = Math.min(startY, currentY);
    const bottom = Math.max(startY, currentY);
    const identities = [
      ...(pageFlow?.nodes ?? [])
        .filter(
          (node) =>
            node.x <= right &&
            node.x + PAGE_FLOW_WIDTH >= left &&
            node.y <= bottom &&
            node.y + node.height >= top,
        )
        .map((node) => node.page.identity),
      ...supplementaryCards
        .filter(
          (card) =>
            card.x <= right &&
            card.x + card.width >= left &&
            card.y <= bottom &&
            card.y + card.height >= top,
        )
        .map((card) => card.resource.identity),
    ];
    controller.groupSelection = identities;
    controller.selectedIdentity = identities[0] ?? "";
    controller.inspectorOpen = identities.length === 1;
  }

  function endGraphSelection(event: PointerEvent): void {
    if (graphSelectionDrag?.pointerId !== event.pointerId) return;
    const drag = graphSelectionDrag;
    graphSelectionDrag = null;
    graphSelectionBox = null;
    if (event.type === "pointercancel") return;
    if (
      Math.hypot(drag.currentX - drag.startX, drag.currentY - drag.startY) < 4
    )
      return;
    const left = Math.min(drag.startX, drag.currentX);
    const right = Math.max(drag.startX, drag.currentX);
    const top = Math.min(drag.startY, drag.currentY);
    const bottom = Math.max(drag.startY, drag.currentY);
    const identities = [
      ...(pageFlow?.nodes ?? [])
        .filter(
          (node) =>
            node.x <= right &&
            node.x + PAGE_FLOW_WIDTH >= left &&
            node.y <= bottom &&
            node.y + node.height >= top,
        )
        .map((node) => node.page.identity),
      ...supplementaryCards
        .filter(
          (card) =>
            card.x <= right &&
            card.x + card.width >= left &&
            card.y <= bottom &&
            card.y + card.height >= top,
        )
        .map((card) => card.resource.identity),
    ];
    controller.groupSelection = identities;
    controller.selectedIdentity = identities[0] ?? "";
    controller.inspectorOpen = identities.length === 1;
  }

  function handleCanvasPointerDown(event: PointerEvent): void {
    beginGraphPan(event);
    beginGraphSelection(event);
  }

  function handleCanvasPointerMove(event: PointerEvent): void {
    moveGraphPan(event);
    moveGraphSelection(event);
  }

  function handleCanvasPointerUp(event: PointerEvent): void {
    endGraphSelection(event);
    controller.endGraphPan();
  }

  function selectBoardRow(
    identity: string,
    rowId: string,
    additive: boolean,
    templateOwner?: string,
  ): void {
    const previous =
      selectedBoardRows?.identity === identity &&
      selectedBoardRows.templateOwner === templateOwner
        ? selectedBoardRows.ids
        : [];
    const ids = additive
      ? previous.includes(rowId)
        ? previous.filter((id) => id !== rowId)
        : [...previous, rowId]
      : [rowId];
    selectedBoardRows = ids.length
      ? {
          identity,
          ids,
          ...(templateOwner ? { templateOwner } : {}),
        }
      : null;
  }

  function showBoardRowMenu(
    anchor: Element,
    identity: string,
    rowId: string,
    label: string,
    kind: string,
    templateOwner?: string,
  ): void {
    const bounds = anchor.getBoundingClientRect();
    boardRowMenu = {
      identity,
      rowId,
      label,
      kind,
      ...(templateOwner ? { templateOwner } : {}),
      x: bounds.left,
      y: bounds.bottom,
    };
    requestAnimationFrame(() =>
      document.getElementById("board-row-menu-first")?.focus(),
    );
  }

  function handleBoardRowKey(
    event: KeyboardEvent,
    identity: string,
    row: VisibleCompositionRow & {
      readonly label: string;
      readonly kind: string;
      readonly templateOwner?: string;
      readonly instanceOwner?: string;
    },
    rows: readonly VisibleCompositionRow[],
  ): void {
    if (event.target !== event.currentTarget) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "c") {
      event.preventDefault();
      void controller.copyBoardCompositionRow(identity, row.id);
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "x") {
      event.preventDefault();
      void controller.copyBoardCompositionRow(identity, row.id, true);
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "v") {
      event.preventDefault();
      void controller.pasteBoardCompositionRow();
      return;
    }
    if (!row.instanceOwner && event.key === " ") {
      event.preventDefault();
      event.stopPropagation();
      selectBoardRow(identity, row.id, true, row.templateOwner);
      return;
    }
    if (row.templateOwner && event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      controller.openCollectionEditor(identity, row.templateOwner);
      return;
    }
    if (row.instanceOwner && event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      controller.openBoardComponentDefinition(identity, row.instanceOwner);
      return;
    }
    if (
      !row.templateOwner &&
      !row.instanceOwner &&
      (event.ctrlKey || event.metaKey) &&
      event.key.toLowerCase() === "d"
    ) {
      event.preventDefault();
      event.stopPropagation();
      void controller.editBoardRow(identity, row.id, "duplicate");
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      if (row.instanceOwner) {
        controller.openBoardComponentDefinition(identity, row.instanceOwner);
        return;
      }
      showBoardRowMenu(
        event.currentTarget as Element,
        identity,
        row.id,
        row.label,
        row.kind,
        row.templateOwner,
      );
      return;
    }
    if (
      !["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(event.key)
    )
      return;
    event.preventDefault();
    event.stopPropagation();
    const action = compositionTreeKeyAction(rows, row.id, event.key);
    if (action?.type === "toggle")
      controller.toggleBoardRow(identity, action.id);
    else if (action?.type === "focus")
      document
        .getElementById(
          `board-row-${encodeURIComponent(identity)}-${encodeURIComponent(action.id)}`,
        )
        ?.focus();
  }

  function handleBoardRowMenuKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      const menu = boardRowMenu;
      boardRowMenu = null;
      if (menu)
        requestAnimationFrame(() =>
          document
            .getElementById(
              `board-row-${encodeURIComponent(menu.identity)}-${encodeURIComponent(menu.rowId)}`,
            )
            ?.focus(),
        );
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const buttons = Array.from(
        (
          event.currentTarget as HTMLElement
        ).querySelectorAll<HTMLButtonElement>("button"),
      );
      const index = buttons.indexOf(
        document.activeElement as HTMLButtonElement,
      );
      buttons[
        (index + (event.key === "ArrowDown" ? 1 : -1) + buttons.length) %
          buttons.length
      ]?.focus();
    }
  }

  function positionCompositionMenu(event: Event): void {
    const details = event.currentTarget as HTMLDetailsElement;
    if (!details.open) return;
    requestAnimationFrame(() => {
      const trigger = details.querySelector("summary");
      const menu = details.querySelector<HTMLElement>(
        ".composition-row-menu-items",
      );
      if (!trigger || !menu) return;
      const bounds = trigger.getBoundingClientRect();
      const width = menu.getBoundingClientRect().width;
      const left = Math.max(
        8,
        Math.min(bounds.right - width, window.innerWidth - width - 8),
      );
      menu.style.left = `${left}px`;
      menu.style.top = `${Math.min(bounds.bottom + 4, window.innerHeight - 8)}px`;
    });
  }
  let minimapOpen = $derived(controller.minimapOpen);
  let pageNodeMode = $derived(controller.pageNodeMode);
  let boardLayers = $derived(controller.boardLayers);
  let zoomMenuOpen = $state(false);
  let pageInspectorTab = $state<
    "overview" | "relations" | "instructions" | "advanced"
  >("overview");
  let pageEditingRoute = $state(false);
  let compositionDragId = $state("");
  let pageAddingElement = $state(false);
  let componentPickerQuery = $state("");
  let componentPickerSelection = $state("");
  let variantEditMenuOpen = $state(false);
  let pageAddingInteraction = $state(false);
  let assetLoading = $derived(controller.assetLoading);
  let assetPreview = $derived(controller.assetPreview);
  let atlasScope = $derived(controller.atlasScope);
  let breadcrumbs = $derived(controller.breadcrumbs);
  let canNavigateBack = $derived(controller.canNavigateBack);
  let canNavigateForward = $derived(controller.canNavigateForward);
  let commandPaletteOpen = $derived(controller.commandPaletteOpen);
  let quickCreateOpen = $derived(controller.quickCreateOpen);
  let commandResults = $derived(controller.commandResults);
  let componentResources = $derived(controller.componentResources);
  let componentChoices = $derived(controller.componentChoices);
  let componentCategories = $derived(
    [
      ...new Set(
        componentResources.map((item) =>
          String(item.value.category ?? "Other"),
        ),
      ),
    ].sort(),
  );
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
  let newInteractionAction = $derived(controller.newInteractionAction);
  let newInteractionSource = $derived(controller.newInteractionSource);
  let newInteractionTarget = $derived(controller.newInteractionTarget);

  let newSavedViewName = $derived(controller.newSavedViewName);
  let newVisualGroupName = $derived(controller.newVisualGroupName);
  let openTabs = $derived(controller.openTabs);
  let pageChildren = $derived(controller.pageChildren);
  let pageInteractionSources = $derived(controller.pageInteractionSources);
  let pageInteractions = $derived(controller.pageInteractions);
  let pageResources = $derived(controller.pageResources);
  let assetResources = $derived(controller.assetResources);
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
  let inspectorOpen = $derived(controller.inspectorOpen);
  let tabsRailOpen = $derived(controller.tabsRailOpen);
  let selectedSavedViewId = $derived(controller.selectedSavedViewId);
  let snapshot = $derived(controller.snapshot);
  let selectionVault = "";
  $effect(() => {
    const handle = snapshot?.handle ?? "";
    if (handle !== selectionVault) {
      selectionVault = handle;
      selectedBoardRows = null;
    }
  });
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
  let boardFrames = $derived(controller.boardFrames);
  let visibleBoardFrames = $derived(controller.visibleBoardFrames);
  let collapsedFrames = $derived(controller.collapsedFrames);
  let supplementaryCards = $derived(controller.supplementaryCards);
  const addQuickPageButton = controller.addQuickPageButton;
  const addNestedPagePrimitive = controller.addNestedPagePrimitive;
  const addPageInteraction = controller.addPageInteraction;
  const duplicatePagePrimitive = controller.duplicatePagePrimitive;
  const reorderPageComposition = controller.reorderPageComposition;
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
  const createResource = controller.createResource;
  const createVault = controller.createVault;
  const createVisualGroup = controller.createVisualGroup;
  const arrangeSelection = controller.arrangeSelection;
  const deletePageInteraction = controller.deletePageInteraction;
  const deleteSelectedResource = controller.deleteSelectedResource;
  const editChildText = controller.editChildText;
  const endNodeDrag = controller.endNodeDrag;
  const inspectStagedOperation = controller.inspectStagedOperation;
  const moveGraphPan = controller.moveGraphPan;
  const moveNodeDrag = controller.moveNodeDrag;
  const moveResourceListFocus = controller.moveResourceListFocus;
  const navigateBack = controller.navigateBack;
  const navigateForward = controller.navigateForward;
  const navigateAtlasScope = controller.navigateAtlasScope;
  function navigateResource(identity: string): void {
    const kind = snapshot?.resources.find(
      (resource) => resource.identity === identity,
    )?.kind;
    if (kind === "component") componentInspectorTab = "overview";
    if (kind === "page") {
      componentReturnContext = null;
      pageInspectorTab = "overview";
      pageEditingRoute = false;
    }
    controller.navigateResource(identity);
  }
  function openCompositionComponent(identity: string): void {
    if (selected?.kind === "page") {
      const detail = document.querySelector<HTMLElement>(".resource-detail");
      componentReturnContext = {
        pageIdentity: selected.identity,
        pageName: selected.name,
        scrollTop: detail?.scrollTop ?? 0,
        tab: pageInspectorTab,
      };
    }
    navigateResource(identity);
  }
  async function returnToComponentParent(): Promise<void> {
    const context = componentReturnContext;
    if (!context) return;
    componentReturnContext = null;
    controller.navigateResource(context.pageIdentity);
    pageInspectorTab = context.tab;
    await tick();
    const detail = document.querySelector<HTMLElement>(".resource-detail");
    if (detail) detail.scrollTop = context.scrollTop;
  }
  const openSelectedDirectory = controller.openSelectedDirectory;
  const prepareNewVault = controller.prepareNewVault;
  const previewAsset = controller.previewAsset;
  const removeVisualGroup = controller.removeVisualGroup;
  const replaceAsset = controller.replaceAsset;
  const resetResourceListScroll = controller.resetResourceListScroll;
  const resolveConflict = controller.resolveConflict;
  const resolveStagedOperation = controller.resolveStagedOperation;
  const runCommand = controller.runCommand;
  const runResourceHistory = controller.runResourceHistory;
  const saveAssetMetadata = controller.saveAssetMetadata;
  const saveGenericResourceFields = controller.saveGenericResourceFields;
  const saveNamedView = controller.saveNamedView;
  const savePageCompositionDraft = controller.savePageCompositionDraft;
  const savePageDetails = controller.savePageDetails;
  const setEntryPage = controller.setEntryPage;
  const updateSelectedPagesAccess = controller.updateSelectedPagesAccess;
  const savePageInteractions = controller.savePageInteractions;
  const saveRelationshipFields = controller.saveRelationshipFields;
  const saveResourceName = controller.saveResourceName;
  const saveThemeTokens = controller.saveThemeTokens;
  const saveTokenValue = controller.saveTokenValue;
  const updateResourceListViewport = controller.updateResourceListViewport;
  let connectionDrag = $state<{
    source: string;
    element: string;
    label: string;
    x1: number;
    y1: number;
    x2: number;
    y2: number;
    pointerId: number;
    startClientX: number;
    startClientY: number;
    moved: boolean;
    instancePath?: readonly string[];
  } | null>(null);
  let suppressPortClick = false;
  function beginConnection(
    event: PointerEvent,
    source: string,
    element: string,
    label: string,
    x: number,
    y: number,
    instancePath?: readonly string[],
  ) {
    if (event.button !== 0) return;
    event.stopPropagation();
    connectionDrag = {
      source,
      element,
      label,
      x1: x,
      y1: y,
      x2: x,
      y2: y,
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      moved: false,
      ...(instancePath ? { instancePath } : {}),
    };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }
  function moveConnection(event: PointerEvent) {
    if (!connectionDrag || connectionDrag.pointerId !== event.pointerId) return;
    const svg = (event.currentTarget as Element).closest("svg");
    if (!svg) return;
    if (
      Math.hypot(
        event.clientX - connectionDrag.startClientX,
        event.clientY - connectionDrag.startClientY,
      ) > 4
    )
      connectionDrag.moved = true;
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
    if (
      !drag.moved &&
      Math.hypot(
        event.clientX - drag.startClientX,
        event.clientY - drag.startClientY,
      ) <= 4
    )
      return;
    suppressPortClick = true;
    window.setTimeout(() => (suppressPortClick = false), 0);
    const target = document
      .elementFromPoint(event.clientX, event.clientY)
      ?.closest("[data-resource-identity]")
      ?.getAttribute("data-resource-identity");
    if (drag.instancePath) {
      const validTarget =
        target &&
        target !== drag.source &&
        snapshot?.resources.some(
          (item) => item.identity === target && item.kind === "page",
        );
      controller.openConnectionPicker(
        drag.source,
        drag.element,
        drag.label,
        validTarget ? target : "",
        { x: drag.x2, y: drag.y2 },
        !validTarget,
        drag.instancePath,
      );
    } else if (
      target &&
      target !== drag.source &&
      snapshot?.resources.some(
        (item) => item.identity === target && item.kind === "page",
      )
    )
      void controller.connectPageElement(
        drag.source,
        drag.element,
        target,
        drag.label,
      );
    else
      controller.openConnectionPicker(
        drag.source,
        drag.element,
        drag.label,
        "",
        { x: drag.x2, y: drag.y2 },
        true,
      );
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
  function groupSelectedPages() {
    if (!newVisualGroupName.trim())
      controller.newVisualGroupName = `Frame ${boardFrames.length + 1}`;
    createVisualGroup();
    controller.setCanvasTool("select");
  }

  let diagnosticsOpen = $state(false);
  let errorDialogElement: HTMLDialogElement | undefined = $state();
  let arrangeDialog: HTMLDialogElement | undefined = $state();
  $effect(() => {
    if (controller.arrangementOpen && arrangeDialog && !arrangeDialog.open)
      arrangeDialog.showModal();
  });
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
    const boardPoint = canvasPoint(event);
    contextMenu = {
      x: event.clientX,
      y: event.clientY,
      identity: identity ?? null,
      boardPoint: boardPoint ?? { x: 0, y: 0 },
    };
  }

  function dismissTransientOverlays(event: KeyboardEvent): void {
    if (!active) return;
    if (event.key !== "Escape") return;
    variantEditMenuOpen = false;
    contextMenu = null;
    boardRowMenu = null;
    zoomMenuOpen = false;
    if (quickCreateOpen) controller.cancelQuickCreate();
    if (
      controller.connectionPicker &&
      !conflictReview &&
      !controller.connectionSaving
    )
      controller.closeConnectionPicker();
    if (
      controller.boardElementTarget &&
      !conflictReview &&
      !controller.boardElementSaving
    )
      controller.boardElementTarget = "";
    if (
      controller.collectionEditor &&
      !conflictReview &&
      !controller.collectionSaving
    )
      controller.closeCollectionEditor();
    if (
      controller.variantEditor &&
      !conflictReview &&
      !controller.variantSaving
    )
      controller.closeVariantEditor();
    if (
      controller.overrideEditor &&
      !conflictReview &&
      !controller.overrideSaving
    )
      controller.closeOverrideEditor();
    if (
      controller.extraction &&
      !conflictReview &&
      !controller.extractionSaving
    )
      controller.closeExtraction();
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
      return JSON.stringify(value);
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
  const designGroups = $derived(groupDesignTokens(currentCollectionResources));
</script>

<svelte:window onkeydown={dismissTransientOverlays} />

{#snippet compositionRowMenu(childId: string, index: number, depth: number)}
  <details class="composition-row-menu" ontoggle={positionCompositionMenu}>
    <summary
      aria-label={`More actions for ${childId || "element"}`}
      title="More actions"><Icon name="more" size={14} /></summary
    >
    <div class="composition-row-menu-items">
      <button
        type="button"
        disabled={!childId || index === 0}
        onclick={() => childId && void changePageComposition(childId, "indent")}
        >Nest under previous</button
      >
      <button
        type="button"
        disabled={!childId || depth === 0}
        onclick={() =>
          childId && void changePageComposition(childId, "outdent")}
        >Move out one level</button
      >
      <button
        type="button"
        disabled={!childId}
        onclick={() => childId && void addNestedPagePrimitive(childId)}
        >Add nested element</button
      >
      <button
        type="button"
        disabled={!childId}
        onclick={() => childId && void duplicatePagePrimitive(childId)}
        >Duplicate</button
      >
      <button
        type="button"
        class="remove-row"
        disabled={!childId}
        onclick={() => childId && void changePageComposition(childId, "remove")}
        >Remove from composition</button
      >
    </div>
  </details>
{/snippet}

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
      class:component-instance-row={Boolean(componentRef?.kind === "component")}
      role="group"
      aria-label={`${String(child.type === "section" ? "div" : (child.type ?? "Element"))}: ${childText(child) || "unnamed"}`}
      style={`--composition-depth: ${Math.min(depth, 6)}`}
      class:drag-target={Boolean(compositionDragId) &&
        compositionDragId !== childId}
      ondragover={(event) => {
        if (compositionDragId) {
          event.preventDefault();
          event.stopPropagation();
        }
      }}
      ondrop={(event) => {
        event.preventDefault();
        event.stopPropagation();
        if (compositionDragId && childId && compositionDragId !== childId)
          void reorderPageComposition(compositionDragId, childId);
        compositionDragId = "";
      }}
    >
      {#if componentRef?.kind === "component" && typeof componentRef.id === "string"}
        <div class="component-instance-left">
          <button
            type="button"
            class="composition-drag-handle"
            draggable="true"
            aria-label={`Drag to reorder ${childText(child) || childId || "element"}`}
            title="Drag to reorder"
            ondragstart={(event) => {
              compositionDragId = childId;
              if (event.dataTransfer) {
                event.dataTransfer.effectAllowed = "move";
                event.dataTransfer.setData("text/plain", childId);
              }
            }}
            ondragend={() => (compositionDragId = "")}
            disabled={!childId}><Icon name="drag-handle" size={14} /></button
          >
          <span class="ordinal">{String(index + 1).padStart(2, "0")}</span>
          <button
            type="button"
            class="component-instance-name"
            title={`Open component ${componentRef.id}`}
            onclick={() =>
              openCompositionComponent(`component:${componentRef.id}`)}
          >
            <Icon name="entity" size={14} />
            {componentResources.find((item) => item.id === componentRef.id)
              ?.name ?? componentRef.id}
          </button>
        </div>
        <div class="component-instance-right">
          {#if typeof child.visibilityCondition === "string" && child.visibilityCondition}
            <span
              class="spec-badge"
              title={`Visibility: ${child.visibilityCondition}`}
              >if {child.visibilityCondition}</span
            >
          {/if}
          {#if childId && selected}
            {@const activeVariantId =
              typeof child.variantId === "string" ? child.variantId : ""}
            <button
              type="button"
              class="component-variant-trigger"
              class:base={!activeVariantId}
              title={activeVariantId
                ? `Variant: ${activeVariantId}`
                : "Variant: Base"}
              onclick={() =>
                controller.openVariantEditor(selected.identity, childId)}
              >{activeVariantId || "Base"}
              <Icon name="chevron-down" size={12} /></button
            >
          {/if}
          <button
            type="button"
            class="composition-open-component"
            aria-label={`Open component ${componentRef.id}`}
            title="Open component"
            onclick={() =>
              openCompositionComponent(`component:${componentRef.id}`)}
            ><Icon name="open-resource" size={13} /></button
          >
          <button
            type="button"
            class="composition-unlink"
            aria-label={`Unlink ${componentResources.find((item) => item.id === componentRef.id)?.name ?? componentRef.id} from composition`}
            title="Unlink component"
            onclick={() =>
              childId && void changePageComposition(childId, "remove")}
            ><Icon name="close" size={15} /></button
          >
        </div>
      {:else}
        <button
          type="button"
          class="composition-drag-handle"
          draggable="true"
          aria-label={`Drag to reorder ${childText(child) || childId || "element"}`}
          title="Drag to reorder"
          ondragstart={(event) => {
            compositionDragId = childId;
            if (event.dataTransfer) {
              event.dataTransfer.effectAllowed = "move";
              event.dataTransfer.setData("text/plain", childId);
            }
          }}
          ondragend={() => (compositionDragId = "")}
          disabled={!childId}><Icon name="drag-handle" size={14} /></button
        >
        <span class="ordinal">{String(index + 1).padStart(2, "0")}</span>
        <span class="primitive-kind"
          >{String(
            child.type === "section"
              ? "div"
              : (child.type ?? (child.component ? "component" : "element")),
          )}</span
        >
        <input
          id={childId
            ? `composition-name-${encodeURIComponent(childId)}`
            : undefined}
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
      {#if (child.type === "image" || child.type === "svg") && childId}
        <select
          aria-label={`Asset for ${childText(child) || childId}`}
          value={(() => {
            const ref = child.asset as Record<string, unknown> | undefined;
            return typeof ref?.kind === "string" && typeof ref.id === "string"
              ? `${ref.kind}:${ref.id}`
              : "";
          })()}
          onchange={(event) =>
            void controller.changeChildAsset(
              childId,
              event.currentTarget.value,
            )}
        >
          <option value="">Choose asset</option>
          {#each assetResources.filter( (asset) => (child.type === "svg" ? isSvgAsset(asset) : isImageAsset(asset)) ) as asset (asset.identity)}
            <option value={asset.identity}>{asset.name}</option>
          {/each}
        </select>
      {/if}
      {#if child.type === "collection" && childId && selected}
        <button
          id={`component-collection-${encodeURIComponent(selected.identity)}-${encodeURIComponent(childId)}`}
          type="button"
          class="quiet-button"
          onclick={() =>
            controller.openCollectionEditor(selected.identity, childId)}
          >Edit collection</button
        >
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
      {#if child.type === "back"}
        <span class="spec-badge">Back to previous page</span>
      {/if}
      {#if !(componentRef?.kind === "component" && typeof componentRef.id === "string")}
        {@render compositionRowMenu(childId, index, depth)}
      {/if}
    </div>
    {#if nestedChildren.length > 0}
      <div class="composition-nested">
        {@render editCompositionRows(nestedChildren, depth + 1)}
      </div>
    {/if}
  {/each}
{/snippet}

<section
  class="blueprint-workspace"
  aria-label="Blueprint workspace"
  onfocusin={disableBrowserSuggestions}
>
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
          disabled={atlasScope === "overview" && !selectedIdentity}
          onclick={() => navigateAtlasScope("overview")}
          ><Icon name="back" size={14} /> Back to canvas</button
        >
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

  {#if error && !snapshot}
    <button
      type="button"
      class="atlas-error-button atlas-error-button-floating"
      aria-haspopup="dialog"
      aria-label="Open error details"
      title="Open error details"
      onclick={() => errorDialogElement?.showModal()}
      ><span class="atlas-error-mark" aria-hidden="true">!</span>Error</button
    >
  {/if}

  {#if loading}
    <div class="loading-state" role="status">Opening blueprint vault…</div>
  {:else if snapshot}
    <div class="workspace">
      <aside class="resource-rail" aria-label="Vault resources">
        <div class="rail-heading">
          <span>Outline</span><span class="count"
            >{snapshot.resources.length}</span
          >
        </div>
        <button
          type="button"
          class="quiet-button rail-back-button"
          disabled={!canNavigateBack}
          onclick={navigateBack}><Icon name="back" size={14} /> Back</button
        >
        <label class="search-field">
          <Icon name="search" size={14} />
          <input
            bind:this={controller.searchInput}
            bind:value={controller.query}
            oninput={resetResourceListScroll}
            placeholder="Find on board"
            aria-label="Find on board"
          />
        </label>
        <button
          type="button"
          class="quiet-button"
          aria-label="Add page"
          title="Add page"
          onclick={() => controller.openQuickCreate("page")}
          ><Icon name="plus" size={16} /></button
        >
        <section class="rail-components" aria-label="Components">
          <div class="rail-heading">
            <span>Components</span><span class="count"
              >{componentChoices.length}</span
            >
          </div>
          {#if componentResources.length}
            <div class="rail-component-list">
              {#each componentCategories as category (category)}
                <section
                  class="component-rail-category"
                  aria-label={`${category} components`}
                >
                  <h3>{category}</h3>
                  {#each componentChoices.filter((item) => String(item.component.value.category ?? "Other") === category) as choice (choice.key)}
                    <button
                      type="button"
                      class="rail-component-row"
                      class:selected={selectedIdentity ===
                        choice.component.identity}
                      class:drop-target={componentDropTarget === choice.key}
                      draggable="true"
                      ondragstart={(event) =>
                        startComponentDrag(event, choice.key)}
                      ondragend={endComponentDrag}
                      ondragover={(event) =>
                        handleComponentDragOver(event, choice.key)}
                      ondragleave={(event) =>
                        handleComponentDragLeave(event, choice.key)}
                      ondrop={(event) => handleComponentDrop(event, choice.key)}
                      onclick={() => {
                        componentInspectorTab = "overview";
                        navigateResource(choice.component.identity);
                      }}
                    >
                      <Icon name="entity" size={14} />
                      <span>{choice.name}</span>
                    </button>
                  {/each}
                </section>
              {/each}
            </div>
          {:else}
            <p class="rail-components-empty">No components yet.</p>
          {/if}
        </section>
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
                  title={`Close ${resource.name}`}
                  onclick={() => closeResourceTab(resource.identity)}
                  ><Icon name="close" size={13} /></button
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
                  class:drop-target={componentDropTarget === resource.identity}
                  class="resource-row"
                  draggable={resource.kind === "component"}
                  ondragstart={(event) => {
                    if (resource.kind === "component")
                      startComponentDrag(event, resource.identity);
                  }}
                  ondragend={() => {
                    if (resource.kind === "component") endComponentDrag();
                  }}
                  ondragover={(event) => {
                    if (
                      resource.kind === "page" ||
                      resource.kind === "component"
                    )
                      handleComponentDragOver(event, resource.identity);
                  }}
                  ondragleave={(event) => {
                    if (
                      resource.kind === "page" ||
                      resource.kind === "component"
                    )
                      handleComponentDragLeave(event, resource.identity);
                  }}
                  ondrop={(event) => {
                    if (
                      resource.kind === "page" ||
                      resource.kind === "component"
                    )
                      handleComponentDrop(event, resource.identity);
                  }}
                  onclick={() =>
                    controller.focusBoardResource(resource.identity)}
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
        <details class="rail-project-settings">
          <summary><Icon name="settings" size={14} /> Project settings</summary>
          <label class="page-access-setting">
            Entry page
            <select
              aria-label="Project entry page"
              value={snapshot.entry ?? ""}
              onchange={(event) => void setEntryPage(event.currentTarget.value)}
            >
              {#each pageResources as page (page.identity)}
                <option value={page.identity}
                  >{page.name} · {String(
                    page.value.route ?? "No route",
                  )}</option
                >
              {/each}
            </select>
          </label>
          <button
            type="button"
            class="quiet-button change-project-button"
            onclick={() => void openSelectedDirectory()}
            ><Icon name="folder-open" size={15} /> Change project</button
          >
        </details>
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
            {#each [{ id: "overview", label: "Pages", icon: "canvas" }, { id: "components", label: "Components", icon: "entity" }, { id: "skills", label: "Skills", icon: "sparkles" }] as const as view (view.id)}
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
            {#if !["design", "assets", "components", "composition", "skills", "settings"].includes(atlasScope)}
              <span class="scope-divider" aria-hidden="true"></span>
              <div
                class="board-mode-switch"
                role="group"
                aria-label="Page node display mode"
              >
                {#each [{ id: "compact", label: "Compact" }, { id: "structural", label: "Structural" }, { id: "schematic", label: "Schematic" }] as const as mode (mode.id)}
                  <button
                    type="button"
                    aria-pressed={pageNodeMode === mode.id}
                    onclick={() => (controller.pageNodeMode = mode.id)}
                    >{mode.label}</button
                  >
                {/each}
              </div>
              <span class="scope-divider" aria-hidden="true"></span>
            {/if}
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
            {#if error}
              <button
                type="button"
                class="atlas-error-button"
                aria-haspopup="dialog"
                aria-label="Open error details"
                title="Open error details"
                onclick={() => errorDialogElement?.showModal()}
                ><span class="atlas-error-mark" aria-hidden="true">!</span
                >Error</button
              >
            {/if}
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
          aria-label="Board controls and components"
          onmouseenter={() => (controller.tabsRailOpen = true)}
          onmouseleave={() => {
            if (!componentDragInProgress) controller.tabsRailOpen = false;
          }}
        >
          <ul class="atlas-component-list" aria-label="Components">
            {#each componentChoices as choice (choice.key)}
              <li>
                <button
                  type="button"
                  class="atlas-component-item"
                  class:selected={selectedIdentity ===
                    choice.component.identity}
                  draggable="true"
                  title="Drag onto a page to add this component"
                  ondragstart={(event) => startComponentDrag(event, choice.key)}
                  ondragend={endComponentDrag}
                  onclick={() => navigateResource(choice.component.identity)}
                >
                  <Icon name="entity" size={15} />
                  <span>{choice.name}</span>
                </button>
              </li>
            {/each}
            {#if componentChoices.length === 0}
              <li class="atlas-component-empty">No components</li>
            {/if}
          </ul>
          <div class="atlas-rail-tools">
            <div class="atlas-rail-section-title">Show on board</div>
            {#each [{ key: "navigation", label: "Navigation" }, { key: "conditions", label: "Conditions" }, { key: "components", label: "Components" }, { key: "assets", label: "Assets" }] as const as layer (layer.key)}
              <button
                type="button"
                class="atlas-rail-toggle"
                aria-pressed={boardLayers[layer.key]}
                onclick={() =>
                  (controller.boardLayers = {
                    ...boardLayers,
                    [layer.key]: !boardLayers[layer.key],
                  })}
              >
                <span class="atlas-rail-check" aria-hidden="true"
                  >{#if boardLayers[layer.key]}<Icon
                      name="check"
                      size={12}
                    />{/if}</span
                >
                {layer.label}
              </button>
            {/each}
          </div>
        </aside>

        <div class="overview-heading">
          <div>
            <nav class="breadcrumbs" aria-label="Navigation history">
              <button
                type="button"
                class="quiet-button"
                disabled={navigationHistory.length === 0}
                onclick={navigateBack}
                ><Icon name="back" size={14} /> Back</button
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
                >Select pages to place inside a frame.</span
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
                aria-label="New frame name"
                placeholder="Frame name"
                maxlength="100"
              />
              <button
                type="button"
                class="quiet-button"
                disabled={groupSelection.length < 1 ||
                  !newVisualGroupName.trim()}
                onclick={createVisualGroup}
                >Frame {groupSelection.length}</button
              >
              {#each boardFrames as group (group.id)}
                <button
                  type="button"
                  class="group-chip"
                  onclick={() => controller.focusFrame(group.id)}
                  title={`Focus ${group.name}`}>Focus {group.name}</button
                >
                <button
                  type="button"
                  class="group-chip"
                  onclick={() => controller.fitFrame(group.id)}
                  title={`Fit ${group.name} to contents`}
                  >Fit {group.name}</button
                >
                <button
                  type="button"
                  class="group-chip"
                  title={`Ungroup ${group.name}`}
                  onclick={() => removeVisualGroup(group.id)}
                  >{group.name} <Icon name="close" size={12} /></button
                >
              {/each}
            </div>
          </div>
          <div
            class="graph-viewport"
            class:pan-active={canvasTool === "pan" ||
              controller.spacePanning ||
              controller.isPanning}
            class:pan-dragging={controller.isPanning}
            class:connect-active={canvasTool === "connect"}
            role="region"
            tabindex="-1"
            aria-label={atlasScope === "overview"
              ? "Application flow"
              : atlasScope === "composition"
                ? "Page composition"
                : `${atlasScope} canvas`}
            bind:this={controller.graphViewportElement}
            ondblclick={handleCanvasDoubleClick}
            oncontextmenu={handleCanvasContextMenu}
            onwheel={controller.panGraphWithWheel}
            onpointerdown={handleCanvasPointerDown}
            onpointermove={handleCanvasPointerMove}
            onpointerup={handleCanvasPointerUp}
            onpointercancel={handleCanvasPointerUp}
            ondragover={handleBoardComponentDragOver}
            ondrop={handleBoardComponentDrop}
          >
            {#if selected?.kind === "flow" && flowOverlayDismissedFor !== selected.identity && snapshot}
              <FlowCanvasOverlay
                flowResource={selected}
                resources={snapshot.resources}
                onNavigate={navigateResource}
                onClose={() => (flowOverlayDismissedFor = selected.identity)}
              />
            {/if}
            {#if !["design", "assets", "components", "composition", "skills", "settings"].includes(atlasScope)}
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
                  <marker
                    id="page-flow-arrow-highlighted"
                    viewBox="0 0 10 10"
                    refX="8"
                    refY="5"
                    markerWidth="7"
                    markerHeight="7"
                    orient="auto-start-reverse"
                  >
                    <path d="M0 0L10 5 0 10Z" fill="#e04455" />
                  </marker>
                </defs>
                <g transform={graphTransform}>
                  {#if pageFlow}
                    {#each visibleBoardFrames.filter((frame) => frame.x * graphZoom + graphPanX < graphViewportSize.width + 100 && (frame.x + frame.width) * graphZoom + graphPanX > -100 && frame.y * graphZoom + graphPanY < graphViewportSize.height + 100 && (frame.y + (collapsedFrames[frame.id] ? 32 : frame.height)) * graphZoom + graphPanY > -100) as frame (frame.id)}
                      <rect
                        class="visual-group-box"
                        x={frame.x}
                        y={frame.y}
                        width={frame.width}
                        height={collapsedFrames[frame.id] ? 32 : frame.height}
                        rx="14"
                      />
                      <rect
                        class="visual-group-header"
                        role="button"
                        tabindex="0"
                        aria-label={`Move frame ${frame.name} with arrow keys`}
                        x={frame.x}
                        y={frame.y}
                        width={frame.width}
                        height="32"
                        onkeydown={(event) =>
                          controller.moveFrameWithKeyboard(event, frame.id)}
                        onpointerdown={(event) =>
                          controller.beginFrameDrag(event, frame.id)}
                        onpointermove={controller.moveFrameDrag}
                        onpointerup={controller.endFrameDrag}
                        onpointercancel={controller.endFrameDrag}
                      />
                      <text
                        class="visual-group-label"
                        x={frame.x + 32}
                        y={frame.y + 16}>{frame.name}</text
                      >
                      <foreignObject
                        x={frame.x + 4}
                        y={frame.y + 3}
                        width="24"
                        height="24"
                      >
                        <button
                          type="button"
                          class="board-row-button"
                          aria-label={`${collapsedFrames[frame.id] ? "Expand" : "Collapse"} ${frame.name}`}
                          aria-expanded={!collapsedFrames[frame.id]}
                          onclick={() =>
                            controller.toggleFrameCollapsed(frame.id)}
                          ><Icon
                            name={collapsedFrames[frame.id]
                              ? "chevron-right"
                              : "chevron-down"}
                            size={12}
                          /></button
                        >
                      </foreignObject>
                      {#if !collapsedFrames[frame.id]}
                        <rect
                          class="visual-group-resize"
                          role="button"
                          tabindex="0"
                          aria-label={`Resize frame ${frame.name} with arrow keys`}
                          x={frame.x + frame.width - 12}
                          y={frame.y + frame.height - 12}
                          width="12"
                          height="12"
                          onkeydown={(event) =>
                            controller.resizeFrameWithKeyboard(event, frame.id)}
                          onpointerdown={(event) =>
                            controller.beginFrameResize(event, frame.id)}
                          onpointermove={controller.moveFrameResize}
                          onpointerup={controller.endFrameResize}
                          onpointercancel={controller.endFrameResize}
                        />
                      {/if}
                    {/each}
                    {@const hasLinkFocus =
                      selectedIdentity.startsWith("page:") ||
                      selectedIdentity.startsWith("component:")}
                    {#each pageFlow.edges.filter((edge) => boardLayers.navigation && (boardLayers.conditions || !edge.conditional) && (!edge.label
                          .toLowerCase()
                          .includes("component") || selectedIdentity === edge.source || selectedIdentity === edge.target)) as edge (edge.id)}
                      {@const edgeHighlighted =
                        hasLinkFocus &&
                        (selectedIdentity === edge.source ||
                          selectedIdentity === edge.target)}
                      {@const edgeFaint = hasLinkFocus && !edgeHighlighted}
                      <path
                        class="page-flow-wire"
                        class:overlay={edge.kind === "open"}
                        class:conditional={edge.conditional}
                        class:highlighted={edgeHighlighted}
                        class:faint={edgeFaint}
                        d={edge.path}
                        marker-end={edgeHighlighted
                          ? "url(#page-flow-arrow-highlighted)"
                          : "url(#page-flow-arrow)"}
                      >
                        <title
                          >{edge.label} · {edge.kind === "open"
                            ? "Open overlay"
                            : "Navigate to page"}{edge.conditional
                            ? " · Conditional"
                            : ""}</title
                        >
                      </path>
                    {/each}
                    {#each pageFlow.nodes as sourceNode (sourceNode.page.identity)}
                      {#each resourceDataDependencies(sourceNode.page, snapshot.resources) as dep (`${sourceNode.page.identity}-${dep.targetIdentity}-${dep.role}-${dep.actorIdentity}-${dep.stepId ?? ""}`)}
                        {@const dataCard = supplementaryCards.find(
                          (card) =>
                            card.resource.identity === dep.targetIdentity,
                        )}
                        {#if dataCard && (selectedIdentity === sourceNode.page.identity || selectedIdentity === dataCard.resource.identity)}
                          {@const pageOnLeft =
                            sourceNode.x + PAGE_FLOW_WIDTH / 2 <=
                            dataCard.x + dataCard.width / 2}
                          {@const x1 = pageOnLeft
                            ? sourceNode.x + PAGE_FLOW_WIDTH
                            : sourceNode.x}
                          {@const y1 = sourceNode.y + 52}
                          {@const x2 = pageOnLeft
                            ? dataCard.x
                            : dataCard.x + dataCard.width}
                          {@const y2 = dataCard.y + dataCard.height / 2}
                          <path
                            class="page-flow-wire dependency"
                            class:conditional={dep.indirect}
                            class:highlighted={hasLinkFocus}
                            d={wirePath(
                              dependencyWire(x1, y1, x2, y2, pageOnLeft),
                            )}
                            marker-end={hasLinkFocus
                              ? "url(#page-flow-arrow-highlighted)"
                              : "url(#page-flow-arrow)"}
                          >
                            <title
                              >{sourceNode.page.name}
                              {dep.role}
                              {dataCard.resource.name}{dep.indirect
                                ? ` (via ${dep.actorName})`
                                : ""}</title
                            >
                          </path>
                        {/if}
                      {/each}
                    {/each}
                    {#if boardLayers.components || boardLayers.assets}
                      {#each pageFlow.nodes as sourceNode (sourceNode.page.identity)}
                        {#each supplementaryCards.filter((card) => ((boardLayers.components && card.resource.kind === "component") || (boardLayers.assets && (card.resource.kind === "asset" || card.resource.kind === "tokenCollection" || card.resource.kind === "theme"))) && (sourceNode.page.references.includes(card.resource.identity) || card.resource.references.includes(sourceNode.page.identity)) && (card.resource.kind !== "component" || selectedIdentity === sourceNode.page.identity || selectedIdentity === card.resource.identity)) as targetCard (sourceNode.page.identity + ":" + targetCard.resource.identity)}
                          {@const pageOnLeft =
                            sourceNode.x + PAGE_FLOW_WIDTH / 2 <=
                            targetCard.x + targetCard.width / 2}
                          {@const x1 = pageOnLeft
                            ? sourceNode.x + PAGE_FLOW_WIDTH
                            : sourceNode.x}
                          {@const y1 = sourceNode.y + 37}
                          {@const x2 = pageOnLeft
                            ? targetCard.x
                            : targetCard.x + targetCard.width}
                          {@const y2 = targetCard.y + targetCard.height / 2}
                          {@const depHighlighted =
                            hasLinkFocus &&
                            (selectedIdentity === sourceNode.page.identity ||
                              selectedIdentity ===
                                targetCard.resource.identity)}
                          {@const depFaint = hasLinkFocus && !depHighlighted}
                          <path
                            class="page-flow-wire dependency"
                            class:component-link={targetCard.resource.kind ===
                              "component"}
                            class:highlighted={depHighlighted}
                            class:faint={depFaint}
                            style:display={selectedIdentity ===
                              sourceNode.page.identity ||
                            selectedIdentity === targetCard.resource.identity
                              ? undefined
                              : "none"}
                            d={wirePath(
                              dependencyWire(x1, y1, x2, y2, pageOnLeft),
                            )}
                          >
                            <title
                              >{targetCard.resource.name} ↔ {sourceNode.page
                                .name}</title
                            >
                          </path>
                          <circle
                            class="dependency-port"
                            class:highlighted={depHighlighted}
                            class:faint={depFaint}
                            cx={x1}
                            cy={y1}
                            r="3"
                          />
                          <circle
                            class="dependency-port"
                            class:highlighted={depHighlighted}
                            class:faint={depFaint}
                            cx={x2}
                            cy={y2}
                            r="3"
                          />
                        {/each}
                      {/each}
                    {/if}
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
                        class:component-drop-target={componentDropTarget ===
                          componentDropKey(node.page.identity)}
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
                        ondragover={(event) =>
                          handleComponentDragOver(event, node.page.identity)}
                        ondragleave={(event) =>
                          handleComponentDragLeave(event, node.page.identity)}
                        ondrop={(event) =>
                          handleComponentDrop(event, node.page.identity)}
                      >
                        <rect
                          class="page-flow-card"
                          width={PAGE_FLOW_WIDTH}
                          height={node.height}
                          rx="12"
                        />
                        <path
                          class="page-browser-bar"
                          d={`M 1 12 Q 1 1 12 1 H ${PAGE_FLOW_WIDTH - 12} Q ${PAGE_FLOW_WIDTH - 1} 1 ${PAGE_FLOW_WIDTH - 1} 12 V 14 H 1 Z`}
                        />
                        <circle
                          class="page-browser-dot"
                          cx="14"
                          cy="7.5"
                          r="2"
                        />
                        <circle
                          class="page-browser-dot"
                          cx="22"
                          cy="7.5"
                          r="2"
                        />
                        <circle
                          class="page-browser-dot"
                          cx="30"
                          cy="7.5"
                          r="2"
                        />
                        {#if pageFlow.entry === node.page.identity}
                          <text
                            class="page-browser-tag"
                            x={PAGE_FLOW_WIDTH - 12}
                            y="10.5"
                            text-anchor="end">ENTRY</text
                          >
                        {:else if node.page.value.presentation === "overlay"}
                          <text
                            class="page-browser-tag"
                            x={PAGE_FLOW_WIDTH - 12}
                            y="10.5"
                            text-anchor="end">OVERLAY</text
                          >
                        {/if}
                        <rect
                          class="page-flow-icon-tile"
                          x="15"
                          y="20"
                          width="28"
                          height="28"
                          rx="7"
                        />
                        <path
                          class="page-flow-icon"
                          d="M23 26h8l5 5v11H23z M31 26v6h5"
                        />
                        <text class="page-flow-title" x="53" y="32"
                          >{node.page.name.slice(0, 24)}</text
                        >
                        <text class="page-flow-route" x="53" y="49"
                          >{String(
                            node.page.value.presentation === "overlay"
                              ? "Overlay"
                              : (node.page.value.route ?? ""),
                          ).slice(0, 27)}</text
                        >
                        {#if node.page.stale}
                          <circle
                            class="page-flow-warning"
                            cx={PAGE_FLOW_WIDTH - 15}
                            cy="19"
                            r="4"><title>Last valid version</title></circle
                          >
                        {/if}
                        {#if pageNodeMode === "compact"}
                          <text class="page-flow-route" x="15" y="82">
                            {node.sectionCount} elements · {node.interactionCount}
                            interactions · {node.stateCount} states
                          </text>
                        {:else if pageNodeMode === "schematic"}
                          <path
                            class="page-flow-divider"
                            d={"M 15 59 H " + (PAGE_FLOW_WIDTH - 15)}
                          />
                          {#each node.schematicBlocks as block (block.id)}
                            <g class="schematic-block">
                              <rect
                                x={block.x}
                                y={block.y}
                                width={block.width}
                                height={block.height}
                                rx="5"
                                class:bar={block.role === "bar"}
                              />
                              {#if block.role === "split" && block.columns?.length}
                                <line
                                  x1={block.x + block.width / 2}
                                  y1={block.y + 4}
                                  x2={block.x + block.width / 2}
                                  y2={block.y + block.height - 4}
                                  class="schematic-split-line"
                                />
                                <text x={block.x + 8} y={block.y + 22}
                                  >{block.columns[0]}</text
                                >
                                {#if block.columns[1]}
                                  <text
                                    x={block.x + block.width / 2 + 8}
                                    y={block.y + 22}>{block.columns[1]}</text
                                  >
                                {/if}
                              {:else}
                                <text
                                  x={block.x + 9}
                                  y={block.y + block.height / 2 + 4}
                                  >{block.label}</text
                                >
                              {/if}
                            </g>
                          {/each}
                        {:else if graphZoom >= 0.5}
                          <path
                            class="page-flow-divider"
                            d={"M 15 59 H " + (PAGE_FLOW_WIDTH - 15)}
                          />
                          <g
                            role="tree"
                            aria-label={`${node.page.name} composition. Press Space to select rows; Control-click selects multiple.`}
                            aria-multiselectable="true"
                          >
                            {#each node.rows as row, index (row.id + ":" + index)}
                              <g
                                id={`board-row-${encodeURIComponent(node.page.identity)}-${encodeURIComponent(row.id)}`}
                                class:component-drop-target={[
                                  "div",
                                  "section",
                                ].includes(row.kind) &&
                                  !row.instanceOwner &&
                                  !row.templateOwner &&
                                  componentDropTarget ===
                                    componentDropKey(
                                      node.page.identity,
                                      row.id,
                                    )}
                                tabindex="0"
                                role="treeitem"
                                aria-label={row.label}
                                aria-level={row.depth + 1}
                                aria-expanded={row.expandable
                                  ? row.expanded
                                  : undefined}
                                aria-selected={selectedBoardRows?.identity ===
                                  node.page.identity &&
                                  selectedBoardRows.ids.includes(row.id)}
                                onfocus={() => {
                                  controller.selectedIdentity =
                                    node.page.identity;
                                }}
                                onkeydown={(event) =>
                                  handleBoardRowKey(
                                    event,
                                    node.page.identity,
                                    row,
                                    node.rows,
                                  )}
                                oncontextmenu={(event) => {
                                  event.preventDefault();
                                  if (row.instanceOwner) {
                                    controller.openBoardComponentDefinition(
                                      node.page.identity,
                                      row.instanceOwner,
                                    );
                                    return;
                                  }
                                  showBoardRowMenu(
                                    event.currentTarget as Element,
                                    node.page.identity,
                                    row.id,
                                    row.label,
                                    row.kind,
                                    row.templateOwner,
                                  );
                                }}
                                onpointerdown={(event) =>
                                  event.stopPropagation()}
                                ondragover={(event) => {
                                  if (
                                    ["div", "section"].includes(row.kind) &&
                                    !row.instanceOwner &&
                                    !row.templateOwner
                                  )
                                    handleComponentDragOver(
                                      event,
                                      node.page.identity,
                                      row.id,
                                    );
                                }}
                                ondragleave={(event) => {
                                  if (
                                    ["div", "section"].includes(row.kind) &&
                                    !row.instanceOwner &&
                                    !row.templateOwner
                                  )
                                    handleComponentDragLeave(
                                      event,
                                      node.page.identity,
                                      row.id,
                                    );
                                }}
                                ondrop={(event) => {
                                  if (
                                    ["div", "section"].includes(row.kind) &&
                                    !row.instanceOwner &&
                                    !row.templateOwner
                                  )
                                    handleComponentDrop(
                                      event,
                                      node.page.identity,
                                      row.id,
                                    );
                                }}
                                onclick={(event) => {
                                  if (row.instanceOwner) return;
                                  event.stopPropagation();
                                  selectBoardRow(
                                    node.page.identity,
                                    row.id,
                                    event.ctrlKey || event.metaKey,
                                    row.templateOwner,
                                  );
                                }}
                              >
                                {#if ["div", "section"].includes(row.kind) && !row.instanceOwner && !row.templateOwner && componentDropTarget === componentDropKey(node.page.identity, row.id)}
                                  <rect
                                    class="page-flow-row-drop-target"
                                    x="14"
                                    y={row.y - 13}
                                    width={PAGE_FLOW_WIDTH - 28}
                                    height="26"
                                    rx="6"
                                  />
                                {/if}
                                {#if selectedBoardRows?.identity === node.page.identity && selectedBoardRows.ids.includes(row.id)}<rect
                                    class="page-flow-row-selection"
                                    x="10"
                                    y={row.y - 14}
                                    width={PAGE_FLOW_WIDTH - 20}
                                    height="28"
                                    rx="6"
                                  />{/if}
                                {#if row.destinations.length}
                                  <rect
                                    class="page-flow-action"
                                    x="14"
                                    y={row.y - 13}
                                    width={PAGE_FLOW_WIDTH - 28}
                                    height="26"
                                    rx="6"
                                  />
                                  {#if !row.expandable}<path
                                      class="page-flow-action-icon"
                                      d={"M 24 " +
                                        (row.y - 5) +
                                        " l 8 5 -8 5 z"}
                                    />{/if}
                                  <circle
                                    class="page-flow-port"
                                    cx={PAGE_FLOW_WIDTH - 2}
                                    cy={row.y}
                                    r="5"
                                  />
                                {:else if !row.expandable}<path
                                    class="page-flow-icon"
                                    d={"M 24 " +
                                      (row.y - 4) +
                                      " h 10 m -10 4 h 10 m -10 4 h 7"}
                                  />{/if}
                                {#if row.expandable}
                                  <foreignObject
                                    x={14 + Math.min(row.depth, 6) * 12}
                                    y={row.y - 13}
                                    width="26"
                                    height="26"
                                  >
                                    <button
                                      type="button"
                                      class="board-row-button"
                                      aria-label={`${row.expanded ? "Collapse" : "Expand"} ${row.label}`}
                                      aria-expanded={row.expanded}
                                      onpointerdown={(event) =>
                                        event.stopPropagation()}
                                      onkeydown={(event) =>
                                        event.stopPropagation()}
                                      onclick={(event) => {
                                        event.stopPropagation();
                                        controller.toggleBoardRow(
                                          node.page.identity,
                                          row.id,
                                        );
                                      }}
                                    >
                                      <Icon
                                        name={row.expanded
                                          ? "chevron-down"
                                          : "chevron-right"}
                                        size={12}
                                      />
                                    </button>
                                  </foreignObject>
                                  {#if !row.expanded && row.childCount > 0}
                                    <text
                                      class="page-flow-route"
                                      x={PAGE_FLOW_WIDTH - 49}
                                      y={row.y + 5}>{row.childCount}</text
                                    >
                                  {/if}
                                  {#if row.kind !== "component"}<foreignObject
                                      x={PAGE_FLOW_WIDTH - 32}
                                      y={row.y - 13}
                                      width="26"
                                      height="26"
                                    >
                                      <button
                                        type="button"
                                        class="board-row-button"
                                        aria-label={row.kind === "collection"
                                          ? `Edit item template for ${row.label}`
                                          : `Add element to ${row.label}`}
                                        onpointerdown={(event) =>
                                          event.stopPropagation()}
                                        onkeydown={(event) =>
                                          event.stopPropagation()}
                                        onclick={(event) => {
                                          event.stopPropagation();
                                          if (row.kind === "collection")
                                            controller.openCollectionEditor(
                                              node.page.identity,
                                              row.id,
                                            );
                                          else
                                            controller.openBoardElement(
                                              node.page.identity,
                                              row.id,
                                            );
                                        }}>+</button
                                      >
                                    </foreignObject>{/if}
                                {/if}
                                {#if row.interactive || ["button", "iconButton", "link", "menuItem"].includes(row.kind)}
                                  <foreignObject
                                    x={PAGE_FLOW_WIDTH - 15}
                                    y={row.y - 13}
                                    width="26"
                                    height="26"
                                  >
                                    <button
                                      id={`board-port-${encodeURIComponent(node.page.identity)}-${encodeURIComponent(row.id)}`}
                                      type="button"
                                      class="board-port-button"
                                      class:connected={row.destinations.length >
                                        0}
                                      class:tool-active={canvasTool ===
                                        "connect"}
                                      aria-label={`${row.label}: ${row.destinations.length ? row.destinations.map((destination) => (destination.kind === "open" ? "opens overlay" : "navigates to page")).join(", ") : "unbound"}. Choose page or overlay destination`}
                                      onkeydown={(event) =>
                                        event.stopPropagation()}
                                      onclick={(event) => {
                                        event.stopPropagation();
                                        if (!suppressPortClick)
                                          controller.openConnectionPicker(
                                            node.page.identity,
                                            row.id,
                                            row.label,
                                            "",
                                            undefined,
                                            false,
                                            row.instancePath,
                                          );
                                      }}
                                      onpointerdown={(event) =>
                                        beginConnection(
                                          event,
                                          node.page.identity,
                                          row.id,
                                          row.label,
                                          node.x + PAGE_FLOW_WIDTH - 2,
                                          node.y + row.y,
                                          row.instancePath,
                                        )}
                                      onpointermove={moveConnection}
                                      onpointerup={endConnection}
                                      onpointercancel={endConnection}
                                      ><Icon name="circle" size={10} /></button
                                    >
                                  </foreignObject>
                                {/if}
                                <text
                                  class="page-flow-label"
                                  x={44 + Math.min(row.depth, 6) * 12}
                                  y={row.y + 5}
                                  >{row.summary.length > 26
                                    ? row.summary.slice(0, 25) + "…"
                                    : row.summary}<title>{row.summary}</title
                                  ></text
                                >
                              </g>
                            {/each}
                          </g>
                          <foreignObject
                            x="14"
                            y={node.height - 35}
                            width={PAGE_FLOW_WIDTH - 28}
                            height="28"
                          >
                            <button
                              id={`board-add-section-${encodeURIComponent(node.page.identity)}`}
                              type="button"
                              class="board-add-section"
                              onpointerdown={(event) => event.stopPropagation()}
                              onkeydown={(event) => event.stopPropagation()}
                              onclick={(event) => {
                                event.stopPropagation();
                                controller.openBoardElement(node.page.identity);
                              }}>+ Add element</button
                            >
                          </foreignObject>
                        {/if}
                      </g>
                    {/each}
                    {#each supplementaryCards as card (card.resource.identity)}
                      <g
                        class="page-flow-node graph-node"
                        class:active={selectedIdentity ===
                          card.resource.identity}
                        class:group-selected={groupSelection.includes(
                          card.resource.identity,
                        )}
                        data-resource-identity={card.resource.identity}
                        transform={`translate(${card.x} ${card.y})`}
                        role="button"
                        tabindex="0"
                        aria-label={`${card.resource.kind}: ${card.resource.name}. Enter selects.`}
                        onclick={(event) =>
                          controller.activateGraphNode(
                            card.resource.identity,
                            event,
                          )}
                        onkeydown={(event) =>
                          controller.handleGraphNodeKeydown(
                            card.resource.identity,
                            event,
                          )}
                        onpointerdown={(event) =>
                          beginNodeDrag(event, card.resource.identity, card)}
                        onpointermove={moveNodeDrag}
                        onpointerup={endNodeDrag}
                        onpointercancel={endNodeDrag}
                      >
                        <title
                          >{card.resource.name} · {card.resource.kind}</title
                        >
                        {#if card.resource.kind === "component"}
                          {@const variantCount = Array.isArray(
                            card.resource.value.variants,
                          )
                            ? card.resource.value.variants.length
                            : 0}
                          {@const stateCount = Array.isArray(
                            card.resource.value.states,
                          )
                            ? card.resource.value.states.length
                            : 0}
                          <rect
                            class="component-pill-card"
                            width={card.width}
                            height={card.height}
                            rx={card.height / 2}
                          />
                          <rect
                            class="component-pill-badge"
                            x="14"
                            y="21"
                            width="34"
                            height="34"
                            rx="17"
                          />
                          <path
                            class="component-pill-icon"
                            d="M31 29l8 9-8 9-8-9z"
                          />
                          <text class="page-flow-title" x="58" y="33"
                            >{card.resource.name.slice(0, 20)}</text
                          >
                          <g class="component-meta-pills">
                            <rect
                              x="58"
                              y="42"
                              width="76"
                              height="20"
                              rx="10"
                            />
                            <text x="96" y="55" text-anchor="middle"
                              >Variants · {variantCount}</text
                            >
                            <rect
                              x="140"
                              y="42"
                              width="72"
                              height="20"
                              rx="10"
                            />
                            <text x="176" y="55" text-anchor="middle"
                              >States · {stateCount}</text
                            >
                          </g>
                        {:else}
                          <rect
                            class="page-flow-card"
                            width={card.width}
                            height={card.height}
                            rx="12"
                          />
                          <text class="graph-kind" x="16" y="24"
                            >{card.resource.kind.toUpperCase()}</text
                          >
                          <text class="page-flow-title" x="16" y="47"
                            >{card.resource.name.slice(0, 30)}</text
                          >
                          <path
                            class="page-flow-divider"
                            d={`M 15 58 H ${card.width - 15}`}
                          />
                          <text class="page-flow-label" x="16" y="82"
                            >{String(
                              card.resource.value.description ??
                                card.resource.kind,
                            ).slice(0, 38)}</text
                          >
                          <text class="page-flow-route" x="16" y="108"
                            >{card.resource.identity.slice(0, 38)}</text
                          >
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
                  {#if graphSelectionBox}
                    <rect
                      class="graph-selection-box"
                      x={graphSelectionBox.x}
                      y={graphSelectionBox.y}
                      width={graphSelectionBox.width}
                      height={graphSelectionBox.height}
                    />
                  {/if}
                </g>
              </svg>
            {/if}
            {#key atlasScope}
              <div
                use:restoreDocumentScroll={atlasScope}
                onscroll={(event) => {
                  if (
                    [
                      "design",
                      "assets",
                      "components",
                      "skills",
                      "settings",
                    ].includes(atlasScope)
                  )
                    documentScroll[atlasScope] = event.currentTarget.scrollTop;
                }}
                class="atlas-content-layer"
                class:document-layer={[
                  "design",
                  "assets",
                  "components",
                  "skills",
                  "settings",
                ].includes(atlasScope)}
                style:transform={[
                  "design",
                  "assets",
                  "components",
                  "skills",
                  "settings",
                ].includes(atlasScope)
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
                  {#if !snapshot.resources.length}<p class="flow-empty">
                      <button
                        type="button"
                        class="quiet-button"
                        aria-label="Add content"
                        title="Add content"
                        onclick={() => controller.openQuickCreate("page")}
                        ><Icon name="plus" size={16} /></button
                      > · Ctrl+K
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
                  <div class="design-document" aria-label="Components">
                    <div class="design-heading">
                      <h1>Components</h1>
                      <button
                        type="button"
                        class="quiet-button"
                        onclick={() => controller.openQuickCreate("component")}
                        ><Icon name="plus" size={15} /> Add component</button
                      >
                    </div>
                    {#if currentCollectionResources.length}
                      <div class="atlas-component-grid">
                        {#each currentCollectionResources as resource (resource.identity)}
                          <button
                            type="button"
                            class="atlas-component-card"
                            class:selected={selectedIdentity ===
                              resource.identity}
                            onclick={() => {
                              componentInspectorTab = "overview";
                              controller.selectedIdentity = resource.identity;
                              controller.inspectorOpen = true;
                            }}
                          >
                            <span class="component-category">
                              {resource.kind === "instance"
                                ? "Instance"
                                : "Component"}
                            </span>
                            <strong class="component-card-name"
                              >{resource.name}</strong
                            >
                            {#if typeof resource.value.description === "string"}
                              <span>{resource.value.description}</span>
                            {/if}
                          </button>
                        {/each}
                      </div>
                    {:else}
                      <p class="atlas-empty-scope">
                        No components in this vault yet.
                      </p>
                    {/if}
                  </div>
                {:else if atlasScope === "skills"}
                  <SkillsView
                    resources={snapshot.resources}
                    onCreateSkill={controller.createSkillResource}
                    onSaveSkill={controller.saveSkillResource}
                  />
                {:else if atlasScope === "settings"}
                  <div class="settings-document" aria-label="Project settings">
                    <div class="settings-heading">
                      <div>
                        <h1>Settings</h1>
                        <p>{snapshot.name}</p>
                      </div>
                      <button
                        type="button"
                        class="quiet-button"
                        onclick={() => navigateAtlasScope("overview")}
                        >Back to board</button
                      >
                    </div>
                    <section class="settings-card">
                      <h2>Project</h2>
                      <label>
                        Entry page
                        <select
                          aria-label="Project entry page"
                          value={snapshot.entry ?? ""}
                          onchange={(event) =>
                            void setEntryPage(event.currentTarget.value)}
                        >
                          {#each pageResources as page (page.identity)}
                            <option value={page.identity}
                              >{page.name} · {String(
                                page.value.route ?? "No route",
                              )}</option
                            >
                          {/each}
                        </select>
                      </label>
                      <div class="settings-actions">
                        <button
                          type="button"
                          class="quiet-button"
                          onclick={() => void openSelectedDirectory()}
                        >
                          <Icon name="folder-open" size={15} /> Change project
                        </button>
                      </div>
                    </section>
                    <section
                      class="settings-card"
                      aria-labelledby="board-settings-title"
                    >
                      <div>
                        <h2 id="board-settings-title">Board display</h2>
                        <p>Saved for this project on this device.</p>
                      </div>
                      <label>
                        Page detail
                        <select
                          value={pageNodeMode}
                          onchange={(event) => {
                            const mode = event.currentTarget.value;
                            if (
                              mode === "structural" ||
                              mode === "schematic" ||
                              mode === "compact"
                            )
                              controller.pageNodeMode = mode;
                          }}
                        >
                          <option value="structural">Structure</option>
                          <option value="schematic">Schematic</option>
                          <option value="compact">Compact</option>
                        </select>
                      </label>
                      <label class="settings-toggle">
                        <input
                          type="checkbox"
                          checked={minimapOpen}
                          onchange={(event) =>
                            (controller.minimapOpen =
                              event.currentTarget.checked)}
                        />
                        <span>Show minimap</span>
                      </label>
                      <fieldset class="settings-layers">
                        <legend>Show connections</legend>
                        {#each [{ key: "navigation", label: "Navigation" }, { key: "conditions", label: "Conditional navigation" }, { key: "components", label: "Components" }, { key: "assets", label: "Assets and design tokens" }] as const as layer (layer.key)}
                          <label class="settings-toggle">
                            <input
                              type="checkbox"
                              checked={boardLayers[layer.key]}
                              onchange={(event) =>
                                (controller.boardLayers = {
                                  ...boardLayers,
                                  [layer.key]: event.currentTarget.checked,
                                })}
                            />
                            <span>{layer.label}</span>
                          </label>
                        {/each}
                      </fieldset>
                    </section>
                  </div>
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
                      <button
                        type="button"
                        class="quiet-button"
                        onclick={() => controller.openQuickCreate("theme")}
                        ><Icon name="plus" size={15} /> Add theme</button
                      >
                    </div>
                    {#each designGroups as group (group.id)}
                      {@const tokens = group.tokens}
                      <section class="design-section">
                        <h2>{group.name}</h2>
                        {#if group.collection}
                          {@const identity = group.collection.identity}
                          <button
                            type="button"
                            class="quiet-button"
                            onclick={() => {
                              controller.selectedIdentity = identity;
                              controller.inspectorOpen = true;
                            }}>Open collection</button
                          >
                        {/if}
                        {#if tokens.length > 0 && tokens.every( (token) => designGroup(token).endsWith("colors") )}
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
                                  controller.selectedIdentity = token.identity;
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
                              {@const preview = designGroup(token)}
                              {@const color = safeCssColor(resolved.value)}
                              <button
                                type="button"
                                class="design-row"
                                class:selected={selectedIdentity ===
                                  token.identity}
                                onclick={() => {
                                  controller.selectedIdentity = token.identity;
                                  controller.inspectorOpen = true;
                                }}
                              >
                                <strong>{token.name}</strong>
                                {#if color}
                                  <span
                                    class="palette-swatch"
                                    style:background={color}
                                  ></span>
                                {:else if preview === "Typography"}
                                  <span
                                    class="type-sample"
                                    style:font-family={Array.isArray(
                                      resolved.value,
                                    )
                                      ? resolved.value.join(", ")
                                      : String(resolved.value ?? "Cantarell")}
                                    >Ag</span
                                  >
                                {:else if preview === "Border radii"}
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
                                {:else if preview === "Spacing" || preview === "Sizing"}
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
                                    : String(token.value?.type ?? "Value")}</span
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
                onclick={() => (controller.minimapOpen = false)}><Icon name="close" size={15} /></button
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
        {#if groupSelection.length > 1}
          <div
            class="multiselection-toolbar"
            aria-label="Selected resources actions"
          >
            <strong>{groupSelection.length} selected</strong>
            <button type="button" onclick={arrangeSelection}>Arrange</button>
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
                class:active={canvasTool === tool.id}
                onpointerdown={(event) => event.stopPropagation()}
                onclick={(event) => {
                  event.stopPropagation();
                  controller.setCanvasTool(tool.id);
                  controller.graphViewportElement?.focus({
                    preventScroll: true,
                  });
                }}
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
            <span class="tools-divider" aria-hidden="true"></span>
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
            aria-label="Zoom and viewport controls"
          >
            <div class="canvas-tool-group" role="group" aria-label="Zoom">
              <button
                type="button"
                aria-label="Zoom out, Ctrl+-"
                aria-describedby="canvas-zoom-out-tooltip"
                onclick={controller.zoomGraphOut}
              >
                <Icon name="zoom-out" size={16} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-zoom-out-tooltip">Zoom out<kbd>Ctrl+-</kbd></span
                >
              </button>
              <div class="zoom-preset-anchor">
                <button
                  type="button"
                  class="zoom-percent-button"
                  aria-label={`Zoom level ${Math.round(graphZoom * 100)}%, open zoom presets`}
                  aria-expanded={zoomMenuOpen}
                  aria-haspopup="menu"
                  aria-describedby="canvas-zoom-level-tooltip"
                  onclick={() => (zoomMenuOpen = !zoomMenuOpen)}
                >
                  {Math.round(graphZoom * 100)}%
                  {#if !zoomMenuOpen}
                    <span
                      class="canvas-tool-tooltip"
                      role="tooltip"
                      id="canvas-zoom-level-tooltip"
                      >Zoom presets<kbd>Ctrl+0</kbd></span
                    >
                  {/if}
                </button>
                {#if zoomMenuOpen}
                  <div
                    class="zoom-preset-menu"
                    role="menu"
                    aria-label="Zoom presets"
                  >
                    {#each ZOOM_PRESETS as preset (preset)}
                      <button
                        type="button"
                        role="menuitem"
                        class:active={Math.round(graphZoom * 100) ===
                          Math.round(preset * 100)}
                        onclick={() => {
                          controller.setGraphZoomPreset(preset);
                          zoomMenuOpen = false;
                        }}
                      >
                        <span>{Math.round(preset * 100)}%</span>
                        {#if preset === 1}<kbd>Ctrl+0</kbd>{/if}
                      </button>
                    {/each}
                    <div class="zoom-menu-divider" role="separator"></div>
                    <button
                      type="button"
                      role="menuitem"
                      onclick={() => {
                        controller.resetGraphViewport();
                        zoomMenuOpen = false;
                      }}
                    >
                      <span>Fit to view</span>
                      <kbd>Shift+1</kbd>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      disabled={!selectedIdentity &&
                        groupSelection.length === 0}
                      onclick={() => {
                        controller.fitGraphSelection();
                        zoomMenuOpen = false;
                      }}
                    >
                      <span>Fit selection</span>
                      <kbd>Shift+2</kbd>
                    </button>
                  </div>
                {/if}
              </div>
              <button
                type="button"
                aria-label="Zoom in, Ctrl+="
                aria-describedby="canvas-zoom-in-tooltip"
                onclick={controller.zoomGraphIn}
              >
                <Icon name="zoom-in" size={16} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-zoom-in-tooltip">Zoom in<kbd>Ctrl+=</kbd></span
                >
              </button>
            </div>

            <span class="tools-divider" aria-hidden="true"></span>

            <div class="canvas-tool-group" role="group" aria-label="Framing">
              <button
                type="button"
                aria-label="Fit to view, Shift+1"
                aria-describedby="canvas-fit-all-tooltip"
                onclick={controller.resetGraphViewport}
              >
                <Icon name="fit" size={15} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-fit-all-tooltip"
                  >Fit to view<kbd>Shift+1</kbd></span
                >
              </button>
              <button
                type="button"
                aria-label="Fit selection, Shift+2"
                aria-describedby="canvas-fit-sel-tooltip"
                disabled={!selectedIdentity && groupSelection.length === 0}
                onclick={controller.fitGraphSelection}
              >
                <Icon name="select" size={15} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-fit-sel-tooltip"
                  >Fit selection<kbd>Shift+2</kbd></span
                >
              </button>
              <button
                type="button"
                aria-label="Center on entry page, Home"
                aria-describedby="canvas-entry-tooltip"
                onclick={controller.centerGraphOnEntry}
              >
                Entry
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-entry-tooltip">Center entry<kbd>Home</kbd></span
                >
              </button>
            </div>

            <span class="tools-divider" aria-hidden="true"></span>

            <div class="canvas-tool-group" role="group" aria-label="Overview">
              <button
                type="button"
                aria-label="Toggle minimap, M"
                aria-describedby="canvas-minimap-tooltip"
                aria-pressed={minimapOpen}
                onclick={() => (controller.minimapOpen = !minimapOpen)}
              >
                <Icon name="grid" size={15} />
                <span
                  class="canvas-tool-tooltip"
                  role="tooltip"
                  id="canvas-minimap-tooltip">Minimap<kbd>M</kbd></span
                >
              </button>
            </div>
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
              onclick={() => (diagnosticsOpen = false)}><Icon name="close" size={15} /></button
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
                  ><span
                    class={`severity-pill ${diagnosticSeverity(diagnostic.code)}`}
                    >{diagnosticSeverity(diagnostic.code)}</span
                  >
                  {diagnostic.code.replaceAll("_", " ")}</span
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
          <article
            class="resource-detail"
            aria-label={selected.kind === "component"
              ? "Component editor"
              : "Resource inspector"}
          >
            {#if selected.kind === "component" && componentReturnContext}
              <button
                type="button"
                class="inspector-context-back"
                onclick={() => void returnToComponentParent()}
                ><Icon name="back" size={14} /> Back to {componentReturnContext.pageName}</button
              >
            {/if}
            <div class="detail-heading">
              <div class="inspector-title">
                <span
                  class="atlas-project-icon"
                  class:component-resource-icon={selected.kind === "component"}
                  class:page-resource-icon={selected.kind === "page"}
                  ><Icon
                    name={selected.kind === "component" ? "entity" : "canvas"}
                    size={17}
                  /></span
                >
                {#if selected.kind === "page" || selected.kind === "component"}
                  <div class="inspector-title-copy">
                    <span class="resource-type-badge"
                      >{selected.kind === "component"
                        ? "COMPONENT"
                        : "PAGE"}</span
                    >
                    <input
                      id="resource-name"
                      class="inspector-title-input"
                      aria-label={selected.kind === "component"
                        ? "Component name"
                        : "Page title"}
                      bind:value={controller.draftName}
                      maxlength="120"
                      readonly={!selectedEditable}
                      onblur={() => void saveResourceName()}
                      onkeydown={(event) => {
                        if (event.key === "Enter") event.currentTarget.blur();
                      }}
                    />
                  </div>
                {:else}
                  <h2>{selected.name}</h2>
                  <span class="inspector-kind">{selected.kind}</span>
                {/if}
              </div>
              {#if !selectedEditable}<span class="stale-label"
                  >READ ONLY · UNSUPPORTED KIND</span
                >{/if}
              {#if selected.stale}<span class="stale-label">STALE SOURCE</span
                >{/if}
              <div class="inspector-heading-actions">
                {#if controller.canDeleteResource(selected.identity)}
                  <button
                    type="button"
                    class="quiet-button component-delete-button"
                    aria-label={`Delete ${selected.kind}`}
                    title={`Delete ${selected.kind}`}
                    onclick={() => void deleteSelectedResource()}
                    ><Icon name="trash" size={15} /></button
                  >
                {/if}
                <button
                  type="button"
                  class="inspector-close"
                  aria-label="Close inspector"
                  title="Close inspector"
                  onclick={() => (controller.inspectorOpen = false)}
                  ><Icon name="close" size={16} /></button
                >
              </div>
            </div>
            {#if draftSourceChanged}
              <p class="draft-source-warning" role="alert">
                The source changed externally. Your editor draft is retained
                from the earlier version; saving will open conflict review.
              </p>
            {/if}
            {#if selected.kind !== "component" && selected.kind !== "page"}
              <details class="source-details">
                <summary>Source details</summary>
                <p class="source-path">{selected.relativePath}</p>
              </details>
            {/if}
            {#if selected.kind === "component" || selected.kind === "page"}
              <div
                class="component-inspector-tabs"
                role="tablist"
                aria-orientation="horizontal"
                aria-label={selected.kind === "component"
                  ? "Component editor tabs"
                  : "Page editor tabs"}
              >
                {#each [{ id: "overview", label: "Overview" }, { id: "relations", label: "Relations" }, { id: "instructions", label: "Instructions" }] as const as tab (tab.id)}
                  {@const activeTab =
                    selected.kind === "component"
                      ? componentInspectorTab
                      : pageInspectorTab}
                  <button
                    type="button"
                    role="tab"
                    aria-selected={activeTab === tab.id}
                    tabindex={activeTab === tab.id ? 0 : -1}
                    class:active={activeTab === tab.id}
                    onkeydown={(event) => {
                      if (
                        !["ArrowLeft", "ArrowRight", "Home", "End"].includes(
                          event.key,
                        )
                      )
                        return;
                      event.preventDefault();
                      const tabs = [
                        ...(event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>(
                          "[role=tab]",
                        ) ?? []),
                      ];
                      const index = tabs.indexOf(event.currentTarget);
                      const nextIndex =
                        event.key === "Home"
                          ? 0
                          : event.key === "End"
                            ? tabs.length - 1
                            : (index +
                                (event.key === "ArrowRight" ? 1 : -1) +
                                tabs.length) %
                              tabs.length;
                      tabs[nextIndex]?.focus();
                      tabs[nextIndex]?.click();
                    }}
                    onclick={() => {
                      if (selected.kind === "component")
                        componentInspectorTab = tab.id;
                      else pageInspectorTab = tab.id;
                    }}>{tab.label}</button
                  >
                {/each}
              </div>
            {/if}
            {#if selected.kind !== "component" && selected.kind !== "page"}
              <div class="rename-row">
                <label for="resource-name">
                  {selected.kind === "component"
                    ? "Component name"
                    : "Resource name"}
                </label>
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
                  onclick={() => void saveResourceName()}
                  >{selected.kind === "component"
                    ? "Save name"
                    : "Save title"}</button
                >
              </div>
            {/if}
            {#if selected.kind === "component" && componentInspectorTab === "overview"}
              <section class="component-basics" aria-label="Metadata">
                <label>
                  Type
                  <input
                    list="component-type-options"
                    value={String(
                      selected.value.category ?? selected.value.type ?? "",
                    )}
                    placeholder="e.g. Navigation, Card"
                    maxlength="80"
                    onchange={(event) =>
                      void controller.saveComponentOverviewField(
                        "category",
                        event.currentTarget.value,
                      )}
                  />
                  <datalist id="component-type-options">
                    {#each [...new Set(componentResources
                          .map((item) => String(item.value.category ?? ""))
                          .filter(Boolean))] as category (category)}
                      <option value={category}></option>
                    {/each}
                  </datalist>
                </label>
                <label>
                  Description
                  <textarea
                    rows="1"
                    maxlength="500"
                    placeholder="What does this component do?"
                    onchange={(event) =>
                      void controller.saveComponentOverviewField(
                        "description",
                        event.currentTarget.value,
                      )}>{String(selected.value.description ?? "")}</textarea
                  >
                </label>
              </section>
              {@const variantItems = Array.isArray(selected.value.variants)
                ? selected.value.variants
                : []}
              <section
                class="composition component-variants"
                aria-label="Variants"
              >
                <details open>
                  <summary>Variants <span>{variantItems.length}</span></summary>
                  {#each variantItems as item, index (index)}
                    {@const variantId =
                      typeof item === "string"
                        ? item
                        : String((item as Record<string, unknown>)?.id ?? "")}
                    <div class="semantic-item">
                      <input
                        aria-label="Rename variant"
                        value={typeof item === "string"
                          ? item
                          : String(
                              (item as Record<string, unknown>)?.name ??
                                variantId,
                            )}
                        onchange={(event) =>
                          void controller.renameComponentNamedItem(
                            "variants",
                            index,
                            event.currentTarget.value,
                          )}
                      />
                      <button
                        type="button"
                        class="order-button"
                        aria-label="Duplicate variant"
                        onclick={() =>
                          void controller.duplicateComponentNamedItem(
                            "variants",
                            index,
                          )}><Icon name="copy" size={15} /></button
                      >
                      <button
                        type="button"
                        class="order-button remove-element"
                        aria-label="Remove variant"
                        onclick={() =>
                          void controller.removeComponentNamedItem(
                            "variants",
                            index,
                          )}><Icon name="trash" size={15} /></button
                      >
                    </div>
                    {@const variantSites = variantId
                      ? componentVariantUseSites(
                          selected.id,
                          variantId,
                          snapshot.resources,
                        )
                      : []}
                    {#if variantSites.length > 0}
                      <div class="variant-use-sites">
                        {#each variantSites as site (`${site.resourceIdentity}-${site.rowId}`)}
                          <button
                            type="button"
                            class="link-button"
                            title={`Open instance ${site.rowId}`}
                            onclick={() =>
                              navigateResource(site.resourceIdentity)}
                            >{site.resourceName} · {site.rowLabel.startsWith(
                              "instance-",
                            )
                              ? "Instance"
                              : site.rowLabel}{site.visibilityCondition
                              ? ` (if ${site.visibilityCondition})`
                              : ""}</button
                          >
                        {/each}
                      </div>
                    {/if}
                  {/each}
                  {#if variantItems.length > 0}
                    <label class="variant-outline-label"
                      >Variant outline
                      <select bind:value={controller.variantEditIndex}>
                        <option value={-1}>Choose variant</option>
                        {#each variantItems as item, index (index)}
                          <option value={index}
                            >{typeof item === "string"
                              ? item
                              : String(
                                  (item as Record<string, unknown>)?.name ??
                                    (item as Record<string, unknown>)?.id ??
                                    "Unnamed",
                                )}</option
                          >
                        {/each}
                      </select>
                    </label>
                    {#if controller.variantEditIndex >= 0}
                      {#if controller.variantEdits === null}
                        <p>
                          This variant has edits that cannot be changed here.
                        </p>
                      {:else}
                        {#if controller.variantUnresolved.length}<p
                            role="alert"
                          >
                            {controller.variantUnresolved.length} variant edit(s)
                            could not be applied. Review or reset them.
                          </p>{/if}
                        <ul class="variant-outline-list">
                          {#each controller.variantEditRows as row (row.id)}<li
                              style:margin-left={`${row.depth * 12}px`}
                            >
                              {row.label}
                            </li>{/each}
                        </ul>
                        {#each controller.variantEdits as edit, editIndex (editIndex)}
                          {@const editRecord =
                            edit && typeof edit === "object"
                              ? (edit as Record<string, unknown>)
                              : null}
                          {@const editType = String(editRecord?.type ?? "")}
                          {@const editTarget = String(editRecord?.target ?? "")}
                          {@const editTargetLabel =
                            controller.variantEditRows.find(
                              (row) => row.id === editTarget,
                            )?.label ?? "Unknown row"}
                          {@const editKindLabel =
                            editType === "update"
                              ? "Label override"
                              : editType === "props"
                                ? "Props override"
                                : editType === "action"
                                  ? "Route action"
                                  : editType === "hide"
                                    ? "Hidden"
                                    : editType === "insertAfter"
                                      ? "Added text"
                                      : "Unsupported override"}
                          <div class="semantic-item variant-override-item">
                            <span>{editTargetLabel} · {editKindLabel}</span>
                            <button
                              type="button"
                              class="variant-override-remove"
                              aria-label={`Remove ${editTargetLabel} ${editKindLabel.toLowerCase()}`}
                              title="Remove override"
                              onclick={() =>
                                void controller.resetVariantEdit(editIndex)}
                              ><Icon name="close" size={15} /></button
                            >
                          </div>
                        {/each}
                        <form
                          class="semantic-add variant-edit-form"
                          onsubmit={(event) => {
                            event.preventDefault();
                            void controller.appendVariantEdit();
                          }}
                        >
                          <select
                            bind:value={controller.variantEditTarget}
                            class="variant-edit-target"
                            aria-label="Variant target"
                          >
                            <option value="">Choose row</option>
                            {#each controller.variantEditRows as row (row.id)}<option
                                value={row.id}>{row.label}</option
                              >{/each}
                          </select>
                          <div class="variant-edit-kind-picker">
                            <button
                              type="button"
                              class="variant-edit-kind-trigger"
                              aria-label="Variant edit"
                              aria-haspopup="menu"
                              aria-expanded={variantEditMenuOpen}
                              onclick={() =>
                                (variantEditMenuOpen = !variantEditMenuOpen)}
                            >
                              {controller.variantEditKind === "update"
                                ? "Override label"
                                : controller.variantEditKind === "props"
                                  ? "Override props"
                                  : controller.variantEditKind === "action"
                                    ? "Set route action"
                                    : controller.variantEditKind === "hide"
                                      ? "Hide row"
                                      : "Add text after"}<Icon
                                name="chevron-down"
                                size={12}
                              />
                            </button>
                            {#if variantEditMenuOpen}
                              <div
                                class="variant-edit-kind-menu"
                                role="menu"
                                aria-label="Override type"
                              >
                                {#each [{ value: "update", label: "Override label" }, { value: "props", label: "Override props" }, { value: "action", label: "Set route action" }, { value: "hide", label: "Hide row" }, { value: "insertAfter", label: "Add text after" }] as option (option.value)}
                                  <button
                                    type="button"
                                    role="menuitemradio"
                                    aria-checked={controller.variantEditKind ===
                                      option.value}
                                    class:active={controller.variantEditKind ===
                                      option.value}
                                    onclick={() => {
                                      controller.variantEditKind =
                                        option.value as typeof controller.variantEditKind;
                                      controller.variantEditValue = "";
                                      variantEditMenuOpen = false;
                                    }}>{option.label}</button
                                  >
                                {/each}
                              </div>
                            {/if}
                          </div>
                          <div class="variant-edit-value-row">
                            {#if controller.variantEditKind === "action"}
                              <select
                                bind:value={controller.variantEditValue}
                                aria-label="Variant route destination"
                              >
                                <option value="">Choose route action</option
                                ><option value="none">No route</option>
                                {#each pageResources as page (page.identity)}<option
                                    value={page.identity}
                                    >{page.name} · {String(
                                      page.value.route ?? "No route",
                                    )}</option
                                  >{/each}
                              </select>
                            {:else if controller.variantEditKind !== "hide"}
                              <input
                                bind:value={controller.variantEditValue}
                                aria-label="Variant text"
                                placeholder={controller.variantEditKind ===
                                "props"
                                  ? "JSON object"
                                  : "Value / label"}
                              />
                            {:else}<span class="variant-edit-hint"
                                >This row will be hidden in the selected
                                variant.</span
                              >{/if}
                            <button
                              type="submit"
                              class="quiet-button"
                              disabled={!controller.variantEditTarget ||
                                (controller.variantEditKind !== "hide" &&
                                  !controller.variantEditValue.trim())}
                              ><Icon name="plus" size={14} /> Add</button
                            >
                          </div>
                        </form>
                      {/if}
                    {/if}
                  {/if}
                  <form
                    class="semantic-add"
                    onsubmit={(event) => {
                      event.preventDefault();
                      const input = event.currentTarget.elements.namedItem(
                        "variant-name",
                      ) as HTMLInputElement;
                      if (input.value.trim()) {
                        void controller.addComponentNamedItem(
                          "variants",
                          input.value,
                        );
                        input.value = "";
                      }
                    }}
                  >
                    <input
                      name="variant-name"
                      aria-label="New variant name"
                      placeholder="Variant name"
                      required
                    />
                    <button type="submit" class="quiet-button"
                      ><Icon name="plus" size={15} /> Add</button
                    >
                  </form>
                </details>
              </section>
            {/if}
            {#if selected.kind === "page"}
              {@const pageNav = derivePageNavigation(
                selected.identity,
                snapshot.resources,
              )}
              {@const pageRefs = selected.references
                .filter((ref) => !ref.startsWith("page:"))
                .map((refId) => ({
                  id: refId,
                  resource: snapshot.resources.find(
                    (r) => r.identity === refId,
                  ),
                }))}
              {@const pageComponentRefs = pageRefs.filter(
                (item) => item.resource?.kind === "component",
              )}
              {@const pageAssetRefs = pageRefs.filter(
                (item) => item.resource?.kind !== "component",
              )}
              {@const pageAccess = controller.pageAccessDraft}
              {@const pageParentFrameId = controller.pageParentFrameId}
              {@const inheritedPageAccess = pageParentFrameId
                ? pageAccess
                : null}
              {#if pageInspectorTab === "overview"}
                <section class="page-spec-summary" aria-label="Page summary">
                  <div class="page-spec-meta-grid">
                    <div>
                      <span class="spec-label">Route</span>
                      {#if selected.value.presentation === "overlay"}
                        <code class="spec-value">Overlay</code>
                      {:else if pageEditingRoute}
                        <input
                          class="page-route-inline-input"
                          bind:value={controller.pageRouteDraft}
                          aria-label="Page route"
                          placeholder="/route"
                          maxlength="180"
                          onblur={() => {
                            void savePageDetails();
                            pageEditingRoute = false;
                          }}
                          onkeydown={(event) => {
                            if (event.key === "Enter")
                              event.currentTarget.blur();
                          }}
                        />
                      {:else}
                        <button
                          type="button"
                          class="route-edit-trigger"
                          onclick={() => (pageEditingRoute = true)}
                          title="Click to edit route"
                        >
                          <code class="spec-value"
                            >{String(selected.value.route ?? "/route")}</code
                          >
                        </button>
                      {/if}
                    </div>
                    {#if pageAccess !== "public"}
                      <div>
                        <span class="spec-label">Access</span>
                        <span class="spec-badge">{pageAccess}</span>
                      </div>
                    {/if}
                  </div>
                  <label class="page-notes-field">
                    <span class="spec-label">Description &amp; notes</span>
                    <textarea
                      bind:value={controller.pagePurposeDraft}
                      aria-label="Page description and notes"
                      placeholder="Describe what this screen does and any key rules..."
                      rows="2"
                      maxlength="500"
                      onblur={() => void savePageDetails()}
                    ></textarea>
                  </label>
                </section>

                <details class="page-spec-section" open>
                  <summary>
                    <span>Composition</span>
                    <span class="count">{pageChildren.length}</span>
                  </summary>
                  {#if pageChildren.length > 0}
                    {@render editCompositionRows(pageChildren, 0)}
                  {:else if !pageAddingElement}
                    <p class="muted">No divs or elements yet.</p>
                  {/if}
                  <div class="component-instance-picker">
                    <input
                      list="page-component-options"
                      bind:value={componentPickerQuery}
                      placeholder="Search or choose component..."
                      aria-label="Search or choose component"
                      oninput={() => {
                        const match = componentChoices.find(
                          (item) =>
                            item.name.toLowerCase() ===
                            componentPickerQuery.toLowerCase(),
                        );
                        componentPickerSelection = match?.key ?? "";
                      }}
                    />
                    <datalist id="page-component-options">
                      {#each componentChoices as choice (choice.key)}
                        <option value={choice.name}
                          >{String(
                            choice.component.value.category ?? "Other",
                          )}</option
                        >
                      {/each}
                    </datalist>
                    <div class="component-instance-picker-actions">
                      <button
                        type="button"
                        class="quiet-button"
                        disabled={!componentPickerSelection}
                        onclick={() =>
                          controller.addComponentToPage(
                            selected.identity,
                            componentPickerSelection,
                          )}
                        ><Icon name="plus" size={14} /> Add component</button
                      >
                      <button
                        type="button"
                        class="quiet-button"
                        onclick={() => {
                          controller.openQuickCreate("component");
                        }}>Create component</button
                      >
                    </div>
                  </div>
                </details>

                <PageRouteStatesInspector
                  {selected}
                  resources={snapshot.resources}
                  onPatch={(patch) => controller.saveResourcePatch(patch)}
                  onNavigate={navigateResource}
                />
              {:else if pageInspectorTab === "instructions"}
                <section
                  class="page-spec-section page-spec-panel"
                  aria-label="Page instructions"
                >
                  <h4>Developer instructions</h4>
                  <p class="instruction-save-hint" role="status">
                    Changes save automatically.
                  </p>
                  {#each promptItems() as prompt, index (`page-prompt-${index}`)}
                    <div class="prompt-item">
                      <div class="prompt-item-heading">
                        <strong>Instruction {index + 1}</strong><button
                          type="button"
                          class="quiet-button"
                          aria-label={`Remove page instruction ${index + 1}`}
                          title="Remove instruction"
                          onclick={() => removePrompt(index)}
                          ><Icon name="trash" size={15} /></button
                        >
                      </div>
                      <textarea
                        class="theme-overrides"
                        value={prompt}
                        aria-label={`Page instruction ${index + 1}`}
                        placeholder="Instructions for implementing this page"
                        rows="3"
                        oninput={(event) => {
                          updatePrompt(index, event.currentTarget.value);
                          schedulePromptSave();
                        }}
                        onblur={flushPromptSave}
                      ></textarea>
                    </div>
                  {/each}
                  <button
                    type="button"
                    class="quiet-button prompt-add"
                    onclick={addPrompt}
                    ><Icon name="plus" size={15} /> Add instruction</button
                  >
                </section>
              {:else if pageInspectorTab === "relations"}
                <details class="page-spec-section" open>
                  <summary
                    ><span>Resources</span><span class="count"
                      >{pageRefs.length}</span
                    ></summary
                  >
                  {#if pageRefs.length > 0}
                    {#if pageComponentRefs.length > 0}
                      <span class="spec-label">Components</span>
                      <ul class="page-spec-list">
                        {#each pageComponentRefs as item (item.id)}
                          <li>
                            <button
                              type="button"
                              class="link-button"
                              onclick={() => navigateResource(item.id)}
                              >{item.resource?.name ?? item.id}</button
                            ><span class="spec-badge component">Component</span>
                          </li>
                        {/each}
                      </ul>
                    {/if}
                    {#if pageAssetRefs.length > 0}
                      <span class="spec-label">Assets &amp; Tokens</span>
                      <ul class="page-spec-list">
                        {#each pageAssetRefs as item (item.id)}
                          <li>
                            <button
                              type="button"
                              class="link-button"
                              onclick={() => navigateResource(item.id)}
                              >{item.resource?.name ?? item.id}</button
                            ><span class="spec-badge"
                              >{item.resource?.kind ?? "Asset"}</span
                            >
                          </li>
                        {/each}
                      </ul>
                    {/if}
                  {:else}<p class="muted">
                      No attached components or assets.
                    </p>{/if}
                </details>
                {#if pageNav.incoming.length || pageNav.outgoing.length}
                  <section
                    class="page-spec-section page-spec-panel"
                    aria-label="Page navigation"
                  >
                    <h4>Incoming navigation ({pageNav.incoming.length})</h4>
                    {#if pageNav.incoming.length > 0}
                      <ul class="page-spec-list">
                        {#each pageNav.incoming as link (link.identity + ":" + (link.viaComponent ?? ""))}
                          <li>
                            <button
                              type="button"
                              class="link-button"
                              onclick={() => navigateResource(link.identity)}
                              >{link.name}</button
                            >
                            <span class="spec-badge"
                              >{link.viaComponent
                                ? `via ${link.viaComponent}`
                                : "Incoming"}</span
                            >
                          </li>
                        {/each}
                      </ul>
                    {/if}

                    <h4>Outgoing navigation ({pageNav.outgoing.length})</h4>
                    {#if pageNav.outgoing.length > 0}
                      <ul class="page-spec-list">
                        {#each pageNav.outgoing as link (link.identity + ":" + (link.viaComponent ?? ""))}
                          <li>
                            <button
                              type="button"
                              class="link-button"
                              onclick={() => navigateResource(link.identity)}
                              >{link.name}</button
                            >
                            <span class="spec-badge"
                              >{link.viaComponent
                                ? `via ${link.viaComponent}`
                                : link.kind === "open"
                                  ? "Overlay"
                                  : "Outgoing"}</span
                            >
                          </li>
                        {/each}
                      </ul>
                    {/if}
                  </section>
                {/if}

                <details class="page-spec-section" open>
                  <summary>
                    <span>Interactions</span>
                    <span class="count">{pageInteractions.length}</span>
                  </summary>
                  {#if pageInteractions.length > 0}
                    <ul class="page-spec-list">
                      {#each pageInteractions as interaction, idx (`int-${idx}`)}
                        {@const action =
                          blueprintInteractionAction(interaction)}
                        {@const sourceLabel =
                          pageInteractionSources.find(
                            (s) => s.id === interaction.source,
                          )?.label ??
                          String(
                            interaction.source ??
                              interaction.id ??
                              `Interaction ${idx + 1}`,
                          )}
                        <li
                          title={typeof interaction.source === "string"
                            ? interaction.source
                            : undefined}
                        >
                          <div>
                            <strong>{sourceLabel}</strong>
                            <small
                              >{String(interaction.event ?? "activate")} → {String(
                                action.type ?? "unconfigured",
                              )}</small
                            >
                          </div>
                          <button
                            type="button"
                            class="quiet-button"
                            aria-label="Remove interaction"
                            onclick={() => void deletePageInteraction(idx)}
                            ><Icon name="close" size={15} /></button
                          >
                        </li>
                      {/each}
                    </ul>
                  {:else if !pageAddingInteraction}
                    <p class="muted">No page-level interactions.</p>
                  {/if}
                  {#if pageInteractionSources.length > 0}
                    <button
                      type="button"
                      class="quiet-button"
                      onclick={() =>
                        (pageAddingInteraction = !pageAddingInteraction)}
                      aria-label={pageAddingInteraction
                        ? "Cancel add interaction"
                        : "Add interaction"}
                      title={pageAddingInteraction
                        ? "Cancel"
                        : "Add interaction"}
                      ><Icon
                        name={pageAddingInteraction ? "close" : "plus"}
                        size={15}
                      /></button
                    >
                    {#if pageAddingInteraction}
                      <div class="interaction-create">
                        <label
                          >Source<select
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
                        {#if newInteractionAction === "navigate"}
                          <label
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
                          >
                        {/if}
                        {#if newInteractionAction === "request"}
                          <label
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
                          >
                        {/if}
                        <button
                          type="button"
                          class="quiet-button"
                          disabled={!newInteractionSource ||
                            (newInteractionAction === "navigate" &&
                              !newInteractionTarget) ||
                            (newInteractionAction === "request" &&
                              !newInteractionTarget)}
                          onclick={() => {
                            void addPageInteraction();
                            pageAddingInteraction = false;
                          }}>Add interaction</button
                        >
                      </div>
                    {/if}
                  {/if}
                </details>
              {:else}
                <section
                  class="page-spec-section page-spec-panel"
                  aria-label="Advanced page spec"
                >
                  <label
                    >Page states JSON
                    <div class="json-editor-shell">
                      <pre
                        bind:this={statesJsonHighlight}
                        class="json-highlight"
                        aria-hidden="true">{@html highlightJson(
                          controller.pageStatesDraft,
                        )}</pre>
                      <textarea
                        class="theme-overrides json-textarea"
                        bind:value={controller.pageStatesDraft}
                        spellcheck="false"
                        onscroll={(event) =>
                          syncJsonScroll(event, statesJsonHighlight)}
                      ></textarea>
                    </div>
                    {#if jsonParseError(controller.pageStatesDraft)}<small
                        class="json-error"
                        role="alert"
                        >{jsonParseError(controller.pageStatesDraft)}</small
                      >{/if}</label
                  >
                  <button
                    type="button"
                    class="quiet-button json-format"
                    onclick={() => formatPageJsonDraft("pageStatesDraft")}
                    >Format JSON</button
                  >
                  <label class="page-access-setting">
                    Access {#if inheritedPageAccess}<span class="spec-badge"
                        >Inherited: {inheritedPageAccess}</span
                      >{/if}
                    <select
                      bind:value={controller.pageAccessDraft}
                      aria-label="Page access"
                      disabled={!!pageParentFrameId}
                      onchange={() => void savePageDetails()}
                    >
                      <option value="public">Public</option>
                      <option value="authenticated">Authenticated</option>
                      <option value="restricted">Restricted</option>
                    </select>
                  </label>
                  <label
                    >Ordered composition JSON
                    <div class="json-editor-shell">
                      <pre
                        bind:this={compositionJsonHighlight}
                        class="json-highlight"
                        aria-hidden="true">{@html highlightJson(
                          controller.compositionDraft,
                        )}</pre>
                      <textarea
                        class="theme-overrides json-textarea"
                        bind:value={controller.compositionDraft}
                        spellcheck="false"
                        onscroll={(event) =>
                          syncJsonScroll(event, compositionJsonHighlight)}
                      ></textarea>
                    </div>
                    {#if jsonParseError(controller.compositionDraft)}<small
                        class="json-error"
                        role="alert"
                        >{jsonParseError(controller.compositionDraft)}</small
                      >{/if}</label
                  >
                  <button
                    type="button"
                    class="quiet-button json-format"
                    onclick={() => formatPageJsonDraft("compositionDraft")}
                    >Format JSON</button
                  >
                  <label
                    >Declarative interactions JSON
                    <div class="json-editor-shell">
                      <pre
                        bind:this={interactionsJsonHighlight}
                        class="json-highlight"
                        aria-hidden="true">{@html highlightJson(
                          controller.interactionsDraft,
                        )}</pre>
                      <textarea
                        class="theme-overrides json-textarea"
                        bind:value={controller.interactionsDraft}
                        spellcheck="false"
                        onscroll={(event) =>
                          syncJsonScroll(event, interactionsJsonHighlight)}
                      ></textarea>
                    </div>
                    {#if jsonParseError(controller.interactionsDraft)}<small
                        class="json-error"
                        role="alert"
                        >{jsonParseError(controller.interactionsDraft)}</small
                      >{/if}</label
                  >
                  <button
                    type="button"
                    class="quiet-button json-format"
                    onclick={() => formatPageJsonDraft("interactionsDraft")}
                    >Format JSON</button
                  >
                  <div class="advanced-save-bar">
                    <button
                      type="button"
                      class="primary-button compact"
                      disabled={Boolean(
                        jsonParseError(controller.pageStatesDraft) ||
                        jsonParseError(controller.compositionDraft) ||
                        jsonParseError(controller.interactionsDraft),
                      )}
                      onclick={() => void savePageAdvancedChanges()}
                      >Save changes</button
                    >
                  </div>
                </section>
              {/if}
            {/if}
            {#if selected.kind === "component"}
              {#if componentInspectorTab === "overview"}
                {@const events = Array.isArray(selected.value.events)
                  ? selected.value.events
                  : []}
                <section
                  class="composition component-elements"
                  aria-label="Component elements"
                >
                  <details open>
                    <summary
                      >Elements <span>{pageChildren.length}</span></summary
                    >
                    {@render editCompositionRows(pageChildren, 0)}
                    <button
                      type="button"
                      class="component-add-element"
                      onclick={() =>
                        controller.openBoardElement(selected.identity)}
                      ><Icon name="plus" size={15} /> Add element</button
                    >
                    {#if componentResources.some((item) => item.identity !== selected.identity)}
                      <form
                        class="add-button-form"
                        onsubmit={(event) => {
                          event.preventDefault();
                          void controller.addComponentInstance(
                            controller.newComponentTarget,
                          );
                        }}
                      >
                        <select
                          bind:value={controller.newComponentTarget}
                          aria-label="Add nested component"
                        >
                          <option value="">Nest component…</option>
                          {#each componentChoices.filter((item) => item.component.identity !== selected.identity) as comp (comp.key)}
                            <option value={comp.key}>{comp.name}</option>
                          {/each}
                        </select>
                        <button
                          type="submit"
                          class="quiet-button"
                          disabled={!controller.newComponentTarget}
                          >Add component</button
                        >
                      </form>
                    {/if}
                  </details>
                  <details class="component-interactions" open>
                    <summary>Interactions <span>{events.length}</span></summary>
                    {#if events.length > 0}
                      {#each events as event, index (`${index}-${String((event as Record<string, unknown>)?.id ?? event)}`)}
                        <div class="component-event-row">
                          <Icon name="connect" size={15} />
                          <span
                            >{typeof event === "string"
                              ? event
                              : String(
                                  (event as Record<string, unknown>)?.name ??
                                    (event as Record<string, unknown>)?.type ??
                                    `Interaction ${index + 1}`,
                                )}</span
                          >
                        </div>
                      {/each}
                    {/if}
                  </details>
                </section>
              {:else if componentInspectorTab === "instructions"}
                <section
                  class="page-spec-section page-spec-panel"
                  aria-label="Component instructions"
                >
                  <h4>Developer instructions</h4>
                  <p class="instruction-save-hint" role="status">
                    Changes save automatically.
                  </p>
                  {#each promptItems() as prompt, index (`component-prompt-${index}`)}
                    <div class="prompt-item">
                      <div class="prompt-item-heading">
                        <strong>Instruction {index + 1}</strong><button
                          type="button"
                          class="quiet-button"
                          aria-label={`Remove component instruction ${index + 1}`}
                          title="Remove instruction"
                          onclick={() => removePrompt(index)}
                          ><Icon name="trash" size={15} /></button
                        >
                      </div>
                      <textarea
                        class="theme-overrides"
                        value={prompt}
                        aria-label={`Component instruction ${index + 1}`}
                        placeholder="Instructions for implementing this component"
                        rows="3"
                        oninput={(event) => {
                          updatePrompt(index, event.currentTarget.value);
                          schedulePromptSave();
                        }}
                        onblur={flushPromptSave}
                      ></textarea>
                    </div>
                  {/each}
                  <button
                    type="button"
                    class="quiet-button prompt-add"
                    onclick={addPrompt}
                    ><Icon name="plus" size={15} /> Add instruction</button
                  >
                </section>
              {:else if componentInspectorTab === "advanced"}
                <section class="composition" aria-label="Component states">
                  {#each ["states"] as field (field)}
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
                        {#if field === "variants"}
                          {@const variantId =
                            typeof item === "string"
                              ? item
                              : String(
                                  (item as Record<string, unknown>)?.id ?? "",
                                )}
                          {@const variantSites = variantId
                            ? componentVariantUseSites(
                                selected.id,
                                variantId,
                                snapshot.resources,
                              )
                            : []}
                          {#if variantSites.length > 0}
                            <div class="variant-use-sites">
                              {#each variantSites as site (`${site.resourceIdentity}-${site.rowId}`)}
                                <button
                                  type="button"
                                  class="link-button"
                                  title={`Open instance ${site.rowId}`}
                                  onclick={() =>
                                    navigateResource(site.resourceIdentity)}
                                  >{site.resourceName} · {site.rowLabel.startsWith(
                                    "instance-",
                                  )
                                    ? "Instance"
                                    : site.rowLabel}{site.visibilityCondition
                                    ? ` (if ${site.visibilityCondition})`
                                    : ""}</button
                                >
                              {/each}
                            </div>
                          {/if}
                        {/if}
                      {/each}
                      {#if field === "variants" && items.length}
                        <label class="variant-outline-label"
                          >Variant outline<select
                            bind:value={controller.variantEditIndex}
                            ><option value={-1}>Choose variant</option
                            >{#each items as item, index (index)}<option
                                value={index}
                                >{typeof item === "string"
                                  ? item
                                  : String(
                                      (item as Record<string, unknown>)?.name ??
                                        (item as Record<string, unknown>)?.id ??
                                        "Unnamed",
                                    )}</option
                              >{/each}</select
                          ></label
                        >
                        {#if controller.variantEditIndex >= 0}
                          {#if controller.variantEdits === null}<p>
                              This variant has edits that cannot be changed
                              here.
                            </p>{:else}
                            {#if controller.variantUnresolved.length}<p
                                role="alert"
                              >
                                {controller.variantUnresolved.length} variant edit(s)
                                could not be applied. Review or reset them.
                              </p>{/if}
                            <ul class="variant-outline-list">
                              {#each controller.variantEditRows as row (row.id)}<li
                                  style:margin-left={`${row.depth * 12}px`}
                                >
                                  {row.label}
                                </li>{/each}
                            </ul>
                            {#each controller.variantEdits as edit, index (index)}
                              {@const editRecord =
                                edit && typeof edit === "object"
                                  ? (edit as Record<string, unknown>)
                                  : null}
                              {@const editType = String(editRecord?.type ?? "")}
                              {@const editTarget = String(
                                editRecord?.target ?? "",
                              )}
                              {@const editTargetLabel =
                                controller.variantEditRows.find(
                                  (row) => row.id === editTarget,
                                )?.label ?? "Unknown row"}
                              {@const editKindLabel =
                                editType === "update"
                                  ? "Label override"
                                  : editType === "props"
                                    ? "Props override"
                                    : editType === "action"
                                      ? "Route action"
                                      : editType === "hide"
                                        ? "Hidden"
                                        : editType === "insertAfter"
                                          ? "Added text"
                                          : "Unsupported override"}
                              <div class="semantic-item variant-override-item">
                                <span>{editTargetLabel} · {editKindLabel}</span>
                                <button
                                  type="button"
                                  class="variant-override-remove"
                                  aria-label={`Remove ${editTargetLabel} ${editKindLabel.toLowerCase()}`}
                                  title="Remove override"
                                  onclick={() =>
                                    void controller.resetVariantEdit(index)}
                                  ><Icon name="close" size={15} /></button
                                >
                              </div>
                            {/each}
                            <form
                              class="semantic-add variant-edit-form"
                              onsubmit={(event) => {
                                event.preventDefault();
                                void controller.appendVariantEdit();
                              }}
                            >
                              <select
                                bind:value={controller.variantEditTarget}
                                class="variant-edit-target"
                                aria-label="Variant target"
                                ><option value="">Choose row</option
                                >{#each controller.variantEditRows as row (row.id)}<option
                                    value={row.id}>{row.label}</option
                                  >{/each}</select
                              >
                              <div class="variant-edit-kind-picker">
                                <button
                                  type="button"
                                  class="variant-edit-kind-trigger"
                                  aria-label="Variant edit"
                                  aria-haspopup="menu"
                                  aria-expanded={variantEditMenuOpen}
                                  onclick={() =>
                                    (variantEditMenuOpen =
                                      !variantEditMenuOpen)}
                                >
                                  {controller.variantEditKind === "update"
                                    ? "Override label"
                                    : controller.variantEditKind === "props"
                                      ? "Override props"
                                      : controller.variantEditKind === "action"
                                        ? "Set route action"
                                        : controller.variantEditKind === "hide"
                                          ? "Hide row"
                                          : "Add text after"}
                                  <Icon name="chevron-down" size={12} />
                                </button>
                                {#if variantEditMenuOpen}
                                  <div
                                    class="variant-edit-kind-menu"
                                    role="menu"
                                    aria-label="Override type"
                                  >
                                    {#each [{ value: "update", label: "Override label" }, { value: "props", label: "Override props" }, { value: "action", label: "Set route action" }, { value: "hide", label: "Hide row" }, { value: "insertAfter", label: "Add text after" }] as option (option.value)}
                                      <button
                                        type="button"
                                        role="menuitemradio"
                                        aria-checked={controller.variantEditKind ===
                                          option.value}
                                        class:active={controller.variantEditKind ===
                                          option.value}
                                        onclick={() => {
                                          controller.variantEditKind =
                                            option.value as typeof controller.variantEditKind;
                                          controller.variantEditValue = "";
                                          variantEditMenuOpen = false;
                                        }}>{option.label}</button
                                      >
                                    {/each}
                                  </div>
                                {/if}
                              </div>
                              <div class="variant-edit-value-row">
                                {#if controller.variantEditKind === "action"}
                                  <select
                                    bind:value={controller.variantEditValue}
                                    aria-label="Variant route destination"
                                  >
                                    <option value="">Choose route action</option
                                    >
                                    <option value="none">No route</option>
                                    {#each pageResources as page (page.identity)}
                                      <option value={page.identity}
                                        >{page.name} · {String(
                                          page.value.route ?? "No route",
                                        )}</option
                                      >
                                    {/each}
                                  </select>
                                {:else if controller.variantEditKind !== "hide"}
                                  <input
                                    bind:value={controller.variantEditValue}
                                    aria-label="Variant text"
                                    placeholder={controller.variantEditKind ===
                                    "props"
                                      ? "JSON object"
                                      : "Value / label"}
                                  />
                                {:else}
                                  <span class="variant-edit-hint"
                                    >This row will be hidden in the selected
                                    variant.</span
                                  >
                                {/if}
                                <button
                                  type="submit"
                                  class="quiet-button"
                                  disabled={!controller.variantEditTarget ||
                                    (controller.variantEditKind !== "hide" &&
                                      !controller.variantEditValue.trim())}
                                  ><Icon name="plus" size={14} /> Add</button
                                >
                              </div>
                            </form>
                          {/if}
                        {/if}
                      {/if}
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
                </section>
              {/if}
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
                  aria-label="Save token"
                  title="Save token"
                  onclick={() => void saveTokenValue()}
                  ><Icon name="save" size={15} /></button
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
                  aria-label="Save theme overrides"
                  title="Save theme overrides"
                  ><Icon name="save" size={15} /></button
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
                  aria-label="Save relationship"
                  title="Save relationship"
                  ><Icon name="save" size={15} /></button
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
                    aria-label="Save metadata"
                    title="Save metadata"><Icon name="save" size={15} /></button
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
            {#if selected.kind === "flow"}
              <FlowInspector
                {selected}
                resources={snapshot.resources}
                onPatch={(patch) => controller.saveResourcePatch(patch)}
                onNavigate={navigateResource}
              />
            {/if}
            {#if selected.kind === "data" || selected.kind === "model"}
              {@const sites = dataUseSites(
                selected.identity,
                snapshot.resources,
              )}
              <details class="page-spec-section" open>
                <summary
                  ><span>Read &amp; write use sites</span><span class="count"
                    >{sites.length}</span
                  ></summary
                >
                {#if sites.length > 0}
                  <ul class="page-spec-list">
                    {#each sites as site (`${site.actorIdentity}-${site.stepId ?? ""}-${site.role}`)}
                      <li>
                        <button
                          type="button"
                          class="link-button"
                          onclick={() => navigateResource(site.actorIdentity)}
                        >
                          {site.actorName}{#if site.stepLabel}
                            · {site.stepLabel}{/if}
                        </button>
                        <span class="spec-badge">{site.role}</span>
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <p class="muted">No documented readers or writers yet.</p>
                {/if}
              </details>
            {/if}
            {#if selected.kind === "endpoint"}
              {@const epDeps = resourceDataDependencies(
                selected,
                snapshot.resources,
              )}
              <details class="page-spec-section" open>
                <summary
                  ><span>Data dependencies</span><span class="count"
                    >{epDeps.length}</span
                  ></summary
                >
                {#if epDeps.length > 0}
                  <ul class="page-spec-list">
                    {#each epDeps as dep (`${dep.targetIdentity}-${dep.role}`)}
                      <li>
                        <button
                          type="button"
                          class="link-button"
                          onclick={() => navigateResource(dep.targetIdentity)}
                        >
                          {snapshot.resources.find(
                            (r) => r.identity === dep.targetIdentity,
                          )?.name ?? dep.targetIdentity}
                        </button>
                        <span class="spec-badge">{dep.role}</span>
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <p class="muted">No data references documented.</p>
                {/if}
              </details>
            {/if}
            {#if genericResourceEditor}
              <section class="composition" aria-label="Resource field editor">
                <div class="composition-heading">
                  <div>
                    <p class="eyebrow">RESOURCE FIELDS</p>
                    <h3>{selected.kind} specification</h3>
                  </div>
                </div>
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
                  aria-label="Save resource fields"
                  title="Save resource fields"
                  ><Icon name="save" size={15} /></button
                >
              </section>
            {/if}
            {#if (selected.kind === "component" && componentInspectorTab === "relations") || (selected.kind !== "component" && selected.kind !== "page")}
              {#if selected.kind === "component" && controller.inspectorReferenceGroups.length === 0 && (snapshot.reverseReferences[selected.identity]?.length ?? 0) === 0}
                <p class="component-empty-hint">No related resources yet.</p>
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
                  {#each snapshot.reverseReferences[selected.identity] ?? [] as identity (identity)}
                    {@const resource = snapshot.resources.find(
                      (item) => item.identity === identity,
                    )}
                    <button
                      type="button"
                      class="reference-pill"
                      title={identity}
                      onclick={() => navigateResource(identity)}
                      >{resource?.name ?? "Unavailable resource"}</button
                    >
                  {/each}
                </div>
              {/if}
            {/if}
            {#if selected.kind !== "component" && selected.kind !== "page"}
              <details class="resource-source-details">
                <summary>View source JSON</summary>
                <pre><code>{JSON.stringify(selected.value, null, 2)}</code
                  ></pre>
              </details>
            {/if}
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
        <h1>Graphite</h1>
        <button
          type="button"
          class="primary-button"
          onclick={() => void openSelectedDirectory()}
          ><Icon name="folder-open" size={16} />Open project</button
        >
        <details class="start-create">
          <summary>Create project</summary>
          <label class="form-label"
            >Project name<input
              bind:value={controller.name}
              maxlength="120"
              placeholder="Polebook"
            /></label
          >
          <button
            type="button"
            class="secondary-button"
            disabled={!name.trim() || !id}
            onclick={() => void prepareNewVault()}>Choose folder</button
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
        </details>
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
          {#each commandResults as result, index (result.id)}
            <button
              type="button"
              role="option"
              aria-selected={controller.commandIndex === index}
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
  {#if boardRowMenu && snapshot}
    {@const rowMenu = boardRowMenu}
    <button
      type="button"
      class="context-menu-dismiss"
      aria-label="Close row actions"
      onclick={() => (boardRowMenu = null)}
    ></button>
    <div
      class="atlas-context-menu"
      role="menu"
      tabindex="-1"
      aria-label={`Actions for ${rowMenu.label}`}
      style:left={`${Math.max(8, Math.min(rowMenu.x, window.innerWidth - 220))}px`}
      style:top={`${Math.max(8, Math.min(rowMenu.y, window.innerHeight - 310))}px`}
      onkeydown={handleBoardRowMenuKey}
    >
      {#if !rowMenu.templateOwner}<button
          id="board-row-menu-first"
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            navigateResource(rowMenu.identity);
          }}>Edit details</button
        >{/if}
      {#if rowMenu.kind === "collection"}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openCollectionEditor(rowMenu.identity, rowMenu.rowId);
          }}>Edit collection</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openExtraction(
              rowMenu.identity,
              rowMenu.rowId,
              `${rowMenu.label} item`,
              "template",
            );
          }}>Extract item template</button
        >
      {:else if rowMenu.templateOwner}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openCollectionEditor(
              rowMenu.identity,
              rowMenu.templateOwner!,
            );
          }}>Edit collection</button
        >
      {/if}
      {#if !rowMenu.templateOwner && ["div", "section", "group"].includes(rowMenu.kind)}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openExtraction(
              rowMenu.identity,
              rowMenu.rowId,
              rowMenu.label,
            );
          }}>Extract component</button
        >
      {/if}
      {#if selectedBoardRows?.identity === rowMenu.identity && selectedBoardRows.templateOwner === rowMenu.templateOwner && selectedBoardRows.ids.length > 1 && selectedBoardRows.ids.includes(rowMenu.rowId)}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const ids = selectedBoardRows?.ids ?? [];
            boardRowMenu = null;
            controller.openExtraction(
              rowMenu.identity,
              rowMenu.rowId,
              `${ids.length} selected rows`,
              rowMenu.templateOwner ? "templateRows" : "row",
              ids,
            );
          }}>Extract selected rows</button
        >
      {/if}
      {#if rowMenu.kind === "component"}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openBoardComponentDefinition(
              rowMenu.identity,
              rowMenu.rowId,
            );
          }}>Open definition</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openVariantEditor(rowMenu.identity, rowMenu.rowId);
          }}>Set variant</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openOverrideEditor(rowMenu.identity, rowMenu.rowId);
          }}>Edit overrides</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openOverrideEditor(
              rowMenu.identity,
              rowMenu.rowId,
              "slot",
            );
          }}>Edit slot overrides</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            controller.openOverrideEditor(
              rowMenu.identity,
              rowMenu.rowId,
              "state",
            );
          }}>Bind state</button
        >
      {/if}
      {#each [{ label: "Duplicate", operation: "duplicate" }, { label: "Move up", operation: "up" }, { label: "Move down", operation: "down" }, { label: "Indent", operation: "indent" }, { label: "Outdent", operation: "outdent" }, { label: "Delete", operation: "remove" }] as item}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            boardRowMenu = null;
            void controller.editBoardRow(
              rowMenu.identity,
              rowMenu.rowId,
              item.operation as
                "duplicate" | "up" | "down" | "indent" | "outdent" | "remove",
            );
          }}>{item.label}</button
        >
      {/each}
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
        {@const contextResource = snapshot.resources.find(
          (item) => item.identity === contextMenu?.identity,
        )}
        {#if contextResource && controller.canDeleteResource(contextResource.identity)}
          <button
            type="button"
            role="menuitem"
            onclick={() => {
              const identity = contextMenu?.identity;
              contextMenu = null;
              if (identity) void deleteSelectedResource(identity);
            }}>Delete {contextResource.kind}</button
          >
        {/if}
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
        {#if atlasScope === "overview"}
          <button
            type="button"
            role="menuitem"
            disabled={!controller.canArrangeBoard}
            onclick={() => {
              contextMenu = null;
              void controller.previewBoardArrangement();
            }}>Auto Arrange</button
          >
        {/if}
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const boardPoint = contextMenu?.boardPoint;
            contextMenu = null;
            controller.openQuickCreate("page", boardPoint);
          }}>Create page</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const boardPoint = contextMenu?.boardPoint;
            contextMenu = null;
            controller.openQuickCreate("overlay", boardPoint);
          }}>Create overlay</button
        >
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            const boardPoint = contextMenu?.boardPoint;
            contextMenu = null;
            controller.openQuickCreate("component", boardPoint);
          }}>Create component</button
        >
      {/if}
    </div>
  {/if}
  {#if controller.arrangementOpen}
    <dialog
      class="quick-create-dialog arrange-preview"
      aria-labelledby="arrange-title"
      bind:this={arrangeDialog}
      oncancel={(event) => {
        event.preventDefault();
        controller.cancelBoardArrangement();
      }}
    >
      <div class="quick-create-heading">
        <h2 id="arrange-title">Auto Arrange preview</h2>
      </div>
      <div class="quick-create-actions">
        <button
          type="button"
          class="secondary-button"
          disabled={controller.arrangingBoard}
          onclick={controller.cancelBoardArrangement}>Cancel</button
        >
        <button
          type="button"
          class="primary-button compact"
          disabled={controller.arrangingBoard}
          onclick={() => void controller.applyBoardArrangement()}
        >
          {controller.arrangingBoard ? "Applying…" : "Apply layout"}
        </button>
      </div>
    </dialog>
  {/if}
  {#if quickCreateOpen && snapshot}
    <div class="quick-create-backdrop" role="presentation">
      <div
        class="quick-create-dialog"
        role="dialog"
        tabindex="-1"
        aria-modal="true"
        aria-labelledby="quick-create-title"
        onkeydown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            controller.cancelQuickCreate();
            return;
          }
          if (event.key !== "Tab") return;
          const focusable = [
            ...event.currentTarget.querySelectorAll<HTMLElement>(
              "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])",
            ),
          ];
          const first = focusable[0];
          const last = focusable.at(-1);
          if (event.shiftKey && document.activeElement === first) {
            event.preventDefault();
            last?.focus();
          } else if (!event.shiftKey && document.activeElement === last) {
            event.preventDefault();
            first?.focus();
          }
        }}
      >
        <form
          class="quick-create-form"
          onsubmit={(event) => {
            event.preventDefault();
            void createResource();
          }}
        >
          <div class="quick-create-heading">
            <div>
              <span class="eyebrow">NEW RESOURCE</span>
              <h2 id="quick-create-title">
                Create {controller.newResourceKind}
              </h2>
            </div>
            <button
              type="button"
              class="inspector-close"
              aria-label="Cancel resource creation"
              onclick={controller.cancelQuickCreate}><Icon name="close" size={15} /></button
            >
          </div>
          <label>
            Name
            <input
              bind:this={controller.quickCreateNameInput}
              bind:value={controller.newResourceName}
              maxlength="120"
              placeholder="Give this resource a name"
            />
          </label>
          {#if controller.newResourceKind === "page"}
            <label>
              Route (optional)
              <input
                bind:value={controller.newResourceRoute}
                placeholder="/route"
                maxlength="180"
              />
            </label>
          {/if}
          <div class="quick-create-actions">
            <button
              type="button"
              class="quiet-button"
              onclick={controller.cancelQuickCreate}>Cancel</button
            >
            <button
              type="submit"
              class="primary-button compact"
              disabled={!controller.newResourceName.trim() ||
                !controller.newResourceId}>Create</button
            >
          </div>
        </form>
      </div>
    </div>
  {/if}
  {#if controller.boardElementTarget && !conflictReview && snapshot}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog"
        aria-label="Add composition element"
        onsubmit={(event) => {
          event.preventDefault();
          void controller.createBoardElement();
        }}
      >
        <div class="quick-create-heading">
          <h2>Add element</h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Cancel element creation"
            disabled={controller.boardElementSaving}
            onclick={() => (controller.boardElementTarget = "")}><Icon name="close" size={15} /></button
          >
        </div>
        <label
          >Find element type<input
            bind:value={controller.boardElementQuery}
            placeholder="Search types"
          /></label
        >
        <label
          >Type
          <select bind:value={controller.boardElementKind}>
            {#each controller.boardElementOptions as [value, label] (value)}
              <option {value}>{label}</option>
            {/each}
          </select>
        </label>
        {#if controller.boardElementOptions.length === 0}<p>
            No matching element types.
          </p>{/if}
        <label
          >Name
          <input
            bind:this={controller.boardElementInput}
            bind:value={controller.boardElementName}
            maxlength="160"
          />
        </label>
        {#if controller.boardElementKind === "component"}
          <label
            >Component
            <select bind:value={controller.boardElementComponent}>
              <option value="">Choose a component</option>
              {#each componentChoices as choice (choice.key)}
                <option value={choice.key}>{choice.name}</option>
              {/each}
            </select>
          </label>
        {/if}
        {#if controller.boardElementKind === "image" || controller.boardElementKind === "svg"}
          <label>
            Asset
            <select
              bind:value={controller.boardElementAsset}
              aria-label="Image or SVG asset"
            >
              <option value="">Choose an asset</option>
              {#each assetResources.filter( (asset) => (controller.boardElementKind === "svg" ? isSvgAsset(asset) : isImageAsset(asset)) ) as asset (asset.identity)}
                <option value={asset.identity}>{asset.name}</option>
              {/each}
            </select>
          </label>
        {/if}
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.boardElementSaving}
            onclick={() => (controller.boardElementTarget = "")}>Cancel</button
          >
          <button
            type="submit"
            class="primary-button compact"
            disabled={controller.boardElementSaving ||
              !controller.boardElementKind ||
              !controller.boardElementName.trim() ||
              (controller.boardElementKind === "component" &&
                !controller.boardElementComponent) ||
              (["image", "svg"].includes(controller.boardElementKind) &&
                !controller.boardElementAsset)}>Add</button
          >
        </div>
      </form>
    </div>
  {/if}
  {#if controller.extraction && !conflictReview && snapshot}
    {@const draft = controller.extraction}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog"
        aria-label="Extract component"
        onsubmit={(event) => {
          event.preventDefault();
          void controller.saveExtraction();
        }}
      >
        <div class="quick-create-heading">
          <h2>Extract component</h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Close extraction"
            disabled={controller.extractionSaving}
            onclick={controller.closeExtraction}><Icon name="close" size={15} /></button
          >
        </div>
        <label
          >Name<input
            bind:this={controller.extractionInput}
            bind:value={draft.name}
            maxlength="120"
            disabled={controller.extractionSaving}
          /></label
        >
        <p>
          Source: {snapshot.resources.find(
            (item) => item.identity === draft.identity,
          )?.name ?? draft.identity} · {draft.label}
        </p>
        <p>
          {draft.mode === "template"
            ? "The item template contents will be replaced by a component instance."
            : "The selected row will be replaced in its current position by a component instance."}
        </p>
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.extractionSaving}
            onclick={controller.closeExtraction}>Cancel</button
          ><button
            type="submit"
            class="primary-button compact"
            disabled={controller.extractionSaving || !draft.name.trim()}
            >Extract</button
          >
        </div>
      </form>
    </div>
  {/if}
  {#if controller.overrideEditor && !conflictReview && snapshot}
    {@const editor = controller.overrideEditor}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog override-dialog"
        aria-label={editor.category === "slot"
          ? "Edit component slot override"
          : editor.category === "state"
            ? "Bind component state"
            : "Edit component prop override"}
        onsubmit={(event) => {
          event.preventDefault();
          void controller.saveOverrideEditor();
        }}
      >
        <div class="quick-create-heading">
          <h2>Edit {editor.category} override</h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Close override editor"
            disabled={controller.overrideSaving}
            onclick={controller.closeOverrideEditor}><Icon name="close" size={15} /></button
          >
        </div>
        {#if controller.overrideOptions.length}
          <label
            >{editor.category === "slot"
              ? "Slot"
              : editor.category === "state"
                ? "Component state"
                : "Prop"}<select
              value={editor.prop}
              disabled={controller.overrideSaving}
              onchange={(event) => {
                if (!controller.selectOverrideProp(event.currentTarget.value))
                  event.currentTarget.value = editor.prop;
              }}
              >{#each controller.overrideOptions as prop (prop.name)}<option
                  value={prop.name}>{prop.name} · {prop.type}</option
                >{/each}</select
            ></label
          >
          {@const selectedProp = controller.overrideOptions.find(
            (prop) => prop.name === editor.prop,
          )}
          {#if editor.category !== "state"}<p>
              Base default: {selectedProp?.inherited === undefined
                ? "Not specified"
                : JSON.stringify(selectedProp.inherited)}
            </p>{/if}
          <label class="collection-state-choice"
            ><input
              type="checkbox"
              bind:checked={editor.reset}
              disabled={controller.overrideSaving}
            /> Reset override</label
          >
          {#if !editor.reset}
            {#if editor.category === "state"}
              <label
                >Page state<select
                  bind:value={editor.text}
                  disabled={controller.overrideSaving}
                  ><option value="">Choose a page state</option
                  >{#if editor.text && !controller.overridePageStates.some((state) => JSON.stringify(state.name) === editor.text)}<option
                      value={editor.text}>Missing state · {editor.text}</option
                    >{/if}{#each controller.overridePageStates as state (state.name)}<option
                      value={JSON.stringify(state.name)}>{state.name}</option
                    >{/each}</select
                ></label
              >
            {:else}<label
                >Override value (JSON)<input
                  bind:value={editor.text}
                  disabled={controller.overrideSaving}
                /></label
              >{/if}
          {/if}
        {:else}<p>
            No declared {editor.category === "slot"
              ? "slots"
              : editor.category === "state"
                ? "states"
                : "props"}.
          </p>{/if}
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.overrideSaving}
            onclick={controller.closeOverrideEditor}>Cancel</button
          ><button
            type="submit"
            class="primary-button compact"
            disabled={controller.overrideSaving || !editor.prop}
            >Save override</button
          >
        </div>
      </form>
    </div>
  {/if}
  {#if controller.variantEditor && !conflictReview && snapshot}
    {@const editor = controller.variantEditor}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog"
        aria-label="Set component variant"
        onsubmit={(event) => {
          event.preventDefault();
          void controller.saveVariantEditor();
        }}
      >
        <div class="quick-create-heading">
          <h2>Set variant</h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Close variant editor"
            disabled={controller.variantSaving}
            onclick={controller.closeVariantEditor}><Icon name="close" size={15} /></button
          >
        </div>
        <div class="variant-field-group">
          <div class="variant-field-header">
            <label for="variant-editor-select">Variant</label>
            <button
              type="button"
              class="variant-open-component"
              onclick={() => {
                const target = editor.component;
                controller.closeVariantEditor();
                navigateResource(target);
              }}>Open component <Icon name="open-resource" size={13} /></button
            >
          </div>
          <select
            id="variant-editor-select"
            bind:value={editor.variantId}
            disabled={controller.variantSaving}
          >
            <option value="">Base</option>
            {#if editor.variantId && !controller.variantOptions.some((item) => item.id === editor.variantId)}<option
                value={editor.variantId}
                >Missing variant · {editor.variantId}</option
              >{/if}
            {#each controller.variantOptions as variant (variant.id)}<option
                value={variant.id}>{variant.name}</option
              >{/each}
          </select>
        </div>
        {#if controller.variantOptions.find((item) => item.id === editor.variantId)?.description}
          <p class="muted">
            {controller.variantOptions.find(
              (item) => item.id === editor.variantId,
            )?.description}
          </p>
        {/if}
        <label
          >Visibility condition<input
            bind:value={editor.visibilityCondition}
            placeholder="e.g. event.upcoming || event.interested"
            disabled={controller.variantSaving}
          /></label
        >
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.variantSaving}
            onclick={controller.closeVariantEditor}>Cancel</button
          ><button
            type="submit"
            class="primary-button compact"
            disabled={controller.variantSaving}>Save variant</button
          >
        </div>
      </form>
    </div>
  {/if}
  {#if controller.collectionEditor && !conflictReview && snapshot}
    {@const editor = controller.collectionEditor}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog collection-dialog"
        aria-label="Edit collection"
        onsubmit={(event) => {
          event.preventDefault();
          void controller.saveCollectionEditor();
        }}
      >
        <div class="quick-create-heading">
          <h2>
            {controller.collectionDepth
              ? "Edit nested collection"
              : "Edit collection"}
          </h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Close collection editor"
            disabled={controller.collectionSaving}
            onclick={controller.closeCollectionEditor}><Icon name="close" size={15} /></button
          >
        </div>
        <label
          >Data source<input
            bind:this={controller.collectionInput}
            bind:value={editor.draft.sourceLabel}
            placeholder="e.g. Posts"
            maxlength="120"
          /></label
        >
        <label
          >Model <select bind:value={editor.draft.sourceId}>
            <option value="">No model selected</option>
            {#if editor.draft.sourceId && !controller.collectionModels.some((item) => item.id === editor.draft.sourceId)}<option
                value={editor.draft.sourceId}
                >Missing model · {editor.draft.sourceId}</option
              >{/if}
            {#each controller.collectionModels as model (model.identity)}<option
                value={model.id}>{model.name}</option
              >{/each}
          </select></label
        >
        <label
          >Order<select bind:value={editor.draft.order}
            ><option value="asProvided">As provided</option><option
              value="newestFirst">Newest first</option
            ><option value="oldestFirst">Oldest first</option></select
          ></label
        >
        <label
          >Filter<select bind:value={editor.draft.filterState}>
            <option value="">No filter</option>
            {#if editor.draft.filterState && !controller.collectionStateOptions.some((state) => state.id === editor.draft.filterState)}<option
                value={editor.draft.filterState}
                >Missing state · {editor.draft.filterState}</option
              >{/if}
            {#each controller.collectionStateOptions as state (state.id)}<option
                value={state.id}>{state.name}</option
              >{/each}
          </select></label
        >
        <label
          >Item template name<input
            bind:value={editor.draft.templateName}
            maxlength="120"
          /></label
        >
        <div>
          <strong>Item template</strong>
          {#if controller.collectionTemplateRows.length}
            <ul class="collection-template-rows">
              {#each controller.collectionTemplateRows as row (row.id)}
                <li style:margin-left={`${row.depth * 16}px`}>
                  <label
                    >Element name<input
                      value={row.label}
                      maxlength="120"
                      disabled={controller.collectionSaving}
                      onchange={(event) =>
                        controller.renameCollectionTemplateElement(
                          row.id,
                          event.currentTarget.value,
                        )}
                    /></label
                  >
                  <div class="collection-template-actions">
                    {#if row.kind === "collection"}
                      <button
                        type="button"
                        class="quiet-button"
                        disabled={controller.collectionSaving}
                        onclick={() => controller.openNestedCollection(row.id)}
                        >Edit collection</button
                      >
                    {/if}
                    {#each [["up", "Move up"], ["down", "Move down"], ["indent", "Indent"], ["outdent", "Outdent"], ["remove", "Remove"]] as [operation, label]}
                      <button
                        type="button"
                        class="quiet-button"
                        disabled={controller.collectionSaving}
                        aria-label={`${label} ${row.label}`}
                        onclick={() =>
                          controller.editCollectionTemplateElement(
                            row.id,
                            operation as
                              "up" | "down" | "indent" | "outdent" | "remove",
                          )}>{label}</button
                      >
                    {/each}
                  </div>
                </li>
              {/each}
            </ul>
          {:else}<p>The item template is empty.</p>{/if}
          <label
            >Element type<select bind:value={controller.collectionTemplateKind}
              >{#each BOARD_ELEMENT_KINDS as [kind, label]}<option value={kind}
                  >{label}</option
                >{/each}</select
            ></label
          >
          {#if controller.collectionTemplateKind === "component"}<label
              >Component<select
                bind:value={controller.collectionTemplateComponent}
                ><option value="">Choose a component</option
                >{#each componentChoices as choice (choice.key)}<option
                    value={choice.key}>{choice.name}</option
                  >{/each}</select
              ></label
            >{/if}
          {#if controller.collectionTemplateKind === "image" || controller.collectionTemplateKind === "svg"}
            <label>
              Asset
              <select
                bind:value={controller.collectionTemplateAsset}
                aria-label="Template image or SVG asset"
              >
                <option value="">Choose an asset</option>
                {#each assetResources.filter( (asset) => (controller.collectionTemplateKind === "svg" ? isSvgAsset(asset) : isImageAsset(asset)) ) as asset (asset.identity)}
                  <option value={asset.identity}>{asset.name}</option>
                {/each}
              </select>
            </label>
          {/if}
          <label
            >Element name<input
              bind:value={controller.collectionTemplateName}
              maxlength="120"
            /></label
          >
          <button
            type="button"
            class="quiet-button"
            disabled={!controller.collectionTemplateName.trim() ||
              (controller.collectionTemplateKind === "component" &&
                !controller.collectionTemplateComponent) ||
              (["image", "svg"].includes(controller.collectionTemplateKind) &&
                !controller.collectionTemplateAsset)}
            onclick={controller.addCollectionTemplateElement}
            >Add template element</button
          >
        </div>
        <div>
          <strong>Display states</strong>
          {#if Array.isArray(editor.row.states) && editor.row.states.length}
            <ul>
              {#each editor.row.states as state}<li>
                  {typeof state === "string"
                    ? state
                    : state && typeof state === "object" && "name" in state
                      ? String(state.name)
                      : "Unknown state"}
                </li>{/each}
            </ul>
          {:else}<p>No display states yet.</p>{/if}
          {#if !controller.collectionHasLoading}<label
              class="collection-state-choice"
              ><input type="checkbox" bind:checked={editor.draft.addLoading} /> Add
              loading state</label
            >{/if}
          {#if !controller.collectionHasEmpty}<label
              class="collection-state-choice"
              ><input type="checkbox" bind:checked={editor.draft.addEmpty} /> Add
              empty state</label
            >{/if}
        </div>
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.collectionSaving}
            onclick={controller.collectionDepth
              ? controller.cancelNestedCollection
              : controller.closeCollectionEditor}>Cancel</button
          ><button
            type="submit"
            class="primary-button compact"
            disabled={controller.collectionSaving ||
              !editor.draft.templateName.trim()}
            >{controller.collectionDepth
              ? "Apply to parent"
              : "Save collection"}</button
          >
        </div>
      </form>
    </div>
  {/if}
  {#if controller.connectionPicker && !conflictReview && snapshot}
    {@const picker = controller.connectionPicker}
    <div class="quick-create-backdrop" role="presentation">
      <form
        class="quick-create-dialog"
        aria-label={`Destination for ${picker.label}`}
        onsubmit={(event) => {
          event.preventDefault();
          if (controller.connectionCreateKind)
            void controller.createConnectionDestination();
          else
            void controller.connectPageElement(
              picker.source,
              picker.element,
              picker.target,
              picker.label,
              true,
            );
        }}
      >
        <div class="quick-create-heading">
          <h2>Connect {picker.label}</h2>
          <button
            type="button"
            class="inspector-close"
            aria-label="Cancel connection"
            disabled={controller.connectionSaving}
            onclick={controller.closeConnectionPicker}><Icon name="close" size={15} /></button
          >
        </div>
        {#if !controller.connectionCreateKind}
          {#if picker.instancePath}<p>
              Saving sets this occurrence's click action. Shared component
              defaults stay unchanged.
            </p>{/if}
          {#if !picker.createOnly}
            <label
              >Find a destination<input
                bind:this={controller.connectionInput}
                bind:value={controller.connectionQuery}
                placeholder="Search pages and overlays"
              /></label
            >
            <label
              >Destination
              <select
                value={picker.target}
                onchange={(event) =>
                  controller.setConnectionTarget(event.currentTarget.value)}
              >
                <option value="">Choose a destination</option>
                {#each controller.connectionTargets as destination (destination.identity)}
                  <option value={destination.identity}
                    >{destination.name} · {destination.value.presentation ===
                    "overlay"
                      ? "Overlay"
                      : "Page"}</option
                  >
                {/each}
              </select>
            </label>
            {#if controller.connectionTargets.length === 0}<p>
                No matching pages or overlays.
              </p>{/if}
          {/if}
          <div class="quick-create-actions">
            {#if picker.instancePath && controller.connectionResetPlan?.status === "replace"}
              <button
                type="button"
                class="quiet-button"
                disabled={controller.connectionSaving}
                onclick={() => void controller.resetInstanceConnection()}
                >Reset to inherited</button
              >
            {/if}
            <button
              type="button"
              class="quiet-button"
              onclick={() => controller.startConnectionCreation("page")}
              >Create page</button
            >
            <button
              type="button"
              class="quiet-button"
              onclick={() => controller.startConnectionCreation("overlay")}
              >Create overlay</button
            >
          </div>
          {#if controller.connectionPlan?.status === "replace"}<p>
              Saving replaces the existing navigation link.
            </p>{/if}
        {:else}
          <label
            >Name<input
              bind:this={controller.connectionCreateInput}
              bind:value={controller.connectionCreateName}
              maxlength="120"
            /></label
          >
          <p>
            {controller.connectionCreateKind === "overlay"
              ? "New overlay"
              : "New page"}; route is blank.
          </p>
          {#if controller.connectionCreatePlan?.status === "replace"}<p>
              Saving replaces the existing navigation link.
            </p>{/if}
          {#if controller.connectionCreatePlan?.status === "unsupported"}<p>
              This action has multiple or non-navigation behaviors. Edit its
              interaction in the inspector.
            </p>{/if}
          <button
            type="button"
            class="quiet-button"
            onclick={() => (controller.connectionCreateKind = "")}>Back</button
          >
        {/if}
        {#if controller.connectionPlan?.status === "unsupported"}<p>
            This action has multiple or non-navigation behaviors. Edit its
            interaction in the inspector.
          </p>{/if}
        <div class="quick-create-actions">
          <button
            type="button"
            class="quiet-button"
            disabled={controller.connectionSaving}
            onclick={controller.closeConnectionPicker}>Cancel</button
          >
          <button
            type="submit"
            class="primary-button compact"
            disabled={controller.connectionSaving ||
              (controller.connectionCreateKind
                ? !controller.connectionCreateName.trim() ||
                  !controller.connectionCreateId ||
                  !controller.connectionCreatePlan ||
                  ["missing", "unsupported"].includes(
                    controller.connectionCreatePlan.status,
                  )
                : picker.createOnly ||
                  !controller.connectionTargets.some(
                    (item) => item.identity === picker.target,
                  ) ||
                  !controller.connectionPlan ||
                  ["missing", "unsupported"].includes(
                    controller.connectionPlan.status,
                  ))}
            >{controller.connectionCreateKind
              ? "Create and connect"
              : "Save link"}</button
          >
        </div>
      </form>
    </div>
  {/if}
  <dialog
    bind:this={errorDialogElement}
    class="atlas-error-dialog"
    aria-labelledby="atlas-error-title"
  >
    {#if error}
      <div class="atlas-error-dialog-content">
        <header class="atlas-error-dialog-heading">
          <div>
            <p>Atlas error</p>
            <h2 id="atlas-error-title">Operation failed</h2>
          </div>
          <button
            type="button"
            class="atlas-error-dialog-close"
            aria-label="Close error details"
            onclick={() => errorDialogElement?.close()}><Icon name="close" size={15} /></button
          >
        </header>
        <p class="atlas-error-message">{error.message}</p>
        <dl class="atlas-error-meta">
          <div>
            <dt>Code</dt>
            <dd>{error.code}</dd>
          </div>
          <div>
            <dt>Source</dt>
            <dd>{error.source}</dd>
          </div>
          <div>
            <dt>Category</dt>
            <dd>{error.category.replaceAll("_", " ")}</dd>
          </div>
          <div>
            <dt>Time</dt>
            <dd>{new Date(error.timestamp).toLocaleString()}</dd>
          </div>
        </dl>
        {#if error.details}
          <details class="atlas-error-technical">
            <summary>Technical details</summary>
            <pre>{error.details}</pre>
          </details>
        {/if}
        <footer>
          <button
            type="button"
            class="quiet-button"
            onclick={() => errorDialogElement?.close()}>Close</button
          >
        </footer>
      </div>
    {/if}
  </dialog>
</section>

<style>
  .collection-template-rows {
    list-style: none;
    padding: 0;
  }
  .collection-template-rows li {
    margin-bottom: 12px;
  }
  .collection-template-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .collection-dialog .collection-state-choice,
  .override-dialog .collection-state-choice {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .collection-dialog .collection-state-choice input,
  .override-dialog .collection-state-choice input {
    width: 16px;
    height: 16px;
    padding: 0;
  }
  .collection-dialog {
    max-height: calc(100vh - 40px);
    overflow-y: auto;
  }
  .blueprint-workspace {
    width: 100%;
    height: 100%;
    min-height: 0;
    background: var(--color-bg-canvas, #000);
    color: var(--color-text-primary, #f2f2f2);
    display: flex;
    flex-direction: column;
    font: 14px/1.45 var(--font-sans);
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
    grid-template-columns: minmax(0, 1fr);
  }
  .resource-rail {
    display: none;
    flex-direction: column;
    min-height: 0;
    padding: 17px 12px 10px;
    border-right: 1px solid #232323;
    background: #0b0b0b;
  }
  .rail-back-button {
    align-self: flex-start;
    margin: 0 3px 12px;
  }
  .rail-components {
    padding: 14px 0 10px;
    border-bottom: 1px solid #232323;
  }
  .rail-component-list {
    display: grid;
    gap: 2px;
  }
  .rail-component-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    padding: 7px 8px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: #aaa;
    text-align: left;
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
  }
  .rail-component-row:active {
    cursor: grabbing;
  }
  .rail-component-row span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rail-component-row:hover,
  .rail-component-row.selected {
    background: #211014;
    color: #f2f2f2;
  }
  .rail-components-empty {
    margin: 0;
    padding: 0 8px 5px;
    color: #777;
    font-size: 11px;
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
  .muted {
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
    background-image: radial-gradient(#292929 1px, transparent 1px);
    background-size: 24px 24px;
    cursor: default;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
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
    font: 600 10px var(--font-sans);
    pointer-events: none;
  }
  .visual-group-header {
    fill: transparent;
    cursor: move;
  }
  .visual-group-resize {
    fill: #8068aa;
    cursor: nwse-resize;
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
  .graph-node:hover rect {
    stroke: #b42335;
    fill: #211517;
  }
  .graph-node.active rect {
    stroke: #383838;
    fill: #211517;
  }
  .graph-node.group-selected rect {
    stroke: #d5965d;
    stroke-width: 2.5;
  }
  .graph-kind {
    fill: #bd777f;
    font: 700 9px var(--font-sans);
    letter-spacing: 1px;
  }
  .graph-name {
    fill: #eee;
    font: 600 12px var(--font-sans);
  }
  .graph-id {
    fill: #777;
    font: 9px var(--font-sans);
  }
  .graph-degree {
    fill: #292929;
  }
  .graph-degree-label {
    fill: #ccc;
    font: 9px var(--font-sans);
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
    color: #bcbcbc;
    font-size: 11px;
  }
  .page-spec-panel {
    margin: 0;
  }
  .page-access-setting {
    display: grid;
    gap: 6px;
    color: var(--color-text-secondary);
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .page-access-setting select:disabled {
    opacity: 0.7;
    cursor: not-allowed;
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
    font: 9px var(--font-sans);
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
  .component-empty-hint {
    margin: 4px 0 6px;
    color: var(--color-text-secondary);
    font-size: 12px;
  }
  .semantic-item,
  .semantic-add {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 4px 0;
  }
  .semantic-add:not(.variant-edit-form) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
  }
  .semantic-item span,
  .semantic-add input,
  .semantic-item input {
    flex: 1;
    min-width: 0;
  }
  .semantic-item input,
  .semantic-add input,
  .variant-edit-value-row input {
    box-sizing: border-box;
    min-height: 30px;
    padding: 5px 8px;
    border: 1px solid var(--color-border-strong-raw);
    border-radius: 6px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
  }
  .semantic-add > button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-height: 30px;
    padding: 5px 10px;
    white-space: nowrap;
  }
  .variant-use-sites {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 4px 0 8px;
    padding-left: 2px;
  }
  .variant-outline-label {
    display: grid;
    gap: 5px;
    margin-top: 8px;
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .variant-outline-label select {
    box-sizing: border-box;
    min-width: 0;
    min-height: 32px;
    width: 100%;
    border: 1px solid #27272a;
    border-radius: 6px;
    background: #18181b;
    color: #e4e4e7;
    padding: 5px 8px;
    font: inherit;
    font-size: 11px;
  }
  .variant-outline-list {
    list-style: none;
    margin: 6px 0;
    padding: 6px 8px;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    background: #101010;
    display: grid;
    gap: 3px;
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .variant-edit-form {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    align-items: stretch;
    gap: 6px;
    padding: 10px;
    margin-top: 6px;
    background: #141414;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 6px;
  }
  .variant-edit-form > .variant-edit-target,
  .variant-edit-kind-picker {
    grid-row: 1;
    min-width: 0;
    width: 100%;
  }
  .variant-edit-form select,
  .variant-edit-kind-trigger {
    box-sizing: border-box;
    min-width: 0;
    height: 30px;
    width: 100%;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #222222;
    color: #e4e4e7;
    padding: 0 9px;
    font: inherit;
    font-size: 12px;
    text-align: left;
  }
  .variant-edit-kind-picker {
    position: relative;
  }
  .variant-edit-kind-trigger {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
  }
  .variant-edit-kind-trigger:hover,
  .variant-edit-kind-menu button:hover,
  .variant-edit-kind-menu button.active {
    background: #27272a;
  }
  .variant-edit-kind-menu {
    position: absolute;
    z-index: 20;
    top: calc(100% + 4px);
    left: 0;
    display: grid;
    width: max(100%, 190px);
    padding: 4px;
    border: 1px solid #27272a;
    border-radius: 7px;
    background: #18181b;
    box-shadow: 0 8px 22px rgb(0 0 0 / 42%);
  }
  .variant-edit-kind-menu button {
    min-height: 31px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #e4e4e7;
    padding: 5px 8px;
    text-align: left;
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .variant-edit-value-row {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .variant-edit-value-row input,
  .variant-edit-value-row select {
    min-width: 0;
    width: 100%;
    height: 30px;
    box-sizing: border-box;
  }
  .variant-edit-value-row > button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    height: 30px;
    padding: 0 12px;
    border-radius: 6px;
    background: #222222;
    font-size: 12px;
    white-space: nowrap;
  }
  .variant-edit-hint {
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .variant-override-item {
    min-height: 32px;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    padding: 4px 7px;
    background: #141414;
  }
  .variant-override-item span {
    overflow-wrap: anywhere;
    color: var(--color-text-primary);
    font-size: 11px;
  }
  .variant-override-remove,
  .component-delete-button {
    display: inline-grid;
    flex: 0 0 auto;
    width: 27px;
    height: 27px;
    padding: 0;
    place-items: center;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    background: #18181b;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .component-delete-button {
    border-color: #4f262c;
    color: var(--color-status-error);
  }
  .variant-override-remove:hover,
  .component-delete-button:hover {
    border-color: #69454b;
    background: #25191b;
    color: var(--color-status-error);
  }
  .variant-override-remove {
    font-size: 17px;
    line-height: 1;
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
    gap: 10px;
  }
  .detail-heading:has(.component-title-copy) .inspector-title {
    align-items: flex-start;
  }
  .inspector-heading-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .component-title-copy {
    display: grid;
    min-width: 0;
    gap: 5px;
  }
  .component-title-copy h2 {
    margin: 0;
    overflow-wrap: normal;
    word-break: normal;
    font-size: 19px;
    line-height: 1.2;
  }
  .component-title-copy .inspector-kind {
    justify-self: start;
  }
  .detail-heading h2 {
    margin: 0;
    font-size: 22px;
  }
  .source-details summary {
    color: var(--color-text-muted);
    font-size: 11px;
    cursor: pointer;
  }
  .source-details .source-path {
    overflow-wrap: anywhere;
    margin-bottom: 10px;
  }
  .source-path {
    color: #777;
    font: 11px var(--font-sans);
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
    font: 11px var(--font-sans);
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
    font: 11px/1.65 var(--font-sans);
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
    width: min(100%, 320px);
  }
  .start-card h1 {
    font-size: 24px;
    margin: 0 0 24px;
  }
  .start-create {
    margin-top: 16px;
  }
  .start-create summary {
    color: var(--color-text-secondary);
    cursor: pointer;
    font-size: 12px;
  }
  .start-create summary:hover {
    color: var(--color-text-primary);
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
    font-family: var(--font-sans);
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
  .loading-state {
    flex: 1;
    display: grid;
    place-items: center;
    color: #929292;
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
    position: relative;
    display: grid;
    grid-template-columns: 20px 20px 48px minmax(35px, 1fr) minmax(48px, 100px);
    align-items: center;
    gap: 3px;
    min-height: 34px;
    border-top: 1px solid #202020;
    padding-left: calc(var(--composition-depth, 0) * 13px);
    padding-right: 31px;
  }
  .composition-row.drag-target {
    background: var(--color-accent-subtle);
  }
  .composition-drag-handle {
    grid-column: 1;
    width: 22px;
    height: 28px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: #888;
    font: 17px/1 var(--font-sans);
    cursor: grab;
  }
  .composition-drag-handle:active {
    cursor: grabbing;
  }
  .composition-drag-handle:disabled {
    cursor: default;
  }
  .composition-row .ordinal {
    grid-column: 2;
  }
  .composition-row .primitive-kind {
    grid-column: 3;
  }
  .composition-row .primitive-text,
  .composition-row > .reference-pill {
    grid-column: 4;
  }
  .composition-row select {
    grid-column: 5;
    width: 100%;
  }
  .composition-row-menu {
    position: absolute;
    top: 3px;
    right: 3px;
    z-index: 1;
    flex-shrink: 0;
  }
  .component-instance-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 36px;
    padding: 8px 10px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 6px;
    background: #181818;
    margin-bottom: 4px;
  }
  .component-instance-left {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
  }
  .component-instance-left .composition-drag-handle {
    flex: 0 0 auto;
    width: 18px;
    height: 22px;
  }
  .component-instance-left .ordinal {
    flex: 0 0 auto;
    color: var(--color-text-muted);
    font: 11px var(--font-sans);
  }
  .component-instance-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--color-text-primary);
    font: 600 12px var(--font-sans);
    text-align: left;
    cursor: pointer;
  }
  .component-instance-name:hover {
    text-decoration: underline;
  }
  .component-instance-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .component-variant-trigger {
    padding: 2px 8px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 4px;
    background: #222222;
    color: var(--color-text-secondary);
    font: 11px var(--font-sans);
    cursor: pointer;
    white-space: nowrap;
  }
  .component-variant-trigger.base {
    color: #888888;
  }
  .component-variant-trigger:hover {
    border-color: rgba(255, 255, 255, 0.2);
    color: var(--color-text-primary);
  }
  .component-instance-row .composition-row-menu {
    position: static;
    flex-shrink: 0;
  }
  .component-instance-row .composition-row-menu > summary {
    width: 24px;
    height: 24px;
    font-size: 16px;
  }
  .composition-row-menu > summary {
    display: grid;
    width: 27px;
    height: 29px;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 5px;
    color: var(--color-text-secondary);
    font-size: 19px;
    line-height: 1;
    list-style: none;
    cursor: pointer;
  }
  .composition-row-menu > summary::-webkit-details-marker {
    display: none;
  }
  .composition-row-menu[open] > summary {
    border-color: var(--board-edge);
    background: var(--color-bg-elevated);
  }
  .composition-row-menu-items {
    position: fixed;
    z-index: 4;
    display: grid;
    min-width: 150px;
    padding: 4px;
    border: 1px solid var(--board-edge);
    border-radius: 7px;
    background: var(--board-surface);
    box-shadow: 0 8px 24px #0008;
  }
  .composition-row-menu-items button {
    padding: 7px 9px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .composition-row-menu-items button:hover,
  .composition-row-menu-items button:focus-visible {
    background: var(--color-bg-subtle);
  }
  .composition-row-menu-items button.remove-element {
    color: #dd8790;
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
    font: 10px var(--font-sans);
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
    display: inline-grid;
    place-items: center;
    padding: 0;
    min-width: 25px;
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
    border-color: #4f262c;
    color: var(--color-status-error);
  }
  .order-button.remove-element:hover {
    border-color: #69454b;
    background: #25191b;
  }
  .composition-empty {
    color: #777;
    font-size: 11px;
  }
  .add-button-form {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px;
    height: 32px;
    margin-top: 8px;
    align-items: stretch;
  }
  .add-button-form select,
  .add-button-form button {
    box-sizing: border-box;
    height: 32px;
    padding: 0 10px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #222222;
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
  }
  .add-button-form select {
    min-width: 0;
    width: 100%;
  }
  .add-button-form button {
    white-space: nowrap;
  }
  @media (max-width: 850px) {
    .page-meta-form {
      grid-template-columns: 1fr 1fr;
    }
    .page-meta-form > label:nth-child(2) {
      grid-column: 1 / -1;
    }
    .composition-row {
      grid-template-columns:
        20px 18px 44px minmax(38px, 1fr) minmax(56px, 90px)
        22px 25px;
      gap: 3px;
    }
    .composition-drag-handle {
      width: 20px;
    }
    .composition-row-menu > summary {
      width: 25px;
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
      grid-template-columns: minmax(0, 1fr);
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
  .resource-rail .rail-project-settings {
    margin: 8px;
    padding: 9px;
    border: 1px solid #242424;
    border-radius: 7px;
    color: #ddd;
  }
  .rail-project-settings summary {
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    font-size: 12px;
  }
  .rail-project-settings .page-access-setting {
    display: grid;
    gap: 6px;
    margin-top: 10px;
  }
  .rail-project-settings select {
    min-width: 0;
    width: 100%;
  }
  .change-project-button {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    justify-content: flex-start;
    margin-top: 10px;
  }
  .instruction-save-hint {
    margin: 0 0 8px;
    color: var(--color-text-muted);
    font-size: 12px;
  }
  .prompt-item {
    display: grid;
    gap: 4px;
    margin: 8px 0;
    border: 1px solid var(--board-edge);
    border-radius: 7px;
    padding: 7px;
  }
  .prompt-item-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .prompt-item textarea {
    min-width: 0;
    width: 100%;
    resize: none;
  }
  .prompt-add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: auto;
  }
  .prompt-save {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: auto;
  }
  .json-editor-shell {
    position: relative;
    min-width: 0;
    min-height: 9rem;
  }
  .json-highlight,
  .json-editor-shell textarea {
    box-sizing: border-box;
    width: 100%;
    min-height: 9rem;
    margin: 0;
    padding: 0.75rem;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    font: 0.78rem/1.5 var(--font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    tab-size: 2;
  }
  .json-highlight {
    position: absolute;
    inset: 0;
    overflow: hidden;
    color: var(--color-text-primary);
    pointer-events: none;
  }
  .json-editor-shell textarea {
    position: relative;
    display: block;
    color: transparent;
    caret-color: var(--color-text-primary);
    background: transparent;
    resize: vertical;
  }
  .json-editor-shell textarea::selection {
    color: transparent;
    background: #6f84bd66;
  }
  .json-highlight :global(.json-key) {
    color: #9db7ff;
  }
  .json-highlight :global(.json-string) {
    color: #a9d39b;
  }
  .json-highlight :global(.json-number) {
    color: #e8b879;
  }
  .json-highlight :global(.json-literal) {
    color: #d79bea;
  }
  .json-highlight :global(.json-punctuation) {
    color: #8893a5;
  }
  .json-textarea {
    font-family: var(--font-mono);
    tab-size: 2;
  }
  .json-error {
    display: block;
    margin-top: 5px;
    color: #f08d98;
    font: 11px var(--font-sans);
    overflow-wrap: anywhere;
  }
  .json-format {
    width: fit-content;
    justify-self: start;
  }
  .advanced-save-bar {
    position: sticky;
    bottom: -1px;
    z-index: 2;
    display: flex;
    justify-content: flex-end;
    margin: 8px -12px -12px;
    border-top: 1px solid var(--board-edge);
    background: var(--board-surface);
    padding: 9px 12px;
  }
  .graph-viewport {
    position: absolute;
    inset: 0;
    width: 100%;
    height: auto;
    overflow: hidden;
    background-color: #000;
    background-image: radial-gradient(#242424 1px, transparent 1px);
    background-size: 24px 24px;
    cursor: default;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .blueprint-workspace textarea {
    resize: none !important;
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
    font: 10px var(--font-sans);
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
    font: 11px var(--font-sans);
  }
  .atlas-issue-indicator {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    color: #8e8e8e;
    font: 11px var(--font-sans);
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
    top: 0;
    bottom: 0;
    left: 0;
    width: 230px;
    display: flex;
    transform: translateX(calc(-100% + 4px));
    transition: transform 150ms ease-out;
    border: 1px solid #2a2a2a;
    border-left: 0;
    background: rgb(14 14 14 / 96%);
    box-shadow: 8px 10px 35px rgb(0 0 0 / 30%);
  }
  .atlas-tab-rail:hover,
  .atlas-tab-rail:focus-within,
  .atlas-tab-rail.open {
    transform: translateX(0);
  }
  .atlas-component-list {
    display: block;
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 10px 12px;
    overflow-y: auto;
    overflow-x: hidden;
    list-style: none;
  }
  .atlas-rail-tools {
    flex: none;
    padding: 9px 10px 9px;
    border-top: 1px solid #292323;
  }
  .atlas-rail-section-title {
    padding: 0 7px 6px;
    color: #777;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }
  .atlas-rail-toggle {
    display: flex;
    width: 100%;
    min-height: 28px;
    align-items: center;
    gap: 8px;
    padding: 4px 7px;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: #999;
    text-align: left;
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .atlas-rail-toggle:hover,
  .atlas-rail-toggle[aria-pressed="true"] {
    border-color: #382326;
    background: #1a1113;
    color: #eee;
  }
  .atlas-rail-check {
    display: grid;
    width: 14px;
    height: 14px;
    place-items: center;
    border: 1px solid #555;
    border-radius: 3px;
    color: #f1a0aa;
    font-size: 10px;
  }
  .atlas-topbar-settings {
    display: grid;
    width: 30px;
    height: 30px;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: #a1a1aa;
    cursor: pointer;
  }
  .atlas-topbar-settings:hover,
  .atlas-topbar-settings[aria-current="page"] {
    border-color: #382326;
    background: #1a1113;
    color: #eee;
  }
  .settings-document {
    max-width: 680px;
    margin: 0 auto;
    padding: 28px 24px;
    display: grid;
    gap: 18px;
  }
  .settings-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .settings-heading h1 {
    margin: 0;
    font-size: 20px;
    color: var(--color-text-primary);
  }
  .settings-heading p {
    margin: 4px 0 0;
    color: var(--color-text-secondary);
    font-size: 12px;
  }
  .settings-card {
    display: grid;
    gap: 16px;
    padding: 18px;
    border: 1px solid var(--board-edge);
    border-radius: 10px;
    background: #0d0d0d;
  }
  .settings-card label {
    display: grid;
    gap: 6px;
    color: var(--color-text-secondary);
    font-size: 12px;
  }
  .settings-card h2 {
    margin: 0;
    font-size: 14px;
    color: var(--color-text-primary);
  }
  .settings-card p {
    margin: 5px 0 0;
    font-size: 12px;
    color: var(--color-text-secondary);
  }
  .settings-card .settings-toggle {
    display: flex;
    align-items: center;
    gap: 9px;
    color: var(--color-text-primary);
  }
  .settings-toggle input {
    accent-color: var(--color-accent);
  }
  .settings-layers {
    display: grid;
    gap: 12px;
    padding: 0;
    border: 0;
    margin: 0;
  }
  .settings-layers legend {
    margin-bottom: 12px;
    color: var(--color-text-secondary);
    font-size: 12px;
  }
  .settings-card select {
    box-sizing: border-box;
    width: 100%;
    min-height: 34px;
    padding: 6px 10px;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
  }
  .settings-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .settings-actions .quiet-button {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  .atlas-component-list li + li {
    margin-top: 3px;
  }
  .atlas-component-item {
    display: flex;
    width: 100%;
    min-height: 34px;
    flex: none;
    align-items: center;
    gap: 9px;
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
  .atlas-component-item span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .atlas-component-item:hover,
  .atlas-component-item:focus-visible,
  .atlas-component-item.selected {
    border-color: #4c292e;
    background: #211416;
    color: #f1dddd;
  }
  .atlas-component-empty {
    padding: 8px 9px;
    color: #777;
    font-size: 12px;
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
  .page-flow-row-selection {
    fill: var(--color-accent-subtle);
    stroke: var(--color-accent);
    pointer-events: none;
  }
  .graph-node .page-flow-action {
    fill: #301a1e;
    stroke: none;
  }
  .graph-node [aria-selected="true"] .page-flow-action {
    fill: var(--color-accent-subtle);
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
  .page-flow-wire.overlay {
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
  .board-row-button,
  .board-add-section {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 4px;
    color: var(--color-text-secondary);
    background: transparent;
    cursor: pointer;
  }
  .board-port-button {
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: transparent;
    color: #e04455;
    font-size: 19px;
    line-height: 1;
    cursor: crosshair;
    opacity: 0;
  }
  .page-flow-node:hover .board-port-button,
  .board-port-button:focus-visible,
  .board-port-button.connected,
  .board-port-button.tool-active {
    opacity: 1;
  }
  .board-row-button:hover,
  .board-add-section:hover {
    color: var(--color-text-primary);
    background: var(--color-bg-hover, #252525);
  }
  .board-add-section {
    text-align: left;
    padding-left: 8px;
  }
  .board-add-section-form {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    height: 100%;
  }
  .board-add-section-form input {
    flex: 1;
    min-width: 0;
    height: 25px;
    padding: 0 7px;
    border: 1px solid #444;
    border-radius: 4px;
    background: #101010;
    color: #f2f2f2;
    font: inherit;
  }
  .board-add-section-form button {
    height: 25px;
    padding: 0 8px;
    border: 1px solid #444;
    border-radius: 4px;
    background: #211014;
    color: #f2f2f2;
    cursor: pointer;
  }
  .board-add-section-form button:disabled {
    opacity: 0.5;
    cursor: default;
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
  .overview .atlas-navigation {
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
      --board-inspector: var(--inspector-width, 250px);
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
  .design-document .atlas-component-grid {
    padding: 0;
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
    font: 9px var(--font-sans);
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
    font: 10px var(--font-sans);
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
    width: 100%;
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
    padding: 22px;
    border: 1px solid #3a3a3a;
    border-radius: 12px;
    background: #111;
    box-shadow: 0 24px 80px rgb(0 0 0 / 60%);
  }
  .quick-create-form {
    display: grid;
    gap: 15px;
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
  .arrange-preview {
    position: fixed;
    inset: auto 0 1rem;
    margin: 0 auto;
    width: max-content;
    max-width: calc(100vw - 2rem);
    color: var(--color-text-primary);
  }

  .arrange-preview::backdrop {
    background: transparent;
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
  .quick-create-dialog input:focus-visible,
  .quick-create-dialog select:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: -1px;
    border-radius: 6px;
  }
  .variant-field-group {
    display: grid;
    gap: 6px;
  }
  .variant-field-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .variant-open-component {
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: 11px;
    white-space: nowrap;
    cursor: pointer;
  }
  .variant-open-component:hover {
    color: var(--color-text-primary);
    text-decoration: underline;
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
  .quick-create-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 36px;
    padding: 0 14px;
    white-space: nowrap;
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
    font: 10px var(--font-sans);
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
  .atlas-error-button {
    min-height: 29px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 9px;
    border: 1px solid #5a3036;
    border-radius: 6px;
    background: #211215;
    color: #edb9bf;
    font: 11px var(--font-sans);
    cursor: pointer;
  }
  .atlas-error-button:hover,
  .atlas-error-button:focus-visible {
    border-color: #a94b58;
    background: #32181d;
    color: #fff;
  }
  .atlas-error-mark {
    width: 15px;
    height: 15px;
    display: grid;
    place-items: center;
    border: 1px solid currentColor;
    border-radius: 50%;
    font: 10px/1 var(--font-sans);
    font-weight: 700;
  }
  .atlas-error-button-floating {
    position: absolute;
    z-index: 70;
    top: 12px;
    right: 16px;
  }
  .atlas-error-dialog {
    width: min(520px, calc(100vw - 32px));
    max-height: min(80vh, 680px);
    margin: auto;
    padding: 0;
    overflow: auto;
    border: 1px solid #493137;
    border-radius: 12px;
    background: #111;
    color: #eee;
    box-shadow: 0 24px 80px rgb(0 0 0 / 65%);
  }
  .atlas-error-dialog::backdrop {
    background: rgb(0 0 0 / 66%);
    backdrop-filter: blur(2px);
  }
  .atlas-error-dialog-content {
    display: grid;
    gap: 16px;
    padding: 22px;
  }
  .atlas-error-dialog-heading {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }
  .atlas-error-dialog-heading p {
    margin: 0 0 4px;
    color: #cf8d96;
    font: 10px var(--font-sans);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .atlas-error-dialog-heading h2 {
    margin: 0;
    font-size: 18px;
  }
  .atlas-error-dialog-close {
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
  .atlas-error-message {
    margin: 0;
    color: #eee;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  .atlas-error-meta {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 12px;
    border: 1px solid #292929;
    border-radius: 8px;
    background: #0c0c0c;
  }
  .atlas-error-meta div {
    display: grid;
    grid-template-columns: 82px minmax(0, 1fr);
    gap: 10px;
  }
  .atlas-error-meta dt {
    color: #888;
  }
  .atlas-error-meta dd {
    margin: 0;
    color: #ccc;
    overflow-wrap: anywhere;
    font: 11px var(--font-mono);
  }
  .atlas-error-technical summary {
    color: #aaa;
    cursor: pointer;
    font-size: 12px;
  }
  .atlas-error-technical pre {
    max-height: 180px;
    overflow: auto;
    padding: 10px;
    border: 1px solid #292929;
    border-radius: 6px;
    background: #090909;
    color: #999;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font: 10px/1.5 var(--font-mono);
  }
  .atlas-error-dialog footer {
    display: flex;
    justify-content: flex-end;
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
    font: 11px var(--font-sans);
  }
  .overview .graph-panel {
    inset: 0 var(--board-inspector) 0 var(--board-sidebar);
  }
  .graph-viewport {
    background-image: radial-gradient(#292425 1px, transparent 1px);
    background-size: 24px 24px;
  }
  .atlas-tab-rail {
    top: 0;
    bottom: 0;
    flex-direction: column;
    overflow: hidden;
    border-color: var(--board-edge);
    background: var(--board-surface);
    box-shadow: none;
  }
  .inspector-title {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 10px;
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
  .resource-detail {
    top: 0;
    right: 0;
    bottom: 0;
    width: min(360px, calc(100% - 24px));
    min-width: min(300px, calc(100% - 24px));
    max-width: min(600px, calc(100vw - 24px));
    resize: horizontal;
    overflow-y: auto;
    overflow-x: hidden;
    border-color: var(--board-edge);
    border-radius: 0;
    background: #111111;
    box-shadow: none;
  }
  .component-inspector-tabs {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    margin: 4px -18px 8px;
    padding: 0 12px;
    border-bottom: 1px solid var(--board-edge);
  }
  .component-inspector-tabs [role="tab"] {
    padding: 10px 4px;
    font-size: 12px;
    text-align: center;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .component-inspector-tabs [role="tab"]:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: -2px;
    border-radius: 4px;
  }
  .component-inspector-tabs [role="tab"].active {
    border-bottom-color: var(--color-accent-hover);
    color: var(--color-text-primary);
  }
  .component-basics {
    display: grid;
    gap: 8px;
    padding: 8px 0 0;
    margin-bottom: 0;
  }
  .component-basics label {
    display: grid;
    gap: 4px;
    color: #888888;
    font-size: 11px;
    font-weight: 500;
  }
  .component-basics input,
  .component-basics textarea {
    width: 100%;
    min-width: 0;
    padding: 6px 9px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #222222;
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
    resize: vertical;
  }
  .component-basics textarea {
    box-sizing: border-box;
    height: 32px;
    min-height: 32px;
    overflow: hidden;
    resize: none;
    transition:
      height 140ms ease,
      min-height 140ms ease;
  }
  .component-basics textarea:focus {
    height: 84px;
    min-height: 84px;
    overflow: auto;
    resize: vertical;
  }
  .component-variants,
  .component-elements {
    margin: 14px 0 0;
    padding: 14px 0 0;
    border: 0;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 0;
    background: transparent;
  }
  .component-variants > details > summary,
  .component-elements > details > summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 0 8px;
    color: #e5e5e5;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    list-style: none;
  }
  .component-variants > details > summary::-webkit-details-marker,
  .component-elements > details > summary::-webkit-details-marker,
  .component-interactions summary::-webkit-details-marker {
    display: none;
  }
  .component-variants > details > summary span,
  .component-elements > details > summary span,
  .component-interactions summary span {
    background: rgba(255, 255, 255, 0.08);
    padding: 1px 6px;
    border-radius: 99px;
    color: var(--color-text-secondary);
    font-size: 11px;
    font-weight: 500;
  }
  .component-add-element {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-height: 32px;
    margin-top: 8px;
    padding: 0 12px;
    border: 1px solid var(--color-accent);
    border-radius: 6px;
    background: var(--color-accent);
    color: var(--color-accent-contrast);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .component-add-element:hover,
  .component-add-element:focus-visible {
    background: var(--color-accent-hover);
    border-color: var(--color-accent-hover);
  }
  .component-interactions {
    margin: 14px 0 0;
    padding: 14px 0 0;
    border: 0;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }
  .component-interactions summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 0 8px;
    color: #e5e5e5;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    list-style: none;
  }
  .component-event-row {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 8px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 6px;
    background: #181818;
    color: var(--color-text-secondary);
    font-size: 12px;
  }
  .inspector-title h2 {
    overflow-wrap: anywhere;
    font-size: 19px;
  }
  .component-title-copy {
    flex: 1 1 auto;
    min-width: 0;
  }
  .component-title-copy h2 {
    overflow-wrap: normal;
    word-break: normal;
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
  .atlas-edit-tools .canvas-tool-tooltip,
  .atlas-canvas-tools .canvas-tool-tooltip {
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
  .atlas-edit-tools button:focus-visible .canvas-tool-tooltip,
  .atlas-canvas-tools button:hover .canvas-tool-tooltip,
  .atlas-canvas-tools button:focus-visible .canvas-tool-tooltip {
    opacity: 1;
    transform: translate(-50%, 0);
  }
  .atlas-edit-tools .canvas-tool-tooltip kbd,
  .atlas-canvas-tools .canvas-tool-tooltip kbd {
    color: #a2a2a2;
    font: 10px var(--font-sans);
    white-space: nowrap;
  }
  .atlas-edit-tools button:nth-last-child(-n + 2) {
    width: 32px;
    padding: 0;
  }
  .canvas-tool-group {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .zoom-preset-anchor {
    position: relative;
    display: flex;
    align-items: center;
  }
  .zoom-preset-menu {
    position: absolute;
    z-index: 45;
    left: 50%;
    bottom: calc(100% + 10px);
    display: flex;
    flex-direction: column;
    min-width: 148px;
    padding: 4px;
    border: 1px solid var(--board-edge);
    border-radius: 9px;
    background: rgb(15 15 15 / 98%);
    box-shadow: 0 10px 28px rgb(0 0 0 / 48%);
    transform: translateX(-50%);
  }
  .zoom-preset-menu button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 11px;
    text-align: left;
    cursor: pointer;
  }
  .zoom-preset-menu button.active {
    background: var(--board-selection);
    color: var(--color-text-primary);
  }
  .zoom-preset-menu button kbd {
    color: #8c8c8c;
    font: 10px var(--font-sans);
  }
  .zoom-menu-divider {
    height: 1px;
    margin: 4px 2px;
    background: var(--board-edge);
  }
  .atlas-canvas-tools button {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 30px;
    padding: 0 7px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .atlas-canvas-tools .zoom-percent-button {
    min-width: 48px;
    font: 11px var(--font-sans);
    font-variant-numeric: tabular-nums;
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
    font: 10px var(--font-sans);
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
    right: calc(var(--board-inspector) + 18px);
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
    cursor: grab;
  }
  .graph-viewport.pan-active.pan-dragging {
    cursor: grabbing;
  }
  .graph-viewport.connect-active {
    cursor: crosshair;
  }
  .graph-selection-box {
    fill: rgb(224 68 85 / 12%);
    stroke: #e04455;
    stroke-width: 1.25;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }
  .atlas-edit-tools button:hover:not(:disabled) {
    background: var(--board-selection);
    color: var(--color-text-primary);
  }
  .atlas-edit-tools button[aria-pressed="true"],
  .atlas-edit-tools button.active {
    border-color: #4f4f58;
    border-radius: 7px;
    background: #2f2f34;
    color: #ffffff;
  }
  .atlas-edit-tools button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .graph-node .page-flow-card {
    fill: #131112;
    stroke: #413839;
  }
  .graph-node .page-browser-bar {
    fill: #231619;
  }
  .graph-node.entry .page-browser-bar,
  .graph-node.active .page-browser-bar {
    fill: #35181e;
  }
  .graph-node .page-browser-dot {
    fill: #6d555a;
  }
  .graph-node.entry .page-browser-dot,
  .graph-node.active .page-browser-dot {
    fill: #c95868;
  }
  .graph-node .page-browser-tag {
    fill: #d89ba4;
    font: 8.5px var(--font-sans);
    letter-spacing: 0.08em;
  }
  .graph-node .component-pill-card {
    fill: #111418;
    stroke: #343d47;
    stroke-width: 1.25;
  }
  .graph-node.active .component-pill-card,
  .graph-node:focus-visible .component-pill-card {
    fill: #151b22;
    stroke: #769fd1;
    stroke-width: 1.8;
  }
  .graph-node .component-pill-badge {
    fill: #19212b;
    stroke: #344457;
    stroke-width: 1;
  }
  .graph-node .component-pill-icon {
    fill: none;
    stroke: #8bb4e6;
    stroke-width: 1.5;
  }
  .graph-node .component-meta-pills rect {
    fill: #182029;
    stroke: #2e3b4a;
    stroke-width: 1;
  }
  .graph-node .component-meta-pills text {
    fill: #9cb3cc;
    font: 10px var(--font-sans);
  }
  .graph-node.active .page-flow-card {
    fill: #241719;
    stroke: #ee7784;
  }
  .page-flow-node.component-drop-target .page-flow-card {
    fill: #211719;
    stroke: var(--color-accent-hover);
    stroke-width: 3px;
  }
  .page-flow-row-drop-target {
    fill: var(--color-accent-subtle);
    stroke: var(--color-accent-hover);
    stroke-width: 1.5px;
    pointer-events: none;
  }
  .page-flow-wire {
    stroke: #d2c9ca;
    transition:
      opacity 120ms ease,
      stroke 120ms ease,
      stroke-width 120ms ease;
  }
  .page-flow-wire.highlighted {
    stroke: #e04455;
    stroke-width: 2.3;
    opacity: 1;
  }
  .page-flow-wire.faint {
    opacity: 0.08;
  }
  .page-flow-wire.dependency {
    stroke: #6e8fa3;
    stroke-dasharray: 4 3;
    opacity: 0.36;
  }
  .page-flow-wire.dependency.component-link {
    stroke: #7b9ec4;
    opacity: 0.42;
  }
  .page-flow-wire.dependency.highlighted {
    stroke: #e04455;
    stroke-width: 2.1;
    opacity: 1;
  }
  .page-flow-wire.dependency.faint {
    opacity: 0.06;
  }
  .dependency-port {
    fill: #151b22;
    stroke: #7b9ec4;
    stroke-width: 1.25;
    opacity: 0.72;
  }
  .dependency-port.highlighted {
    fill: #211014;
    stroke: #e04455;
    opacity: 1;
  }
  .dependency-port.faint {
    opacity: 0.08;
  }
  .scope-divider {
    width: 1px;
    height: 18px;
    margin: 0 4px;
    background: var(--board-edge);
    align-self: center;
  }
  .board-mode-switch {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .board-mode-switch button {
    height: 26px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
  }
  .board-mode-switch button[aria-pressed="true"] {
    background: var(--board-selection);
    border-color: var(--board-edge);
    color: var(--color-text-primary);
  }
  .schematic-block rect {
    fill: #1b1819;
    stroke: #3c3435;
    stroke-width: 1;
  }
  .schematic-block rect.bar {
    fill: #221d1e;
  }
  .schematic-block text {
    fill: #a79ea0;
    font-size: 10px;
    font-family: var(--font-sans);
  }
  .schematic-split-line {
    stroke: #3c3435;
    stroke-width: 1;
  }
  .severity-pill {
    display: inline-block;
    padding: 1px 5px;
    margin-right: 6px;
    border-radius: 4px;
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .severity-pill.error {
    background: rgb(180 35 53 / 24%);
    color: #f08a96;
  }
  .severity-pill.advisory {
    background: rgb(161 161 161 / 16%);
    color: #c2c2c2;
  }
  .page-spec-summary {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px 0;
  }
  .page-spec-meta-grid {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .spec-label {
    display: block;
    color: #888888;
    font-size: 11px;
    font-weight: 500;
  }
  .spec-value {
    font: 12px var(--font-mono);
    color: var(--color-text-primary);
  }
  .spec-badge {
    display: inline-block;
    padding: 2px 6px;
    border-radius: 4px;
    background: #222222;
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .page-purpose-copy {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: 12px;
    line-height: 1.45;
  }
  .page-spec-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    padding-top: 14px;
    margin-top: 14px;
  }
  .page-spec-section summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    color: #e5e5e5;
  }
  .page-spec-section summary .count {
    background: rgba(255, 255, 255, 0.08);
    padding: 1px 6px;
    border-radius: 99px;
    font-size: 11px;
    font-weight: 500;
    color: var(--color-text-secondary);
  }
  .component-instance-picker {
    display: flex;
    flex-direction: column;
    width: 100%;
    margin-top: 4px;
  }
  .component-instance-picker input {
    box-sizing: border-box;
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #141414;
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
  }
  .component-instance-picker-actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-top: 8px;
    width: 100%;
  }
  .component-instance-picker-actions .quiet-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    width: 100%;
    min-height: 32px;
    padding: 0 8px;
    border-radius: 6px;
    background: #222222;
    font-size: 12px;
    white-space: nowrap;
  }
  .page-spec-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .page-spec-list li {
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
    color: var(--color-text-secondary);
    font-size: 11px;
  }
  .page-inline-edit {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .page-inline-edit input {
    flex: 1;
    min-width: 0;
  }
  .inspector-title-input {
    min-width: 0;
    flex: 1;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-primary);
    font: 600 15px var(--font-sans);
    padding: 3px 6px;
  }
  .inspector-title-input:hover,
  .inspector-title-input:focus {
    border-color: var(--board-edge);
    background: var(--color-bg-elevated);
    outline: none;
  }
  .route-edit-trigger {
    border: 0;
    padding: 2px 4px;
    border-radius: 5px;
    background: transparent;
    cursor: pointer;
  }
  .route-edit-trigger:hover {
    background: var(--color-bg-elevated);
  }
  .page-route-inline-input {
    width: 100%;
    padding: 4px 7px;
    border: 1px solid var(--board-edge);
    border-radius: 6px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: 12px var(--font-mono);
  }
  .page-notes-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .page-notes-field textarea {
    width: 100%;
    padding: 7px 9px;
    border: 1px solid var(--board-edge);
    border-radius: 7px;
    background: var(--color-bg-elevated);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12px;
    resize: vertical;
  }
  .spec-badge.component {
    background: rgb(110 143 163 / 18%);
    color: #9cb3cc;
  }
  .page-spec-actions {
    display: flex;
    gap: 8px;
    padding-top: 12px;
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
