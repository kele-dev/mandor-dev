<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Snippet } from "svelte";

  /** `disabled` closes the open tooltip too: under a dialog none may stay. */
  let { disabled = false, children }: { disabled?: boolean; children: Snippet } = $props();
</script>

<Tooltip.Provider delayDuration={500} disableHoverableContent {disabled}>
  {@render children()}
</Tooltip.Provider>
