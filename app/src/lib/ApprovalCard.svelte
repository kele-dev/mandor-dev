<script lang="ts">
  // A worker asks for permission: run a command or write outside what its sandbox
  // allows. The task waits until you answer; Deny lets it carry on without it.
  // Mandor asks here too, before a run that costs money; then Deny ends the task.
  import { api, errorText, type ApprovalDecision, type ApprovalRequest } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  /** `compact`: inside a worker tile, where the three buttons must be in view. */
  let { taskId, request, compact = false }: { taskId: string; request: ApprovalRequest; compact?: boolean } = $props();

  let busy: ApprovalDecision | null = $state(null);
  let error: string | null = $state(null);
  let gone = $state(false);

  const paid = $derived(request.kind === "paid_run");
  const title = $derived(
    paid
      ? t("May this task use a paid API?", "Boleh tugas ini memakai API berbayar?")
      : request.kind === "command"
      ? t("Needs permission to run a command", "Butuh izin menjalankan perintah")
      : t("Needs permission to write a file", "Butuh izin menulis file"),
  );

  const task = $derived(store.tasks[taskId]);
  const plain = (path: string) => path.replace(/[\\/]+$/, "").toLowerCase();
  /** Only when it is not the folder one works in. */
  const elsewhere = $derived(request.cwd && plain(request.cwd) !== plain(task?.info?.project ?? "") ? request.cwd : null);

  /** The time limit goes on while the task waits; it is said when little is left. */
  const SOON = 5;
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(timer);
  });
  const left = $derived(task?.began && task.info?.limit_ms ? Math.max(0, Math.ceil((task.began + task.info.limit_ms - now) / 60_000)) : null);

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

{#snippet detail()}
  {#if request.command}<pre class="cmd mono">{request.command}</pre>{/if}
  {#if paid}
    <div class="line">{request.reason}</div>
    <div class="muted line">{t("Nothing is paid until you allow it. Deny ends the task.", "Belum ada biaya sebelum kamu izinkan. Kalau ditolak, tugasnya berhenti.")}</div>
  {:else if request.reason}<div class="muted line">{t("The agent's reason", "Alasan dari agen")}: {request.reason}</div>{/if}
  {#if elsewhere}<div class="muted line small">Folder: <code>{elsewhere}</code></div>{/if}
{/snippet}

<div class={["card", { compact }]} role="group" aria-label={title}>
  <div class="head">
    <strong>{title}</strong>
  </div>
  {#if compact}
    <!-- In a tile this part scrolls by itself, so it can be focused. -->
    <Scroll class="detail" tabindex={0} role="region" aria-label={t("Permission details", "Detail izin")}>{@render detail()}</Scroll>
  {:else}
    {@render detail()}
  {/if}
  <div class="actions" data-answer tabindex="-1">
    <Button variant="primary" small disabled={busy !== null} onclick={() => answer("accept")}>
      {#if busy === "accept"}<Spinner />{/if}{busy === "accept" ? t("Sending…", "Mengirim…") : t("Allow once", "Izinkan sekali")}
    </Button>
    {#if !paid}
    <Button small disabled={busy !== null} onclick={() => answer("accept_for_session")}
      {@attach tip(t("Also allow the same request again while this task runs", "Izinkan juga permintaan yang sama berikutnya selama tugas ini berjalan"))}>
      {#if busy === "accept_for_session"}<Spinner />{/if}{busy === "accept_for_session" ? t("Sending…", "Mengirim…") : t("Allow for this task", "Izinkan untuk tugas ini")}
    </Button>
    {/if}
    <Button variant="danger" small disabled={busy !== null} onclick={() => answer("decline")}>
      {#if busy === "decline"}<Spinner />{/if}{busy === "decline" ? t("Sending…", "Mengirim…") : t("Deny", "Tolak")}
    </Button>
    {#if left !== null && left <= SOON}
      <span class="warn small hint">{t(`The task stops in ${counted(left, "minute", "minutes")}`, `Tugasnya berhenti dalam ${left} menit`)}</span>
    {/if}
  </div>
  {#if error}<div class="bad line" role="alert">{error}</div>{/if}
  {#if gone}<div class="bad line" role="status">{t("This task no longer runs in this window.", "Tugas ini sudah tidak berjalan di jendela ini.")}</div>{/if}
</div>

<style>
  .card {
    margin: 10px 0 4px;
    padding: 12px 14px 10px;
    border: 1px solid color-mix(in srgb, var(--warn) 55%, transparent);
    border-radius: var(--radius);
    background: var(--panel);
  }
  .head { display: flex; align-items: center; gap: 8px; }
  .cmd {
    margin: 8px 0 4px;
    padding: 6px 8px;
    background: var(--bg);
    border-radius: var(--radius-in);
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 12px;
  }
  .line { margin-top: 4px; font-size: var(--text-sm); }
  .small:not(button) { font-size: var(--text-xs); }
  .actions { outline: none; display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-top: 8px; }
  .hint { margin-left: auto; }
  .compact { --control-h-sm: 24px; margin: 4px 0 0; padding: 5px 8px; font-size: var(--text-xs); }
  /* Room for the command and three lines of the reason: that is what one reads before allowing it. */
  .compact :global(.detail) { max-height: 96px; margin-top: 4px; }
  .compact .cmd { margin: 0; padding: 3px 6px; }
  .compact .line { margin-top: 2px; font-size: var(--text-xs); }
  /* However low the tile is, the answer stays in view; what does not fit scrolls behind it. */
  .compact .actions { position: sticky; bottom: 0; gap: 4px; margin-top: 2px; padding: 2px 0; background: var(--panel); }
  .compact .actions :global(button) { padding: 2px 6px; }
</style>
