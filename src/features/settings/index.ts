import type { FeatureDefinition } from "../../app/featureTypes.ts";
import SettingsView from "./SettingsView.svelte";

export const settingsFeature: FeatureDefinition<"settings"> = {
  id: "settings",
  name: "Settings",
  description: "Appearance preferences and resolved storage directories",
  view: SettingsView,
};
