<script lang="ts">
  import { Checkbox } from "bits-ui";
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let { checked, onchange, disabled = false, describedby, children }: {
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    describedby?: string;
    children: Snippet;
  } = $props();

  const id = $props.id();
</script>

<div class="ui-toggle">
  <Checkbox.Root {id} class="ui-checkbox" {disabled} aria-describedby={describedby} bind:checked={() => checked, onchange}>
    {#snippet children({ checked: on })}
      {#if on}<Icon name="check" size={12} />{/if}
    {/snippet}
  </Checkbox.Root>
  <label for={id}>{@render children()}</label>
</div>
