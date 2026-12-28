<script lang="ts">
  import { Textarea } from "bits-ui";
  import type { HTMLTextareaAttributes } from "svelte/elements";

  let { value = $bindable(), ref = $bindable(), ...rest }:
    Omit<HTMLTextareaAttributes, "value" | "rows"> & { value?: string | null; rows?: number | string; ref?: HTMLTextAreaElement | null } = $props();
</script>

<!-- Bits UI refuses to bind `undefined`, which a page's draft can be. -->
<Textarea.Root
  {...(rest as object)}
  bind:value={() => value ?? "", (v) => (value = v)}
  bind:ref={() => ref ?? null, (v) => (ref = v as HTMLTextAreaElement | null)}
/>
