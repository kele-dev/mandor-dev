<script lang="ts">
  // How the open folder is worked on: its team, what may cost money and how files are written. It
  // stands in the bar at the top, and on a row of its own when the window is narrow (App.svelte).
  import { errorText, WRITE_MODES, type SpendingMode, type WriteMode } from "./api";
  import { mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Select from "./ui/Select.svelte";
  import { tip } from "./ui/tip";

  const writeMode = $derived<WriteMode>(store.project?.write_mode ?? "auto");
  const spending = $derived<SpendingMode>(store.project?.spending ?? "automatic");
  const agents = $derived(store.team ? store.mentionsOf(store.team.id).map((m) => `@${mentionLabel(m)}`).join(" ") : "");
  const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

  async function save(change: () => Promise<unknown>) {
    try {
      await change();
    } catch (e) {
      store.error = errorText(e);
    }
  }
</script>

<div class="teambar">
  <div class="pick clear">
    <span>{t("Team", "Tim")}</span>
    <Select
      small
      quiet
      label={t("Team", "Tim")}
      tip={store.team ? `${store.team.name}: ${agents}` : undefined}
      value={store.project?.team_id ?? ""}
      options={[
        { value: "", label: t("Not chosen", "Belum dipilih") },
        ...store.teams.teams.map((team) => ({ value: team.id, label: team.name })),
      ]}
      onchange={(id) => save(() => store.setTeam(id || null))}
    />
  </div>
  {#if !store.team}
    <Button small onclick={() => { store.view = "teams"; store.editTeam = "new:claude-codex"; }}>{t("Set up a team", "Susun Tim")}</Button>
  {/if}
  <div class="pick" {@attach tip(t("Spending Guard. Applies to new helper tasks in this folder, including MCP and retries. Known costs come from subscriptions, Claude Code or catalog prices.", "Penjaga Biaya. Berlaku untuk tugas pembantu baru di folder ini, termasuk MCP dan percobaan ulang. Biaya diketahui dari langganan, Claude Code, atau harga katalog."))}>
    <span>{t("Spending Guard", "Penjaga Biaya")}</span>
    <Select
      small
      quiet
      label={t("Spending Guard", "Penjaga Biaya")}
      value={spending}
      disabled={store.savingSpending}
      options={[
        { value: "automatic", label: t("Automatic", "Otomatis") },
        { value: "subscription_only", label: t("Subscription only", "Hanya langganan") },
        { value: "known_cost_only", label: t("Known cost only", "Hanya biaya yang diketahui") },
        { value: "ask_before_paid", label: t("Ask before paid work", "Tanya sebelum memakai API berbayar") },
      ]}
      onchange={(choice) => save(() => store.setSpending(choice))}
    />
  </div>
  <div class="pick clear">
    <span>{t("Writing", "Penulisan")}</span>
    <Select
      small
      quiet
      label={t("Writing", "Penulisan")}
      tip={`${WRITE_MODES.find((m) => m.id === writeMode)?.help ?? ""} (Shift+Tab)`}
      value={writeMode}
      options={WRITE_MODES.map((m) => ({ value: m.id, label: capital(m.label) }))}
      onchange={(mode) => save(() => store.setWrite(mode, store.project?.accept ?? null))}
    />
  </div>
  {#if store.team}
    <Button small class="verify" aria-expanded={store.verifyFor !== null && store.centerTab === "chat"} onclick={() => store.openVerification()}>{t("Verify", "Verifikasi")}</Button>
  {/if}
</div>

<style>
  .teambar { display: flex; flex-wrap: wrap; gap: 4px 10px; align-items: center; font-size: var(--text-xs); }
  .pick { display: flex; align-items: center; color: var(--muted); }
  .teambar :global(button) { white-space: nowrap; }
  /* The modes are sentences, and what the folder may write must be read in full. */
  .pick :global(.ui-select) { max-width: 17rem; }
  .teambar :global(:where(.verify)) { margin-left: auto; }
  /* The words that the values explain go first; `main` is the container (App.svelte). */
  @container main (max-width: 1080px) { .clear > span { display: none; } }
  @container main (min-width: 821px) and (max-width: 900px) { .pick > span { display: none; } }
  @container main (max-width: 520px) { .pick > span { display: none; } }
</style>
