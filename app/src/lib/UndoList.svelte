<script lang="ts">
  // The undo list of the open folder: tasks whose changes are applied, newest first.
  // Opened with /undo or by pressing Esc twice.
  import { onMount, tick, untrack } from "svelte";
  import { api, errorText, taskAgentLabel, type CulpritSearch, type WriteOutcome } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import { VerificationRun } from "./verification.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let root: HTMLElement | null = $state(null);
  let items: [string, WriteOutcome][] = $state([]);
  let loading = $state(true);
  let error: string | null = $state(null);
  let busy: string | null = $state(null);

  async function load() {
    loading = true;
    try {
      items = await store.undoable();
      const culprit = found?.culprit;
      if (culprit && !items.some(([id]) => id === culprit)) {
        // It may come from the CLI or another folder of the repository, not from this conversation.
        items = [...items, ...(await api.changesFor([culprit])).filter(([, w]) => w.state === "applied")];
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
  void load();

  onMount(() => root?.focus());

  const goalOf = (id: string) => store.entries.find((e) => e.task_id === id);

  const run = $derived(store.current ? store.verification[store.current] : undefined);
  const searching = $derived(run?.stage === "culprit");
  const stopping = $derived(searching && !!run?.cancelled);
  const found = $derived.by(() => {
    const s = run?.search;
    return s && typeof s === "object" ? s : null;
  });
  const canSearch = $derived(!!store.project?.accept && store.project?.write_mode !== "read_only");
  const culpritGoal = $derived(found?.culprit ? (goalOf(found.culprit)?.goal ?? found.culprit) : "");

  /** Brings the culprit row into view when the answer comes in. */
  const reveal = (id: string) => (el: HTMLElement) => {
    if (found?.culprit === id) el.scrollIntoView({ block: "nearest" });
  };

  /** The pressed button is gone or disabled once the list changes: keep focus inside the panel. */
  async function keepFocus() {
    await tick();
    const active = document.activeElement;
    if (active === document.body || active?.matches(":disabled")) root?.focus();
  }

  // Also when the list was closed and opened again during a search.
  $effect(() => {
    void searching;
    void keepFocus();
  });

  // The answer may name a task from the CLI or another folder: its row is not in the list yet.
  $effect(() => {
    const culprit = found?.culprit;
    if (!culprit) return;
    untrack(() => {
      if (!loading && !items.some(([id]) => id === culprit)) void load();
    });
  });

  async function undo(id: string) {
    busy = id;
    error = null;
    try {
      await store.act(id, "undo");
      await load();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
    await keepFocus();
  }

  function findCulprit() {
    const project = store.current;
    if (!project) return;
    store.verification[project] ??= new VerificationRun(project);
    void store.verification[project].findCulprit();
  }
</script>

<div class="undo">
  <Scroll bind:viewport={root} role="region" tabindex={-1} aria-labelledby="undo-title" aria-describedby="undo-about">
    <div class="pad">
      <div class="head">
        <strong id="undo-title">{t("Undo", "Urungkan")}</strong>
        <span class="muted" id="undo-about">{t("applied changes of this folder, newest first", "perubahan yang sudah diterapkan di folder ini, terbaru di atas")}</span>
        <Button small class="right" onclick={onClose}>{t("Close (Esc)", "Tutup (Esc)")}</Button>
      </div>
      {#if canSearch && items.length}
        <div class="find">
          <Button small aria-describedby="find-about" disabled={!!run?.busy || busy !== null} onclick={findCulprit}>
            {#if searching}<Spinner />{/if}{t("Find what broke the check", "Cari yang merusak cek")}
          </Button>
          {#if searching}
            <Button small onclick={() => run?.cancel()}>{t("Cancel the search", "Batalkan pencarian")}</Button>
          {:else}
            <span class="muted small" id="find-about">{t("Runs the folder's check in a private copy, without the newest changes.", "Menjalankan cek folder di salinan terpisah, tanpa perubahan terbaru.")}</span>
          {/if}
        </div>
      {/if}
      <div class={found ? "" : "muted"} role="status">
        {#if loading}
          <Spinner />{t("Loading…", "Memuat…")}
        {:else if !items.length}
          {t("No changes have been applied in this conversation yet.", "Belum ada perubahan yang diterapkan di percakapan ini.")}
        {/if}
        {#if !loading && searching}
          <Spinner />{stopping ? t("Stopping the check…", "Menghentikan cek…") : t("Searching. The check may run up to 5 times.", "Mencari. Cek bisa berjalan sampai 5 kali.")}
        {/if}
        {#if !loading && found}
          {#if found.check.passed}
            <span class="ok">{t("The check passes in this folder now.", "Cek di folder ini sekarang lulus.")}</span>
          {:else if found.culprit}
            {t("The check started to fail with this change:", "Cek mulai gagal sejak perubahan ini:")}
            <span class="culprit" {@attach tip(culpritGoal)}>{culpritGoal}</span>
          {:else if found.tried.length}
            {t(`The check also fails without the newest ${counted(found.tried.length, "change", "changes")}, so the cause is older or lies elsewhere.`, `Tanpa ${found.tried.length} perubahan terbaru pun cek tetap gagal, jadi penyebabnya lebih lama atau di tempat lain.`)}
          {:else}
            {t("The check fails, but no change could be taken out to find the cause.", "Cek gagal, tetapi tidak ada perubahan yang bisa dikeluarkan untuk mencari penyebabnya.")}
          {/if}
        {/if}
      </div>
      {#if !loading && found}
        {#if found.stuck.length}
          <div class="muted small">{t(`${counted(found.stuck.length, "change", "changes")} could not be tested, because the same lines changed later.`, `${found.stuck.length} perubahan tidak bisa diuji, karena baris yang sama sudah berubah lagi.`)}</div>
        {/if}
        {#each found.warnings as warning}<div class="warn small">{warning}</div>{/each}
        {#if found.check.output_tail}
          <Fold class="output" title={t("Output of the check", "Keluaran cek")}>
            <Scroll class="tail" axis="both" label={t("Output of the check", "Keluaran cek")}><pre>{found.check.output_tail}</pre></Scroll>
          </Fold>
        {/if}
      {/if}
      {#if run && typeof run.search === "string"}<div class="bad" role="alert" {@attach (el) => el.scrollIntoView({ block: "nearest" })}>{run.search}</div>{/if}
      {#if error}<div class="bad" role="alert" {@attach (el) => el.scrollIntoView({ block: "nearest" })}>{error}</div>{/if}
      {#if !loading && items.length}
        {#each items as [id, w] (id)}
          <div class="item" {@attach reveal(id)}>
            <code>{goalOf(id) ? taskAgentLabel(goalOf(id)!) : "?"}</code>
            <span class="goal" {@attach tip(goalOf(id)?.goal ?? id)}>{goalOf(id)?.goal ?? id}</span>
            {#if found?.culprit === id}<span class="tag bad">{t("check fails since this", "cek gagal sejak ini")}</span>{/if}
            <span class="muted small">{t(counted(w.files.length, "file", "files"), `${w.files.length} file`)}</span>
            <Button small disabled={busy !== null} onclick={() => undo(id)}>
              {#if busy === id}<Spinner />{/if}{busy === id ? t("Undoing…", "Membatalkan…") : t("Undo", "Urungkan")}
            </Button>
          </div>
        {/each}
        <div class="muted small">
          {t(
            "Undo is safest from the newest one. If the files changed again, Mandor changes nothing and tells you.",
            "Undo paling aman dimulai dari yang terbaru. Kalau file-nya sudah berubah lagi, Mandor tidak mengubah apa pun dan memberi tahu kamu.",
          )}
        </div>
      {/if}
    </div>
  </Scroll>
</div>

<style>
  .undo { display: flex; flex-direction: column; max-height: 40vh; border-top: 1px solid var(--line); background: var(--panel); }
  .pad { padding: 8px 16px; }
  .head { display: flex; gap: 8px; align-items: center; margin-bottom: 6px; }
  .head :global(:where(.right)) { flex: none; margin-left: auto; }
  .item { display: flex; gap: 8px; align-items: center; padding: 3px 0; font-size: var(--text-sm); }
  .goal { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .small:not(button) { font-size: var(--text-xs); }
  .undo :global(.output) { font-size: var(--text-xs); }
  .find { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: center; margin-bottom: 6px; }
  .culprit { display: inline-block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; vertical-align: bottom; }
  .undo :global(.tail) { max-height: 10rem; margin: 4px 0; }
  .undo pre { margin: 0; font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
