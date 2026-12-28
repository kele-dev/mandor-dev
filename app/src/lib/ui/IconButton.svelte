<script lang="ts">
  import type { ClassValue, HTMLButtonAttributes } from "svelte/elements";
  import Button from "./Button.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import { tip as attachTip } from "./tip";

  let { icon, label, tip, size, class: extra, ref = $bindable(null), ...rest }:
    Omit<HTMLButtonAttributes, "title" | "aria-label" | "children" | "type" | "id" | "tabindex"> & {
      icon: IconName;
      /** The name of the button, and the text of its tooltip. */
      label: string;
      /** A tooltip that says more than the name. */
      tip?: string;
      size?: number;
      ref?: HTMLElement | null;
    } = $props();
</script>

<Button bind:ref {...rest} class={["icon-btn", extra]} aria-label={label} {@attach attachTip(tip ?? label)}>
  <Icon name={icon} {size} />
</Button>
