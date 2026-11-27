import type { FeatureDefinition } from "../../app/featureTypes.ts";
import TemplatesView from "./TemplatesView.svelte";

export const templatesFeature: FeatureDefinition<"templates"> = {
  id: "templates",
  name: "Templates",
  description: "Template Studio and reusable preset library",
  nav: {
    label: "Templates",
    order: 17,
  },
  view: TemplatesView,
};
