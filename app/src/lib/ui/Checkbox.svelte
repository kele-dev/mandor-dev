<script lang="ts">
  import { Checkbox } from "bits-ui";
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  import Label from "./Label.svelte";

  let { checked, partly = false, onchange, disabled = false, describedby, children }: {
    checked: boolean;
    /** Some of what it stands for is on. */
    partly?: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    describedby?: string;
    children: Snippet;
  } = $props();

  const id = $props.id();
</script>

<div class="ui-toggle">
  <Checkbox.Root {id} class="ui-checkbox" {disabled} aria-describedby={describedby} indeterminate={partly} bind:checked={() => checked, onchange}>
    {#snippet children({ checked: on, indeterminate })}
      {#if indeterminate}<span class="ui-partly"></span>{:else if on}<Icon name="check" size={12} />{/if}
    {/snippet}
  </Checkbox.Root>
  <Label for={id}>{@render children()}</Label>
</div>
