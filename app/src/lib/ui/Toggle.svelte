<script lang="ts">
  // A button that is on or off.
  import { Toggle } from "bits-ui";
  import type { HTMLButtonAttributes } from "svelte/elements";

  let { pressed, onchange, ref = $bindable(null), children, ...rest }:
    Omit<HTMLButtonAttributes, "type" | "onchange"> & {
      pressed: boolean;
      onchange: (pressed: boolean) => void;
      ref?: HTMLElement | null;
    } = $props();
</script>

<Toggle.Root {...(rest as object)} bind:ref bind:pressed={() => pressed, onchange}>
  {@render children?.()}
</Toggle.Root>
