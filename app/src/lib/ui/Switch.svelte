<script lang="ts">
  // A setting that is saved at once; a choice in a form or list is ui/Checkbox.
  import { Switch } from "bits-ui";
  import type { Snippet } from "svelte";
  import Label from "./Label.svelte";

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
  <Switch.Root {id} class="ui-switch" {disabled} aria-describedby={describedby} bind:checked={() => checked, onchange}>
    <Switch.Thumb class="ui-thumb" />
  </Switch.Root>
  <Label for={id}>{@render children()}</Label>
</div>
