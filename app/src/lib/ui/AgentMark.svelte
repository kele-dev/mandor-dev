<script lang="ts" module>
  import type { CliId } from "../api";

  // Only a mark whose owner lets others use it to name the product, as its file stands
  // (public/THIRD_PARTY_NOTICES.txt names the source). The others get letters of Mandor's own:
  // their owners ask for permission first. DESIGN.md, "Marks of the agents".
  const LOGOS: Partial<Record<CliId, string>> = { opencode: "/marks/opencode.svg" };
  const LETTERS: Record<CliId, string> = { claude: "Cl", codex: "Cx", opencode: "Oc", agy: "Ag", omp: "Om" };
</script>

<script lang="ts">
  let { cli }: { cli: CliId } = $props();
</script>

<!-- The name of the program always stands beside it, so it says nothing to a screen reader. -->
{#if LOGOS[cli]}
  <img class="mark" src={LOGOS[cli]} alt="" width="20" height="20" />
{:else}
  <span class="mark letters" aria-hidden="true">{LETTERS[cli] ?? "?"}</span>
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
