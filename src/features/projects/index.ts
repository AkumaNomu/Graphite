import type { FeatureDefinition } from "../../app/featureTypes.ts";
import ProjectsView from "./ProjectsView.svelte";

export const projectsFeature: FeatureDefinition<"projects"> = {
  id: "projects",
  name: "Projects",
  description: "Organize projects, local directories, resources, and tasks",
  nav: {
    label: "Projects",
    order: 12,
    shortcutHint: "Alt+2",
  },
  view: ProjectsView,
};
