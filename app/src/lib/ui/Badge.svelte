<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Tone } from "../tasks";
  import Dot from "./Dot.svelte";

  let { tone = "muted", children }: { tone?: Tone; children: Snippet } = $props();
</script>

<span class={["badge", tone]}>
  <Dot {tone} />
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
  /* The dot carries the color of what goes well. */
  .badge.work, .badge.ok { color: var(--text); }
  /* Only what waits for the user has an edge in its color. */
  .badge.warn { border-color: currentColor; }
</style>
