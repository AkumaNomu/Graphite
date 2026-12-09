<script lang="ts">
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import BlueprintWorkspace from "./BlueprintWorkspace.svelte";

  let { active = true }: FeatureViewProps = $props();
</script>

<BlueprintWorkspace {active} />
