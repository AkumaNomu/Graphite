import {
  MAX_ARRAY_LENGTH,
  MAX_DP_CELLS,
  MAX_GRAPH_EDGES,
  MAX_GRAPH_NODES,
  MAX_TRACE_EVENTS,
  TRACE_SCHEMA_VERSION,
  type AlgorithmExecutionTrace,
  type PseudocodeLine,
  type TraceEventKind,
  type TraceStepEvent,
} from "./types.ts";

export const PLAYBACK_SPEEDS = [0.25, 0.5, 1, 1.5, 2, 4] as const;

export function clampStepIndex(index: number, totalSteps: number): number {
  if (totalSteps <= 0) return 0;
  if (!Number.isFinite(index)) return 0;
  return Math.max(0, Math.min(totalSteps - 1, Math.floor(index)));
}

export function stepForward(currentIndex: number, totalSteps: number): number {
  return clampStepIndex(currentIndex + 1, totalSteps);
}

export function stepBackward(currentIndex: number, totalSteps: number): number {
  return clampStepIndex(currentIndex - 1, totalSteps);
}

export function jumpToFirst(): number {
  return 0;
}

export function jumpToLast(totalSteps: number): number {
  return Math.max(0, totalSteps - 1);
}

export function findNextMilestoneStep(
  events: readonly TraceStepEvent[],
  currentIndex: number,
  milestoneKinds: readonly TraceEventKind[],
): number {
  if (events.length === 0) return 0;
  const set = new Set<TraceEventKind>(milestoneKinds);
  for (let i = Math.max(0, currentIndex + 1); i < events.length; i += 1) {
    const evt = events[i];
    if (evt && set.has(evt.kind)) {
      return i;
    }
  }
  return events.length - 1;
}

export function findPrevMilestoneStep(
  events: readonly TraceStepEvent[],
  currentIndex: number,
  milestoneKinds: readonly TraceEventKind[],
): number {
  if (events.length === 0) return 0;
  const set = new Set<TraceEventKind>(milestoneKinds);
  for (let i = Math.min(events.length - 1, currentIndex - 1); i >= 0; i -= 1) {
    const evt = events[i];
    if (evt && set.has(evt.kind)) {
      return i;
    }
  }
  return 0;
}

export function computeProgressPercent(
  currentIndex: number,
  totalSteps: number,
): number {
  if (totalSteps <= 1) return 100;
  const clamped = clampStepIndex(currentIndex, totalSteps);
  return Math.round((clamped / (totalSteps - 1)) * 100);
}

export function computeStepIntervalMs(speed: number): number {
  const safeSpeed = Number.isFinite(speed) && speed > 0 ? speed : 1;
  return Math.max(90, Math.round(680 / safeSpeed));
}

const VALID_EVENT_KINDS = new Set<TraceEventKind>([
  "init",
  "compare",
  "swap",
  "read",
  "write",
  "visit",
  "enqueue",
  "dequeue",
  "push",
  "pop",
  "relax",
  "recurse",
  "return",
  "partition",
  "merge",
  "update_cell",
  "highlight",
  "complete",
]);

export interface TraceValidationResult {
  readonly ok: boolean;
  readonly errors: readonly string[];
  readonly trace?: AlgorithmExecutionTrace;
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function validateTraceDocument(raw: unknown): TraceValidationResult {
  const errors: string[] = [];
  if (!isPlainRecord(raw)) {
    return { ok: false, errors: ["Trace root must be a JSON object."] };
  }

  if (raw.schemaVersion !== TRACE_SCHEMA_VERSION) {
    errors.push(
      `Unsupported trace schemaVersion (expected ${TRACE_SCHEMA_VERSION}).`,
    );
  }

  const origin =
    raw.origin === "verified_algorithm" ||
    raw.origin === "authored_demonstration"
      ? raw.origin
      : null;
  if (!origin) {
    errors.push(
      'Trace origin must be "verified_algorithm" or "authored_demonstration".',
    );
  }

  const algorithmId =
    typeof raw.algorithmId === "string" && raw.algorithmId.trim().length > 0
      ? raw.algorithmId.trim()
      : "";
  if (!algorithmId) {
    errors.push("algorithmId must be a non-empty string.");
  }

  const title =
    typeof raw.title === "string" && raw.title.trim().length > 0
      ? raw.title.trim()
      : "";
  if (!title) {
    errors.push("title must be a non-empty string.");
  }

  if (!Array.isArray(raw.pseudocode) || raw.pseudocode.length > 120) {
    errors.push("pseudocode must be an array with at most 120 lines.");
  }
  const lineIds = new Set<string>();
  const pseudocode: PseudocodeLine[] = [];
  if (Array.isArray(raw.pseudocode)) {
    for (let i = 0; i < raw.pseudocode.length; i += 1) {
      const line = raw.pseudocode[i];
      if (
        !isPlainRecord(line) ||
        typeof line.id !== "string" ||
        typeof line.text !== "string"
      ) {
        errors.push(`pseudocode[${i}] must have string id and text.`);
        continue;
      }
      lineIds.add(line.id);
      pseudocode.push({
        id: line.id,
        text: line.text.slice(0, 200),
        indent:
          typeof line.indent === "number" && line.indent >= 0
            ? Math.min(8, Math.floor(line.indent))
            : 0,
      });
    }
  }

  if (!Array.isArray(raw.events) || raw.events.length === 0) {
    errors.push("events must be a non-empty array.");
  } else if (raw.events.length > MAX_TRACE_EVENTS) {
    errors.push(`events exceeds limit of ${MAX_TRACE_EVENTS}.`);
  }

  const validatedEvents: TraceStepEvent[] = [];
  if (Array.isArray(raw.events) && raw.events.length <= MAX_TRACE_EVENTS) {
    for (let i = 0; i < raw.events.length; i += 1) {
      const evt = raw.events[i];
      if (!isPlainRecord(evt)) {
        errors.push(`events[${i}] must be an object.`);
        continue;
      }
      if (
        typeof evt.kind !== "string" ||
        !VALID_EVENT_KINDS.has(evt.kind as TraceEventKind)
      ) {
        errors.push(`events[${i}].kind "${String(evt.kind)}" is invalid.`);
      }
      if (typeof evt.lineId !== "string") {
        errors.push(`events[${i}].lineId must be a string.`);
      } else if (
        pseudocode.length > 0 &&
        evt.lineId.length > 0 &&
        !lineIds.has(evt.lineId)
      ) {
        errors.push(
          `events[${i}].lineId "${evt.lineId}" does not exist in pseudocode.`,
        );
      }
      if (typeof evt.explanation !== "string") {
        errors.push(`events[${i}].explanation must be a string.`);
      }
      if (!isPlainRecord(evt.snapshot)) {
        errors.push(`events[${i}].snapshot must be an object.`);
        continue;
      }

      const snap = evt.snapshot;
      if (snap.array !== undefined) {
        if (!isPlainRecord(snap.array) || !Array.isArray(snap.array.values)) {
          errors.push(`events[${i}].snapshot.array.values must be an array.`);
        } else if (snap.array.values.length > MAX_ARRAY_LENGTH) {
          errors.push(
            `events[${i}].snapshot.array exceeds ${MAX_ARRAY_LENGTH} elements.`,
          );
        }
      }
      if (snap.graph !== undefined) {
        if (
          !isPlainRecord(snap.graph) ||
          !Array.isArray(snap.graph.nodes) ||
          !Array.isArray(snap.graph.edges)
        ) {
          errors.push(
            `events[${i}].snapshot.graph must define nodes and edges arrays.`,
          );
        } else {
          if (snap.graph.nodes.length > MAX_GRAPH_NODES) {
            errors.push(
              `events[${i}].snapshot.graph.nodes exceeds ${MAX_GRAPH_NODES}.`,
            );
          }
          if (snap.graph.edges.length > MAX_GRAPH_EDGES) {
            errors.push(
              `events[${i}].snapshot.graph.edges exceeds ${MAX_GRAPH_EDGES}.`,
            );
          }
        }
      }
      if (snap.dpTable !== undefined) {
        if (
          !isPlainRecord(snap.dpTable) ||
          !Array.isArray(snap.dpTable.cells)
        ) {
          errors.push(`events[${i}].snapshot.dpTable.cells must be an array.`);
        } else {
          const rows = snap.dpTable.cells.length;
          const cols = Array.isArray(snap.dpTable.cells[0])
            ? snap.dpTable.cells[0].length
            : 0;
          if (rows * cols > MAX_DP_CELLS) {
            errors.push(
              `events[${i}].snapshot.dpTable exceeds ${MAX_DP_CELLS} cells.`,
            );
          }
        }
      }

      if (errors.length === 0) {
        validatedEvents.push({
          index: i,
          kind: evt.kind as TraceEventKind,
          lineId: String(evt.lineId),
          explanation: String(evt.explanation).slice(0, 500),
          ...(Array.isArray(evt.invariants)
            ? { invariants: evt.invariants.map((item) => String(item)) }
            : {}),
          snapshot: snap as unknown as TraceStepEvent["snapshot"],
        });
      }
    }
  }

  if (errors.length > 0 || !origin) {
    return { ok: false, errors };
  }

  return {
    ok: true,
    errors: [],
    trace: {
      schemaVersion: TRACE_SCHEMA_VERSION,
      origin,
      algorithmId,
      title,
      pseudocode,
      events: validatedEvents,
      truncated: Boolean(raw.truncated),
      warnings: Array.isArray(raw.warnings)
        ? raw.warnings.map((w) => String(w))
        : [],
      finalSummary:
        typeof raw.finalSummary === "string"
          ? raw.finalSummary
          : "Trace loaded.",
    },
  };
}
