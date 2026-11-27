import type { FeatureDefinition } from "../../app/featureTypes.ts";
import DiagramsView from "./DiagramsView.svelte";

export const diagramsFeature: FeatureDefinition<"diagrams"> = {
  id: "diagrams",
  name: "Diagrams",
  description: "Visual node-edge diagram builder and Mermaid studio",
  nav: {
    label: "Diagrams",
    order: 16,
  },
  view: DiagramsView,
};
