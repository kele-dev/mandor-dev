<script lang="ts">
  // The undo list of the open folder: tasks whose changes are applied, newest first.
  // Opened with /undo or by pressing Esc twice.
  import { onMount, tick } from "svelte";
  import { errorText, taskAgentLabel, type WriteOutcome } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let root: HTMLDivElement | undefined = $state();
  let items: [string, WriteOutcome][] = $state([]);
  let loading = $state(true);
  let error: string | null = $state(null);
  let busy: string | null = $state(null);

  async function load() {
    loading = true;
    try {
      items = await store.undoable();
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
  void load();

  onMount(() => root?.focus());

  const goalOf = (id: string) => store.entries.find((e) => e.task_id === id);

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
    // The pressed button is gone once the list has loaded again: keep focus inside the panel.
    await tick();
    if (document.activeElement === document.body) root?.focus();
  }
</script>


<div class="undo" bind:this={root} role="region" tabindex="-1" aria-labelledby="undo-title" aria-describedby="undo-about">
  <div class="head">
    <strong id="undo-title">{t("Undo", "Urungkan")}</strong>
    <span class="muted" id="undo-about">{t("applied changes of this folder, newest first", "perubahan yang sudah diterapkan di folder ini, terbaru di atas")}</span>
    <button class="small right" onclick={onClose}>{t("Close (Esc)", "Tutup (Esc)")}</button>
  </div>
  <div class="muted" role="status">
    {#if loading}
      {t("Loading…", "Memuat…")}
    {:else if !items.length}
      {t("No changes have been applied in this conversation yet.", "Belum ada perubahan yang diterapkan di percakapan ini.")}
    {/if}
  </div>
  {#if !loading && items.length}
    {#each items as [id, w] (id)}
      <div class="item">
        <code>{goalOf(id) ? taskAgentLabel(goalOf(id)!) : "?"}</code>
        <span class="goal">{goalOf(id)?.goal ?? id}</span>
        <span class="muted small">{t(counted(w.files.length, "file", "files"), `${w.files.length} file`)}</span>
        <button class="small" disabled={busy !== null} onclick={() => undo(id)}>
          {busy === id ? t("Undoing…", "Membatalkan…") : t("Undo", "Urungkan")}
        </button>
      </div>
    {/each}
    <div class="muted small">
      {t(
        "Undo is safest from the newest one. If the files changed again, Mandor changes nothing and tells you.",
        "Undo paling aman dimulai dari yang terbaru. Kalau file-nya sudah berubah lagi, Mandor tidak mengubah apa pun dan memberi tahu kamu.",
      )}
    </div>
  {/if}
  {#if error}<div class="bad" role="alert">{error}</div>{/if}
</div>

<style>
  .undo { border-top: 1px solid var(--line); padding: 8px 16px; background: var(--panel-2); max-height: 40vh; overflow: auto; }
  .head { display: flex; gap: 8px; align-items: center; margin-bottom: 6px; }
  .right { flex: none; margin-left: auto; }
  .item { display: flex; gap: 8px; align-items: center; padding: 3px 0; font-size: var(--text-sm); }
  .goal { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .undo:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .small { font-size: var(--text-xs); }
</style>
