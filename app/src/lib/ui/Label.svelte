<script lang="ts">
  import { Label } from "bits-ui";
  import type { HTMLLabelAttributes } from "svelte/elements";

  let { for: field, ref = $bindable(null), children, ...rest }: HTMLLabelAttributes & { ref?: HTMLElement | null } = $props();

  // Bits UI stops a double click from selecting the label. In a field inside it, that click selects a word.
  function press(e: MouseEvent, stop: unknown) {
    if (!(e.target as Element).closest("input, textarea")) (stop as (e: MouseEvent) => void)(e);
  }
</script>

<Label.Root {...(rest as object)} for={field} bind:ref>
  {#snippet child({ props })}
    <label {...props} for={field} onmousedown={(e) => press(e, props.onmousedown)}>{@render children?.()}</label>
  {/snippet}
</Label.Root>
