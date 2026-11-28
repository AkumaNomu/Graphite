export const ZOOM_MIN = 0.1;
export const ZOOM_MAX = 1.6;
export const ZOOM_STEP = 0.1;
export const ZOOM_PRESETS = [0.25, 0.5, 0.75, 1, 1.25, 1.5] as const;

export interface BoardViewport {
  readonly zoom: number;
  readonly panX: number;
  readonly panY: number;
}

export interface WheelGestureInput {
  readonly deltaX: number;
  readonly deltaY: number;
  readonly deltaMode: number;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  readonly viewportHeight: number;
  readonly anchor: { readonly x: number; readonly y: number };
}

export function zoomBoardAt(
  viewport: BoardViewport,
  targetZoom: number,
  anchor: { readonly x: number; readonly y: number },
): BoardViewport {
  const zoom = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, targetZoom));
  const ratio = zoom / viewport.zoom;
  return {
    zoom,
    panX: anchor.x - (anchor.x - viewport.panX) * ratio,
    panY: anchor.y - (anchor.y - viewport.panY) * ratio,
  };
}

export function stepZoomLevel(
  currentZoom: number,
  direction: "in" | "out",
): number {
  const delta = direction === "in" ? ZOOM_STEP : -ZOOM_STEP;
  const next = Math.round((currentZoom + delta) * 100) / 100;
  return Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, next));
}

export function panBoardBy(
  viewport: BoardViewport,
  dx: number,
  dy: number,
): BoardViewport {
  return {
    zoom: viewport.zoom,
    panX: viewport.panX + dx,
    panY: viewport.panY + dy,
  };
}

export function applyWheelGesture(
  viewport: BoardViewport,
  input: WheelGestureInput,
): BoardViewport {
  const unit =
    input.deltaMode === 1
      ? 16
      : input.deltaMode === 2
        ? Math.max(1, input.viewportHeight)
        : 1;

  if (input.ctrlKey || input.metaKey) {
    const targetZoom = viewport.zoom * Math.exp(-input.deltaY * unit * 0.0015);
    return zoomBoardAt(viewport, targetZoom, input.anchor);
  }

  if (input.shiftKey && input.deltaX === 0 && input.deltaY !== 0) {
    return panBoardBy(viewport, -input.deltaY * unit, 0);
  }

  return panBoardBy(viewport, -input.deltaX * unit, -input.deltaY * unit);
}

export function resolvePanArrowDelta(
  key: string,
  shiftKey: boolean,
): { readonly dx: number; readonly dy: number } | null {
  const step = shiftKey ? 160 : 48;
  switch (key) {
    case "ArrowLeft":
      return { dx: step, dy: 0 };
    case "ArrowRight":
      return { dx: -step, dy: 0 };
    case "ArrowUp":
      return { dx: 0, dy: step };
    case "ArrowDown":
      return { dx: 0, dy: -step };
    default:
      return null;
  }
}
