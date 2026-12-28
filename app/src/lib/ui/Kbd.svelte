<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<kbd>{@render children()}</kbd>

<style>
  kbd {
    font-family: var(--mono);
    font-size: var(--text-xs);
    line-height: 16px;
    padding: 0 5px;
    border: 1px solid var(--line-input);
    box-shadow: 0 2px 0 0 rgba(255, 255, 255, 0.07);
    border-radius: var(--radius-xs);
    color: var(--muted);
    background: var(--panel-2);
  }
</style>
