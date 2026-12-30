<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";
  // Apply, Discard and Undo for a task's changes. Used on the card in the conversation
  // and in the Diff panel.
  import { errorText, taskAgentLabel, type ChangeAction, type WriteOutcome } from "./api";
  import { written } from "./comments";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Menu from "./ui/Menu.svelte";
  import { ask } from "./ui/ask.svelte";
  import CommitDialog from "./CommitDialog.svelte";
  import { canCommit } from "./tasks";
  import Spinner from "./ui/Spinner.svelte";
  import { tip } from "./ui/tip";

  let { taskId, write, line }: {
    taskId: string;
    write: WriteOutcome;
    /** The changes are in the folder and take one line: Undo, this, and the rest in a menu. */
    line?: Snippet;
  } = $props();

  /** The action that runs: its button shows it, and all of them wait. */
  let running: ChangeAction | null = $state(null);
  /** Just after an action the next button does not count yet: the second click of a double click lands on it. */
  let settling = $state(false);
  let settle: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(settle));
  const busy = $derived(running !== null || settling);
  let error: string | null = $state(null);

  /** The files being picked; null when all of them go. */
  const picked = $derived(store.picking[taskId] ?? null);
  /** What the next apply takes: the picked files, or those left out of a part that is applied. */
  const rest = $derived(write.state === "applied" ? (write.left_out ?? []) : []);
  const next = $derived(rest.length ? rest : picked ? write.files.filter((f) => picked.includes(f.path)) : write.files);
  const outside = $derived(next.filter((f) => !f.in_scope));
  const canApply = $derived(["pending", "conflict", "undone"].includes(write.state));
  const clashes = $derived(write.state === "conflict");
  const canUndo = $derived(write.state === "applied");
  const canSave = $derived(store.canSave(taskId));
  /** The folder has a command that starts its program, and it does not run with these changes already. */
  const canTry = $derived(write.state === "pending" && !!write.files.length && write.files.every((f) => f.in_scope) && !!store.project?.try_out && store.trying?.taskId !== taskId);
  const otherRuns = $derived(store.trying && !store.trying.over);
  /** All of it is in a commit that GitHub does not have. */
  const canSend = $derived(write.state === "applied" && !!write.committed && !canCommit(write) && store.onGitHub(taskId) === false);
  /** Undone here, but still in a commit: that is what is left to do, and applying them again is not. */
  const saveFirst = $derived(canSave && write.state === "undone");
  let saving = $state(false);
  /** Discarded by hand: a newer version of the same changes took the place of the others. */
  const canRestore = $derived(write.state === "discarded" && write.files.length > 0 && !store.superseded(taskId));
  const verification = $derived(store.current ? store.verification[store.current] : null);
  const verifying = $derived(verification?.busy && verification.participants.includes(taskId));

  async function run(action: ChangeAction) {
    const id = taskId;
    if (action === "apply_force") {
      const list = outside.map((f) => f.path).join("\n");
      const ok = await ask({
        title: t("Apply files outside the chosen part?", "Terapkan juga file di luar bagian yang boleh diubah?"),
        text: t(
          `${counted(outside.length, "file is", "files are")} outside the part this task may change:\n${list}`,
          `${outside.length} file ada di luar bagian yang boleh diubah tugas ini:\n${list}`,
        ),
        action: t("Apply", "Terapkan"),
      });
      // The question did not stop the program: the button may be gone or disabled by now.
      if (!ok || id !== taskId || busy || !(canApply || rest.length) || !outside.length) return;
    }
    if (action === "apply" && checkFailed) {
      const applyingRest = rest.length > 0;
      const ok = await ask({
        title: t("Apply although the check failed?", "Terapkan walau ceknya gagal?"),
        text: t(`\`${write.accept?.command}\` did not pass with these changes. You can undo them later.`, `\`${write.accept?.command}\` tidak lulus dengan perubahan ini. Nanti masih bisa kamu urungkan.`),
        action: t("Apply", "Terapkan"),
      });
      if (!ok || id !== taskId || busy || verifying || (applyingRest ? !rest.length : !canApply)) return;
    }
    running = action;
    error = null;
    try {
      const part = picked && canApply && action.startsWith("apply") ? next.map((f) => f.path) : undefined;
      await store.act(taskId, action, part);
    } catch (e) {
      // A clash is on the card, with the names of the files.
      error = store.writeOf(id)?.state === "conflict" && action !== "discard" ? null : errorText(e);
    } finally {
      running = null;
      settling = true;
      settle = setTimeout(() => (settling = false), 500);
    }
  }

  const entry = $derived(store.entries.find((e) => e.task_id === taskId));
  const checkFailed = $derived(!!write.accept && !write.accept.passed);
  const canFix = $derived(checkFailed && write.state === "pending" && store.commentable(entry));
  const asking = $derived(!!store.asking[taskId]);
  /** Being changed again, held for the answer to a question, or with words for the agent that are not sent: then an apply is not what comes next. */
  const later = $derived(!!store.reworkedBy(taskId) || store.asksYou(taskId) || (store.commentable(entry) && written(store.comments[taskId] ?? []).length > 0));
  async function askAgent(how: (e: NonNullable<typeof entry>) => Promise<unknown>) {
    if (!entry) return;
    error = null;
    try {
      await how(entry);
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

{#snippet save()}
  <Button variant={saveFirst ? "primary" : undefined} small disabled={busy} onclick={() => (saving = true)}>{t("Save to Git", "Simpan ke Git")}</Button>
{/snippet}

{#if canApply || canUndo || canRestore}
  <span class="actions" data-answer tabindex="-1">
    {#if line}
      {const more = $derived([
        ...(canSave ? [{ id: "save", label: t("Save to Git", "Simpan ke Git") }] : []),
        ...(canSend ? [{ id: "send", label: t("Send to GitHub", "Kirim ke GitHub") }] : []),
      ])}
      <Button small disabled={busy} onclick={() => run("undo")}>{#if running === "undo"}<Spinner />{/if}{t("Undo", "Urungkan")}</Button>
      {@render line()}
      {#if more.length}<Menu icon="more" label={t("More", "Lainnya")} items={more} disabled={busy} onpick={(id) => (id === "save" ? (saving = true) : (store.sending = store.current))} />{/if}
    {:else if canApply && picked}
      <Button variant="primary" small disabled={busy || verifying || !next.length} onclick={() => run(outside.length ? "apply_force" : "apply")}>
        {#if busy}<Spinner />{/if}{t(`Apply ${counted(next.length, "file", "files")}`, `Terapkan ${next.length} file`)}
      </Button>
      <Button small disabled={busy} onclick={() => store.pickFiles(taskId, false)}>{t("Back", "Kembali")}</Button>
    {:else if canApply}
      {#if saveFirst}{@render save()}{/if}
      {#if canFix}
        <Button variant={later ? undefined : "primary"} small disabled={busy || asking || verifying} onclick={() => askAgent((e) => store.askForFix(e))}>{#if asking}<Spinner />{/if}{t("Ask for a fix", "Minta diperbaiki")}</Button>
      {/if}
      <!-- A verification keeps its own way to ask for a new version. -->
      {#if clashes && write.files.length && store.commentable(entry) && !entry?.verification}
        <Button variant={later ? undefined : "primary"} small disabled={busy || asking || verifying} onclick={() => askAgent((e) => store.askToAdapt(e))}>{#if asking}<Spinner />{/if}{t(`Ask ${entry ? taskAgentLabel(entry) : ""} to adapt it`, `Minta ${entry ? taskAgentLabel(entry) : ""} menyesuaikan`)}</Button>
      {/if}
      {#if !write.files.length}
        <!-- There is nothing to apply: the changes could not be read or saved. -->
      {:else if outside.length}
        <Button small disabled={busy} onclick={() => run("apply_force")}>{#if running === "apply_force"}<Spinner />{/if}{t("Apply all", "Terapkan semua")}</Button>
      {:else}
        <Button variant={checkFailed || clashes || later || saveFirst ? undefined : "primary"} small disabled={busy || verifying} onclick={() => run("apply")}>{#if running === "apply"}<Spinner />{/if}{clashes ? t("Try again", "Coba lagi") : t("Apply", "Terapkan")}</Button>
      {/if}
      {#if write.files.length > 1}
        <Button small disabled={busy || verifying} onclick={() => store.pickFiles(taskId, true)}>{t("Pick files", "Pilih file")}</Button>
      {/if}
      {#if canTry}
        <Button small disabled={busy || !!otherRuns} {@attach tip(otherRuns ? t("Stop the program that runs now first", "Hentikan dulu program yang sedang berjalan") : t("Runs the program in a copy with these changes", "Menjalankan programnya di salinan dengan perubahan ini"))} onclick={() => void store.tryOut(store.current!, taskId)}>{t("Try it", "Coba")}</Button>
      {/if}
      {#if write.state === "pending" && !outside.length && store.canVerify}
        <Button small disabled={busy} onclick={() => store.openVerification(taskId)}>{t("Verify", "Verifikasi")}</Button>
      {/if}
      <Button variant="danger" small disabled={busy || verifying} onclick={() => run("discard")}>{#if running === "discard"}<Spinner />{/if}{t("Discard", "Buang")}</Button>
    {/if}
    {#if !line}
    {#if rest.length}
      <Button small disabled={busy} onclick={() => run(outside.length ? "apply_force" : "apply")}>{#if running?.startsWith("apply")}<Spinner />{/if}{t("Apply the rest", "Terapkan sisanya")}</Button>
    {/if}
    {#if canRestore}
      <Button small disabled={busy} onclick={() => run("restore")}>{#if running === "restore"}<Spinner />{/if}{t("Bring back", "Kembalikan")}</Button>
    {/if}
    {#if canSave && !picked && !saveFirst}{@render save()}{/if}
    {#if canSend && !picked}
      <Button small disabled={busy} onclick={() => (store.sending = store.current)}>{t("Send to GitHub", "Kirim ke GitHub")}</Button>
    {/if}
    {#if canUndo}
      <Button small disabled={busy} onclick={() => run("undo")}>{#if running === "undo"}<Spinner />{/if}{t("Undo", "Urungkan")}</Button>
    {/if}
    {/if}
  </span>
{/if}
{#if saving}<CommitDialog {taskId} title={entry ? store.titleOf(entry).title : taskId} onclose={() => (saving = false)} />{/if}
{#if error}<div class="bad error" role="alert">{error}</div>{/if}

<style>
  .actions { display: inline-flex; flex-wrap: wrap; gap: 6px; outline: none; scroll-margin-bottom: 28px; }
  .error { flex-basis: 100%; font-size: var(--text-sm); }
</style>
