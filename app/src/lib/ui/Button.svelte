<script lang="ts">
  import { Button } from "bits-ui";
  import type { HTMLButtonAttributes } from "svelte/elements";

  let { variant, small = false, type = "button", class: extra, ref = $bindable(null), children, ...rest }:
    HTMLButtonAttributes & {
      variant?: "primary" | "danger" | "ghost" | "bare" | "link";
      small?: boolean;
      ref?: HTMLElement | null;
    } = $props();
</script>

<!-- Bits UI would give it a `tabindex`, which app.css keeps for areas. -->
<Button.Root tabindex={undefined} {...rest} {type} class={[variant, { small }, extra]} bind:ref>
  {@render children?.()}
</Button.Root>
