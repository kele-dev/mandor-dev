<script lang="ts">
  import { Separator } from "bits-ui";
  import type { HTMLAttributes } from "svelte/elements";

  let { class: extra, ref = $bindable(null), ...rest }: HTMLAttributes<HTMLDivElement> & { ref?: HTMLElement | null } = $props();
</script>

<Separator.Root {...(rest as object)} class={["ui-separator", extra]} bind:ref />
