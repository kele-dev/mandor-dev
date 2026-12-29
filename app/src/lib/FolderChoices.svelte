<script lang="ts">
  // What tasks of the open folder may cost and how they write files. They stand in the message box, or in
  // the bar at the top while the Terminal tab is open. Icons name them, and their tooltips say more.
  import { errorText, WRITE_MODES, type SpendingMode, type WriteMode } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Icon from "./ui/Icon.svelte";
  import Select from "./ui/Select.svelte";
  import { tip } from "./ui/tip";

  const writeMode = $derived<WriteMode>(store.project?.write_mode ?? "auto");
  const spending = $derived<SpendingMode>(store.project?.spending ?? "automatic");
  const writeHelp = $derived(WRITE_MODES.find((m) => m.id === writeMode)?.help ?? "");
  const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

  async function save(change: () => Promise<unknown>) {
    try {
      await change();
    } catch (e) {
      store.error = errorText(e);
    }
  }
</script>

<div class="choices">
  <div class="pick" {@attach tip(`${t("How files are written", "Cara menulis file")}: ${writeHelp} (Shift+Tab)`)}>
    <Icon name="edit" size={13} />
    <Select
      small
      quiet
      label={t("Writing", "Penulisan")}
      value={writeMode}
      options={WRITE_MODES.map((m) => ({ value: m.id, label: capital(m.label) }))}
      onchange={(mode) => save(() => store.setWrite(mode, store.project?.accept ?? null))}
    />
  </div>
  <div class="pick" {@attach tip(t("Spending Guard. Applies to new helper tasks in this folder, including MCP and retries. Known costs come from subscriptions, Claude Code or catalog prices.", "Penjaga Biaya. Berlaku untuk tugas pembantu baru di folder ini, termasuk MCP dan percobaan ulang. Biaya diketahui dari langganan, Claude Code, atau harga katalog."))}>
    <Icon name="cost" size={13} />
    <Select
      small
      quiet
      label={t("Spending Guard", "Penjaga Biaya")}
      value={spending}
      disabled={store.savingSpending}
      options={[
        { value: "automatic", label: t("Automatic cost", "Biaya otomatis") },
        { value: "subscription_only", label: t("Subscription only", "Hanya langganan") },
        { value: "known_cost_only", label: t("Known cost only", "Hanya biaya yang diketahui") },
        { value: "ask_before_paid", label: t("Ask before paid work", "Tanya sebelum memakai API berbayar") },
      ]}
      onchange={(choice) => save(() => store.setSpending(choice))}
    />
  </div>
</div>

<style>
  .choices { display: flex; flex-wrap: wrap; gap: 2px 10px; align-items: center; min-width: 0; color: var(--muted); }
  .pick { display: flex; align-items: center; min-width: 0; }
  /* What the folder may write must be read in full. */
  .pick :global(.ui-select) { max-width: 17rem; padding-left: 5px; }
  /* The words say it alone where the room is short. */
  @container (max-width: 480px) { .pick > :global(.icon) { display: none; } }
</style>
