import type { FeatureDefinition } from "../../app/featureTypes.ts";
import DiagnosticsView from "./DiagnosticsView.svelte";

export const diagnosticsFeature: FeatureDefinition<"diagnostics"> = {
  id: "diagnostics",
  name: "Diagnostics",
  description: "Runtime and IPC verification",
  nav: {
    label: "Diagnostics",
    order: 20,
    shortcutHint: "Alt+6",
  },
  view: DiagnosticsView,
};
