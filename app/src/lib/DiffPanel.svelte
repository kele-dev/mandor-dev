<script lang="ts">
  // The Diff tab of the right panel: the changes of the picked task (or the newest task of
  // this folder that changed files), with Apply, Discard and Undo.
  import { api, errorText, taskAgentLabel } from "./api";
  import ChangeActions from "./ChangeActions.svelte";
  import DiffViewer from "./diff/DiffViewer.svelte";
  import { counted, t } from "./i18n";
  import Pictures from "./Pictures.svelte";
  import Proof from "./Proof.svelte";
  import { store } from "./store.svelte";
  import { diffStat } from "./tasks";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Spinner from "./ui/Spinner.svelte";
  import Segments from "./ui/Segments.svelte";
  import Toggle from "./ui/Toggle.svelte";
  import Scroll from "./ui/Scroll.svelte";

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
      <Button variant="link" {@attach tip(t("Jump to this task in the conversation", "Lompat ke tugas ini di percakapan"))} onclick={() => (store.scrollTo = taskId)}>
        {#if entry}<span class="mention">{taskAgentLabel(entry)}</span> {entry.goal}{:else}{t("Task", "Tugas")} {taskId}{/if}
      </Button>
      {#if stat}
        <span class="mono muted stat">{t(counted(stat.files, "file", "files"), `${stat.files} file`)} · <span class="ok">+{stat.additions}</span> <span class="bad">−{stat.deletions}</span></span>
      {/if}
    </div>
    <div class="tools">
      <Segments
        kind="choice"
        small
        label={t("Diff view", "Tampilan diff")}
        items={[
          { id: "unified", label: t("Unified", "Satu kolom") },
          { id: "split", label: t("Split", "Dua kolom") },
        ]}
        value={diffStyle}
        onchange={setStyle}
      />
      <Toggle class="small toggle" pressed={wrap} onchange={toggleWrap} {@attach tip(t("Wrap long lines", "Bungkus baris panjang"))}>{t("Wrap", "Bungkus")}</Toggle>
      <span class="spacer"></span>
      <ChangeActions {taskId} {write} />
    </div>
  </div>
  <!-- The diff is drawn in a shadow root: the body must stay reachable by keyboard. -->
  <Scroll fill tabindex={0} role="region" aria-label={t("Diff", "Diff")}>
    <div class="body">
      {#if store.current && store.project?.picture && (write.state === "pending" || write.state === "applied")}
        <Pictures {taskId} project={store.current} />
      {/if}
      {#if store.current && store.project?.accept && store.project.write_mode !== "read_only" && (write.state === "pending" || write.state === "applied")}
        <Proof {taskId} project={store.current} />
      {/if}
      {#if error}
        <div class="bad" role="alert">{error}</div>
      {:else if patch === null}
        <div class="muted"><Spinner />{t("Loading the diff…", "Memuat diff…")}</div>
      {:else if !patch.trim()}
        <div class="muted">{t("The diff is empty (for example only binary files changed).", "Diff kosong (misalnya hanya file biner yang berubah).")}</div>
      {:else}
        <DiffViewer {patch} {diffStyle} {wrap} focusFile={store.focusFile} onFocused={() => (store.focusFile = null)} />
        {#if patchCut}
          <div class="muted small">{t("The diff is cut at 512 KB. See all of it with", "Diff dipotong di 512 KB. Lihat semuanya dengan")} <code>mandor diff {taskId}</code>.</div>
        {/if}
      {/if}
    </div>
  </Scroll>
{/if}

<style>
  .empty { padding: 16px; font-size: var(--text-sm); }
  .head { padding: 10px 12px 8px; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 8px; }
  .title { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .title :global(:where(.link)) {
    text-align: left;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stat { font-size: var(--text-xs); }
  .tools { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .body { padding: 12px; }
  .small:not(button) { font-size: var(--text-xs); }
</style>
