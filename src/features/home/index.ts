import type { FeatureDefinition } from "../../app/featureTypes.ts";
import HomeView from "./HomeView.svelte";

export const homeFeature: FeatureDefinition<"home"> = {
  id: "home",
  name: "Home",
  description: "Workspace entry view",
  nav: {
    label: "Home",
    order: 10,
    shortcutHint: "Alt+1",
  },
  view: HomeView,
};
