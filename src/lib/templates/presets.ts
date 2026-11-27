import { TEMPLATE_SCHEMA_VERSION, type TemplateDefinition } from "./types.ts";

export const BUILTIN_PRESETS: readonly TemplateDefinition[] = [
  // 1. Project overview
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.project-overview",
    revision: 1,
    name: "Project Overview",
    description:
      "Structured summary of project goals, architecture, milestones, and links.",
    category: "document",
    tags: ["project", "overview", "markdown"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "projectName",
        label: "Project Name",
        type: "text",
        required: true,
        defaultValue: "Graphite Workspace",
      },
      {
        key: "status",
        label: "Status",
        type: "enum",
        required: true,
        defaultValue: "active",
        options: [
          { value: "planned", label: "Planned" },
          { value: "active", label: "Active" },
          { value: "paused", label: "Paused" },
          { value: "completed", label: "Completed" },
        ],
      },
      {
        key: "summary",
        label: "Executive Summary",
        type: "multiline",
        required: true,
        defaultValue: "Local-first desktop workspace.",
      },
      {
        key: "objectives",
        label: "Key Objectives",
        type: "list",
        itemType: "text",
        defaultValue: [
          "Maintain clear module boundaries",
          "Deliver reliable offline persistence",
        ],
      },
      {
        key: "repoAsset",
        label: "Architecture Diagram Asset",
        type: "asset_ref",
        required: false,
        allowedExtensions: [".png", ".jpg", ".md"],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# {{projectName}}\n\n**Status:** {{status}}\n\n## Summary\n\n{{summary}}\n\n## Key Objectives\n\n{{#each objectives}}- {{this}}\n{{/each}}{{#if repoAsset}}\n**Reference Asset:** {{repoAsset | code}}\n{{/if}}",
    },
    preview: {
      sampleInputs: {
        projectName: "Graphite V0.2",
        status: "active",
        summary: "Adding visual authoring and deterministic templates.",
        objectives: ["Template schema v1", "Context-aware escaping"],
      },
    },
  },

  // 2. Implementation plan
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.plan.implementation-plan",
    revision: 1,
    name: "Implementation Plan",
    description:
      "Phased engineering plan with scope, constraints, and ordered tasks.",
    category: "plan",
    tags: ["plan", "engineering", "tasks"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Feature / Phase Title",
        type: "text",
        required: true,
        defaultValue: "Feature Plan",
      },
      {
        key: "goal",
        label: "Objective",
        type: "multiline",
        required: true,
        defaultValue: "Deliver the target milestone cleanly.",
      },
      {
        key: "tasks",
        label: "Work Items",
        type: "table",
        minRows: 1,
        columns: [
          { key: "step", label: "Step", type: "text", required: true },
          { key: "owner", label: "Module", type: "text", required: true },
          { key: "done", label: "Done", type: "boolean" },
        ],
        defaultValue: [
          {
            step: "Define typed contracts",
            owner: "src/lib/templates",
            done: true,
          },
          { step: "Add unit tests", owner: "src/lib/templates", done: false },
        ],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Implementation Plan: {{title}}\n\n## Objective\n\n{{goal}}\n\n## Tasks\n\n| Step | Module | Complete |\n| --- | --- | --- |\n{{#each tasks}}| {{step | cell}} | {{owner | cell}} | [{{done | checkbox}}] |\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        title: "Template Engine",
        goal: "Establish deterministic generation.",
        tasks: [{ step: "Schema v1", owner: "templates", done: true }],
      },
    },
  },

  // 3. Bug report
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.bug-report",
    revision: 1,
    name: "Bug Report",
    description:
      "Reproducible issue report with environment, steps, and expected vs actual results.",
    category: "document",
    tags: ["bug", "troubleshooting"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Bug Title",
        type: "text",
        required: true,
        defaultValue: "Unexpected validation failure",
      },
      {
        key: "severity",
        label: "Severity",
        type: "enum",
        required: true,
        defaultValue: "medium",
        options: [
          { value: "low", label: "Low" },
          { value: "medium", label: "Medium" },
          { value: "high", label: "High" },
          { value: "critical", label: "Critical" },
        ],
      },
      {
        key: "steps",
        label: "Reproduction Steps",
        type: "list",
        itemType: "text",
        minItems: 1,
        defaultValue: ["Open Documents view", "Save file"],
      },
      {
        key: "expected",
        label: "Expected Behavior",
        type: "multiline",
        required: true,
        defaultValue: "Saves cleanly without warning.",
      },
      {
        key: "actual",
        label: "Actual Behavior",
        type: "multiline",
        required: true,
        defaultValue: "Reports conflict error.",
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Bug: {{title}}\n\n**Severity:** {{severity}}\n\n## Steps to Reproduce\n\n{{#each steps}}{{@index1}}. {{this}}\n{{/each}}\n## Expected\n\n{{expected}}\n\n## Actual\n\n{{actual}}\n",
    },
    preview: {
      sampleInputs: {
        title: "Stale revision message",
        severity: "low",
        steps: ["Open preset", "Save twice"],
        expected: "Increment revision",
        actual: "Conflict toast shown",
      },
    },
  },

  // 4. Code review
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.code-review",
    revision: 1,
    name: "Code Review",
    description:
      "Structured engineering review notes with verdict and findings table.",
    category: "document",
    tags: ["review", "quality"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "subject",
        label: "Change / PR Title",
        type: "text",
        required: true,
        defaultValue: "Phase 11 Template Engine",
      },
      {
        key: "verdict",
        label: "Verdict",
        type: "enum",
        required: true,
        defaultValue: "approve_with_notes",
        options: [
          { value: "approve", label: "Approve" },
          { value: "approve_with_notes", label: "Approve with Notes" },
          { value: "request_changes", label: "Request Changes" },
        ],
      },
      {
        key: "summary",
        label: "Review Summary",
        type: "multiline",
        required: true,
        defaultValue: "Clean module boundaries and context-specific escaping.",
      },
      {
        key: "findings",
        label: "Findings",
        type: "table",
        columns: [
          { key: "area", label: "Area", type: "text", required: true },
          { key: "note", label: "Note", type: "text", required: true },
        ],
        defaultValue: [
          {
            area: "escaping.ts",
            note: "Add test for backticks inside inline code",
          },
        ],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Code Review: {{subject}}\n\n**Verdict:** {{verdict}}\n\n## Summary\n\n{{summary}}\n\n## Findings\n\n| Area | Note |\n| --- | --- |\n{{#each findings}}| {{area | cell}} | {{note | cell}} |\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        subject: "Template Validator",
        verdict: "approve",
        summary: "All edge cases handled.",
        findings: [{ area: "validation.ts", note: "Good bounds checks" }],
      },
    },
  },

  // 5. Architecture Decision Record (ADR)
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.adr",
    revision: 1,
    name: "Architecture Decision Record (ADR)",
    description:
      "Standard ADR capturing context, decision, rationale, and trade-offs.",
    category: "document",
    tags: ["architecture", "adr", "decision"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "adrNumber",
        label: "ADR Number",
        type: "number",
        integer: true,
        min: 1,
        required: true,
        defaultValue: 1,
      },
      {
        key: "title",
        label: "Decision Title",
        type: "text",
        required: true,
        defaultValue: "Use Declarative Templates Without Eval",
      },
      {
        key: "context",
        label: "Context",
        type: "multiline",
        required: true,
        defaultValue: "Templates must remain safe on untrusted imports.",
      },
      {
        key: "decision",
        label: "Decision",
        type: "multiline",
        required: true,
        defaultValue:
          "Adopt a constrained AST evaluator with context escaping.",
      },
      {
        key: "consequences",
        label: "Consequences",
        type: "multiline",
        required: true,
        defaultValue: "Zero eval surface; explicit typed modifiers.",
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# ADR-{{adrNumber}}: {{title}}\n\n## Context\n\n{{context}}\n\n## Decision\n\n{{decision}}\n\n## Consequences\n\n{{consequences}}\n",
    },
    preview: {
      sampleInputs: {
        adrNumber: 12,
        title: "Revision Pinning",
        context: "Presets evolve over time.",
        decision: "Pin instances to templateRevision.",
        consequences: "Existing docs stay reproducible.",
      },
    },
  },

  // 6. Lecture notes
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.study.lecture-notes",
    revision: 1,
    name: "Lecture Notes",
    description:
      "Structured CS/Math lecture note sheet with metadata record and takeaways.",
    category: "study",
    tags: ["study", "lecture", "notes"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "meta",
        label: "Course Metadata",
        type: "record",
        required: true,
        fields: [
          {
            key: "course",
            label: "Course",
            type: "text",
            required: true,
            defaultValue: "CS 301 — Algorithms",
          },
          {
            key: "topic",
            label: "Topic",
            type: "text",
            required: true,
            defaultValue: "Dynamic Programming",
          },
        ],
        defaultValue: {
          course: "CS 301 — Algorithms",
          topic: "Dynamic Programming",
        },
      },
      {
        key: "overview",
        label: "Core Intuition",
        type: "multiline",
        required: true,
        defaultValue: "Break overlapping subproblems into memoized states.",
      },
      {
        key: "keyPoints",
        label: "Key Takeaways",
        type: "list",
        itemType: "text",
        defaultValue: ["Define subproblem state cleanly", "Verify base cases"],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# {{meta.course}}: {{meta.topic}}\n\n## Core Intuition\n\n{{overview}}\n\n## Key Takeaways\n\n{{#each keyPoints}}- {{this}}\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        meta: { course: "MATH 240", topic: "Eigenvalues" },
        overview: "Directions scaled linearly by matrix A.",
        keyPoints: ["Characteristic polynomial det(A - lambda I) = 0"],
      },
    },
  },

  // 7. Theorem / Proof
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.study.theorem-proof",
    revision: 1,
    name: "Theorem and Proof",
    description:
      "Formal theorem statement, hypotheses, proof steps, and conclusion.",
    category: "study",
    tags: ["math", "proof", "theorem"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "theoremName",
        label: "Theorem Name",
        type: "text",
        required: true,
        defaultValue: "Master Theorem (Simplified)",
      },
      {
        key: "statement",
        label: "Statement",
        type: "multiline",
        required: true,
        defaultValue:
          "Recurrences T(n) = a T(n/b) + f(n) admit asymptotic bounds.",
      },
      {
        key: "proofSteps",
        label: "Proof Steps",
        type: "list",
        itemType: "text",
        minItems: 1,
        defaultValue: [
          "Expand recursion tree to depth log_b(n)",
          "Sum work across each level",
        ],
      },
      {
        key: "qed",
        label: "Include QED Marker",
        type: "boolean",
        defaultValue: true,
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Theorem: {{theoremName}}\n\n## Statement\n\n{{statement}}\n\n## Proof\n\n{{#each proofSteps}}{{@index1}}. {{this}}\n{{/each}}{{#if qed}}\n**Q.E.D.**\n{{/if}}",
    },
    preview: {
      sampleInputs: {
        theoremName: "Correctness of BFS Shortest Path",
        statement: "BFS visits unweighted vertices in non-decreasing distance.",
        proofSteps: ["Base case distance 0", "Inductive step on FIFO queue"],
        qed: true,
      },
    },
  },

  // 8. Experiment report
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.study.experiment-report",
    revision: 1,
    name: "Experiment Report",
    description:
      "Hypothesis, benchmark configuration, metrics table, and conclusions.",
    category: "study",
    tags: ["experiment", "ml", "benchmark"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Experiment Name",
        type: "text",
        required: true,
        defaultValue: "FTS5 vs Linear Scan Benchmark",
      },
      {
        key: "hypothesis",
        label: "Hypothesis",
        type: "multiline",
        required: true,
        defaultValue:
          "SQLite FTS5 prefix search remains sub-50ms for 1,500+ items.",
      },
      {
        key: "metrics",
        label: "Metrics",
        type: "table",
        minRows: 1,
        columns: [
          { key: "metric", label: "Metric", type: "text", required: true },
          {
            key: "baseline",
            label: "Baseline",
            type: "number",
            required: true,
          },
          { key: "variant", label: "Variant", type: "number", required: true },
        ],
        defaultValue: [
          { metric: "Query Latency (ms)", baseline: 42, variant: 4 },
        ],
      },
      {
        key: "conclusion",
        label: "Conclusion",
        type: "multiline",
        required: true,
        defaultValue: "Hypothesis confirmed.",
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Experiment: {{title}}\n\n## Hypothesis\n\n{{hypothesis}}\n\n## Measured Metrics\n\n| Metric | Baseline | Variant |\n| --- | --- | --- |\n{{#each metrics}}| {{metric | cell}} | {{baseline}} | {{variant}} |\n{{/each}}\n## Conclusion\n\n{{conclusion}}\n",
    },
    preview: {
      sampleInputs: {
        title: "Batch Normalization Ablation",
        hypothesis: "Improves convergence speed.",
        metrics: [{ metric: "Val Accuracy", baseline: 0.84, variant: 0.91 }],
        conclusion: "Retain normalization layer.",
      },
    },
  },

  // 9. Simple Mermaid flowchart
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.diagram.mermaid-flowchart",
    revision: 1,
    name: "Mermaid Flowchart",
    description:
      "Configurable top-down or left-right flowchart with escaped node labels.",
    category: "diagram",
    tags: ["mermaid", "flowchart", "diagram"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "direction",
        label: "Direction",
        type: "enum",
        required: true,
        defaultValue: "TD",
        options: [
          { value: "TD", label: "Top to Bottom (TD)" },
          { value: "LR", label: "Left to Right (LR)" },
        ],
      },
      {
        key: "steps",
        label: "Flow Edges",
        type: "table",
        minRows: 1,
        columns: [
          { key: "from", label: "From Node", type: "text", required: true },
          { key: "edgeLabel", label: "Edge Label", type: "text" },
          { key: "to", label: "To Node", type: "text", required: true },
        ],
        defaultValue: [
          { from: "Validate Input", edgeLabel: "ok", to: "Render Output" },
          { from: "Render Output", edgeLabel: "preview", to: "Show Block" },
        ],
      },
      {
        key: "includeBranch",
        label: "Include Error Branch",
        type: "boolean",
        defaultValue: true,
      },
      {
        key: "branchSource",
        label: "Branch From Node",
        type: "text",
        defaultValue: "Validate Input",
      },
      {
        key: "branchLabel",
        label: "Branch Label",
        type: "text",
        defaultValue: "invalid",
      },
      {
        key: "branchTarget",
        label: "Branch Target Node",
        type: "text",
        defaultValue: "Show Validation Error",
      },
    ],
    output: {
      kind: "mermaid",
      mode: "declarative_text",
      template:
        'flowchart {{direction | id}}\n{{#each steps}}    {{from | id}}["{{from}}"] -->{{#if edgeLabel}}|"{{edgeLabel}}"|{{/if}} {{to | id}}["{{to}}"]\n{{/each}}{{#if includeBranch}}    {{branchSource | id}} -.->|"{{branchLabel}}"| {{branchTarget | id}}["{{branchTarget}}"]\n{{/if}}',
    },
    preview: {
      sampleInputs: {
        direction: "LR",
        steps: [{ from: "Start", edgeLabel: "next", to: "Done" }],
      },
    },
  },

  // 10. Sequence diagram
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.diagram.mermaid-sequence",
    revision: 1,
    name: "Mermaid Sequence Diagram",
    description: "Ordered participant interaction sequence diagram.",
    category: "diagram",
    tags: ["mermaid", "sequence", "api"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "interactions",
        label: "Messages",
        type: "table",
        minRows: 1,
        columns: [
          { key: "sender", label: "Sender", type: "text", required: true },
          { key: "receiver", label: "Receiver", type: "text", required: true },
          { key: "message", label: "Message", type: "text", required: true },
        ],
        defaultValue: [
          {
            sender: "CLI",
            receiver: "NamedPipe",
            message: "Send JSON request",
          },
          {
            sender: "NamedPipe",
            receiver: "AppState",
            message: "Execute command",
          },
          { sender: "AppState", receiver: "CLI", message: "Return response" },
        ],
      },
    ],
    output: {
      kind: "mermaid",
      mode: "declarative_text",
      template:
        "sequenceDiagram\n{{#each interactions}}    {{sender | id}}->>{{receiver | id}}: {{message}}\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        interactions: [
          { sender: "Client", receiver: "Server", message: "GET /status" },
        ],
      },
    },
  },

  // 11. Decision tree
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.diagram.mermaid-decision-tree",
    revision: 1,
    name: "Mermaid Decision Tree",
    description:
      "Binary decision tree branching from a root question to yes/no outcomes.",
    category: "diagram",
    tags: ["mermaid", "decision-tree", "logic"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "question",
        label: "Root Decision Question",
        type: "text",
        required: true,
        defaultValue: "Is input valid?",
      },
      {
        key: "yesLabel",
        label: "Yes Branch Label",
        type: "text",
        required: true,
        defaultValue: "Generate output",
      },
      {
        key: "noLabel",
        label: "No Branch Label",
        type: "text",
        required: true,
        defaultValue: "Show field error",
      },
    ],
    output: {
      kind: "mermaid",
      mode: "declarative_text",
      template:
        'flowchart TD\n    Q{"{{question}}"}\n    Y["{{yesLabel}}"]\n    N["{{noLabel}}"]\n    Q -->|Yes| Y\n    Q -->|No| N\n',
    },
    preview: {
      sampleInputs: {
        question: "Schema v1?",
        yesLabel: "Validate fields",
        noLabel: "Reject import",
      },
    },
  },

  // 12. Basic LaTeX equation
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.math.latex-equation",
    revision: 1,
    name: "LaTeX Equation",
    description:
      "Labeled mathematical equation block with optional condition annotation.",
    category: "math",
    tags: ["latex", "equation", "katex"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "lhs",
        label: "Left-Hand Side",
        type: "text",
        required: true,
        defaultValue: "f(x)",
      },
      {
        key: "rhs",
        label: "Right-Hand Side",
        type: "text",
        required: true,
        defaultValue: "\\sum_{i=1}^{n} w_i x_i + b",
      },
      {
        key: "label",
        label: "Condition / Annotation",
        type: "text",
        required: false,
        defaultValue: "x \\in \\mathbb{R}^n",
      },
    ],
    output: {
      kind: "latex",
      mode: "declarative_text",
      template:
        "{{lhs | math}} = {{rhs | math}}{{#if label}} \\quad \\text{({{label}})}{{/if}}",
    },
    preview: {
      sampleInputs: {
        lhs: "E",
        rhs: "mc^2",
        label: "at rest",
      },
    },
  },

  // 13. Basic LaTeX matrix
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.math.latex-matrix",
    revision: 1,
    name: "LaTeX 2x2 Matrix",
    description:
      "Parameterized 2x2 matrix with configurable bracket style and optional symbol name.",
    category: "math",
    tags: ["latex", "matrix", "linear-algebra"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "symbol",
        label: "Matrix Symbol",
        type: "text",
        required: true,
        defaultValue: "A",
      },
      {
        key: "matrixEnv",
        label: "Bracket Style",
        type: "enum",
        required: true,
        defaultValue: "bmatrix",
        options: [
          { value: "bmatrix", label: "Square [ ]" },
          { value: "pmatrix", label: "Parentheses ( )" },
          { value: "vmatrix", label: "Determinant | |" },
        ],
      },
      {
        key: "a11",
        label: "Row 1, Col 1",
        type: "text",
        required: true,
        defaultValue: "1",
      },
      {
        key: "a12",
        label: "Row 1, Col 2",
        type: "text",
        required: true,
        defaultValue: "0",
      },
      {
        key: "a21",
        label: "Row 2, Col 1",
        type: "text",
        required: true,
        defaultValue: "0",
      },
      {
        key: "a22",
        label: "Row 2, Col 2",
        type: "text",
        required: true,
        defaultValue: "1",
      },
    ],
    output: {
      kind: "latex",
      mode: "declarative_text",
      template:
        "{{symbol | math}} = \\begin{ {{matrixEnv | math}} } {{a11 | math}} & {{a12 | math}} \\\\ {{a21 | math}} & {{a22 | math}} \\end{ {{matrixEnv | math}} }",
    },
    preview: {
      sampleInputs: {
        symbol: "R(\\theta)",
        matrixEnv: "bmatrix",
        a11: "\\cos\\theta",
        a12: "-\\sin\\theta",
        a21: "\\sin\\theta",
        a22: "\\cos\\theta",
      },
    },
  },

  // 14. Structured diagram JSON (verifies diagram_json output family)
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.diagram.structured-graph",
    revision: 1,
    name: "Structured Graph Spec",
    description:
      "Canonical JSON node-edge specification for Phase 13 visual diagrams.",
    category: "diagram",
    tags: ["diagram_json", "graph", "structured"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Diagram Title",
        type: "text",
        required: true,
        defaultValue: "Client-Server Flow",
      },
      {
        key: "accentColor",
        label: "Accent Color",
        type: "color",
        required: true,
        defaultValue: "#2563eb",
      },
      {
        key: "nodes",
        label: "Nodes",
        type: "table",
        minRows: 1,
        columns: [
          { key: "id", label: "Node ID", type: "text", required: true },
          { key: "label", label: "Label", type: "text", required: true },
        ],
        defaultValue: [
          { id: "ui", label: "Frontend Shell" },
          { id: "db", label: "SQLite Store" },
        ],
      },
    ],
    output: {
      kind: "diagram_json",
      mode: "structured_json",
      spec: {
        schemaVersion: 1,
        kind: "diagram",
        title: { $var: "title" },
        accentColor: { $var: "accentColor" },
        nodes: {
          $each: "nodes",
          $map: {
            id: { $var: "id" },
            label: { $var: "label" },
            shape: "rounded",
          },
        },
        edges: [],
      },
    },
    preview: {
      sampleInputs: {
        title: "Sample Graph",
        accentColor: "#2563eb",
        nodes: [{ id: "a", label: "Alpha" }],
      },
    },
  },

  // 15. Structured chart JSON (verifies chart_json output family)
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.chart.series-plot",
    revision: 1,
    name: "XY Series Chart Spec",
    description:
      "Canonical JSON plot specification with numeric bounds and axis labels.",
    category: "chart",
    tags: ["chart", "plot", "data"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Chart Title",
        type: "text",
        required: true,
        defaultValue: "Training Loss",
      },
      {
        key: "xLabel",
        label: "X Axis Label",
        type: "text",
        required: true,
        defaultValue: "Epoch",
      },
      {
        key: "yLabel",
        label: "Y Axis Label",
        type: "text",
        required: true,
        defaultValue: "Loss",
      },
      {
        key: "values",
        label: "Y Series Values",
        type: "list",
        itemType: "number",
        minItems: 1,
        defaultValue: [1.0, 0.55, 0.25, 0.12],
      },
    ],
    output: {
      kind: "chart_json",
      mode: "structured_json",
      spec: {
        schemaVersion: 1,
        chartType: "line",
        title: { $var: "title" },
        xAxis: { label: { $var: "xLabel" } },
        yAxis: { label: { $var: "yLabel" } },
        series: { $var: "values" },
      },
    },
    preview: {
      sampleInputs: {
        title: "Loss Curve",
        xLabel: "Step",
        yLabel: "MSE",
        values: [0.9, 0.4, 0.2],
      },
    },
  },

  // 16. Algorithm config JSON (verifies algorithm_config output family)
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.algorithm.sorting-config",
    revision: 1,
    name: "Sorting Trace Configuration",
    description:
      "Deterministic input array and seed specification for algorithm visualizations.",
    category: "algorithm",
    tags: ["algorithm", "sorting", "seed"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "algorithmId",
        label: "Algorithm",
        type: "enum",
        required: true,
        defaultValue: "quicksort",
        options: [
          { value: "bubble_sort", label: "Bubble Sort" },
          { value: "insertion_sort", label: "Insertion Sort" },
          { value: "merge_sort", label: "Merge Sort" },
          { value: "quicksort", label: "Quicksort" },
        ],
      },
      {
        key: "seed",
        label: "Deterministic Seed",
        type: "number",
        integer: true,
        min: 0,
        max: 1000000,
        required: true,
        defaultValue: 42,
      },
      {
        key: "inputArray",
        label: "Input Values",
        type: "list",
        itemType: "number",
        minItems: 2,
        maxItems: 64,
        defaultValue: [8, 3, 5, 1, 9, 2],
      },
    ],
    output: {
      kind: "algorithm_config",
      mode: "structured_json",
      spec: {
        schemaVersion: 1,
        algorithmId: { $var: "algorithmId" },
        seed: { $var: "seed" },
        input: { $var: "inputArray" },
      },
    },
    preview: {
      sampleInputs: {
        algorithmId: "merge_sort",
        seed: 7,
        inputArray: [5, 2, 4, 1],
      },
    },
  },

  // 17. Trusted SVG generator (verifies svg output family)
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.svg.concept-badge",
    revision: 1,
    name: "Architecture Concept Box",
    description:
      "Declarative sanitized SVG node card generated without arbitrary HTML/scripts.",
    category: "diagram",
    tags: ["svg", "architecture", "card"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "title",
        label: "Module Title",
        type: "text",
        required: true,
        defaultValue: "Template Engine",
      },
      {
        key: "subtitle",
        label: "Role",
        type: "text",
        required: true,
        defaultValue: "Deterministic Generator",
      },
      {
        key: "accentColor",
        label: "Border Accent Color",
        type: "color",
        required: true,
        defaultValue: "#2563eb",
      },
    ],
    output: {
      kind: "svg",
      mode: "declarative_svg",
      spec: {
        width: 320,
        height: 110,
        background: "#f8fafc",
        elements: [
          {
            type: "rect",
            x: 10,
            y: 10,
            width: 300,
            height: 90,
            rx: 8,
            fill: "#ffffff",
            stroke: { $var: "accentColor" },
            strokeWidth: 2,
          },
          {
            type: "text",
            x: 160,
            y: 48,
            fontSize: 16,
            textAnchor: "middle",
            fill: "#0f172a",
            text: "{{title}}",
          },
          {
            type: "text",
            x: 160,
            y: 74,
            fontSize: 12,
            textAnchor: "middle",
            fill: "#475569",
            text: "{{subtitle}}",
          },
        ],
      },
    },
    preview: {
      sampleInputs: {
        title: "StorageService",
        subtitle: "SQLite + Atomic JSON",
        accentColor: "#16a34a",
      },
    },
  },

  // 18. Architecture report
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.architecture-report",
    revision: 1,
    name: "Architecture Report",
    description:
      "System architecture overview covering component responsibilities, boundaries, and risks.",
    category: "document",
    tags: ["architecture", "report", "design"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "systemName",
        label: "System Name",
        type: "text",
        required: true,
        defaultValue: "Graphite Desktop Shell",
      },
      {
        key: "overview",
        label: "Architectural Overview",
        type: "multiline",
        required: true,
        defaultValue:
          "Modular monolith separating Rust domain persistence from Svelte UI views.",
      },
      {
        key: "components",
        label: "Core Components",
        type: "table",
        minRows: 1,
        columns: [
          { key: "name", label: "Component", type: "text", required: true },
          {
            key: "responsibility",
            label: "Responsibility",
            type: "text",
            required: true,
          },
        ],
        defaultValue: [
          {
            name: "src-tauri/src",
            responsibility: "SQLite, atomic files, IPC",
          },
          { name: "src/features", responsibility: "Isolated feature modules" },
        ],
      },
      {
        key: "risks",
        label: "Operational Risks & Mitigations",
        type: "list",
        itemType: "text",
        defaultValue: [
          "Untrusted input must pass strict schema validation and escaping",
        ],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Architecture Report: {{systemName}}\n\n## Overview\n\n{{overview}}\n\n## Components\n\n| Component | Responsibility |\n| --- | --- |\n{{#each components}}| {{name | cell}} | {{responsibility | cell}} |\n{{/each}}\n## Risks & Mitigations\n\n{{#each risks}}- {{this}}\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        systemName: "Template Engine",
        overview: "Shared deterministic schema v1 pipeline.",
        components: [{ name: "engine.ts", responsibility: "AST evaluation" }],
        risks: ["Enforce output size caps"],
      },
    },
  },

  // 19. API endpoint documentation
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.doc.api-endpoint",
    revision: 1,
    name: "API Endpoint Documentation",
    description:
      "Structured HTTP/IPC endpoint reference with parameters, responses, and notes.",
    category: "document",
    tags: ["api", "endpoint", "reference"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "method",
        label: "HTTP Method",
        type: "enum",
        required: true,
        defaultValue: "POST",
        options: [
          { value: "GET", label: "GET" },
          { value: "POST", label: "POST" },
          { value: "PUT", label: "PUT" },
          { value: "DELETE", label: "DELETE" },
        ],
      },
      {
        key: "route",
        label: "Endpoint Path",
        type: "text",
        required: true,
        defaultValue: "/v1/templates/render",
      },
      {
        key: "summary",
        label: "Summary",
        type: "multiline",
        required: true,
        defaultValue:
          "Validates inputs against a template revision and renders output.",
      },
      {
        key: "params",
        label: "Parameters",
        type: "table",
        columns: [
          { key: "name", label: "Name", type: "text", required: true },
          { key: "type", label: "Type", type: "text", required: true },
          { key: "required", label: "Required", type: "boolean" },
        ],
        defaultValue: [
          { name: "templateId", type: "string", required: true },
          { name: "revision", type: "integer", required: true },
        ],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# {{method}} {{route | code}}\n\n{{summary}}\n\n## Parameters\n\n| Name | Type | Required |\n| --- | --- | --- |\n{{#each params}}| {{name | code}} | {{type | cell}} | [{{required | checkbox}}] |\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        method: "GET",
        route: "/v1/presets",
        summary: "Lists installed template definitions.",
        params: [{ name: "category", type: "string", required: false }],
      },
    },
  },

  // 20. Algorithm study sheet
  {
    schemaVersion: TEMPLATE_SCHEMA_VERSION,
    id: "builtin.study.algorithm-sheet",
    revision: 1,
    name: "Algorithm Study Sheet",
    description:
      "CS study template capturing key idea, invariant, complexity bounds, and edge cases.",
    category: "study",
    tags: ["algorithm", "study", "complexity"],
    author: "Graphite",
    source: "builtin",
    readOnly: true,
    inputs: [
      {
        key: "algorithm",
        label: "Algorithm Name",
        type: "text",
        required: true,
        defaultValue: "Dijkstra's Shortest Path",
      },
      {
        key: "idea",
        label: "Key Idea & Invariant",
        type: "multiline",
        required: true,
        defaultValue:
          "Greedily finalize the closest unvisited vertex using a min-priority queue; requires non-negative edge weights.",
      },
      {
        key: "timeComplexity",
        label: "Time Complexity",
        type: "text",
        required: true,
        defaultValue: "O((V + E) log V)",
      },
      {
        key: "spaceComplexity",
        label: "Space Complexity",
        type: "text",
        required: true,
        defaultValue: "O(V)",
      },
      {
        key: "pitfalls",
        label: "Common Edge Cases",
        type: "list",
        itemType: "text",
        defaultValue: [
          "Negative weights invalidate greedy relaxation",
          "Disconnected vertices retain infinity distance",
        ],
      },
    ],
    output: {
      kind: "markdown",
      mode: "declarative_text",
      template:
        "# Algorithm Study Sheet: {{algorithm}}\n\n## Key Idea & Invariant\n\n{{idea}}\n\n## Complexity\n\n- **Time:** {{timeComplexity | code}}\n- **Space:** {{spaceComplexity | code}}\n\n## Edge Cases & Limitations\n\n{{#each pitfalls}}- {{this}}\n{{/each}}",
    },
    preview: {
      sampleInputs: {
        algorithm: "Binary Search",
        idea: "Halve sorted search interval while maintaining target containment.",
        timeComplexity: "O(log n)",
        spaceComplexity: "O(1)",
        pitfalls: ["Empty array", "Midpoint integer overflow"],
      },
    },
  },
];

const BUILTIN_BY_ID = new Map<string, TemplateDefinition>(
  BUILTIN_PRESETS.map((p) => [p.id, p]),
);

export function listBuiltinPresets(): readonly TemplateDefinition[] {
  return BUILTIN_PRESETS;
}

export function getBuiltinPreset(id: string): TemplateDefinition | undefined {
  return BUILTIN_BY_ID.get(id);
}

/**
 * Duplicates a read-only built-in or existing preset into a mutable user template definition.
 */
export function duplicatePresetForUser(
  source: TemplateDefinition,
  newId: string,
  newName?: string,
): TemplateDefinition {
  return {
    ...JSON.parse(JSON.stringify(source)),
    id: newId,
    revision: 1,
    name: newName?.trim() || `${source.name} (Copy)`,
    source: "user",
    readOnly: false,
  };
}
