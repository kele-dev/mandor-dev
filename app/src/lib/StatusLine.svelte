<script lang="ts">
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Icon from "./ui/Icon.svelte";
  import Dot from "./ui/Dot.svelte";
  import SaveManyDialog from "./SaveManyDialog.svelte";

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

  /** Changes in this folder that no commit holds. Tasks that /clear put away do not count. */
  const unsaved = $derived(store.entries.filter((e) => !e.cleared && store.unsaved[store.current ?? ""]?.includes(e.task_id)).length);
  /** The program that is tried has a word of its own. The count of the engine can come a moment after it. */
  const running = $derived(Math.max(0, store.counts.running - (store.trying && !store.trying.over ? 1 : 0)));
  let saving = $state(false);
</script>

<!-- One line that is always there, so that the sheet above keeps its height. It says only what is so now. -->
<footer>
  {#if store.waiting.length}
    <Button variant="bare" class="next" {@attach tip(t("Go to the next one (F8)", "Ke yang berikutnya (F8)"))} onclick={() => void store.nextWaiting()}>
      <Dot tone="warn" />{t(`${store.waiting.length} waiting for you`, `${store.waiting.length} menunggu kamu`)}<Icon name="chevronRight" size={12} />
    </Button>
  {/if}
  {#if store.trying && !store.trying.over}
    {const run = $derived(store.trying)}
    <Button variant="bare" class="next quiet" {@attach tip(t("Go to the change that is being tried", "Ke perubahan yang sedang dicoba"))} onclick={() => void store.selectTask(run.project, run.taskId)}><Dot tone="work" />{t("Trying a change", "Mencoba perubahan")}</Button>
  {/if}
  {#if running}<span {@attach tip(codexSubFree === 0 ? t("One of them uses your Codex subscription, which runs one task at a time", "Salah satunya memakai langganan Codex-mu, yang menjalankan satu tugas dalam satu waktu") : undefined)}><Dot tone="work" />{t(`${running} running`, `${running} berjalan`)}</span>{/if}
  {#if store.counts.queued}<span class="muted">{t(`${store.counts.queued} queued`, `${store.counts.queued} antre`)}</span>{/if}
  {#if store.counts.paused}<span class="warn"><Dot tone="warn" />{t("Queue paused", "Antrean dijeda")}</span>{/if}
  {#if unsaved}
    <Button variant="bare" class="save" {@attach tip(t("Applied in this folder, but in no commit yet", "Sudah diterapkan di folder ini, tapi belum masuk commit"))} onclick={() => (saving = true)}>
      {t(`${unsaved} not saved in Git`, `${unsaved} belum disimpan ke Git`)}
    </Button>
  {/if}
</footer>
{#if saving}<SaveManyDialog onclose={() => (saving = false)} />{/if}

<style>
  footer { display: flex; gap: 14px; align-items: center; height: 28px; padding: 0 6px 0 14px; font-size: var(--text-xs); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; }
  footer > :global(*) { flex: none; display: inline-flex; align-items: center; gap: 7px; }
  footer > :global(.save) { margin-left: auto; padding: 0 8px; background: transparent; color: var(--muted); font-weight: 400; }
  footer > :global(.save:hover) { color: var(--text); }
  footer > :global(.next) { gap: 7px; margin-left: -8px; padding: 0 8px; background: transparent; color: var(--warn); }
  footer > :global(.next.quiet) { color: inherit; }
</style>
