import type { FeatureDefinition } from "../../app/featureTypes.ts";
import SearchView from "./SearchView.svelte";

export const searchFeature: FeatureDefinition<"search"> = {
  id: "search",
  name: "Search",
  description:
    "Full-text workspace search across projects, notes, docs, and inbox",
  nav: {
    label: "Search",
    order: 19,
    shortcutHint: "Ctrl+Shift+F",
  },
  view: SearchView,
};
