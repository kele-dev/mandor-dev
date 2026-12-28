<script lang="ts">
  // Apply, Discard and Undo for a task's changes. Used on the card in the conversation
  // and in the Diff panel.
  import { errorText, type ChangeAction, type WriteOutcome } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { ask } from "./ui/ask.svelte";

  let { taskId, write }: { taskId: string; write: WriteOutcome } = $props();

  let busy = $state(false);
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
    busy = true;
    error = null;
    try {
      await store.act(taskId, action);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if canApply || canUndo}
  <span class="actions">
    {#if canApply}
      {#if write.state === "pending" && !outside.length}
        <button class="small" disabled={busy} onclick={() => store.openVerification(taskId)}>{t("Review / verify", "Review / verifikasi")}</button>
      {/if}
      {#if outside.length}
        <button class="small" disabled={busy} onclick={() => run("apply_force")}>{t("Apply all", "Terapkan semua")}</button>
      {:else}
        <button class="small primary" disabled={busy || verifying} onclick={() => run("apply")}>{t("Apply", "Terapkan")}</button>
      {/if}
      <button class="small danger" disabled={busy || verifying} onclick={() => run("discard")}>{t("Discard", "Buang")}</button>
    {/if}
    {#if canUndo}
      <button class="small" disabled={busy} onclick={() => run("undo")}>{t("Undo", "Urungkan")}</button>
    {/if}
  </span>
{/if}
{#if error}<div class="bad error" role="alert">{error}</div>{/if}

<style>
  .actions { display: inline-flex; gap: 6px; }
  .error { flex-basis: 100%; font-size: var(--text-sm); }
</style>
