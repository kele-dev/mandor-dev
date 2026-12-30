<script lang="ts">
  // What tasks of the open folder may cost and how they write files. They stand in the message box, or in
  // the bar at the top while the Terminal tab is open. Icons name them, the words are short, and the
  // tooltips and the open lists say more. The cost is here only when it was changed; FolderSettings.svelte always has both.
  import { errorText, WRITE_MODES, type SpendingMode, type WriteMode } from "./api";
  import { t } from "./i18n";
  import { spendingModes } from "./spending";
  import { store } from "./store.svelte";
  import Icon from "./ui/Icon.svelte";
  import Select from "./ui/Select.svelte";
  import { tip } from "./ui/tip";

  const writeMode = $derived<WriteMode>(store.project?.write_mode ?? "auto");
  const spending = $derived<SpendingMode>(store.project?.spending ?? "automatic");
  const mode = $derived(WRITE_MODES.find((m) => m.id === writeMode));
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
  <div class="pick" {@attach tip(`${capital(mode?.short ?? mode?.label ?? "")}: ${mode?.help ?? ""} (Ctrl+Shift+M)`)}>
    <Icon name="edit" size={13} />
    <Select
      small
      quiet
      label={t("Writing", "Penulisan")}
      value={writeMode}
      options={WRITE_MODES.map((m) => ({ value: m.id, label: capital(m.label), short: m.short && capital(m.short) }))}
      onchange={(mode) => save(() => store.setWrite(mode, store.project?.accept ?? null))}
    />
  </div>
  {#if spending !== "automatic"}
  <div class="pick" {@attach tip(`${spendingModes().find((m) => m.value === spending)?.label ?? ""}. ` + t("Applies to new tasks in this folder, also those from the main agent and retries.", "Berlaku untuk tugas baru di folder ini, termasuk yang dari agen utama dan percobaan ulang."))}>
    <Icon name="cost" size={13} />
    <Select
      small
      quiet
      label={t("Spending Guard", "Penjaga Biaya")}
      value={spending}
      disabled={store.savingSpending}
      options={spendingModes()}
      onchange={(choice) => save(() => store.setSpending(choice))}
    />
  </div>
  {/if}
</div>

<style>
  .choices { display: flex; gap: 2px 10px; align-items: center; min-width: 0; color: var(--muted); }
  .pick { display: flex; align-items: center; min-width: 0; }
  /* What the folder may write must be read in full. */
  .pick :global(.ui-select) { max-width: 17rem; padding-left: 5px; }
  /* The words say it alone where the room is short. */
  @container (max-width: 480px) {
    .pick > :global(.icon) { display: none; }
    .choices { gap: 2px; }
  }
  @container (max-width: 560px) { .choices:has(.pick + .pick) > .pick > :global(.icon) { display: none; } }
</style>
