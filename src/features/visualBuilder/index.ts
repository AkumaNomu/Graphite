import type { FeatureDefinition } from "../../app/featureTypes.ts";
import VisualBuilderView from "./VisualBuilderView.svelte";

export const visualBuilderFeature: FeatureDefinition<"visualBuilder"> = {
  id: "visualBuilder",
  name: "Block Builder",
  description:
    "Author custom step-by-step interactive walkthroughs and declarative trace blocks",
  nav: {
    label: "Block Builder",
    order: 16.8,
  },
  view: VisualBuilderView,
};
