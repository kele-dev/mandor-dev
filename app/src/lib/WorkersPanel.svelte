<script lang="ts">
  // The Workers tab of the right panel: running and queued tasks of every folder.
  import { authLabel, CLI_NAMES, folderName, taskAgentLabel, type CliId } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { taskStatus, taskTitle } from "./tasks";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 5000);
    return () => clearInterval(t);
  });

  const live = $derived(
    store.liveAll().map((info) => ({
      t: info,
      s: taskStatus(
        info.phase,
        null,
        store.allEntries[info.project]?.find((e) => e.task_id === info.task_id)?.created,
        now,
        store.pendingApprovals(info.task_id).length > 0,
      ),
    })),
  );
</script>

<Scroll fill>
  <div class="body">
    {#if !live.length}
      <p class="muted">{t("No task is running or queued. Tasks that you send from the conversation show here.", "Tidak ada tugas yang berjalan atau antre. Tugas yang kamu kirim dari percakapan muncul di sini.")}</p>
    {:else}
      {#each live as { t: task, s } (task.task_id)}
        <div class="row">
          <div class="top">
            <Badge tone={s.tone}>{s.label}</Badge>
            <span class="mention">{taskAgentLabel(task)}</span>
            <span class="muted small">{CLI_NAMES[task.cli as CliId] ?? task.cli_name} · {authLabel(task.auth, task.provider)}</span>
            <span class="spacer"></span>
            <Button variant="danger" small onclick={() => store.cancel(task.task_id)}>{t("Stop", "Hentikan")}</Button>
          </div>
          <Button variant="bare" class="goal" {@attach tip(task.goal)} onclick={() => store.selectTask(task.project, task.task_id)}>
            <span class="muted">{folderName(task.project)} ·</span> {taskTitle(task.goal).title}
          </Button>
        </div>
      {/each}
    {/if}
    <div class="foot muted small">
      {#if store.counts.paused}<span class="warn">{t("The queue is paused from the icon beside the clock.", "Antrean dijeda dari ikon di dekat jam.")}</span>{/if}
      {t("Installed CLIs and login modes are on the", "CLI yang terpasang dan mode login ada di")}
      <Button variant="link" onclick={() => (store.view = "workers")}>{t("Programs page", "halaman Program")}</Button>, {t("tokens on the", "token di")}
      <Button variant="link" onclick={() => (store.view = "usage")}>{t("Usage page", "halaman Pemakaian")}</Button>.
    </div>
  </div>
</Scroll>

<style>
  .body { display: flex; padding: 12px; flex-direction: column; gap: 10px; }
  .row { border-radius: var(--radius); padding: 8px 10px; background: var(--panel); }
  .top { display: flex; gap: 8px; align-items: center; }
  .spacer { flex: 1; }
  .row :global(:where(.goal)) {
    display: block;
    width: 100%;
    margin-top: 4px;
    min-height: 24px;
    background: transparent;
    border: none;
    padding: 0;
    text-align: left;
    font-size: var(--text-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row :global(:where(.goal):hover:not(:disabled)) { text-decoration: underline; }
  .foot { margin-top: auto; }
  .small:not(button) { font-size: var(--text-xs); }
</style>
