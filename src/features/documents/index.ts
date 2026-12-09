import type { FeatureDefinition } from "../../app/featureTypes.ts";
import DocumentsView from "./DocumentsView.svelte";

export const documentsFeature: FeatureDefinition<"documents"> = {
  id: "documents",
  name: "Typeset",
  description: "Read Markdown, text, and PDF files",
  nav: {
    label: "Typeset",
    order: 2,
  },
  view: DocumentsView,
};
