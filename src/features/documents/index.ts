import type { FeatureDefinition } from "../../app/featureTypes.ts";
import DocumentsView from "./DocumentsView.svelte";

export const documentsFeature: FeatureDefinition<"documents"> = {
  id: "documents",
  name: "Documents",
  description: "Open, view, edit, and organize Markdown and text files",
  nav: {
    label: "Documents",
    order: 15,
    shortcutHint: "Alt+3",
  },
  view: DocumentsView,
};
