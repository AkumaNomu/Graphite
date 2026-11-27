import type { TemplateInputField } from "../templates/types.ts";

export const VISUALIZATION_SCHEMA_VERSION = 1 as const;
export const MAX_EXPRESSION_LENGTH = 240;
export const MAX_CSV_ROWS = 2000;

export type VisualizationKind =
  | "function_plot"
  | "derivative_tangent"
  | "riemann_integral"
  | "matrix_transform_2d"
  | "vector_projection"
  | "probability_distribution"
  | "truth_table"
  | "projectile_motion"
  | "data_chart"
  | "confusion_matrix"
  | "gradient_descent";

export interface VisualizationPreset {
  readonly schemaVersion: number;
  readonly id: string;
  readonly revision: number;
  readonly name: string;
  readonly category:
    | "Functions"
    | "Calculus"
    | "Linear Algebra"
    | "Discrete Math"
    | "Probability"
    | "Physics"
    | "Data Visualization"
    | "AI & ML";
  readonly kind: VisualizationKind;
  readonly description: string;
  readonly formulaLatex: string;
  readonly units: string;
  readonly assumptions: readonly string[];
  readonly numericalNotice?: string;
  readonly controls: readonly TemplateInputField[];
  readonly defaultParams: Readonly<Record<string, unknown>>;
}

export interface ComputedMetric {
  readonly label: string;
  readonly value: string;
}

export interface ComputedPlotResult {
  readonly kind: VisualizationKind;
  readonly title: string;
  readonly xMin: number;
  readonly xMax: number;
  readonly yMin: number;
  readonly yMax: number;
  readonly xLabel: string;
  readonly yLabel: string;
  readonly curves: ReadonlyArray<{
    readonly label: string;
    readonly color: string;
    readonly dashed?: boolean;
    readonly points: ReadonlyArray<readonly [number, number] | null>;
  }>;
  readonly bars?: ReadonlyArray<{
    readonly x: number;
    readonly y: number;
    readonly width: number;
    readonly height: number;
    readonly color: string;
    readonly label?: string;
  }>;
  readonly vectors?: ReadonlyArray<{
    readonly x1: number;
    readonly y1: number;
    readonly x2: number;
    readonly y2: number;
    readonly color: string;
    readonly label: string;
  }>;
  readonly points?: ReadonlyArray<{
    readonly x: number;
    readonly y: number;
    readonly color: string;
    readonly label?: string;
  }>;
  readonly heatmap?: {
    readonly rowLabels: readonly string[];
    readonly colLabels: readonly string[];
    readonly values: ReadonlyArray<readonly number[]>;
  };
  readonly tableData?: {
    readonly headers: readonly string[];
    readonly rows: ReadonlyArray<readonly string[]>;
  };
  readonly metrics: readonly ComputedMetric[];
  readonly warnings: readonly string[];
}
