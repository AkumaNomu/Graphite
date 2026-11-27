export interface AuthoringInsertItem {
  readonly id: string;
  readonly command: string;
  readonly label: string;
  readonly category: "math" | "markdown" | "diagram" | "visualization";
  readonly snippet: string;
}

export const AUTHORING_INSERT_ITEMS: readonly AuthoringInsertItem[] = [
  {
    id: "eq-fraction",
    command: "/frac",
    label: "Fraction (LaTeX)",
    category: "math",
    snippet: "$$\\frac{a}{b}$$",
  },
  {
    id: "eq-integral",
    command: "/integral",
    label: "Definite Integral",
    category: "math",
    snippet: "$$\\int_{a}^{b} f(x)\\,dx = F(b) - F(a)$$",
  },
  {
    id: "eq-matrix",
    command: "/matrix",
    label: "2x2 Matrix",
    category: "math",
    snippet:
      "$$\nA = \\begin{bmatrix}\n  a & b \\\\\n  c & d\n\\end{bmatrix}\n$$",
  },
  {
    id: "eq-aligned",
    command: "/aligned",
    label: "Aligned System",
    category: "math",
    snippet:
      "$$\n\\begin{aligned}\n  f(x) &= x^2 + 2x + 1 \\\\\n       &= (x + 1)^2\n\\end{aligned}\n$$",
  },
  {
    id: "eq-greek",
    command: "/greek",
    label: "Greek Symbols Row",
    category: "math",
    snippet:
      "$\\alpha, \\beta, \\gamma, \\theta, \\lambda, \\sigma, \\Sigma, \\Omega$",
  },
  {
    id: "md-table",
    command: "/table",
    label: "Markdown Table",
    category: "markdown",
    snippet:
      "| Column A | Column B | Notes |\n| --- | --- | --- |\n| Item 1 | Value 1 | Summary |\n",
  },
  {
    id: "md-callout-note",
    command: "/note",
    label: "Note Callout",
    category: "markdown",
    snippet: "> [!NOTE]\n> Key observation or definition.\n",
  },
  {
    id: "md-callout-warn",
    command: "/warning",
    label: "Warning Callout",
    category: "markdown",
    snippet: "> [!WARNING]\n> Important caveat or precondition.\n",
  },
  {
    id: "diag-mermaid",
    command: "/mermaid",
    label: "Mermaid Flowchart",
    category: "diagram",
    snippet:
      "```mermaid\nflowchart TD\n  Start([Start]) --> Process[Process Input]\n  Process --> Done([Done])\n```\n",
  },
  {
    id: "viz-plot",
    command: "/plot",
    label: "Math Plot Block (workspace-viz)",
    category: "visualization",
    snippet:
      '```workspace-viz\n{\n  "schemaVersion": 1,\n  "kind": "plot",\n  "specId": "math.function-plotter",\n  "revision": 1,\n  "title": "Sinusoid & Cosine Comparison",\n  "spec": {\n    "presetId": "math.function-plotter",\n    "params": {\n      "expr": "sin(x)",\n      "expr2": "0.5*cos(x)",\n      "xMin": -6,\n      "xMax": 6\n    }\n  }\n}\n```\n',
  },
  {
    id: "viz-algorithm",
    command: "/algorithm",
    label: "Algorithm Trace Block (workspace-viz)",
    category: "visualization",
    snippet:
      '```workspace-viz\n{\n  "schemaVersion": 1,\n  "kind": "algorithm",\n  "specId": "quicksort",\n  "revision": 1,\n  "title": "Quicksort Trace",\n  "spec": {\n    "algorithmId": "quicksort",\n    "params": {\n      "values": "24, 9, 29, 14, 19, 11"\n    }\n  }\n}\n```\n',
  },
];

export function filterInsertItems(
  query: string,
): readonly AuthoringInsertItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return AUTHORING_INSERT_ITEMS;
  return AUTHORING_INSERT_ITEMS.filter(
    (item) =>
      item.label.toLowerCase().includes(q) ||
      item.command.toLowerCase().includes(q) ||
      item.category.toLowerCase().includes(q),
  );
}
