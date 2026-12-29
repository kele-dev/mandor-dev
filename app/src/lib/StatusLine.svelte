<script lang="ts">
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Icon from "./ui/Icon.svelte";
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

<!-- One line that is always there, so that the sheet above keeps its height. It says only what is so now. -->
<footer>
  {#if store.waiting.length}
    <Button variant="bare" class="next" {@attach tip(t("Go to the next one (F8)", "Ke yang berikutnya (F8)"))} onclick={() => void store.nextWaiting()}>
      <Dot tone="warn" />{t(`${store.waiting.length} waiting for you`, `${store.waiting.length} menunggu kamu`)}<Icon name="chevronRight" size={12} />
    </Button>
  {/if}
  {#if store.counts.running}<span><Dot tone="work" />{t(`${store.counts.running} running`, `${store.counts.running} berjalan`)}</span>{/if}
  {#if store.counts.queued}<span class="muted">{t(`${store.counts.queued} queued`, `${store.counts.queued} antre`)}</span>{/if}
  {#if store.counts.paused}<span class="warn"><Dot tone="warn" />{t("Queue paused", "Antrean dijeda")}</span>{/if}
  {#if codexSubFree === 0}<span class="muted extra">{t("Codex subscription in use", "Langganan Codex sedang dipakai")}</span>{/if}
  <span class="spacer"></span>
  {#if store.usageToday !== null}
    <Button variant="bare" class="usage" {@attach tip(t("Open the Usage page", "Buka halaman Pemakaian"))} onclick={() => (store.view = "usage")}>
      {t(`${compactTokens(store.usageToday)} tokens today`, `${compactTokens(store.usageToday)} token hari ini`)}
    </Button>
  {/if}
</footer>

<style>
  footer { display: flex; gap: 14px; align-items: center; height: 28px; padding: 0 6px 0 14px; font-size: var(--text-xs); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; }
  footer > :global(*) { flex: none; display: inline-flex; align-items: center; gap: 7px; }
  .spacer { flex: 1; }
  @container main (max-width: 600px) { .extra { display: none; } }
  footer > :global(.next) { gap: 7px; margin-left: -8px; padding: 0 8px; background: transparent; color: var(--warn); }
  footer :global(.usage) { background: transparent; color: var(--muted); padding: 0 8px; }
</style>
