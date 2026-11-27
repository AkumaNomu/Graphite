import type { AlgorithmDefinition } from "./types.ts";

export const DEFAULT_GRAPH_EDGES =
  "A->B:1, A->C:1, B->D:1, B->E:1, C->F:1, D->G:1, E->G:1, F->H:1";
export const DEFAULT_WEIGHTED_EDGES =
  "A->B:4, A->C:2, B->C:1, B->D:5, C->D:8, C->E:10, D->E:2, D->F:6, E->F:3";

export const ALGORITHM_DEFINITIONS: readonly AlgorithmDefinition[] = [
  {
    id: "bubble_sort",
    revision: 1,
    family: "sorting",
    name: "Bubble Sort",
    summary:
      "Repeatedly sweeps adjacent pairs, bubbling the largest remaining element to the sorted tail.",
    complexity: {
      timeBest: "O(n)",
      timeAvg: "O(n^2)",
      timeWorst: "O(n^2)",
      space: "O(1)",
    },
    prerequisites: ["Comparable array elements"],
    invariants: [
      "After pass i, the last i elements occupy their final sorted positions.",
      "If a full pass completes with zero swaps, the entire array is sorted.",
    ],
    inputKind: "array",
    inputs: [
      {
        key: "values",
        label: "Array Values (comma-separated)",
        type: "text",
        defaultValue: "34, 12, 48, 7, 25, 19, 41",
        description: "Up to 64 finite numbers separated by commas or spaces.",
      },
    ],
    examples: [
      {
        id: "mixed",
        label: "Mixed",
        params: { values: "34, 12, 48, 7, 25, 19, 41" },
      },
      {
        id: "reversed",
        label: "Reverse Sorted",
        params: { values: "50, 40, 30, 20, 10, 5" },
      },
      {
        id: "duplicates",
        label: "With Duplicates",
        params: { values: "18, 5, 18, 2, 9, 5, 12" },
      },
    ],
    pseudocode: [
      { id: "bs-1", text: "for pass from 0 to n - 2:", indent: 0 },
      { id: "bs-2", text: "swapped = false", indent: 1 },
      { id: "bs-3", text: "for j from 0 to n - pass - 2:", indent: 1 },
      { id: "bs-4", text: "if arr[j] > arr[j + 1]:", indent: 2 },
      {
        id: "bs-5",
        text: "swap arr[j], arr[j + 1]; swapped = true",
        indent: 3,
      },
      { id: "bs-6", text: "mark index n - pass - 1 sorted", indent: 1 },
      { id: "bs-7", text: "if not swapped: break early", indent: 1 },
    ],
  },
  {
    id: "insertion_sort",
    revision: 1,
    family: "sorting",
    name: "Insertion Sort",
    summary:
      "Builds a sorted prefix one element at a time by shifting larger elements rightward.",
    complexity: {
      timeBest: "O(n)",
      timeAvg: "O(n^2)",
      timeWorst: "O(n^2)",
      space: "O(1)",
    },
    prerequisites: ["Sequential random-access sequence"],
    invariants: [
      "Subarray arr[0..i-1] is always sorted at the start of iteration i.",
      "Relative order of equal elements is preserved (stable).",
    ],
    inputKind: "array",
    inputs: [
      {
        key: "values",
        label: "Array Values (comma-separated)",
        type: "text",
        defaultValue: "29, 10, 14, 37, 13, 6, 22",
      },
    ],
    examples: [
      {
        id: "mixed",
        label: "Mixed",
        params: { values: "29, 10, 14, 37, 13, 6, 22" },
      },
      {
        id: "nearly",
        label: "Nearly Sorted",
        params: { values: "5, 8, 12, 10, 18, 25, 22, 30" },
      },
      {
        id: "single",
        label: "Single Element",
        params: { values: "42" },
      },
    ],
    pseudocode: [
      { id: "is-1", text: "for i from 1 to n - 1:", indent: 0 },
      { id: "is-2", text: "key = arr[i]; j = i - 1", indent: 1 },
      { id: "is-3", text: "while j >= 0 and arr[j] > key:", indent: 1 },
      { id: "is-4", text: "arr[j + 1] = arr[j]; j = j - 1", indent: 2 },
      { id: "is-5", text: "arr[j + 1] = key", indent: 1 },
    ],
  },
  {
    id: "selection_sort",
    revision: 1,
    family: "sorting",
    name: "Selection Sort",
    summary:
      "Selects the minimum element from the unsorted suffix and swaps it into position i.",
    complexity: {
      timeBest: "O(n^2)",
      timeAvg: "O(n^2)",
      timeWorst: "O(n^2)",
      space: "O(1)",
    },
    prerequisites: ["Comparable array elements"],
    invariants: [
      "arr[0..i-1] contains the i smallest elements in sorted order.",
      "Performs at most n - 1 swaps.",
    ],
    inputKind: "array",
    inputs: [
      {
        key: "values",
        label: "Array Values (comma-separated)",
        type: "text",
        defaultValue: "64, 25, 12, 22, 11, 38",
      },
    ],
    examples: [
      {
        id: "classic",
        label: "Classic",
        params: { values: "64, 25, 12, 22, 11, 38" },
      },
      {
        id: "reversed",
        label: "Descending",
        params: { values: "45, 35, 25, 15, 5" },
      },
    ],
    pseudocode: [
      { id: "ss-1", text: "for i from 0 to n - 2:", indent: 0 },
      { id: "ss-2", text: "minIdx = i", indent: 1 },
      { id: "ss-3", text: "for j from i + 1 to n - 1:", indent: 1 },
      { id: "ss-4", text: "if arr[j] < arr[minIdx]: minIdx = j", indent: 2 },
      {
        id: "ss-5",
        text: "if minIdx != i: swap arr[i], arr[minIdx]",
        indent: 1,
      },
    ],
  },
  {
    id: "merge_sort",
    revision: 1,
    family: "sorting",
    name: "Merge Sort",
    summary:
      "Divide-and-conquer stable sort that recursively splits halves and merges sorted runs.",
    complexity: {
      timeBest: "O(n log n)",
      timeAvg: "O(n log n)",
      timeWorst: "O(n log n)",
      space: "O(n)",
    },
    prerequisites: ["O(n) auxiliary merge buffer"],
    invariants: [
      "merge(left, mid, right) receives two independently sorted subarrays.",
      "The merged range arr[left..right] is globally sorted before return.",
    ],
    inputKind: "array",
    inputs: [
      {
        key: "values",
        label: "Array Values (comma-separated)",
        type: "text",
        defaultValue: "38, 27, 43, 3, 9, 82, 10",
      },
    ],
    examples: [
      {
        id: "classic",
        label: "Classic 7",
        params: { values: "38, 27, 43, 3, 9, 82, 10" },
      },
      {
        id: "duplicates",
        label: "Duplicates",
        params: { values: "9, 4, 9, 2, 7, 2, 5, 1" },
      },
    ],
    pseudocode: [
      { id: "ms-1", text: "mergeSort(left, right):", indent: 0 },
      { id: "ms-2", text: "if left >= right: return", indent: 1 },
      { id: "ms-3", text: "mid = floor((left + right) / 2)", indent: 1 },
      {
        id: "ms-4",
        text: "mergeSort(left, mid); mergeSort(mid + 1, right)",
        indent: 1,
      },
      { id: "ms-5", text: "compare left[p] and right[q]", indent: 1 },
      { id: "ms-6", text: "write smaller value back into arr[k]", indent: 1 },
    ],
  },
  {
    id: "quicksort",
    revision: 1,
    family: "sorting",
    name: "Quicksort (Lomuto Partition)",
    summary:
      "Partitions each range around a pivot so smaller elements move left and larger move right.",
    complexity: {
      timeBest: "O(n log n)",
      timeAvg: "O(n log n)",
      timeWorst: "O(n^2)",
      space: "O(log n) stack",
    },
    prerequisites: ["In-place swaps and stack frames"],
    invariants: [
      "After partition(low, high), pivot sits at its final sorted index p.",
      "Every element left of p is <= pivot and right of p is > pivot.",
    ],
    inputKind: "array",
    inputs: [
      {
        key: "values",
        label: "Array Values (comma-separated)",
        type: "text",
        defaultValue: "24, 9, 29, 14, 19, 27, 11, 18",
      },
    ],
    examples: [
      {
        id: "balanced",
        label: "Balanced",
        params: { values: "24, 9, 29, 14, 19, 27, 11, 18" },
      },
      {
        id: "pivot_worst",
        label: "Already Sorted",
        params: { values: "5, 10, 15, 20, 25, 30" },
      },
    ],
    pseudocode: [
      { id: "qs-1", text: "quickSort(low, high):", indent: 0 },
      {
        id: "qs-2",
        text: "if low >= high: mark single element done",
        indent: 1,
      },
      { id: "qs-3", text: "pivot = arr[high]; i = low", indent: 1 },
      {
        id: "qs-4",
        text: "for j from low to high - 1: compare arr[j] <= pivot",
        indent: 1,
      },
      { id: "qs-5", text: "swap arr[i], arr[j]; i = i + 1", indent: 2 },
      { id: "qs-6", text: "swap arr[i], arr[high] (place pivot)", indent: 1 },
      {
        id: "qs-7",
        text: "recurse left (low..p-1) & right (p+1..high)",
        indent: 1,
      },
    ],
  },
  {
    id: "binary_search",
    revision: 1,
    family: "search",
    name: "Binary Search",
    summary:
      "Halves a sorted search interval on each probe to locate a target value in logarithmic time.",
    complexity: {
      timeBest: "O(1)",
      timeAvg: "O(log n)",
      timeWorst: "O(log n)",
      space: "O(1)",
    },
    prerequisites: ["Input array is sorted in non-decreasing order"],
    invariants: [
      "If target exists in arr, it lies within arr[low..high].",
      "At each step, high - low strictly decreases.",
    ],
    inputKind: "array_target",
    inputs: [
      {
        key: "values",
        label: "Array Values (auto-sorted if needed)",
        type: "text",
        defaultValue: "4, 9, 13, 18, 24, 31, 39, 45, 52",
      },
      {
        key: "target",
        label: "Target Value",
        type: "number",
        defaultValue: 31,
      },
    ],
    examples: [
      {
        id: "found",
        label: "Target Found",
        params: { values: "4, 9, 13, 18, 24, 31, 39, 45, 52", target: 31 },
      },
      {
        id: "missing",
        label: "Target Missing",
        params: { values: "4, 9, 13, 18, 24, 31, 39, 45, 52", target: 27 },
      },
    ],
    pseudocode: [
      { id: "bin-1", text: "low = 0; high = n - 1", indent: 0 },
      { id: "bin-2", text: "while low <= high:", indent: 0 },
      { id: "bin-3", text: "mid = floor((low + high) / 2)", indent: 1 },
      { id: "bin-4", text: "if arr[mid] == target: return mid", indent: 1 },
      { id: "bin-5", text: "if arr[mid] < target: low = mid + 1", indent: 1 },
      { id: "bin-6", text: "else: high = mid - 1", indent: 1 },
      { id: "bin-7", text: "return -1 (not found)", indent: 0 },
    ],
  },
  {
    id: "bfs",
    revision: 1,
    family: "graph",
    name: "Breadth-First Search (BFS)",
    summary:
      "Explores a graph level by level from a start vertex using a FIFO queue, finding minimum-hop paths.",
    complexity: {
      timeBest: "O(V + E)",
      timeAvg: "O(V + E)",
      timeWorst: "O(V + E)",
      space: "O(V)",
    },
    prerequisites: ["Unweighted or hop-counted adjacency graph"],
    invariants: [
      "Vertices are dequeued in non-decreasing hop distance from start.",
      "Every queued vertex is marked visited immediately to prevent duplicate enqueues.",
    ],
    inputKind: "graph",
    inputs: [
      {
        key: "edges",
        label: "Edges (A->B or A-B, comma-separated)",
        type: "multiline",
        defaultValue: DEFAULT_GRAPH_EDGES,
      },
      {
        key: "startNode",
        label: "Start Vertex",
        type: "text",
        defaultValue: "A",
      },
      {
        key: "directed",
        label: "Directed Graph",
        type: "boolean",
        defaultValue: true,
      },
    ],
    examples: [
      {
        id: "dag",
        label: "Layered Graph",
        params: { edges: DEFAULT_GRAPH_EDGES, startNode: "A", directed: true },
      },
      {
        id: "cycle_disconnected",
        label: "Cycle + Disconnected",
        params: {
          edges: "A->B, B->C, C->A, C->D, X->Y",
          startNode: "A",
          directed: true,
        },
      },
    ],
    pseudocode: [
      {
        id: "bfs-1",
        text: "dist[start] = 0; enqueue(start); mark visited",
        indent: 0,
      },
      { id: "bfs-2", text: "while queue not empty:", indent: 0 },
      { id: "bfs-3", text: "u = dequeue()", indent: 1 },
      { id: "bfs-4", text: "for each neighbor v of u:", indent: 1 },
      {
        id: "bfs-5",
        text: "if v not visited: mark visited, dist[v] = dist[u] + 1, enqueue(v)",
        indent: 2,
      },
      { id: "bfs-6", text: "traversal complete", indent: 0 },
    ],
  },
  {
    id: "dfs",
    revision: 1,
    family: "graph",
    name: "Depth-First Search (DFS)",
    summary:
      "Explores along each branch as deeply as possible before backtracking via the recursion stack.",
    complexity: {
      timeBest: "O(V + E)",
      timeAvg: "O(V + E)",
      timeWorst: "O(V + E)",
      space: "O(V) stack",
    },
    prerequisites: ["Directed or undirected graph"],
    invariants: [
      "The call stack always reflects the active ancestor chain from start to current vertex.",
      "Each reachable vertex is entered once.",
    ],
    inputKind: "graph",
    inputs: [
      {
        key: "edges",
        label: "Edges (A->B, comma-separated)",
        type: "multiline",
        defaultValue: DEFAULT_GRAPH_EDGES,
      },
      {
        key: "startNode",
        label: "Start Vertex",
        type: "text",
        defaultValue: "A",
      },
      {
        key: "directed",
        label: "Directed Graph",
        type: "boolean",
        defaultValue: true,
      },
    ],
    examples: [
      {
        id: "tree_like",
        label: "Layered Graph",
        params: { edges: DEFAULT_GRAPH_EDGES, startNode: "A", directed: true },
      },
      {
        id: "undirected_cycle",
        label: "Undirected Cycle",
        params: {
          edges: "A->B, B->C, C->D, D->A, B->E",
          startNode: "A",
          directed: false,
        },
      },
    ],
    pseudocode: [
      { id: "dfs-1", text: "dfs(u):", indent: 0 },
      { id: "dfs-2", text: "mark u visited", indent: 1 },
      { id: "dfs-3", text: "for each neighbor v of u:", indent: 1 },
      {
        id: "dfs-4",
        text: "if v not visited: parent[v] = u; dfs(v)",
        indent: 2,
      },
      { id: "dfs-5", text: "return from u (backtrack)", indent: 1 },
    ],
  },
  {
    id: "dijkstra",
    revision: 1,
    family: "graph",
    name: "Dijkstra's Shortest Path",
    summary:
      "Greedily settles the closest unvisited vertex and relaxes outgoing non-negative edges.",
    complexity: {
      timeBest: "O((V + E) log V)",
      timeAvg: "O((V + E) log V)",
      timeWorst: "O((V + E) log V)",
      space: "O(V)",
    },
    prerequisites: [
      "All edge weights must be >= 0 (negative weights rejected)",
    ],
    invariants: [
      "Once vertex u is settled (extracted minimum), dist[u] equals its true shortest distance.",
      "Relaxing u->v maintains upper-bound distance correctness.",
    ],
    inputKind: "weighted_graph",
    inputs: [
      {
        key: "edges",
        label: "Weighted Edges (A->B:weight)",
        type: "multiline",
        defaultValue: DEFAULT_WEIGHTED_EDGES,
      },
      {
        key: "startNode",
        label: "Start Vertex",
        type: "text",
        defaultValue: "A",
      },
      {
        key: "targetNode",
        label: "Target Vertex (for path highlight)",
        type: "text",
        defaultValue: "F",
      },
      {
        key: "directed",
        label: "Directed Graph",
        type: "boolean",
        defaultValue: true,
      },
    ],
    examples: [
      {
        id: "standard",
        label: "Standard 6-Node",
        params: {
          edges: DEFAULT_WEIGHTED_EDGES,
          startNode: "A",
          targetNode: "F",
          directed: true,
        },
      },
      {
        id: "shortcut",
        label: "Multi-Hop Shortcut",
        params: {
          edges: "S->A:10, S->B:2, B->C:3, C->A:1, A->T:2, C->T:9",
          startNode: "S",
          targetNode: "T",
          directed: true,
        },
      },
    ],
    pseudocode: [
      {
        id: "dij-1",
        text: "dist[*] = inf; dist[start] = 0; push (0, start)",
        indent: 0,
      },
      { id: "dij-2", text: "while pq not empty:", indent: 0 },
      { id: "dij-3", text: "u = extractMin(pq); settle u", indent: 1 },
      { id: "dij-4", text: "for each edge (u, v, w):", indent: 1 },
      { id: "dij-5", text: "if dist[u] + w < dist[v]: relax edge", indent: 2 },
      { id: "dij-6", text: "update dist[v], parent[v], push to pq", indent: 3 },
      { id: "dij-7", text: "reconstruct shortest path to target", indent: 0 },
    ],
  },
  {
    id: "fibonacci_dp",
    revision: 1,
    family: "dynamic_programming",
    name: "Fibonacci DP (Bottom-Up)",
    summary:
      "Tabulates F(0)..F(n) sequentially so overlapping subproblems are solved exactly once.",
    complexity: {
      timeBest: "O(n)",
      timeAvg: "O(n)",
      timeWorst: "O(n)",
      space: "O(n) table",
    },
    prerequisites: ["Non-negative integer n <= 35"],
    invariants: [
      "dp[k] stores exact Fibonacci number F(k) before k + 1 is evaluated.",
    ],
    inputKind: "fib",
    inputs: [
      {
        key: "n",
        label: "n (0..25)",
        type: "number",
        defaultValue: 8,
        min: 0,
        max: 25,
      },
    ],
    examples: [
      { id: "fib8", label: "F(8)", params: { n: 8 } },
      { id: "fib0", label: "F(0) Base", params: { n: 0 } },
      { id: "fib12", label: "F(12)", params: { n: 12 } },
    ],
    pseudocode: [
      { id: "fib-1", text: "dp[0] = 0; if n >= 1: dp[1] = 1", indent: 0 },
      { id: "fib-2", text: "for k from 2 to n:", indent: 0 },
      { id: "fib-3", text: "dp[k] = dp[k - 1] + dp[k - 2]", indent: 1 },
      { id: "fib-4", text: "return dp[n]", indent: 0 },
    ],
  },
  {
    id: "knapsack_01",
    revision: 1,
    family: "dynamic_programming",
    name: "0/1 Knapsack (DP Table)",
    summary:
      "Maximizes total item value within integer capacity W and reconstructs chosen items.",
    complexity: {
      timeBest: "O(nW)",
      timeAvg: "O(nW)",
      timeWorst: "O(nW)",
      space: "O(nW)",
    },
    prerequisites: ["Integer weights >= 1 and capacity W >= 0"],
    invariants: [
      "dp[i][w] holds maximum value achievable using a subset of first i items within capacity w.",
      "Backtracking from dp[n][W] recovers the exact selected item set.",
    ],
    inputKind: "knapsack",
    inputs: [
      {
        key: "items",
        label: "Items (name:weight:value, comma-separated)",
        type: "text",
        defaultValue: "Map:2:6, Compass:2:10, Rope:3:12, Lantern:4:15",
      },
      {
        key: "capacity",
        label: "Capacity W",
        type: "number",
        defaultValue: 6,
        min: 0,
        max: 20,
      },
    ],
    examples: [
      {
        id: "expedition",
        label: "4 Items, W=6",
        params: {
          items: "Map:2:6, Compass:2:10, Rope:3:12, Lantern:4:15",
          capacity: 6,
        },
      },
      {
        id: "zero_cap",
        label: "Zero Capacity",
        params: { items: "A:2:5, B:3:8", capacity: 0 },
      },
    ],
    pseudocode: [
      { id: "kn-1", text: "initialize row 0 and col 0 to 0", indent: 0 },
      { id: "kn-2", text: "for i from 1 to n; for w from 1 to W:", indent: 0 },
      { id: "kn-3", text: "exclude = dp[i - 1][w]", indent: 1 },
      {
        id: "kn-4",
        text: "if weight[i] <= w: take max(exclude, val[i] + dp[i-1][w-wt[i]])",
        indent: 1,
      },
      { id: "kn-5", text: "else: dp[i][w] = exclude", indent: 1 },
      { id: "kn-6", text: "backtrack dp[n][W] to select items", indent: 0 },
    ],
  },
  {
    id: "lcs",
    revision: 1,
    family: "dynamic_programming",
    name: "Longest Common Subsequence (LCS)",
    summary:
      "Computes the length and characters of the longest subsequence common to two strings.",
    complexity: {
      timeBest: "O(mn)",
      timeAvg: "O(mn)",
      timeWorst: "O(mn)",
      space: "O(mn)",
    },
    prerequisites: ["Two finite character sequences (len <= 18)"],
    invariants: [
      "dp[i][j] equals the LCS length of prefixes A[0..i-1] and B[0..j-1].",
    ],
    inputKind: "lcs",
    inputs: [
      {
        key: "textA",
        label: "Sequence A",
        type: "text",
        defaultValue: "ABCBDAB",
      },
      {
        key: "textB",
        label: "Sequence B",
        type: "text",
        defaultValue: "BDCABA",
      },
    ],
    examples: [
      {
        id: "clrs",
        label: "CLRS Classic",
        params: { textA: "ABCBDAB", textB: "BDCABA" },
      },
      {
        id: "dna",
        label: "Short DNA",
        params: { textA: "AGGTAB", textB: "GXTXAYB" },
      },
    ],
    pseudocode: [
      { id: "lcs-1", text: "initialize row 0 and col 0 to 0", indent: 0 },
      { id: "lcs-2", text: "for i from 1 to m; for j from 1 to n:", indent: 0 },
      {
        id: "lcs-3",
        text: "if A[i-1] == B[j-1]: dp[i][j] = 1 + dp[i-1][j-1]",
        indent: 1,
      },
      {
        id: "lcs-4",
        text: "else: dp[i][j] = max(dp[i-1][j], dp[i][j-1])",
        indent: 1,
      },
      {
        id: "lcs-5",
        text: "backtrack from dp[m][n] to recover LCS",
        indent: 0,
      },
    ],
  },
];

export function getAlgorithmDefinition(
  id: string,
): AlgorithmDefinition | undefined {
  return ALGORITHM_DEFINITIONS.find((def) => def.id === id);
}
