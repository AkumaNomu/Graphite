import type { FeatureDefinition } from "../../app/featureTypes.ts";
import CanvasView from "./CanvasView.svelte";

export const canvasFeature: FeatureDefinition<"canvas"> = {
  id: "canvas",
  name: "Atlas",
  description: "Filesystem-first blueprint workspace",
  nav: {
    label: "Atlas",
    order: 1,
  },
  view: CanvasView,
};
