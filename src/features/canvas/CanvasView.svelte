<script lang="ts">
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import BlueprintWorkspace from "./BlueprintWorkspace.svelte";

  let { onNavigate: _onNavigate }: FeatureViewProps = $props();
</script>

<BlueprintWorkspace />
