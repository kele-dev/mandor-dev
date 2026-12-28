<script lang="ts">
  import { Input } from "bits-ui";
  import type { HTMLInputAttributes } from "svelte/elements";

  let { value = $bindable(), ref = $bindable(), ...rest }:
    Omit<HTMLInputAttributes, "value" | "maxlength"> & { value?: string | null; maxlength?: number | string; ref?: HTMLInputElement | null } = $props();
</script>

<!-- Bits UI refuses to bind `undefined`, which a page's draft can be. -->
<Input.Root
  {...(rest as object)}
  bind:value={() => value ?? "", (v) => (value = v)}
  bind:ref={() => ref ?? null, (v) => (ref = v as HTMLInputElement | null)}
/>
