import { getAlgorithmDefinition } from "./presets.ts";
import {
  MAX_ARRAY_LENGTH,
  MAX_DP_CELLS,
  MAX_GRAPH_EDGES,
  MAX_GRAPH_NODES,
  MAX_TRACE_EVENTS,
  TRACE_SCHEMA_VERSION,
  type AlgorithmDefinition,
  type AlgorithmExecutionTrace,
  type AlgorithmStateSnapshot,
  type ArraySnapshot,
  type AuxContainerSnapshot,
  type CallFrameSnapshot,
  type DpTableSnapshot,
  type GraphSnapshot,
  type GraphTraceEdge,
  type GraphTraceNode,
  type OperationCounters,
  type TraceEventKind,
  type TraceStepEvent,
} from "./types.ts";

export interface TraceRunOptions {
  readonly maxSteps?: number;
  readonly signal?: { cancelled: boolean };
}

export interface ParsedKnapsackItem {
  readonly name: string;
  readonly weight: number;
  readonly value: number;
}

class TraceRecorder {
  readonly events: TraceStepEvent[] = [];
  truncated = false;
  readonly warnings: string[] = [];
  private readonly maxSteps: number;
  private readonly signal: { cancelled: boolean } | undefined;

  counters: {
    comparisons: number;
    swaps: number;
    reads: number;
    writes: number;
    visits: number;
    relaxations: number;
    cellsUpdated: number;
  } = {
    comparisons: 0,
    swaps: 0,
    reads: 0,
    writes: 0,
    visits: 0,
    relaxations: 0,
    cellsUpdated: 0,
  };

  constructor(options?: TraceRunOptions) {
    const requested = options?.maxSteps ?? MAX_TRACE_EVENTS;
    this.maxSteps = Math.max(
      10,
      Math.min(MAX_TRACE_EVENTS, Math.floor(requested)),
    );
    this.signal = options?.signal;
  }

  canContinue(): boolean {
    if (this.signal?.cancelled) {
      if (!this.truncated) {
        this.truncated = true;
        this.warnings.push("Trace generation cancelled by user.");
      }
      return false;
    }
    if (this.events.length >= this.maxSteps) {
      if (!this.truncated) {
        this.truncated = true;
        this.warnings.push(
          `Trace truncated at safety limit (${this.maxSteps} steps).`,
        );
      }
      return false;
    }
    return true;
  }

  emit(
    kind: TraceEventKind,
    lineId: string,
    explanation: string,
    snapshot: Omit<AlgorithmStateSnapshot, "counters">,
    invariants?: readonly string[],
  ): boolean {
    if (!this.canContinue()) {
      return false;
    }
    const index = this.events.length;
    const counters: OperationCounters = {
      comparisons: this.counters.comparisons,
      swaps: this.counters.swaps,
      reads: this.counters.reads,
      writes: this.counters.writes,
      visits: this.counters.visits,
      relaxations: this.counters.relaxations,
      cellsUpdated: this.counters.cellsUpdated,
      stepCount: index + 1,
    };
    this.events.push({
      index,
      kind,
      lineId,
      explanation,
      ...(invariants !== undefined ? { invariants: [...invariants] } : {}),
      snapshot: {
        ...snapshot,
        counters,
      },
    });
    return true;
  }
}

export function createSeededRng(seed: number): () => number {
  let state = seed >>> 0 || 1;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function generateSeededArrayString(count = 8, seed = 42): string {
  const safeCount = Math.max(2, Math.min(24, Math.floor(count)));
  const rng = createSeededRng(seed);
  const vals: number[] = [];
  for (let i = 0; i < safeCount; i += 1) {
    vals.push(Math.floor(rng() * 88) + 8);
  }
  return vals.join(", ");
}

export function parseNumberArray(raw: unknown): number[] {
  if (Array.isArray(raw)) {
    const out = raw.map((v) => Number(v));
    if (out.some((n) => !Number.isFinite(n))) {
      throw new Error("Array contains non-finite numbers.");
    }
    if (out.length > MAX_ARRAY_LENGTH) {
      throw new Error(`Array exceeds limit of ${MAX_ARRAY_LENGTH} elements.`);
    }
    return out;
  }
  const text = typeof raw === "string" ? raw.trim() : String(raw ?? "").trim();
  if (text.length === 0) {
    return [];
  }
  const tokens = text
    .split(/[\s,;]+/)
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
  if (tokens.length > MAX_ARRAY_LENGTH) {
    throw new Error(`Array exceeds limit of ${MAX_ARRAY_LENGTH} elements.`);
  }
  const nums: number[] = [];
  for (const tok of tokens) {
    const num = Number(tok);
    if (!Number.isFinite(num)) {
      throw new Error(`Invalid numeric value "${tok}" in array.`);
    }
    nums.push(num);
  }
  return nums;
}

export interface ParsedGraph {
  readonly nodes: readonly GraphTraceNode[];
  readonly edges: readonly GraphTraceEdge[];
  readonly directed: boolean;
  readonly weighted: boolean;
  readonly adjacency: ReadonlyMap<
    string,
    readonly {
      readonly to: string;
      readonly weight: number;
      readonly edgeId: string;
    }[]
  >;
}

export function parseGraphInput(
  rawEdges: unknown,
  directed: boolean,
  weighted: boolean,
  startNode: string,
): ParsedGraph {
  const text = typeof rawEdges === "string" ? rawEdges.trim() : "";
  const nodeIds = new Set<string>();
  const rawList: { from: string; to: string; weight: number }[] = [];

  if (text.length > 0) {
    const chunks = text
      .split(/[,\n;]+/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    if (chunks.length > MAX_GRAPH_EDGES) {
      throw new Error(`Edge count exceeds limit of ${MAX_GRAPH_EDGES}.`);
    }
    for (const chunk of chunks) {
      const m =
        /^([A-Za-z0-9_]+)\s*(?:->|-)\s*([A-Za-z0-9_]+)(?::\s*([-+]?\d+(?:\.\d+)?))?$/.exec(
          chunk,
        );
      if (!m) {
        throw new Error(
          `Invalid edge syntax "${chunk}". Expected "A->B" or "A->B:weight".`,
        );
      }
      const from = m[1]!;
      const to = m[2]!;
      const weight = m[3] !== undefined ? Number(m[3]) : 1;
      if (!Number.isFinite(weight)) {
        throw new Error(`Invalid edge weight in "${chunk}".`);
      }
      nodeIds.add(from);
      nodeIds.add(to);
      rawList.push({ from, to, weight });
    }
  }

  const trimmedStart = startNode.trim();
  if (trimmedStart.length > 0) {
    nodeIds.add(trimmedStart);
  }
  if (nodeIds.size === 0) {
    throw new Error("Graph must have at least one node.");
  }
  if (nodeIds.size > MAX_GRAPH_NODES) {
    throw new Error(`Graph exceeds limit of ${MAX_GRAPH_NODES} nodes.`);
  }

  const sortedIds = [...nodeIds].sort((a, b) => a.localeCompare(b));
  // Deterministic circular/chord placement
  const cx = 260;
  const cy = 155;
  const rx = 185;
  const ry = 115;
  const nodes: GraphTraceNode[] = sortedIds.map((id, i) => {
    const angle =
      -Math.PI / 2 + (2 * Math.PI * i) / Math.max(1, sortedIds.length);
    return {
      id,
      label: id,
      x: Math.round(cx + rx * Math.cos(angle)),
      y: Math.round(cy + ry * Math.sin(angle)),
    };
  });

  const adjMap = new Map<
    string,
    { to: string; weight: number; edgeId: string }[]
  >();
  for (const id of sortedIds) {
    adjMap.set(id, []);
  }

  const edges: GraphTraceEdge[] = rawList.map((e, idx) => {
    const edgeId = `e-${idx}-${e.from}-${e.to}`;
    adjMap.get(e.from)?.push({ to: e.to, weight: e.weight, edgeId });
    if (!directed && e.from !== e.to) {
      adjMap.get(e.to)?.push({ to: e.from, weight: e.weight, edgeId });
    }
    return {
      id: edgeId,
      from: e.from,
      to: e.to,
      ...(weighted ? { weight: e.weight } : {}),
    };
  });

  return {
    nodes,
    edges,
    directed,
    weighted,
    adjacency: adjMap,
  };
}

export function parseKnapsackItems(raw: unknown): ParsedKnapsackItem[] {
  const text = typeof raw === "string" ? raw.trim() : "";
  if (text.length === 0) {
    return [];
  }
  const chunks = text
    .split(/[,\n;]+/)
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
  const items: ParsedKnapsackItem[] = [];
  for (const chunk of chunks) {
    const parts = chunk.split(":").map((s) => s.trim());
    if (parts.length !== 3) {
      throw new Error(
        `Invalid knapsack item "${chunk}". Expected "Name:weight:value".`,
      );
    }
    const name = parts[0] || `Item ${items.length + 1}`;
    const weight = Number(parts[1]);
    const value = Number(parts[2]);
    if (!Number.isInteger(weight) || weight < 1) {
      throw new Error(
        `Knapsack item "${name}" weight must be an integer >= 1.`,
      );
    }
    if (!Number.isFinite(value) || value < 0) {
      throw new Error(`Knapsack item "${name}" value must be >= 0.`);
    }
    items.push({ name, weight, value });
  }
  return items;
}

function makeArraySnapshot(
  arr: readonly number[],
  opts?: Partial<Omit<ArraySnapshot, "values">>,
): ArraySnapshot {
  return {
    values: [...arr],
    activeIndices: [...(opts?.activeIndices ?? [])],
    compareIndices: [...(opts?.compareIndices ?? [])],
    swapIndices: [...(opts?.swapIndices ?? [])],
    sortedIndices: [...(opts?.sortedIndices ?? [])],
    ...(opts?.pivotIndex !== undefined ? { pivotIndex: opts.pivotIndex } : {}),
    ...(opts?.range !== undefined ? { range: opts.range } : {}),
    ...(opts?.pointers !== undefined ? { pointers: { ...opts.pointers } } : {}),
  };
}

function makeGraphSnapshot(
  graph: ParsedGraph,
  opts: {
    visitedIds?: Iterable<string>;
    frontierIds?: Iterable<string>;
    currentId?: string;
    activeEdgeId?: string;
    pathIds?: readonly string[];
    distances?: Readonly<Record<string, number | string>>;
    parents?: Readonly<Record<string, string | null>>;
  },
): GraphSnapshot {
  return {
    directed: graph.directed,
    weighted: graph.weighted,
    nodes: graph.nodes,
    edges: graph.edges,
    visitedIds: [...(opts.visitedIds ?? [])],
    frontierIds: [...(opts.frontierIds ?? [])],
    ...(opts.currentId !== undefined ? { currentId: opts.currentId } : {}),
    ...(opts.activeEdgeId !== undefined
      ? { activeEdgeId: opts.activeEdgeId }
      : {}),
    ...(opts.pathIds !== undefined ? { pathIds: [...opts.pathIds] } : {}),
    ...(opts.distances !== undefined
      ? { distances: { ...opts.distances } }
      : {}),
    ...(opts.parents !== undefined ? { parents: { ...opts.parents } } : {}),
  };
}

function runBubbleSort(
  def: AlgorithmDefinition,
  input: number[],
  rec: TraceRecorder,
): string {
  const arr = [...input];
  const n = arr.length;
  const sorted = new Set<number>();

  rec.emit("init", "bs-1", `Starting Bubble Sort on ${n} element(s).`, {
    array: makeArraySnapshot(arr),
    variables: { n },
  });

  if (n <= 1) {
    if (n === 1) sorted.add(0);
    rec.emit("complete", "bs-7", "Array of length <= 1 is trivially sorted.", {
      array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
      variables: { n },
    });
    return `Sorted [${arr.join(", ")}]`;
  }

  for (let pass = 0; pass < n - 1; pass += 1) {
    let swapped = false;
    for (let j = 0; j < n - pass - 1; j += 1) {
      rec.counters.reads += 2;
      rec.counters.comparisons += 1;
      const a = arr[j]!;
      const b = arr[j + 1]!;
      if (
        !rec.emit(
          "compare",
          "bs-4",
          `Compare arr[${j}] (${a}) and arr[${j + 1}] (${b}).`,
          {
            array: makeArraySnapshot(arr, {
              compareIndices: [j, j + 1],
              sortedIndices: [...sorted],
              pointers: { j },
            }),
            variables: { pass, j, swapped },
          },
          def.invariants,
        )
      ) {
        return "Trace truncated";
      }

      if (a > b) {
        arr[j] = b;
        arr[j + 1] = a;
        swapped = true;
        rec.counters.swaps += 1;
        rec.counters.writes += 2;
        if (
          !rec.emit(
            "swap",
            "bs-5",
            `Swap ${a} and ${b} because ${a} > ${b}.`,
            {
              array: makeArraySnapshot(arr, {
                swapIndices: [j, j + 1],
                sortedIndices: [...sorted],
                pointers: { j },
              }),
              variables: { pass, j, swapped: true },
            },
            def.invariants,
          )
        ) {
          return "Trace truncated";
        }
      }
    }
    sorted.add(n - pass - 1);
    rec.emit(
      "highlight",
      "bs-6",
      `Position ${n - pass - 1} (${arr[n - pass - 1]}) is now in final position.`,
      {
        array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
        variables: { pass, swapped },
      },
    );
    if (!swapped) {
      for (let k = 0; k < n; k += 1) sorted.add(k);
      rec.emit("complete", "bs-7", "No swaps in pass; stopping early.", {
        array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
        variables: { pass, swapped: false },
      });
      return `Sorted [${arr.join(", ")}] cleanly with early exit`;
    }
  }

  for (let k = 0; k < n; k += 1) sorted.add(k);
  rec.emit("complete", "bs-7", "All elements sorted.", {
    array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
    variables: { n },
  });
  return `Sorted [${arr.join(", ")}]`;
}

function runInsertionSort(
  def: AlgorithmDefinition,
  input: number[],
  rec: TraceRecorder,
): string {
  const arr = [...input];
  const n = arr.length;
  rec.emit("init", "is-1", `Starting Insertion Sort on ${n} element(s).`, {
    array: makeArraySnapshot(arr, { sortedIndices: n > 0 ? [0] : [] }),
    variables: { n },
  });

  for (let i = 1; i < n; i += 1) {
    const key = arr[i]!;
    rec.counters.reads += 1;
    let j = i - 1;
    const prefix = Array.from({ length: i }, (_, idx) => idx);
    if (
      !rec.emit(
        "read",
        "is-2",
        `Pick key = arr[${i}] (${key}) to insert into sorted prefix [0..${i - 1}].`,
        {
          array: makeArraySnapshot(arr, {
            activeIndices: [i],
            sortedIndices: prefix,
            pointers: { i, j },
          }),
          variables: { i, key, j },
        },
        def.invariants,
      )
    ) {
      return "Trace truncated";
    }

    while (j >= 0) {
      rec.counters.reads += 1;
      rec.counters.comparisons += 1;
      const cur = arr[j]!;
      const shouldShift = cur > key;
      if (
        !rec.emit(
          "compare",
          "is-3",
          `Compare arr[${j}] (${cur}) > key (${key}): ${shouldShift}.`,
          {
            array: makeArraySnapshot(arr, {
              compareIndices: [j, j + 1],
              sortedIndices: prefix,
              pointers: { i, j },
            }),
            variables: { i, key, j },
          },
        )
      ) {
        return "Trace truncated";
      }
      if (!shouldShift) break;
      arr[j + 1] = cur;
      rec.counters.writes += 1;
      if (
        !rec.emit(
          "write",
          "is-4",
          `Shift arr[${j}] (${cur}) right to index ${j + 1}.`,
          {
            array: makeArraySnapshot(arr, {
              swapIndices: [j, j + 1],
              sortedIndices: prefix,
              pointers: { i, j },
            }),
            variables: { i, key, j },
          },
        )
      ) {
        return "Trace truncated";
      }
      j -= 1;
    }

    arr[j + 1] = key;
    rec.counters.writes += 1;
    const updatedPrefix = Array.from({ length: i + 1 }, (_, idx) => idx);
    if (
      !rec.emit("write", "is-5", `Place key (${key}) at index ${j + 1}.`, {
        array: makeArraySnapshot(arr, {
          activeIndices: [j + 1],
          sortedIndices: updatedPrefix,
          pointers: { insert: j + 1 },
        }),
        variables: { i, key, insertedAt: j + 1 },
      })
    ) {
      return "Trace truncated";
    }
  }

  rec.emit("complete", "is-5", "Insertion Sort complete.", {
    array: makeArraySnapshot(arr, {
      sortedIndices: Array.from({ length: n }, (_, idx) => idx),
    }),
    variables: { n },
  });
  return `Sorted [${arr.join(", ")}]`;
}

function runSelectionSort(
  def: AlgorithmDefinition,
  input: number[],
  rec: TraceRecorder,
): string {
  const arr = [...input];
  const n = arr.length;
  const sorted: number[] = [];

  rec.emit("init", "ss-1", `Starting Selection Sort on ${n} element(s).`, {
    array: makeArraySnapshot(arr),
    variables: { n },
  });

  for (let i = 0; i < n - 1; i += 1) {
    let minIdx = i;
    rec.counters.reads += 1;
    rec.emit("highlight", "ss-2", `Assume minimum at index ${i} (${arr[i]}).`, {
      array: makeArraySnapshot(arr, {
        activeIndices: [minIdx],
        sortedIndices: sorted,
        pointers: { i, minIdx },
      }),
      variables: { i, minIdx },
    });

    for (let j = i + 1; j < n; j += 1) {
      rec.counters.reads += 2;
      rec.counters.comparisons += 1;
      const candidate = arr[j]!;
      const curMin = arr[minIdx]!;
      if (
        !rec.emit(
          "compare",
          "ss-4",
          `Compare arr[${j}] (${candidate}) with current min arr[${minIdx}] (${curMin}).`,
          {
            array: makeArraySnapshot(arr, {
              compareIndices: [j, minIdx],
              sortedIndices: sorted,
              pointers: { i, minIdx, j },
            }),
            variables: { i, minIdx, j },
          },
          def.invariants,
        )
      ) {
        return "Trace truncated";
      }
      if (candidate < curMin) {
        minIdx = j;
      }
    }

    if (minIdx !== i) {
      const tmp = arr[i]!;
      arr[i] = arr[minIdx]!;
      arr[minIdx] = tmp;
      rec.counters.swaps += 1;
      rec.counters.writes += 2;
      rec.emit(
        "swap",
        "ss-5",
        `Swap arr[${i}] and new min at index ${minIdx} (${arr[i]}).`,
        {
          array: makeArraySnapshot(arr, {
            swapIndices: [i, minIdx],
            sortedIndices: sorted,
            pointers: { i, minIdx },
          }),
          variables: { i, minIdx },
        },
      );
    }
    sorted.push(i);
  }

  rec.emit("complete", "ss-5", "Selection Sort complete.", {
    array: makeArraySnapshot(arr, {
      sortedIndices: Array.from({ length: n }, (_, idx) => idx),
    }),
    variables: { n },
  });
  return `Sorted [${arr.join(", ")}]`;
}

function runMergeSort(
  _def: AlgorithmDefinition,
  input: number[],
  rec: TraceRecorder,
): string {
  const arr = [...input];
  const n = arr.length;
  const callStack: CallFrameSnapshot[] = [];
  let frameCounter = 0;

  rec.emit("init", "ms-1", `Starting Merge Sort on ${n} element(s).`, {
    array: makeArraySnapshot(arr),
    callStack: [],
    variables: { n },
  });

  function mergeSortRange(left: number, right: number, depth: number): void {
    if (!rec.canContinue()) return;
    frameCounter += 1;
    const frameId = `ms-${frameCounter}`;
    callStack.push({
      id: frameId,
      label: "mergeSort",
      args: `[${left}..${right}]`,
      depth,
      state: "active",
    });

    if (left >= right) {
      rec.emit(
        "recurse",
        "ms-2",
        `Base case reached for [${left}..${right}].`,
        {
          array: makeArraySnapshot(arr, {
            activeIndices: left === right ? [left] : [],
            range: [left, right],
          }),
          callStack: [...callStack],
          variables: { left, right },
        },
      );
      callStack.pop();
      return;
    }

    const mid = Math.floor((left + right) / 2);
    rec.emit("recurse", "ms-3", `Split [${left}..${right}] at mid = ${mid}.`, {
      array: makeArraySnapshot(arr, {
        range: [left, right],
        pointers: { left, mid, right },
      }),
      callStack: [...callStack],
      variables: { left, mid, right },
    });

    const frame = callStack[callStack.length - 1];
    if (frame) {
      callStack[callStack.length - 1] = { ...frame, state: "waiting" };
    }
    mergeSortRange(left, mid, depth + 1);
    mergeSortRange(mid + 1, right, depth + 1);

    const frameBack = callStack[callStack.length - 1];
    if (frameBack) {
      callStack[callStack.length - 1] = { ...frameBack, state: "active" };
    }

    const leftCopy = arr.slice(left, mid + 1);
    const rightCopy = arr.slice(mid + 1, right + 1);
    rec.counters.reads += leftCopy.length + rightCopy.length;
    let p = 0;
    let q = 0;
    let k = left;

    while (p < leftCopy.length && q < rightCopy.length) {
      rec.counters.comparisons += 1;
      const lv = leftCopy[p]!;
      const rv = rightCopy[q]!;
      rec.emit(
        "compare",
        "ms-5",
        `Compare left (${lv}) and right (${rv}) for slot ${k}.`,
        {
          array: makeArraySnapshot(arr, {
            compareIndices: [left + p, mid + 1 + q],
            range: [left, right],
            pointers: { write: k },
          }),
          callStack: [...callStack],
          variables: { left, mid, right, k },
        },
      );
      if (lv <= rv) {
        arr[k] = lv;
        p += 1;
      } else {
        arr[k] = rv;
        q += 1;
      }
      rec.counters.writes += 1;
      rec.emit("merge", "ms-6", `Write ${arr[k]} into arr[${k}].`, {
        array: makeArraySnapshot(arr, {
          activeIndices: [k],
          range: [left, right],
          pointers: { write: k },
        }),
        callStack: [...callStack],
        variables: { k, value: arr[k]! },
      });
      k += 1;
    }

    while (p < leftCopy.length) {
      arr[k] = leftCopy[p]!;
      rec.counters.writes += 1;
      rec.emit(
        "merge",
        "ms-6",
        `Copy remaining left value ${arr[k]} to arr[${k}].`,
        {
          array: makeArraySnapshot(arr, {
            activeIndices: [k],
            range: [left, right],
          }),
          callStack: [...callStack],
          variables: { k, value: arr[k]! },
        },
      );
      p += 1;
      k += 1;
    }

    while (q < rightCopy.length) {
      arr[k] = rightCopy[q]!;
      rec.counters.writes += 1;
      rec.emit(
        "merge",
        "ms-6",
        `Copy remaining right value ${arr[k]} to arr[${k}].`,
        {
          array: makeArraySnapshot(arr, {
            activeIndices: [k],
            range: [left, right],
          }),
          callStack: [...callStack],
          variables: { k, value: arr[k]! },
        },
      );
      q += 1;
      k += 1;
    }

    callStack.pop();
  }

  if (n > 0) {
    mergeSortRange(0, n - 1, 0);
  }
  rec.emit("complete", "ms-1", "Merge Sort complete.", {
    array: makeArraySnapshot(arr, {
      sortedIndices: Array.from({ length: n }, (_, idx) => idx),
    }),
    callStack: [],
    variables: { n },
  });
  return `Sorted [${arr.join(", ")}]`;
}

function runQuicksort(
  def: AlgorithmDefinition,
  input: number[],
  rec: TraceRecorder,
): string {
  const arr = [...input];
  const n = arr.length;
  const sorted = new Set<number>();
  const callStack: CallFrameSnapshot[] = [];
  let frameCounter = 0;

  rec.emit("init", "qs-1", `Starting Quicksort on ${n} element(s).`, {
    array: makeArraySnapshot(arr),
    callStack: [],
    variables: { n },
  });

  function qs(low: number, high: number, depth: number): void {
    if (!rec.canContinue()) return;
    if (low > high) return;
    if (low === high) {
      sorted.add(low);
      rec.emit(
        "highlight",
        "qs-2",
        `Single-element range [${low}] (${arr[low]}) is in final position.`,
        {
          array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
          callStack: [...callStack],
          variables: { low, high },
        },
      );
      return;
    }

    frameCounter += 1;
    callStack.push({
      id: `qs-${frameCounter}`,
      label: "quickSort",
      args: `[${low}..${high}]`,
      depth,
      state: "active",
    });

    const pivot = arr[high]!;
    rec.counters.reads += 1;
    let i = low;
    rec.emit(
      "partition",
      "qs-3",
      `Choose pivot arr[${high}] = ${pivot} for range [${low}..${high}].`,
      {
        array: makeArraySnapshot(arr, {
          pivotIndex: high,
          sortedIndices: [...sorted],
          range: [low, high],
          pointers: { i, pivot: high },
        }),
        callStack: [...callStack],
        variables: { low, high, pivot, i },
      },
      def.invariants,
    );

    for (let j = low; j < high; j += 1) {
      rec.counters.reads += 1;
      rec.counters.comparisons += 1;
      const val = arr[j]!;
      rec.emit(
        "compare",
        "qs-4",
        `Compare arr[${j}] (${val}) <= pivot (${pivot}).`,
        {
          array: makeArraySnapshot(arr, {
            compareIndices: [j],
            pivotIndex: high,
            sortedIndices: [...sorted],
            range: [low, high],
            pointers: { i, j, pivot: high },
          }),
          callStack: [...callStack],
          variables: { i, j, pivot },
        },
      );
      if (val <= pivot) {
        if (i !== j) {
          const tmp = arr[i]!;
          arr[i] = arr[j]!;
          arr[j] = tmp;
          rec.counters.swaps += 1;
          rec.counters.writes += 2;
          rec.emit(
            "swap",
            "qs-5",
            `Swap arr[${i}] and arr[${j}] (${arr[i]} <= pivot).`,
            {
              array: makeArraySnapshot(arr, {
                swapIndices: [i, j],
                pivotIndex: high,
                sortedIndices: [...sorted],
                range: [low, high],
                pointers: { i, j, pivot: high },
              }),
              callStack: [...callStack],
              variables: { i, j, pivot },
            },
          );
        }
        i += 1;
      }
    }

    if (i !== high) {
      const tmp = arr[i]!;
      arr[i] = arr[high]!;
      arr[high] = tmp;
      rec.counters.swaps += 1;
      rec.counters.writes += 2;
    }
    sorted.add(i);
    rec.emit(
      "swap",
      "qs-6",
      `Place pivot ${pivot} at final sorted index ${i}.`,
      {
        array: makeArraySnapshot(arr, {
          activeIndices: [i],
          sortedIndices: [...sorted],
          range: [low, high],
          pointers: { pivot: i },
        }),
        callStack: [...callStack],
        variables: { pivotIndex: i, pivot },
      },
      def.invariants,
    );

    const frame = callStack[callStack.length - 1];
    if (frame) {
      callStack[callStack.length - 1] = { ...frame, state: "waiting" };
    }
    rec.emit(
      "recurse",
      "qs-7",
      `Recurse into [${low}..${i - 1}] and [${i + 1}..${high}].`,
      {
        array: makeArraySnapshot(arr, { sortedIndices: [...sorted] }),
        callStack: [...callStack],
        variables: { leftEnd: i - 1, rightStart: i + 1 },
      },
    );

    qs(low, i - 1, depth + 1);
    qs(i + 1, high, depth + 1);
    callStack.pop();
  }

  if (n > 0) {
    qs(0, n - 1, 0);
  }
  rec.emit("complete", "qs-1", "Quicksort complete.", {
    array: makeArraySnapshot(arr, {
      sortedIndices: Array.from({ length: n }, (_, idx) => idx),
    }),
    callStack: [],
    variables: { n },
  });
  return `Sorted [${arr.join(", ")}]`;
}

function runBinarySearch(
  def: AlgorithmDefinition,
  input: number[],
  target: number,
  rec: TraceRecorder,
): string {
  const arr = [...input].sort((a, b) => a - b);
  const n = arr.length;
  let low = 0;
  let high = n - 1;

  rec.emit(
    "init",
    "bin-1",
    `Binary Search for target ${target} across ${n} sorted element(s).`,
    {
      array: makeArraySnapshot(arr, {
        ...(n > 0 ? { range: [low, high], pointers: { low, high } } : {}),
      }),
      variables: { target, low, high },
    },
  );

  while (low <= high) {
    const mid = Math.floor((low + high) / 2);
    const val = arr[mid]!;
    rec.counters.reads += 1;
    rec.counters.comparisons += 1;
    if (
      !rec.emit(
        "compare",
        "bin-3",
        `Probe mid = ${mid}: arr[${mid}] = ${val} vs target ${target}.`,
        {
          array: makeArraySnapshot(arr, {
            activeIndices: [mid],
            range: [low, high],
            pointers: { low, mid, high },
          }),
          variables: { target, low, mid, high, probeValue: val },
        },
        def.invariants,
      )
    ) {
      return "Trace truncated";
    }

    if (val === target) {
      rec.emit("complete", "bin-4", `Found target ${target} at index ${mid}.`, {
        array: makeArraySnapshot(arr, {
          sortedIndices: [mid],
          pointers: { found: mid },
        }),
        variables: { target, foundIndex: mid },
      });
      return `Found ${target} at index ${mid}`;
    }

    if (val < target) {
      low = mid + 1;
      rec.emit(
        "highlight",
        "bin-5",
        `${val} < ${target}; narrow search to right half [${low}..${high}].`,
        {
          array: makeArraySnapshot(arr, {
            range: [low, high],
            pointers: low <= high ? { low, high } : {},
          }),
          variables: { target, low, high },
        },
      );
    } else {
      high = mid - 1;
      rec.emit(
        "highlight",
        "bin-6",
        `${val} > ${target}; narrow search to left half [${low}..${high}].`,
        {
          array: makeArraySnapshot(arr, {
            range: [low, high],
            pointers: low <= high ? { low, high } : {},
          }),
          variables: { target, low, high },
        },
      );
    }
  }

  rec.emit(
    "complete",
    "bin-7",
    `Target ${target} is not present in the array.`,
    {
      array: makeArraySnapshot(arr),
      variables: { target, foundIndex: -1 },
    },
  );
  return `Target ${target} not found (-1)`;
}

function runBfs(
  def: AlgorithmDefinition,
  graph: ParsedGraph,
  startNode: string,
  rec: TraceRecorder,
): string {
  const distances: Record<string, number | string> = {};
  const parents: Record<string, string | null> = {};
  for (const n of graph.nodes) {
    distances[n.id] = "∞";
    parents[n.id] = null;
  }

  const visited = new Set<string>([startNode]);
  const queue: string[] = [startNode];
  distances[startNode] = 0;
  rec.counters.visits += 1;

  const containers = (): AuxContainerSnapshot[] => [
    { kind: "queue", label: "BFS Queue", items: [...queue] },
    { kind: "set", label: "Visited", items: [...visited] },
  ];

  rec.emit(
    "enqueue",
    "bfs-1",
    `Initialize BFS at ${startNode}; dist[${startNode}] = 0.`,
    {
      graph: makeGraphSnapshot(graph, {
        visitedIds: visited,
        frontierIds: queue,
        currentId: startNode,
        distances,
        parents,
      }),
      auxContainers: containers(),
      variables: { startNode, visitedCount: visited.size },
    },
    def.invariants,
  );

  while (queue.length > 0) {
    const u = queue.shift()!;
    if (
      !rec.emit(
        "dequeue",
        "bfs-3",
        `Dequeue vertex ${u} (dist = ${distances[u]}).`,
        {
          graph: makeGraphSnapshot(graph, {
            visitedIds: visited,
            frontierIds: queue,
            currentId: u,
            distances,
            parents,
          }),
          auxContainers: containers(),
          variables: { current: u, queueLen: queue.length },
        },
      )
    ) {
      return "Trace truncated";
    }

    const neighbors = [...(graph.adjacency.get(u) ?? [])].sort((a, b) =>
      a.to.localeCompare(b.to),
    );
    for (const edge of neighbors) {
      rec.counters.reads += 1;
      if (!visited.has(edge.to)) {
        visited.add(edge.to);
        rec.counters.visits += 1;
        distances[edge.to] = Number(distances[u]) + 1;
        parents[edge.to] = u;
        queue.push(edge.to);
        if (
          !rec.emit(
            "enqueue",
            "bfs-5",
            `Discover ${edge.to} from ${u}; set dist[${edge.to}] = ${distances[edge.to]} and enqueue.`,
            {
              graph: makeGraphSnapshot(graph, {
                visitedIds: visited,
                frontierIds: queue,
                currentId: u,
                activeEdgeId: edge.edgeId,
                distances,
                parents,
              }),
              auxContainers: containers(),
              variables: {
                current: u,
                neighbor: edge.to,
                distance: distances[edge.to]!,
              },
            },
            def.invariants,
          )
        ) {
          return "Trace truncated";
        }
      }
    }
  }

  rec.emit(
    "complete",
    "bfs-6",
    `BFS complete. Reached ${visited.size}/${graph.nodes.length} vertices.`,
    {
      graph: makeGraphSnapshot(graph, {
        visitedIds: visited,
        frontierIds: [],
        distances,
        parents,
      }),
      auxContainers: containers(),
      variables: { reached: visited.size, totalVertices: graph.nodes.length },
    },
  );
  return `Visited order: ${[...visited].join(" -> ")}`;
}

function runDfs(
  def: AlgorithmDefinition,
  graph: ParsedGraph,
  startNode: string,
  rec: TraceRecorder,
): string {
  const visited = new Set<string>();
  const parents: Record<string, string | null> = {};
  for (const n of graph.nodes) {
    parents[n.id] = null;
  }
  const order: string[] = [];
  const callStack: CallFrameSnapshot[] = [];

  const aux = (): AuxContainerSnapshot[] => [
    { kind: "set", label: "Visit Order", items: [...order] },
  ];

  rec.emit("init", "dfs-1", `Initialize DFS from start vertex ${startNode}.`, {
    graph: makeGraphSnapshot(graph, { visitedIds: visited, parents }),
    callStack: [],
    auxContainers: aux(),
    variables: { startNode },
  });

  function dfs(u: string, depth: number): void {
    if (!rec.canContinue()) return;
    visited.add(u);
    order.push(u);
    rec.counters.visits += 1;
    callStack.push({
      id: `dfs-${u}`,
      label: "dfs",
      args: u,
      depth,
      state: "active",
    });

    if (
      !rec.emit(
        "visit",
        "dfs-2",
        `Enter vertex ${u} (visit #${order.length}).`,
        {
          graph: makeGraphSnapshot(graph, {
            visitedIds: visited,
            frontierIds: callStack.map((f) => f.args),
            currentId: u,
            parents,
          }),
          callStack: [...callStack],
          auxContainers: aux(),
          variables: { current: u, depth },
        },
        def.invariants,
      )
    ) {
      return;
    }

    const neighbors = [...(graph.adjacency.get(u) ?? [])].sort((a, b) =>
      a.to.localeCompare(b.to),
    );
    for (const edge of neighbors) {
      rec.counters.reads += 1;
      if (!visited.has(edge.to)) {
        parents[edge.to] = u;
        rec.emit("recurse", "dfs-4", `Follow edge ${u} -> ${edge.to}.`, {
          graph: makeGraphSnapshot(graph, {
            visitedIds: visited,
            frontierIds: callStack.map((f) => f.args),
            currentId: u,
            activeEdgeId: edge.edgeId,
            parents,
          }),
          callStack: [...callStack],
          auxContainers: aux(),
          variables: { from: u, to: edge.to },
        });
        const top = callStack[callStack.length - 1];
        if (top) callStack[callStack.length - 1] = { ...top, state: "waiting" };
        dfs(edge.to, depth + 1);
        const topBack = callStack[callStack.length - 1];
        if (topBack)
          callStack[callStack.length - 1] = { ...topBack, state: "active" };
      }
    }

    callStack.pop();
    rec.emit("return", "dfs-5", `Backtrack from vertex ${u}.`, {
      graph: makeGraphSnapshot(graph, {
        visitedIds: visited,
        frontierIds: callStack.map((f) => f.args),
        ...(callStack.length > 0
          ? { currentId: callStack[callStack.length - 1]!.args }
          : {}),
        parents,
      }),
      callStack: [...callStack],
      auxContainers: aux(),
      variables: { finished: u },
    });
  }

  dfs(startNode, 0);
  rec.emit(
    "complete",
    "dfs-1",
    `DFS complete (${order.length} reachable vertices).`,
    {
      graph: makeGraphSnapshot(graph, { visitedIds: visited, parents }),
      callStack: [],
      auxContainers: aux(),
      variables: { visitedCount: order.length },
    },
  );
  return `DFS order: ${order.join(" -> ")}`;
}

function runDijkstra(
  def: AlgorithmDefinition,
  graph: ParsedGraph,
  startNode: string,
  targetNode: string,
  rec: TraceRecorder,
): string {
  for (const edge of graph.edges) {
    if ((edge.weight ?? 0) < 0) {
      throw new Error(
        `Dijkstra requires non-negative weights; found ${edge.from}->${edge.to}:${edge.weight}.`,
      );
    }
  }

  const dist = new Map<string, number>();
  const parents: Record<string, string | null> = {};
  const settled = new Set<string>();
  const pq: { node: string; d: number }[] = [];

  for (const n of graph.nodes) {
    dist.set(n.id, Infinity);
    parents[n.id] = null;
  }
  dist.set(startNode, 0);
  pq.push({ node: startNode, d: 0 });

  const formatDist = (): Record<string, number | string> => {
    const out: Record<string, number | string> = {};
    for (const [k, v] of dist.entries()) {
      out[k] = Number.isFinite(v) ? v : "∞";
    }
    return out;
  };

  const aux = (): AuxContainerSnapshot[] => [
    {
      kind: "priority_queue",
      label: "Priority Queue",
      items: [...pq]
        .sort((a, b) => a.d - b.d)
        .map((item) => `${item.node}:${item.d}`),
    },
    { kind: "set", label: "Settled", items: [...settled] },
  ];

  rec.emit(
    "init",
    "dij-1",
    `Initialize Dijkstra at ${startNode} with dist[${startNode}] = 0.`,
    {
      graph: makeGraphSnapshot(graph, {
        visitedIds: settled,
        frontierIds: [startNode],
        currentId: startNode,
        distances: formatDist(),
        parents,
      }),
      auxContainers: aux(),
      variables: { startNode, targetNode },
    },
    def.invariants,
  );

  while (pq.length > 0) {
    pq.sort((a, b) => a.d - b.d || a.node.localeCompare(b.node));
    const top = pq.shift()!;
    if (settled.has(top.node) || top.d > (dist.get(top.node) ?? Infinity)) {
      continue;
    }

    settled.add(top.node);
    rec.counters.visits += 1;
    if (
      !rec.emit(
        "visit",
        "dij-3",
        `Extract minimum vertex ${top.node} with shortest distance ${top.d}.`,
        {
          graph: makeGraphSnapshot(graph, {
            visitedIds: settled,
            frontierIds: pq.map((p) => p.node),
            currentId: top.node,
            distances: formatDist(),
            parents,
          }),
          auxContainers: aux(),
          variables: { current: top.node, distance: top.d },
        },
        def.invariants,
      )
    ) {
      return "Trace truncated";
    }

    const neighbors = [...(graph.adjacency.get(top.node) ?? [])].sort((a, b) =>
      a.to.localeCompare(b.to),
    );
    for (const edge of neighbors) {
      const candidate = top.d + edge.weight;
      const oldDist = dist.get(edge.to) ?? Infinity;
      rec.counters.comparisons += 1;
      rec.counters.reads += 1;
      if (candidate < oldDist) {
        dist.set(edge.to, candidate);
        parents[edge.to] = top.node;
        pq.push({ node: edge.to, d: candidate });
        rec.counters.relaxations += 1;
        if (
          !rec.emit(
            "relax",
            "dij-6",
            `Relax ${top.node}->${edge.to} (weight ${edge.weight}): dist[${edge.to}] improved ${Number.isFinite(oldDist) ? oldDist : "∞"} -> ${candidate}.`,
            {
              graph: makeGraphSnapshot(graph, {
                visitedIds: settled,
                frontierIds: pq.map((p) => p.node),
                currentId: top.node,
                activeEdgeId: edge.edgeId,
                distances: formatDist(),
                parents,
              }),
              auxContainers: aux(),
              variables: {
                from: top.node,
                to: edge.to,
                newDist: candidate,
              },
            },
            def.invariants,
          )
        ) {
          return "Trace truncated";
        }
      }
    }
  }

  const pathIds: string[] = [];
  if (
    targetNode &&
    dist.has(targetNode) &&
    Number.isFinite(dist.get(targetNode))
  ) {
    let cur: string | null = targetNode;
    const guard = new Set<string>();
    while (cur && !guard.has(cur)) {
      guard.add(cur);
      pathIds.unshift(cur);
      cur = parents[cur] ?? null;
    }
  }

  const targetDist = targetNode ? dist.get(targetNode) : undefined;
  const summary =
    pathIds.length > 0 &&
    targetDist !== undefined &&
    Number.isFinite(targetDist)
      ? `Shortest path ${pathIds.join(" -> ")} (distance ${targetDist})`
      : `Settled ${settled.size} vertices from ${startNode}`;

  rec.emit("complete", "dij-7", summary, {
    graph: makeGraphSnapshot(graph, {
      visitedIds: settled,
      frontierIds: [],
      ...(pathIds.length > 0 ? { pathIds } : {}),
      distances: formatDist(),
      parents,
    }),
    auxContainers: aux(),
    variables: {
      settledCount: settled.size,
      ...(pathIds.length > 0 ? { shortestPath: pathIds.join("->") } : {}),
    },
  });
  return summary;
}

function runFibonacciDp(
  def: AlgorithmDefinition,
  nRaw: number,
  rec: TraceRecorder,
): string {
  const n = Math.floor(nRaw);
  if (!Number.isInteger(n) || n < 0 || n > 25) {
    throw new Error("Fibonacci n must be an integer between 0 and 25.");
  }

  const dp: (number | null)[] = Array.from({ length: n + 1 }, () => null);
  const colLabels = Array.from({ length: n + 1 }, (_, i) => String(i));
  const snapshotTable = (
    active?: readonly [number, number],
    deps?: readonly (readonly [number, number])[],
  ): DpTableSnapshot => ({
    rowLabels: ["F(k)"],
    colLabels,
    cells: [[...dp]],
    ...(active !== undefined ? { activeCell: active } : {}),
    ...(deps !== undefined ? { dependencyCells: deps } : {}),
  });

  dp[0] = 0;
  rec.counters.cellsUpdated += 1;
  if (n >= 1) {
    dp[1] = 1;
    rec.counters.cellsUpdated += 1;
  }

  rec.emit(
    "init",
    "fib-1",
    n >= 1
      ? "Initialize base cases F(0) = 0, F(1) = 1."
      : "Initialize base case F(0) = 0.",
    {
      dpTable: snapshotTable([0, n >= 1 ? 1 : 0]),
      variables: { n },
    },
    def.invariants,
  );

  for (let k = 2; k <= n; k += 1) {
    const a = dp[k - 1] ?? 0;
    const b = dp[k - 2] ?? 0;
    rec.counters.reads += 2;
    dp[k] = a + b;
    rec.counters.writes += 1;
    rec.counters.cellsUpdated += 1;
    rec.emit(
      "update_cell",
      "fib-3",
      `Compute F(${k}) = F(${k - 1}) + F(${k - 2}) = ${a} + ${b} = ${dp[k]}.`,
      {
        dpTable: snapshotTable(
          [0, k],
          [
            [0, k - 1],
            [0, k - 2],
          ],
        ),
        variables: { k, result: dp[k]! },
      },
    );
  }

  rec.emit("complete", "fib-4", `F(${n}) = ${dp[n]}.`, {
    dpTable: snapshotTable([0, n]),
    variables: { n, result: dp[n]! },
  });
  return `F(${n}) = ${dp[n]}`;
}

function runKnapsack01(
  def: AlgorithmDefinition,
  items: ParsedKnapsackItem[],
  capacityRaw: number,
  rec: TraceRecorder,
): string {
  const capacity = Math.floor(capacityRaw);
  if (!Number.isInteger(capacity) || capacity < 0 || capacity > 30) {
    throw new Error("Knapsack capacity must be an integer between 0 and 30.");
  }
  const n = items.length;
  if ((n + 1) * (capacity + 1) > MAX_DP_CELLS) {
    throw new Error(`Knapsack table exceeds limit of ${MAX_DP_CELLS} cells.`);
  }

  const dp: number[][] = Array.from({ length: n + 1 }, () =>
    Array.from({ length: capacity + 1 }, () => 0),
  );
  const rowLabels = [
    "0 items",
    ...items.map((it) => `${it.name} (w=${it.weight},v=${it.value})`),
  ];
  const colLabels = Array.from({ length: capacity + 1 }, (_, w) => `W=${w}`);

  const cloneTable = (
    active?: readonly [number, number],
    deps?: readonly (readonly [number, number])[],
    path?: readonly (readonly [number, number])[],
  ): DpTableSnapshot => ({
    rowLabels,
    colLabels,
    cells: dp.map((row) => [...row]),
    ...(active !== undefined ? { activeCell: active } : {}),
    ...(deps !== undefined ? { dependencyCells: deps } : {}),
    ...(path !== undefined ? { reconstructPath: path } : {}),
  });

  rec.emit(
    "init",
    "kn-1",
    `Initialize (0..${n}) x (0..${capacity}) DP table with zeros.`,
    {
      dpTable: cloneTable([0, 0]),
      variables: { items: n, capacity },
    },
  );

  for (let i = 1; i <= n; i += 1) {
    const item = items[i - 1]!;
    for (let w = 1; w <= capacity; w += 1) {
      const exclude = dp[i - 1]![w]!;
      rec.counters.reads += 1;
      const deps: [number, number][] = [[i - 1, w]];
      let best = exclude;
      let lineId = "kn-5";
      let msg = `Item "${item.name}" (w=${item.weight}) > W=${w}; keep exclude value ${exclude}.`;

      if (item.weight <= w) {
        const include = item.value + dp[i - 1]![w - item.weight]!;
        rec.counters.reads += 1;
        rec.counters.comparisons += 1;
        deps.push([i - 1, w - item.weight]);
        best = Math.max(exclude, include);
        lineId = "kn-4";
        msg = `dp[${i}][${w}] = max(exclude=${exclude}, include=${item.value}+${dp[i - 1]![w - item.weight]!}) = ${best}.`;
      }
      dp[i]![w] = best;
      rec.counters.writes += 1;
      rec.counters.cellsUpdated += 1;
      if (
        !rec.emit(
          "update_cell",
          lineId,
          msg,
          {
            dpTable: cloneTable([i, w], deps),
            variables: { i, w, value: best },
          },
          def.invariants,
        )
      ) {
        return "Trace truncated";
      }
    }
  }

  // Reconstruct selected items
  const path: [number, number][] = [[n, capacity]];
  const chosen: string[] = [];
  let remW = capacity;
  for (let i = n; i >= 1; i -= 1) {
    if (dp[i]![remW]! !== dp[i - 1]![remW]!) {
      const item = items[i - 1]!;
      chosen.unshift(item.name);
      remW -= item.weight;
    }
    path.push([i - 1, remW]);
  }

  const optimal = dp[n]![capacity]!;
  rec.emit(
    "complete",
    "kn-6",
    `Optimal value = ${optimal}; chosen items: [${chosen.join(", ") || "none"}].`,
    {
      dpTable: cloneTable([n, capacity], undefined, path),
      variables: { optimalValue: optimal, chosenCount: chosen.length },
    },
  );
  return `Optimal value ${optimal} (items: ${chosen.join(", ") || "none"})`;
}

function runLcs(
  def: AlgorithmDefinition,
  textA: string,
  textB: string,
  rec: TraceRecorder,
): string {
  if (textA.length > 18 || textB.length > 18) {
    throw new Error(
      "LCS sequence length must be <= 18 characters for interactive table clarity.",
    );
  }
  const m = textA.length;
  const n = textB.length;
  const dp: number[][] = Array.from({ length: m + 1 }, () =>
    Array.from({ length: n + 1 }, () => 0),
  );
  const rowLabels = ["∅", ...textA.split("")];
  const colLabels = ["∅", ...textB.split("")];

  const cloneTable = (
    active?: readonly [number, number],
    deps?: readonly (readonly [number, number])[],
    path?: readonly (readonly [number, number])[],
  ): DpTableSnapshot => ({
    rowLabels,
    colLabels,
    cells: dp.map((row) => [...row]),
    ...(active !== undefined ? { activeCell: active } : {}),
    ...(deps !== undefined ? { dependencyCells: deps } : {}),
    ...(path !== undefined ? { reconstructPath: path } : {}),
  });

  rec.emit(
    "init",
    "lcs-1",
    `Initialize LCS table (${m + 1}x${n + 1}) for "${textA}" and "${textB}".`,
    {
      dpTable: cloneTable([0, 0]),
      variables: { m, n },
    },
  );

  for (let i = 1; i <= m; i += 1) {
    for (let j = 1; j <= n; j += 1) {
      const chA = textA[i - 1]!;
      const chB = textB[j - 1]!;
      rec.counters.comparisons += 1;
      let deps: [number, number][];
      let val: number;
      let lineId: string;
      let msg: string;
      if (chA === chB) {
        val = 1 + dp[i - 1]![j - 1]!;
        deps = [[i - 1, j - 1]];
        lineId = "lcs-3";
        msg = `Match '${chA}' == '${chB}': dp[${i}][${j}] = 1 + dp[${i - 1}][${j - 1}] = ${val}.`;
      } else {
        const up = dp[i - 1]![j]!;
        const left = dp[i]![j - 1]!;
        val = Math.max(up, left);
        deps = [
          [i - 1, j],
          [i, j - 1],
        ];
        lineId = "lcs-4";
        msg = `'${chA}' != '${chB}': dp[${i}][${j}] = max(${up}, ${left}) = ${val}.`;
      }
      dp[i]![j] = val;
      rec.counters.writes += 1;
      rec.counters.cellsUpdated += 1;
      if (
        !rec.emit(
          "update_cell",
          lineId,
          msg,
          {
            dpTable: cloneTable([i, j], deps),
            variables: { i, j, chA, chB, val },
          },
          def.invariants,
        )
      ) {
        return "Trace truncated";
      }
    }
  }

  // Reconstruct LCS string
  const path: [number, number][] = [[m, n]];
  let lcsChars = "";
  let i = m;
  let j = n;
  while (i > 0 && j > 0) {
    if (textA[i - 1] === textB[j - 1]) {
      lcsChars = textA[i - 1]! + lcsChars;
      i -= 1;
      j -= 1;
    } else if (dp[i - 1]![j]! >= dp[i]![j - 1]!) {
      i -= 1;
    } else {
      j -= 1;
    }
    path.push([i, j]);
  }

  const length = dp[m]![n]!;
  rec.emit(
    "complete",
    "lcs-5",
    `LCS length = ${length}, sequence = "${lcsChars}".`,
    {
      dpTable: cloneTable([m, n], undefined, path),
      variables: { lcsLength: length, lcs: lcsChars },
    },
  );
  return `LCS "${lcsChars}" (length ${length})`;
}

export function runAlgorithmTrace(
  algorithmId: string,
  params: Readonly<Record<string, string | number | boolean>>,
  options?: TraceRunOptions,
): AlgorithmExecutionTrace {
  const def = getAlgorithmDefinition(algorithmId);
  if (!def) {
    throw new Error(`Unknown algorithm "${algorithmId}".`);
  }

  const rec = new TraceRecorder(options);
  let finalSummary = "";

  switch (def.id) {
    case "bubble_sort":
      finalSummary = runBubbleSort(def, parseNumberArray(params.values), rec);
      break;
    case "insertion_sort":
      finalSummary = runInsertionSort(
        def,
        parseNumberArray(params.values),
        rec,
      );
      break;
    case "selection_sort":
      finalSummary = runSelectionSort(
        def,
        parseNumberArray(params.values),
        rec,
      );
      break;
    case "merge_sort":
      finalSummary = runMergeSort(def, parseNumberArray(params.values), rec);
      break;
    case "quicksort":
      finalSummary = runQuicksort(def, parseNumberArray(params.values), rec);
      break;
    case "binary_search": {
      const target = Number(params.target);
      if (!Number.isFinite(target)) {
        throw new Error("Binary Search target must be a finite number.");
      }
      finalSummary = runBinarySearch(
        def,
        parseNumberArray(params.values),
        target,
        rec,
      );
      break;
    }
    case "bfs": {
      const startNode = String(params.startNode ?? "A").trim() || "A";
      const directed = Boolean(params.directed ?? true);
      const graph = parseGraphInput(params.edges, directed, false, startNode);
      finalSummary = runBfs(def, graph, startNode, rec);
      break;
    }
    case "dfs": {
      const startNode = String(params.startNode ?? "A").trim() || "A";
      const directed = Boolean(params.directed ?? true);
      const graph = parseGraphInput(params.edges, directed, false, startNode);
      finalSummary = runDfs(def, graph, startNode, rec);
      break;
    }
    case "dijkstra": {
      const startNode = String(params.startNode ?? "A").trim() || "A";
      const targetNode = String(params.targetNode ?? "").trim();
      const directed = Boolean(params.directed ?? true);
      const graph = parseGraphInput(params.edges, directed, true, startNode);
      finalSummary = runDijkstra(def, graph, startNode, targetNode, rec);
      break;
    }
    case "fibonacci_dp":
      finalSummary = runFibonacciDp(def, Number(params.n ?? 0), rec);
      break;
    case "knapsack_01":
      finalSummary = runKnapsack01(
        def,
        parseKnapsackItems(params.items),
        Number(params.capacity ?? 0),
        rec,
      );
      break;
    case "lcs": {
      const textA = String(params.textA ?? "");
      const textB = String(params.textB ?? "");
      finalSummary = runLcs(def, textA, textB, rec);
      break;
    }
    default:
      throw new Error(`Unsupported algorithm "${def.id}".`);
  }

  return {
    schemaVersion: TRACE_SCHEMA_VERSION,
    origin: "verified_algorithm",
    algorithmId: def.id,
    title: def.name,
    pseudocode: def.pseudocode,
    events: rec.events,
    truncated: rec.truncated,
    warnings: rec.warnings,
    finalSummary,
  };
}
