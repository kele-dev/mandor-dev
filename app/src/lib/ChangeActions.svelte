<script lang="ts">
  import { onDestroy } from "svelte";
  // Apply, Discard and Undo for a task's changes. Used on the card in the conversation
  // and in the Diff panel.
  import { errorText, taskAgentLabel, type ChangeAction, type WriteOutcome } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { ask } from "./ui/ask.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { taskId, write }: { taskId: string; write: WriteOutcome } = $props();

  /** The action that runs: its button shows it, and all of them wait. */
  let running: ChangeAction | null = $state(null);
  /** Just after an action the next button does not count yet: the second click of a double click lands on it. */
  let settling = $state(false);
  let settle: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(settle));
  const busy = $derived(running !== null || settling);
  let error: string | null = $state(null);

  const outside = $derived(write.files.filter((f) => !f.in_scope));
  const canApply = $derived(["pending", "conflict", "undone"].includes(write.state));
  const clashes = $derived(write.state === "conflict");
  const canUndo = $derived(write.state === "applied");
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
        action: t("Apply all", "Terapkan semua"),
      });
      // The question did not stop the program: the button may be gone or disabled by now.
      if (!ok || id !== taskId || busy || !canApply || !outside.length) return;
    }
    if (action === "apply" && checkFailed) {
      const ok = await ask({
        title: t("Apply although the check failed?", "Terapkan walau ceknya gagal?"),
        text: t(`\`${write.accept?.command}\` did not pass with these changes. You can undo them later.`, `\`${write.accept?.command}\` tidak lulus dengan perubahan ini. Nanti masih bisa kamu urungkan.`),
        action: t("Apply", "Terapkan"),
      });
      if (!ok || id !== taskId || busy || verifying || !canApply) return;
    }
    if (action === "discard") {
      const ok = await ask({
        title: t("Discard these changes?", "Buang perubahan ini?"),
        text: t("The changes stay stored in Mandor's data folder.", "Perubahannya tetap tersimpan di folder data Mandor."),
        action: t("Discard", "Buang"),
        danger: true,
      });
      if (!ok || id !== taskId || busy || verifying || !canApply) return;
    }
    running = action;
    error = null;
    try {
      await store.act(taskId, action);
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
  let asking = $state(false);
  async function askAgent(how: (e: NonNullable<typeof entry>) => Promise<unknown>) {
    if (!entry) return;
    asking = true;
    error = null;
    try {
      await how(entry);
    } catch (e) {
      error = errorText(e);
    } finally {
      asking = false;
    }
  }
</script>

{#if canApply || canUndo}
  <span class="actions" data-answer tabindex="-1">
    {#if canApply}
      {#if canFix}
        <Button variant="primary" small disabled={busy || asking || verifying} onclick={() => askAgent((e) => store.askForFix(e))}>{#if asking}<Spinner />{/if}{t("Ask for a fix", "Minta diperbaiki")}</Button>
      {/if}
      <!-- A verification keeps its own way to ask for a new version. -->
      {#if clashes && write.files.length && store.commentable(entry) && !entry?.verification}
        <Button variant="primary" small disabled={busy || asking || verifying} onclick={() => askAgent((e) => store.askToAdapt(e))}>{#if asking}<Spinner />{/if}{t(`Ask ${entry ? taskAgentLabel(entry) : ""} to adapt it`, `Minta ${entry ? taskAgentLabel(entry) : ""} menyesuaikan`)}</Button>
      {/if}
      {#if !write.files.length}
        <!-- There is nothing to apply: the changes could not be read or saved. -->
      {:else if outside.length}
        <Button small disabled={busy} onclick={() => run("apply_force")}>{#if running === "apply_force"}<Spinner />{/if}{t("Apply all", "Terapkan semua")}</Button>
      {:else}
        <Button variant={checkFailed || clashes ? undefined : "primary"} small disabled={busy || verifying} onclick={() => run("apply")}>{#if running === "apply"}<Spinner />{/if}{clashes ? t("Try again", "Coba lagi") : t("Apply", "Terapkan")}</Button>
      {/if}
      {#if write.state === "pending" && !outside.length && store.canVerify}
        <Button small disabled={busy} onclick={() => store.openVerification(taskId)}>{t("Verify", "Verifikasi")}</Button>
      {/if}
      <Button variant="danger" small disabled={busy || verifying} onclick={() => run("discard")}>{#if running === "discard"}<Spinner />{/if}{t("Discard", "Buang")}</Button>
    {/if}
    {#if canUndo}
      <Button small disabled={busy} onclick={() => run("undo")}>{#if running === "undo"}<Spinner />{/if}{t("Undo", "Urungkan")}</Button>
    {/if}
  </span>
{/if}
{#if error}<div class="bad error" role="alert">{error}</div>{/if}

<style>
  .actions { display: inline-flex; flex-wrap: wrap; gap: 6px; outline: none; }
  .error { flex-basis: 100%; font-size: var(--text-sm); }
</style>
