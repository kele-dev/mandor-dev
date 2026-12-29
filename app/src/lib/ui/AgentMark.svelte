<script lang="ts" module>
  import type { CliId } from "../api";

  // The logo of the program, as its file stands: public/THIRD_PARTY_NOTICES.txt names the source and
  // whose trademark it is. omp has no logo file and gets letters of Mandor's own.
  // DESIGN.md, "Marks of the agents".
  const LOGOS: Partial<Record<CliId, string>> = {
    claude: "/marks/claude-code.svg",
    codex: "/marks/codex.svg",
    opencode: "/marks/opencode.svg",
    agy: "/marks/antigravity.svg",
  };
</script>

<script lang="ts">
  let { cli }: { cli: CliId } = $props();
</script>

<!-- The name of the program always stands beside it, so it says nothing to a screen reader. -->
{#if LOGOS[cli]}
  <img class="mark" src={LOGOS[cli]} alt="" width="20" height="20" />
{:else}
  <span class="mark letters" aria-hidden="true">{cli.charAt(0).toUpperCase() + cli.slice(1, 2)}</span>
{/if}

<style>
  .mark { flex: none; display: inline-grid; place-items: center; width: 20px; height: 20px; }
  .letters {
    border-radius: var(--radius-xs);
    background: var(--panel-2);
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.03em;
  }
</style>
