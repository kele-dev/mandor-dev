<script lang="ts">
  // Apply, Discard and Undo for a task's changes. Used on the card in the conversation
  // and in the Diff panel.
  import { errorText, type ChangeAction, type WriteOutcome } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { ask } from "./ui/ask.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { taskId, write }: { taskId: string; write: WriteOutcome } = $props();

  /** The action that runs: its button shows it, and all of them wait. */
  let running: ChangeAction | null = $state(null);
  const busy = $derived(running !== null);
  let error: string | null = $state(null);

  const outside = $derived(write.files.filter((f) => !f.in_scope));
  const canApply = $derived(["pending", "conflict", "undone"].includes(write.state));
  const canUndo = $derived(write.state === "applied");
  const verification = $derived(store.current ? store.verification[store.current] : null);
  const verifying = $derived(verification?.busy && verification.participants.includes(taskId));

  async function run(action: ChangeAction) {
    const id = taskId;
    if (action === "apply_force") {
      const list = outside.map((f) => f.path).join("\n");
      const ok = await ask({
        title: t("Apply files outside the scope?", "Terapkan file di luar scope?"),
        text: t(
          `${counted(outside.length, "file is", "files are")} outside the scope:\n${list}`,
          `${outside.length} file ada di luar scope:\n${list}`,
        ),
        action: t("Apply all", "Terapkan semua"),
      });
      // The question did not stop the program: the button may be gone or disabled by now.
      if (!ok || id !== taskId || busy || !canApply || !outside.length) return;
    }
    if (action === "discard") {
      const ok = await ask({
        title: t("Discard these changes?", "Buang perubahan ini?"),
        text: t("The patch stays in Mandor's data folder.", "Patch-nya tetap tersimpan di folder data Mandor."),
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
      error = errorText(e);
    } finally {
      running = null;
    }
  }
</script>

{#if canApply || canUndo}
  <span class="actions">
    {#if canApply}
      {#if write.state === "pending" && !outside.length}
        <Button small disabled={busy} onclick={() => store.openVerification(taskId)}>{t("Review / verify", "Review / verifikasi")}</Button>
      {/if}
      {#if outside.length}
        <Button small disabled={busy} onclick={() => run("apply_force")}>{#if running === "apply_force"}<Spinner />{/if}{t("Apply all", "Terapkan semua")}</Button>
      {:else}
        <Button variant="primary" small disabled={busy || verifying} onclick={() => run("apply")}>{#if running === "apply"}<Spinner />{/if}{t("Apply", "Terapkan")}</Button>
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
  .actions { display: inline-flex; gap: 6px; }
  .error { flex-basis: 100%; font-size: var(--text-sm); }
</style>
