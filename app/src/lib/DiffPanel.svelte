<script lang="ts">
  // The Diff tab of the right panel: the changes of the picked task (or the newest task of
  // this folder that changed files), with Apply, Discard and Undo.
  import { on } from "svelte/events";
  import { api, errorText, taskAgentLabel } from "./api";
  import ChangeActions from "./ChangeActions.svelte";
  import ChangeNotes from "./ChangeNotes.svelte";
  import PickAll from "./PickAll.svelte";
  import DiffViewer from "./diff/DiffViewer.svelte";
  import { written, type DiffComment } from "./comments";
  import FileMenu from "./FileMenu.svelte";
  import LineComment from "./diff/LineComment.svelte";
  import { counted, mentionLabel, t } from "./i18n";
  import Pictures from "./Pictures.svelte";
  import Proof from "./Proof.svelte";
  import { store } from "./store.svelte";
  import { diffStat } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import { tip } from "./ui/tip";
  import Spinner from "./ui/Spinner.svelte";
  import Menu from "./ui/Menu.svelte";
  import { VerificationRun } from "./verification.svelte";
  import Scroll from "./ui/Scroll.svelte";

  const STYLE_KEY = "mandor.diff.style";
  let diffStyle: "unified" | "split" = $state(localStorage.getItem(STYLE_KEY) === "split" ? "split" : "unified");
  let wrap = $state(localStorage.getItem("mandor.diff.wrap") === "1");

  const taskId = $derived(store.diffTask);
  const write = $derived(taskId ? store.writeOf(taskId) : null);
  const entry = $derived(taskId ? store.entries.find((e) => e.task_id === taskId) : undefined);
  const stat = $derived(write ? diffStat(write.files) : null);

  let patch: string | null = $state(null);
  let patchCut = $state(false);
  let scroller = $state<HTMLElement | null>(null);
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

  const canProve = $derived(
    !!store.project?.accept && store.project.write_mode !== "read_only" && !!write && (write.state === "pending" || write.state === "applied"),
  );
  const canComment = $derived(store.commentable(entry) && !patchCut);
  const picked = $derived(taskId ? store.picking[taskId] : undefined);
  const fileList = $derived(picked && (patchCut || error || patch === "") ? new Set(picked) : null);
  const comments = $derived((taskId && store.comments[taskId]) || []);
  const ready = $derived(written(comments));
  const comment = (at: Omit<DiffComment, "id" | "text">) => {
    if (taskId) store.addComment(taskId, at);
  };
  const sending = $derived(!!taskId && !!store.asking[taskId]);
  let sendError: string | null = $state(null);
  const fixer = $derived(taskId ? store.reworkedBy(taskId) : null);
  async function sendComments() {
    if (!entry || patch === null || sending || !canComment || !ready.length) return;
    sendError = null;
    try {
      await store.sendComments(entry, patch);
    } catch (e) {
      sendError = errorText(e);
    }
  }
  /** Ctrl+Enter sends all comments, also from inside one. */
  const onSendKey = (el: HTMLElement) =>
    on(el, "keydown", (e) => {
      if (e.key !== "Enter" || !e.ctrlKey || e.isComposing || !ready.length) return;
      e.preventDefault();
      e.stopPropagation();
      void sendComments();
    });

  const options = $derived([
    ...(canComment ? [{ id: "comment", label: t("Comment on all changes", "Komentari semua perubahan") }] : []),
    { id: "split", label: t("Two columns", "Dua kolom"), checked: diffStyle === "split" },
    { id: "wrap", label: t("Wrap long lines", "Bungkus baris panjang"), checked: wrap },
    ...(canProve
      ? [{
          id: "prove",
          label: t("Find changes the check does not need", "Cari perubahan yang tidak dibutuhkan cek"),
          help: t("Runs the folder's check in a separate copy, without each file in turn (at most 12).", "Menjalankan cek folder di salinan terpisah, bergantian tanpa tiap file (paling banyak 12)."),
          disabled: !!(store.current && store.verification[store.current]?.busy),
        }]
      : []),
  ]);
  function choose(id: string) {
    if (id === "comment") comment({ file: null, side: "additions", from: 0, to: 0 });
    else if (id === "split") setStyle(diffStyle === "split" ? "unified" : "split");
    else if (id === "wrap") toggleWrap();
    else if (id === "prove" && taskId && store.current) {
      store.verification[store.current] ??= new VerificationRun(store.current);
      void store.verification[store.current]!.prove(taskId);
    }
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
      <Button variant="bare" class="goal" {@attach tip(t("Jump to this task in the conversation", "Lompat ke tugas ini di percakapan"))} onclick={() => (store.scrollTo = taskId)}>
        {entry ? store.titleOf(entry).title : `${t("Task", "Tugas")} ${taskId}`}
      </Button>
      <span class="muted about">
        {#if fixer}{t(`being changed by ${taskAgentLabel(fixer)}`, `sedang diperbaiki ${taskAgentLabel(fixer)}`)}{" · "}{:else if entry}{taskAgentLabel(entry)}{" · "}{/if}{#if stat}{t(counted(stat.files, "file", "files"), `${stat.files} file`)}{#if stat.files > 1}{" "}<span class="ok">+{stat.additions}</span> <span class="bad">−{stat.deletions}</span>{/if}{/if}
      </span>
      {#if write.state === "applied" && write.left_out?.length}
        <span class="muted about left">{t(`Not applied: ${write.left_out.map((f) => f.path).join(", ")}`, `Tidak diterapkan: ${write.left_out.map((f) => f.path).join(", ")}`)}</span>
      {/if}
    </div>
    <ChangeNotes {write} asked={["asks", "answered"].includes(store.stateOf(taskId) ?? "")} partly={!!store.picking[taskId] || !!write.left_out?.length} />
    {#if patchCut}
      <div class="warn small">{t("The diff is cut at 512 KB. See all of it with", "Diff dipotong di 512 KB. Lihat semuanya dengan")} <code>mandor diff {taskId}</code>.</div>
    {/if}
    <div class="tools" data-changes={taskId}>
      {#if write.state === "applied" || write.state === "discarded"}<span class="spacer"></span>{/if}
      <ChangeActions {taskId} {write} />
      {#if write.state !== "applied" && write.state !== "discarded"}<span class="spacer"></span>{/if}
      <Menu icon="more" label={t("View and checks", "Tampilan dan cek")} items={options} onpick={choose} />
    </div>
  </div>
  {#if ready.length && entry}
    <div class="send">
      <span>{t(counted(ready.length, "comment", "comments"), `${ready.length} komentar`)}</span>
      {#if sendError}<span class="bad" role="alert">{sendError}</span>{/if}
      <span class="spacer"></span>
      <Button variant="primary" small disabled={sending || !canComment} {@attach tip(write.state === "pending" ? t("It goes on with these changes, and the new ones take their place (Ctrl+Enter)", "Ia melanjutkan perubahan ini, dan hasil barunya menggantikannya (Ctrl+Enter)") : t("It goes on in the same files (Ctrl+Enter)", "Ia melanjutkan di file yang sama (Ctrl+Enter)"))} onclick={sendComments}>
        {#if sending}<Spinner />{/if}{t("Send to", "Kirim ke")} @{mentionLabel(entry.agent)}
      </Button>
    </div>
  {/if}
  {#if picked}<div class="all"><PickAll {taskId} files={write.files} /></div>{/if}
  <!-- The diff is drawn in a shadow root: the body must stay reachable by keyboard. -->
  <Scroll fill bind:viewport={scroller} tabindex={0} role="region" aria-label={t("Diff", "Diff")} {@attach onSendKey}>
    <FileMenu>
    {#snippet children(props)}
    <div {...props} class="body">
      {#if fileList}
        <div class="paths" {@attach (el) => { el.scrollIntoView({ block: "start" }); }}>
          {#each write.files as file (file.path)}
            <Checkbox checked={fileList.has(file.path)} onchange={(on) => store.pickFile(taskId!, file.path, on)}>
              {file.path}{#if !file.in_scope}<span class="bad">{" · "}{t("outside the chosen part", "di luar bagian yang boleh diubah")}</span>{/if}
            </Checkbox>
          {/each}
        </div>
      {/if}
      {#if store.current && store.project?.picture && (write.state === "pending" || write.state === "applied")}
        <Pictures {taskId} project={store.current} />
      {/if}
      {#if canProve && store.current}
        <Proof {taskId} project={store.current} />
      {/if}
      {#if error}
        <div class="bad" role="alert">{error}</div>
      {:else if patch === null}
        <div class="muted"><Spinner />{t("Loading the diff…", "Memuat diff…")}</div>
      {:else if !patch.trim()}
        <div class="muted">{t("The diff is empty (for example only binary files changed).", "Diff kosong (misalnya hanya file biner yang berubah).")}</div>
      {:else}
        {#key taskId}
          {#each comments.filter((c) => !c.file) as c (c.id)}<LineComment {taskId} id={c.id} />{/each}
          <DiffViewer {patch} {diffStyle} {wrap} focusFile={store.focusFile} onFocused={() => (store.focusFile = null)} {taskId} {comments} onComment={canComment ? comment : undefined} picked={patchCut ? undefined : picked} onpick={(path, on) => store.pickFile(taskId!, path, on)} {scroller} />
        {/key}
      {/if}
    </div>
    {/snippet}
    </FileMenu>
  </Scroll>
{/if}

<style>
  .empty { padding: 48px 32px; font-size: var(--text-sm); text-align: center; text-wrap: balance; }
  .head { padding: 10px 8px 8px 14px; display: flex; flex-direction: column; gap: 8px; }
  .title { min-width: 0; }
  .title :global(:where(.goal)) { display: block; max-width: 100%; margin-left: -6px; padding: 0 6px; background: transparent; text-align: left; font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .about { font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .left { display: block; }
  .tools { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .send { display: flex; align-items: center; gap: 10px; margin: 0 8px 8px; padding: 6px 6px 6px 14px; background: var(--panel); border-radius: var(--radius); font-size: var(--text-sm); animation: list-in 150ms ease-out; }
  .all { padding: 0 14px 6px; font-size: var(--text-sm); }
  .body { padding: 4px 8px 12px; }
  .paths { display: grid; gap: 6px; margin: 0 6px 12px; font-size: var(--text-sm); overflow-wrap: anywhere; }
  .warn { overflow-wrap: anywhere; }
  .small:not(button) { font-size: var(--text-xs); }
</style>
