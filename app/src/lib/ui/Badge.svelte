<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Tone } from "../tasks";

  let { tone = "muted", dot = false, children }: { tone?: Tone; dot?: boolean; children: Snippet } = $props();
</script>

<span class={["badge", tone]}>
  {#if dot}<span class="dot"></span>{/if}
  {@render children()}
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    line-height: 18px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--line-input);
    white-space: nowrap;
    flex: none;
  }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  /* Only what waits for the user has an edge in its color. */
  .badge.warn { border-color: currentColor; }
</style>
