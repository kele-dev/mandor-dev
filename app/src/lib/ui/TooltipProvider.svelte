<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Snippet } from "svelte";
  import Tips from "./Tips.svelte";

  /** `disabled`: a dialog is open, the page under it gets no tooltip and keeps none. */
  let { disabled = false, children }: { disabled?: boolean; children: Snippet } = $props();
</script>

<Tooltip.Provider disableHoverableContent {disabled}>
  {@render children()}
  <Tips {disabled} />
</Tooltip.Provider>
