import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  alignNodes,
  applyAutoLayout,
  DIAGRAM_PRESETS,
  DIAGRAM_SCHEMA_VERSION,
  diagramSpecToTemplateDefinition,
  distributeNodes,
  exportDiagramMarkdownBlock,
  exportDiagramToMermaid,
  exportDiagramToSvg,
  importMermaidSubset,
  isGuidedFamily,
  type AlignmentMode,
  type DiagramEdge,
  type DiagramGroup,
  type DiagramNode,
  type DiagramOrientation,
  type DiagramShape,
  type DiagramSpec,
} from "../../lib/diagrams/index.ts";
import {
  deleteSavedDiagram,
  exportDiagramFileWithDialog,
  listSavedDiagrams,
  saveDiagramSpec,
  type DiagramRecoveryWarning,
} from "../../lib/ipc/diagrams.ts";
import { saveUserTemplate } from "../../lib/ipc/templates.ts";
import {
  commitDiagramSnapshot,
  copyDiagramSelection,
  createDiagramHistory,
  deleteDiagramSelection,
  pasteDiagramClipboard,
  redoDiagram,
  undoDiagram,
  type DiagramClipboard,
  type DiagramHistory,
} from "./diagramsCore.ts";

let uidCounter = 1;

function nextId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${uidCounter++}`;
}

export function createDiagramsController() {
  const initialSpec = structuredClone(DIAGRAM_PRESETS[0]!) as DiagramSpec;

  let savedDiagrams = $state<DiagramSpec[]>([]);
  let warnings = $state<DiagramRecoveryWarning[]>([]);
  let history = $state<DiagramHistory>(createDiagramHistory(initialSpec));
  let selectedNodeIds = $state<Set<string>>(new Set());
  let selectedEdgeId = $state<string | null>(null);
  let clipboard = $state<DiagramClipboard>({ nodes: [], edges: [] });

  let mermaidSourceDraft = $state<string>(
    exportDiagramToMermaid(initialSpec).source,
  );
  let mermaidWarnings = $state<string[]>([]);
  let mermaidImportError = $state<string | null>(null);

  let loading = $state(false);
  let saving = $state(false);
  let statusNotice = $state<string | null>(null);
  let error = $state<StructuredError | null>(null);

  const activeSpec = $derived(history.present);
  const canUndo = $derived(history.past.length > 0);
  const canRedo = $derived(history.future.length > 0);
  const isGuided = $derived(isGuidedFamily(activeSpec.family));
  const selectedNodes = $derived(
    activeSpec.nodes.filter((n) => selectedNodeIds.has(n.id)),
  );
  const selectedEdge = $derived(
    activeSpec.edges.find((e) => e.id === selectedEdgeId) ?? null,
  );

  function syncMermaidFromSpec(spec: DiagramSpec): void {
    const res = exportDiagramToMermaid(spec);
    mermaidSourceDraft = res.source;
    mermaidWarnings = [...res.warnings];
  }

  function commitSpec(next: DiagramSpec): void {
    history = commitDiagramSnapshot(history, next);
    syncMermaidFromSpec(next);
  }

  function replacePresentWithoutHistory(next: DiagramSpec): void {
    history = { ...history, present: next };
  }

  async function initialize(): Promise<void> {
    loading = true;
    error = null;
    try {
      const report = await listSavedDiagrams();
      savedDiagrams = [...report.diagrams];
      warnings = [...report.warnings];
      if (savedDiagrams[0]) {
        loadSpec(savedDiagrams[0]);
      } else {
        syncMermaidFromSpec(activeSpec);
      }
    } catch (err) {
      const classified = classifyError(err, {
        source: "feature:diagrams:init",
      });
      if (classified.category === "ipc") {
        syncMermaidFromSpec(activeSpec);
      } else {
        error = classified;
      }
    } finally {
      loading = false;
    }
  }

  function loadSpec(spec: DiagramSpec, asNewUserCopy = false): void {
    const cloned = structuredClone(spec) as DiagramSpec;
    const ready: DiagramSpec = asNewUserCopy
      ? {
          ...cloned,
          id: `diag.${cloned.family}-${Date.now().toString(36).slice(-4)}`,
          revision: 1,
        }
      : cloned;
    history = createDiagramHistory(ready);
    selectedNodeIds = new Set();
    selectedEdgeId = null;
    mermaidImportError = null;
    syncMermaidFromSpec(ready);
  }

  function loadPreset(preset: DiagramSpec): void {
    loadSpec(preset, true);
    statusNotice = `Loaded preset '${preset.name}'.`;
  }

  function createBlank(): void {
    const blank: DiagramSpec = {
      schemaVersion: DIAGRAM_SCHEMA_VERSION,
      id: `diag.custom-${Date.now().toString(36).slice(-5)}`,
      revision: 1,
      name: "Untitled Diagram",
      family: "flowchart",
      orientation: "TD",
      layout: { snapToGrid: true, gridSize: 20, showGrid: true },
      groups: [],
      nodes: [
        {
          id: "n1",
          label: "Start Node",
          shape: "terminal",
          x: 160,
          y: 80,
          width: 150,
          height: 52,
        },
      ],
      edges: [],
    };
    loadSpec(blank);
  }

  function undo(): void {
    const next = undoDiagram(history);
    if (next !== history) {
      history = next;
      syncMermaidFromSpec(next.present);
    }
  }

  function redo(): void {
    const next = redoDiagram(history);
    if (next !== history) {
      history = next;
      syncMermaidFromSpec(next.present);
    }
  }

  function addNode(shape: DiagramShape = "rounded"): void {
    const count = activeSpec.nodes.length + 1;
    const node: DiagramNode = {
      id: nextId("node"),
      label: `Node ${count}`,
      shape,
      x: 80 + ((count * 30) % 240),
      y: 80 + ((count * 25) % 180),
      width: shape === "circle" ? 84 : 150,
      height: shape === "circle" ? 64 : shape === "diamond" ? 64 : 52,
    };
    commitSpec({ ...activeSpec, nodes: [...activeSpec.nodes, node] });
    selectedNodeIds = new Set([node.id]);
    selectedEdgeId = null;
  }

  function addGroup(): void {
    const grp: DiagramGroup = {
      id: nextId("grp"),
      label: `Group ${activeSpec.groups.length + 1}`,
      x: 60,
      y: 60,
      width: 280,
      height: 180,
    };
    commitSpec({ ...activeSpec, groups: [...activeSpec.groups, grp] });
  }

  function connectNodes(sourceId: string, targetId: string): void {
    if (sourceId === targetId) return;
    const edge: DiagramEdge = {
      id: nextId("edge"),
      sourceId,
      targetId,
      directed: true,
      dashed: false,
      arrowType: "arrow",
    };
    commitSpec({ ...activeSpec, edges: [...activeSpec.edges, edge] });
    selectedEdgeId = edge.id;
  }

  function updateNode(id: string, patch: Partial<DiagramNode>): void {
    commitSpec({
      ...activeSpec,
      nodes: activeSpec.nodes.map((n) =>
        n.id === id ? { ...n, ...patch } : n,
      ),
    });
  }

  function moveNodesLive(
    updates: ReadonlyMap<string, { readonly x: number; readonly y: number }>,
  ): void {
    replacePresentWithoutHistory({
      ...activeSpec,
      nodes: activeSpec.nodes.map((n) => {
        const u = updates.get(n.id);
        return u ? { ...n, x: u.x, y: u.y } : n;
      }),
    });
  }

  function finalizeNodeDrag(startSpec: DiagramSpec): void {
    const moved = activeSpec;
    if (startSpec === moved) return;
    history = commitDiagramSnapshot({ ...history, present: startSpec }, moved);
    syncMermaidFromSpec(moved);
  }

  function updateEdge(id: string, patch: Partial<DiagramEdge>): void {
    commitSpec({
      ...activeSpec,
      edges: activeSpec.edges.map((e) =>
        e.id === id ? { ...e, ...patch } : e,
      ),
    });
  }

  function deleteSelection(): void {
    if (selectedNodeIds.size === 0 && !selectedEdgeId) return;
    commitSpec(
      deleteDiagramSelection(activeSpec, selectedNodeIds, selectedEdgeId),
    );
    selectedNodeIds = new Set();
    selectedEdgeId = null;
  }

  function duplicateSelection(): void {
    const clip = copyDiagramSelection(activeSpec, selectedNodeIds);
    const res = pasteDiagramClipboard(activeSpec, clip, nextId("dup"));
    if (res.pastedIds.length > 0) {
      commitSpec(res.spec);
      selectedNodeIds = new Set(res.pastedIds);
    }
  }

  function copySelection(): void {
    clipboard = copyDiagramSelection(activeSpec, selectedNodeIds);
    statusNotice = `Copied ${clipboard.nodes.length} node(s).`;
  }

  function pasteSelection(): void {
    const res = pasteDiagramClipboard(activeSpec, clipboard, nextId("pst"));
    if (res.pastedIds.length > 0) {
      commitSpec(res.spec);
      selectedNodeIds = new Set(res.pastedIds);
    }
  }

  function runAutoLayout(orientation?: DiagramOrientation): void {
    commitSpec(applyAutoLayout(activeSpec, orientation));
    statusNotice = "Applied automatic topological layout.";
  }

  function alignSelection(mode: AlignmentMode): void {
    if (selectedNodeIds.size < 2) return;
    commitSpec({
      ...activeSpec,
      nodes: alignNodes(activeSpec.nodes, selectedNodeIds, mode),
    });
  }

  function distributeSelection(axis: "horizontal" | "vertical"): void {
    if (selectedNodeIds.size < 3) return;
    commitSpec({
      ...activeSpec,
      nodes: distributeNodes(activeSpec.nodes, selectedNodeIds, axis),
    });
  }

  function applyMermaidImport(sourceText: string): void {
    mermaidSourceDraft = sourceText;
    const res = importMermaidSubset(sourceText, activeSpec.name);
    mermaidWarnings = [...res.warnings];
    if (!res.ok || !res.spec) {
      mermaidImportError = res.error ?? "Mermaid import failed.";
      return;
    }
    mermaidImportError = null;
    commitSpec({
      ...res.spec,
      id: activeSpec.id,
      revision: activeSpec.revision,
    });
    statusNotice = "Imported Mermaid subset to visual canvas.";
  }

  async function saveCurrent(): Promise<void> {
    saving = true;
    error = null;
    try {
      const toSave: DiagramSpec = {
        ...activeSpec,
        mermaidSource: mermaidSourceDraft,
      };
      const saved = await saveDiagramSpec(toSave);
      replacePresentWithoutHistory(saved);
      const report = await listSavedDiagrams();
      savedDiagrams = [...report.diagrams];
      statusNotice = `Saved '${saved.name}' (rev ${saved.revision}).`;
    } catch (err) {
      error = classifyError(err, { source: "feature:diagrams:save" });
    } finally {
      saving = false;
    }
  }

  async function removeSaved(id: string): Promise<void> {
    error = null;
    try {
      await deleteSavedDiagram(id);
      const report = await listSavedDiagrams();
      savedDiagrams = [...report.diagrams];
      statusNotice = `Deleted saved diagram '${id}'.`;
    } catch (err) {
      error = classifyError(err, { source: "feature:diagrams:delete" });
    }
  }

  async function saveAsReusableTemplate(): Promise<void> {
    error = null;
    try {
      const slug = activeSpec.name
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-|-$/g, "");
      const tplId = `usr.diag.${slug || "diagram"}-${Date.now().toString(36).slice(-4)}`;
      const tpl = diagramSpecToTemplateDefinition(activeSpec, tplId);
      const saved = await saveUserTemplate({
        definition: tpl,
        createOnly: true,
      });
      statusNotice = `Saved reusable template '${saved.name}' (${saved.id}).`;
    } catch (err) {
      error = classifyError(err, { source: "feature:diagrams:toTemplate" });
    }
  }

  async function exportFormat(
    kind: "json" | "mermaid" | "svg" | "png",
    theme: "light" | "dark",
  ): Promise<void> {
    error = null;
    try {
      const base =
        activeSpec.name
          .toLowerCase()
          .replace(/[^a-z0-9._-]+/g, "-")
          .replace(/^-|-$/g, "") || "diagram";

      if (kind === "json") {
        const bytes = new TextEncoder().encode(
          JSON.stringify(activeSpec, null, 2),
        );
        const p = await exportDiagramFileWithDialog(
          `${base}.json`,
          "Diagram JSON",
          ["json"],
          bytes,
        );
        if (p) statusNotice = `Exported JSON to ${p}`;
        return;
      }
      if (kind === "mermaid") {
        const bytes = new TextEncoder().encode(
          exportDiagramMarkdownBlock(activeSpec),
        );
        const p = await exportDiagramFileWithDialog(
          `${base}.md`,
          "Markdown Mermaid Block",
          ["md", "mmd"],
          bytes,
        );
        if (p) statusNotice = `Exported Mermaid Markdown to ${p}`;
        return;
      }

      const svgText = exportDiagramToSvg(activeSpec, theme);
      if (kind === "svg") {
        const bytes = new TextEncoder().encode(svgText);
        const p = await exportDiagramFileWithDialog(
          `${base}.svg`,
          "SVG Image",
          ["svg"],
          bytes,
        );
        if (p) statusNotice = `Exported SVG to ${p}`;
        return;
      }

      // PNG conversion via offscreen HTMLCanvasElement from sanitized SVG data URI
      const img = new Image();
      const svgUri = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgText)}`;
      const pngBytes = await new Promise<Uint8Array>((resolve, reject) => {
        img.onload = () => {
          const canvas = document.createElement("canvas");
          canvas.width = Math.max(1, img.width);
          canvas.height = Math.max(1, img.height);
          const ctx = canvas.getContext("2d");
          if (!ctx) {
            reject(new Error("Canvas 2D context unavailable"));
            return;
          }
          ctx.drawImage(img, 0, 0);
          canvas.toBlob((blob) => {
            if (!blob) {
              reject(new Error("PNG encoding returned empty blob"));
              return;
            }
            void blob.arrayBuffer().then((buf) => resolve(new Uint8Array(buf)));
          }, "image/png");
        };
        img.onerror = () => reject(new Error("Failed to rasterize SVG to PNG"));
        img.src = svgUri;
      });
      const p = await exportDiagramFileWithDialog(
        `${base}.png`,
        "PNG Image",
        ["png"],
        pngBytes,
      );
      if (p) statusNotice = `Exported PNG to ${p}`;
    } catch (err) {
      error = classifyError(err, { source: "feature:diagrams:export" });
    }
  }

  return {
    get savedDiagrams() {
      return savedDiagrams;
    },
    get warnings() {
      return warnings;
    },
    get activeSpec() {
      return activeSpec;
    },
    get canUndo() {
      return canUndo;
    },
    get canRedo() {
      return canRedo;
    },
    get isGuided() {
      return isGuided;
    },
    get selectedNodeIds() {
      return selectedNodeIds;
    },
    set selectedNodeIds(v: Set<string>) {
      selectedNodeIds = v;
    },
    get selectedEdgeId() {
      return selectedEdgeId;
    },
    set selectedEdgeId(v: string | null) {
      selectedEdgeId = v;
    },
    get selectedNodes() {
      return selectedNodes;
    },
    get selectedEdge() {
      return selectedEdge;
    },
    get mermaidSourceDraft() {
      return mermaidSourceDraft;
    },
    get mermaidWarnings() {
      return mermaidWarnings;
    },
    get mermaidImportError() {
      return mermaidImportError;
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
    clearError: () => {
      error = null;
    },
    initialize,
    loadSpec,
    loadPreset,
    createBlank,
    commitSpec,
    undo,
    redo,
    addNode,
    addGroup,
    connectNodes,
    updateNode,
    moveNodesLive,
    finalizeNodeDrag,
    updateEdge,
    deleteSelection,
    duplicateSelection,
    copySelection,
    pasteSelection,
    runAutoLayout,
    alignSelection,
    distributeSelection,
    applyMermaidImport,
    saveCurrent,
    removeSaved,
    saveAsReusableTemplate,
    exportFormat,
  };
}
