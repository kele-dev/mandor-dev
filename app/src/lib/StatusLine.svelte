<script lang="ts">
  import { authLabel, CLI_NAMES } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { compactTokens } from "./usage";

  // A Tim has at most one Codex subscription agent.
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

<footer class="mono">
  {#if store.team}
    <span>{t("Team", "Tim")}: {store.team.name}</span>
    <span class="muted">{t("main", "utama")}: {CLI_NAMES[store.team.main.cli]} ({authLabel(store.team.main.auth, store.providerName(store.team.main.provider))})</span>
  {:else}
    <span class="muted">{t("Team: not chosen", "Tim: belum dipilih")}</span>
  {/if}
  <span class={store.counts.running ? "warn" : "muted"}>{t("running", "berjalan")}: {store.counts.running}</span>
  <!-- Also at 0: a text that comes and goes can add a line and resize the terminal. -->
  <span class="muted">{t("queued", "antre")}: {store.counts.queued}</span>
  {#if store.counts.paused}<span class="warn">{t("queue paused", "antrean dijeda")}</span>{/if}
  {#if codexSubFree !== null}<span class="muted">{t("Codex subscription slot", "slot Codex langganan")}: {codexSubFree}/1</span>{/if}
  {#if store.usageToday !== null}
    <button class="usage muted" title={t("Open the Usage page", "Buka halaman Pemakaian")} onclick={() => (store.view = "usage")}>
      {t("tokens today", "token hari ini")}: {compactTokens(store.usageToday)}
    </button>
  {/if}
  <span
    class="muted right"
    title="Mandor {store.info?.version ?? ''} · {t('ToS table', 'tabel ToS')} {store.info?.policy_checked_on ?? '?'}"
    >Mandor {store.info?.version ?? ""} · {t("ToS table", "tabel ToS")} {store.info?.policy_checked_on ?? "?"}</span
  >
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
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
  }
  footer > * { flex: none; }
  .right { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; margin-left: auto; }
  .usage { background: transparent; border: none; padding: 0; }
  .usage:focus-visible { outline-offset: -1px; }
</style>
