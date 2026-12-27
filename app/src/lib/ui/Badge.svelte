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
    padding: 0 7px;
    border-radius: 9px;
    border: 1px solid currentColor;
    white-space: nowrap;
    flex: none;
  }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  .accent { color: var(--accent); }
  .ok { color: var(--ok); }
  .bad { color: var(--bad); }
  .warn { color: var(--warn); }
  .muted { color: var(--muted); border-color: var(--line); }
</style>
