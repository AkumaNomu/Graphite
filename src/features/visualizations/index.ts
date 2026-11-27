import type { FeatureDefinition } from "../../app/featureTypes.ts";
import VisualizationsView from "./VisualizationsView.svelte";

export const visualizationsFeature: FeatureDefinition<"visualizations"> = {
  id: "visualizations",
  name: "Math & Plots",
  description: "Interactive mathematical, scientific, and data visualizations",
  nav: {
    label: "Math & Plots",
    order: 16.5,
  },
  view: VisualizationsView,
};
