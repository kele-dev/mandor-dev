<script lang="ts">
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Dot from "./ui/Dot.svelte";
  import { compactTokens } from "./usage";

  // Tasks with the Codex subscription run one at a time.
  const codexSubFree = $derived.by(() => {
    const team = store.team;
    if (!team) return null;
    const uses = [team.main, ...team.helpers].some((a) => a.cli === "codex" && a.auth === "subscription");
    if (!uses) return null;
    const busy = Object.values(store.tasks).some(
      (t) => t.info && t.info.phase === "running" && t.info.cli === "codex" && t.info.auth === "subscription",
    );
    return busy ? 0 : 1;
  });
</script>

<footer>
  <span class={store.counts.running ? "work" : "muted"}><Dot tone={store.counts.running ? "work" : "muted"} />{t("Running", "Berjalan")}: {store.counts.running}</span>
  <!-- Also at 0: a text that comes and goes can add a line and resize the terminal. -->
  <span class="muted">{t("Queued", "Antre")}: {store.counts.queued}</span>
  {#if store.counts.paused}<span class="warn"><Dot tone="warn" />{t("Queue paused", "Antrean dijeda")}</span>{/if}
  {#if codexSubFree !== null}<span class="muted">{t("Codex subscription slot", "Slot Codex langganan")}: {codexSubFree}/1</span>{/if}
  {#if store.usageToday !== null}
    <Button variant="link" class="muted" {@attach tip(t("Open the Usage page", "Buka halaman Pemakaian"))} onclick={() => (store.view = "usage")}>
      {t("Tokens today", "Token hari ini")}: {compactTokens(store.usageToday)}
    </Button>
  {/if}
</footer>

<style>
  footer {
    display: flex;
    /* A second line when the texts do not fit, so that nothing is cut off. */
    flex-wrap: wrap;
    gap: 2px 16px;
    padding: 4px 16px;
    border-top: 1px solid var(--line);
    background: var(--panel);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
  }
  footer > :global(*) { flex: none; display: inline-flex; align-items: center; gap: 6px; min-height: 20px; }
  /* As high for the pointer as the bar. */
  footer :global(.link) { position: relative; }
  footer :global(.link)::after { content: ""; position: absolute; inset: -3px -6px; }
  footer :global(.link:focus-visible) { outline-offset: -1px; }
</style>
