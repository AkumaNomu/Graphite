import type { FeatureDefinition } from "../../app/featureTypes.ts";
import NotesView from "./NotesView.svelte";

export const notesFeature: FeatureDefinition<"notes"> = {
  id: "notes",
  name: "Notes",
  description: "Persistent sticky notes and quick capture",
  nav: {
    label: "Notes",
    order: 18,
    shortcutHint: "Alt+5",
  },
  view: NotesView,
};
