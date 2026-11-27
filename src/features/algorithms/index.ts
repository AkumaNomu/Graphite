import type { FeatureDefinition } from "../../app/featureTypes.ts";
import AlgorithmsView from "./AlgorithmsView.svelte";

export const algorithmsFeature: FeatureDefinition<"algorithms"> = {
  id: "algorithms",
  name: "Algorithm Studio",
  description:
    "Step-by-step visualizers for sorting, search, graph, and dynamic programming algorithms",
  nav: {
    label: "Algorithms",
    order: 16.7,
  },
  view: AlgorithmsView,
};
