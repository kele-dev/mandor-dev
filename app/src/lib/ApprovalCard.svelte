<script lang="ts">
  // A worker asks for permission: run a command or write outside what its sandbox
  // allows. The task waits until you answer; Deny lets it carry on without it.
  import { api, errorText, type ApprovalDecision, type ApprovalRequest } from "./api";
  import { t } from "./i18n";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Spinner from "./ui/Spinner.svelte";

  /** `compact`: inside a worker tile, where the three buttons must be in view. */
  let { taskId, request, compact = false }: { taskId: string; request: ApprovalRequest; compact?: boolean } = $props();

  let busy: ApprovalDecision | null = $state(null);
  let error: string | null = $state(null);
  let gone = $state(false);

  const title = $derived(
    request.kind === "command"
      ? t("Needs permission to run a command", "Butuh izin menjalankan perintah")
      : t("Needs permission to write a file", "Butuh izin menulis file"),
  );

  async function answer(decision: ApprovalDecision) {
    busy = decision;
    error = null;
    gone = false;
    try {
      const ok = await api.answerApproval(taskId, request.approval_id, decision);
      gone = !ok;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }
</script>

<div class={["card", { compact }]} role="group" aria-label={title}>
  <div class="head">
    <strong>{title}</strong>
  </div>
  <!-- In a tile this part scrolls by itself, so it can be focused. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="detail"
    tabindex={compact ? 0 : undefined}
    role={compact ? "region" : undefined}
    aria-label={compact ? t("Permission details", "Detail izin") : undefined}
  >
    {#if request.command}<pre class="cmd mono">{request.command}</pre>{/if}
    {#if request.reason}<div class="muted line">{t("The agent's reason", "Alasan dari agen")}: {request.reason}</div>{/if}
    {#if request.cwd}<div class="muted line small">Folder: <code>{request.cwd}</code></div>{/if}
  </div>
  <div class="actions">
    <Button variant="primary" small disabled={busy !== null} onclick={() => answer("accept")}>
      {#if busy === "accept"}<Spinner />{/if}{busy === "accept" ? t("Sending…", "Mengirim…") : t("Allow once", "Izinkan sekali")}
    </Button>
    <Button small disabled={busy !== null} onclick={() => answer("accept_for_session")}
      {@attach tip(t("Also allow the same request again while this task runs", "Izinkan juga permintaan yang sama berikutnya selama tugas ini berjalan"))}>
      {#if busy === "accept_for_session"}<Spinner />{/if}{busy === "accept_for_session" ? t("Sending…", "Mengirim…") : t("Allow for this task", "Izinkan untuk tugas ini")}
    </Button>
    <Button variant="danger" small disabled={busy !== null} onclick={() => answer("decline")}>
      {#if busy === "decline"}<Spinner />{/if}{busy === "decline" ? t("Sending…", "Mengirim…") : t("Deny", "Tolak")}
    </Button>
    {#if !compact}
      <span class="muted small hint">{t("The task waits for your answer; its total time limit still counts.", "Tugas menunggu jawabanmu; batas waktu total tugas tetap berlaku.")}</span>
    {/if}
  </div>
  {#if error}<div class="bad line" role="alert">{error}</div>{/if}
  {#if gone}<div class="bad line" role="status">{t("This task no longer runs in this window.", "Tugas ini sudah tidak berjalan di jendela ini.")}</div>{/if}
</div>

<style>
  .card {
    margin: 10px 0 4px;
    padding: 10px 12px;
    border: 1px solid var(--warn);
    border-radius: var(--radius);
    background: var(--panel);
    box-shadow: var(--shadow-card);
  }
  .head { display: flex; align-items: center; gap: 8px; }
  .cmd {
    margin: 8px 0 4px;
    padding: 6px 8px;
    background: var(--panel-2);
    border-radius: var(--radius-sm);
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 12px;
  }
  .line { margin-top: 4px; font-size: var(--text-sm); }
  .small:not(button) { font-size: var(--text-xs); }
  .actions { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-top: 8px; }
  .hint { margin-left: auto; }
  .compact { --control-h-sm: 28px; margin: 4px 0 0; padding: 5px 8px; font-size: var(--text-xs); }
  .compact .detail { max-height: 54px; overflow: auto; margin-top: 4px; }
  .compact .cmd { margin: 0; padding: 3px 6px; }
  .compact .line { margin-top: 2px; font-size: var(--text-xs); }
  .compact .actions { gap: 4px; margin-top: 4px; }
  .compact .actions :global(button) { padding: 2px 6px; }
</style>
