<script lang="ts">
  // The Diff tab of the right panel: the changes of the picked task (or the newest task of
  // this folder that changed files), with Apply, Discard and Undo.
  import { api, errorText, taskAgentLabel } from "./api";
  import ChangeActions from "./ChangeActions.svelte";
  import DiffViewer from "./diff/DiffViewer.svelte";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { diffStat } from "./tasks";

  const STYLE_KEY = "mandor.diff.style";
  let diffStyle: "unified" | "split" = $state(localStorage.getItem(STYLE_KEY) === "split" ? "split" : "unified");
  let wrap = $state(localStorage.getItem("mandor.diff.wrap") === "1");

  const taskId = $derived.by(() => {
    const f = store.focusTask;
    if (f && store.writeOf(f)?.files.length) return f;
    return [...store.entries].reverse().find((e) => store.writeOf(e.task_id)?.files.length)?.task_id ?? null;
  });
  const write = $derived(taskId ? store.writeOf(taskId) : null);
  const entry = $derived(taskId ? store.entries.find((e) => e.task_id === taskId) : undefined);
  const stat = $derived(write ? diffStat(write.files) : null);

  let patch: string | null = $state(null);
  let patchCut = $state(false);
  let error: string | null = $state(null);
  let loadedFor: string | null = null;

  $effect(() => {
    const id = taskId;
    if (id === loadedFor) return;
    loadedFor = id;
    patch = null;
    patchCut = false;
    error = null;
    if (!id) return;
    api
      .taskChanges(id)
      .then((v) => {
        if (loadedFor !== id) return;
        patch = v?.patch ?? "";
        patchCut = v?.patch_cut ?? false;
      })
      .catch((e) => {
        if (loadedFor === id) error = errorText(e);
      });
  });

  function setStyle(s: "unified" | "split") {
    diffStyle = s;
    localStorage.setItem(STYLE_KEY, s);
  }
  function toggleWrap() {
    wrap = !wrap;
    localStorage.setItem("mandor.diff.wrap", wrap ? "1" : "0");
  }
</script>

{#if !taskId || !write}
  <div class="empty muted">
    {t(
      "No changes to show yet. A diff appears here after the Coder or the Tester changes files; press",
      "Belum ada perubahan untuk ditampilkan. Diff muncul di sini setelah Penulis kode atau Penguji mengubah file; tekan",
    )}
    <strong>{t("Open diff", "Buka diff")}</strong>
    {t('on the "changed files" card in the conversation.', 'pada kartu "file berubah" di percakapan.')}
  </div>
{:else}
  <div class="head">
    <div class="title">
      <button class="link" title={t("Jump to this task in the conversation", "Lompat ke tugas ini di percakapan")} onclick={() => (store.scrollTo = taskId)}>
        {#if entry}<code>{taskAgentLabel(entry)}</code> {entry.goal}{:else}{t("Task", "Tugas")} {taskId}{/if}
      </button>
      {#if stat}
        <span class="mono muted stat">{t(counted(stat.files, "file", "files"), `${stat.files} file`)} · <span class="ok">+{stat.additions}</span> <span class="bad">−{stat.deletions}</span></span>
      {/if}
    </div>
    <div class="tools">
      <div class="seg" role="group" aria-label={t("Diff view", "Tampilan diff")}>
        <button class={["small", { on: diffStyle === "unified" }]} aria-pressed={diffStyle === "unified"} onclick={() => setStyle("unified")}>{t("Unified", "Satu kolom")}</button>
        <button class={["small", { on: diffStyle === "split" }]} aria-pressed={diffStyle === "split"} onclick={() => setStyle("split")}>{t("Split", "Dua kolom")}</button>
      </div>
      <button class={["small", { on: wrap }]} aria-pressed={wrap} onclick={toggleWrap} title={t("Wrap long lines", "Bungkus baris panjang")}>{t("Wrap", "Bungkus")}</button>
      <span class="spacer"></span>
      <ChangeActions {taskId} {write} />
    </div>
  </div>
  <!-- The diff is drawn in a shadow root that the check cannot see; the body must stay reachable by keyboard. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="body" tabindex="0" role="region" aria-label={t("Diff", "Diff")}>
    {#if error}
      <div class="bad" role="alert">{error}</div>
    {:else if patch === null}
      <div class="muted">{t("Loading the diff…", "Memuat diff…")}</div>
    {:else if !patch.trim()}
      <div class="muted">{t("The diff is empty (for example only binary files changed).", "Diff kosong (misalnya hanya file biner yang berubah).")}</div>
    {:else}
      <DiffViewer {patch} {diffStyle} {wrap} focusFile={store.focusFile} onFocused={() => (store.focusFile = null)} />
      {#if patchCut}
        <div class="muted small">{t("The diff is cut at 512 KB. See all of it with", "Diff dipotong di 512 KB. Lihat semuanya dengan")} <code>mandor diff {taskId}</code>.</div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .empty { padding: 16px; font-size: var(--text-sm); }
  .head { padding: 10px 12px 8px; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 8px; }
  .title { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .link {
    background: transparent;
    border: none;
    padding: 0;
    text-align: left;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .link:hover:not(:disabled) { color: var(--accent); }
  .stat { font-size: var(--text-xs); }
  .tools { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .seg { display: inline-flex; }
  .seg button { border-radius: 0; }
  .seg button:first-child { border-radius: var(--radius-sm) 0 0 var(--radius-sm); }
  .seg button:last-child { border-radius: 0 var(--radius-sm) var(--radius-sm) 0; margin-left: -1px; }
  button.on { border-color: var(--accent); color: var(--accent); position: relative; }
  .body { padding: 12px; overflow: auto; flex: 1; min-height: 0; }
  .small { font-size: var(--text-xs); }
</style>
