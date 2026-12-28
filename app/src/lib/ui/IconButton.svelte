<script lang="ts" module>
  // Only Tab puts the focus here by hand. A script that returns it (after a dialog or a panel) must not
  // open the tooltip, and :focus-visible cannot tell the two apart after a key press.
  let tabbed = false;
  addEventListener("keydown", (e) => (tabbed = e.key === "Tab"), true);
  addEventListener("pointerdown", () => (tabbed = false), true);
</script>

<script lang="ts">
  import { Tooltip } from "bits-ui";
  import { flushSync } from "svelte";
  import type { ClassValue, HTMLButtonAttributes } from "svelte/elements";
  import Icon, { type IconName } from "./Icon.svelte";

  let { icon, label, tip, size, class: extra, disabled = false, ref = $bindable(null), ...rest }:
    Omit<HTMLButtonAttributes, "title" | "aria-label" | "children" | "disabled" | "type" | "id" | "tabindex"> & {
      icon: IconName;
      /** The name of the button, and the text of its tooltip. */
      label: string;
      /** A tooltip that says more than the name. */
      tip?: string;
      size?: number;
      disabled?: boolean;
      ref?: HTMLElement | null;
    } = $props();

  let open = $state(false);

  // Bits UI would call preventDefault on the Escape that closes a tooltip. Closing it first, and at
  // once, leaves the key to the window as if there were no tooltip.
  function escape(e: KeyboardEvent) {
    if (e.key !== "Escape" || !open) return;
    open = false;
    flushSync();
  }
</script>

<svelte:window onkeydowncapture={escape} />

<Tooltip.Root bind:open>
  <Tooltip.Trigger bind:ref {disabled} {...rest}>
    {#snippet child({ props })}
      <!-- The tooltip repeats the name, so it describes the button only when it says more. -->
      <button
        {...props}
        class={["icon-btn", extra]}
        aria-label={label}
        aria-describedby={tip ? (props["aria-describedby"] as string | undefined) : undefined}
        onfocus={(e) => tabbed && (props.onfocus as (e: FocusEvent) => void)(e)}
      >
        <Icon name={icon} {size} />
      </button>
    {/snippet}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content class="ui-tip" side="bottom" sideOffset={6} collisionPadding={8} aria-hidden="true">
      {tip ?? label}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
