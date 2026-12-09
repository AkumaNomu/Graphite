import { canvasFeature } from "../features/canvas/index.ts";
import { documentsFeature } from "../features/documents/index.ts";
import { settingsFeature } from "../features/settings/index.ts";
import { buildFeatureRegistry } from "./registryCore.ts";

const FEATURE_LIST = [
  canvasFeature,
  documentsFeature,
  settingsFeature,
] as const;

export const featureRegistry = buildFeatureRegistry(FEATURE_LIST);
export type FeatureId = (typeof FEATURE_LIST)[number]["id"];
export const DEFAULT_FEATURE_ID: FeatureId = "canvas";
