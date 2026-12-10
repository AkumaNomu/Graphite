<script lang="ts" module>
  export type IconName =
    | "graphite"
    | "minimize"
    | "maximize"
    | "restore"
    | "close"
    | "rail"
    | "pin"
    | "plus"
    | "select"
    | "pan"
    | "text"
    | "entity"
    | "port"
    | "connect"
    | "group"
    | "undo"
    | "redo"
    | "layout"
    | "inspector"
    | "zoom-in"
    | "zoom-out"
    | "fit"
    | "grid"
    | "search"
    | "command"
    | "canvas"
    | "atlas"
    | "back"
    | "open-resource"
    | "drag-handle"
    | "circle"
    | "chevron-down"
    | "more"
    | "chevron-right"
    | "trash"
    | "edit"
    | "copy"
    | "save"
    | "folder-open"
    | "upload"
    | "download"
    | "layers"
    | "table"
    | "tree"
    | "timeline"
    | "graph"
    | "sparkles"
    | "settings"
    | "check"
    | "warning";
</script>

<script lang="ts">
  import {
    Box,
    Minus,
    Square,
    Copy,
    X,
    PanelLeft,
    Pin,
    Plus,
    MousePointer2,
    Hand,
    Type,
    CircleDot,
    GitBranch,
    Group,
    Undo2,
    Redo2,
    LayoutDashboard,
    PanelRight,
    ZoomIn,
    ZoomOut,
    Maximize,
    Grid2X2,
    Search,
    Command,
    PanelsTopLeft,
    Network,
    ArrowLeft,
    ArrowUpRight,
    GripVertical,
    Circle,
    ChevronDown,
    Ellipsis,
    ChevronRight,
    Trash2,
    Pencil,
    Save,
    FolderOpen,
    Upload,
    Download,
    Layers,
    Table,
    TreePine,
    ListTree,
    Sparkles,
    Settings,
    Check,
    TriangleAlert,
  } from "@lucide/svelte";

  const icons = {
    graphite: Box,
    minimize: Minus,
    maximize: Square,
    restore: Copy,
    close: X,
    rail: PanelLeft,
    pin: Pin,
    plus: Plus,
    select: MousePointer2,
    pan: Hand,
    text: Type,
    entity: Box,
    port: CircleDot,
    connect: GitBranch,
    group: Group,
    undo: Undo2,
    redo: Redo2,
    layout: LayoutDashboard,
    inspector: PanelRight,
    "zoom-in": ZoomIn,
    "zoom-out": ZoomOut,
    fit: Maximize,
    grid: Grid2X2,
    search: Search,
    command: Command,
    canvas: PanelsTopLeft,
    atlas: Network,
    back: ArrowLeft,
    "open-resource": ArrowUpRight,
    "drag-handle": GripVertical,
    circle: Circle,
    "chevron-down": ChevronDown,
    more: Ellipsis,
    "chevron-right": ChevronRight,
    trash: Trash2,
    edit: Pencil,
    copy: Copy,
    save: Save,
    "folder-open": FolderOpen,
    upload: Upload,
    download: Download,
    layers: Layers,
    table: Table,
    tree: TreePine,
    timeline: ListTree,
    graph: Network,
    sparkles: Sparkles,
    settings: Settings,
    check: Check,
    warning: TriangleAlert,
  } as const;

  let {
    name,
    size = 15,
    strokeWidth = 1.6,
  }: {
    name: IconName;
    size?: number;
    strokeWidth?: number;
  } = $props();
  const Glyph = $derived(icons[name]);
</script>

<Glyph {size} {strokeWidth} aria-hidden="true" class="g-icon" />
