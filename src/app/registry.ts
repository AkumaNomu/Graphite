import { canvasFeature } from "../features/canvas/index.ts";
import { buildFeatureRegistry } from "./registryCore.ts";

// Other implemented features are preserved in src/features/* and hidden from
// the normal UI in this canvas-first pass.
const FEATURE_LIST = [canvasFeature] as const;

export const featureRegistry = buildFeatureRegistry(FEATURE_LIST);
export type FeatureId = (typeof FEATURE_LIST)[number]["id"];
export const DEFAULT_FEATURE_ID: FeatureId = "canvas";
