<script lang="ts">
  import { api, errorText, folderName } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { openTerminals } from "./termstate.svelte";
  import { modal } from "./ui/modal";

  /** The button that was pressed, while Mandor quits. */
  let pressed = $state<"end" | "leave" | null>(null);
  let failure = $state<string | null>(null);

  const tasks = $derived(store.counts.running + store.counts.queued > 0);
  const open = $derived(openTerminals());
  const total = $derived(open.length + store.unseenTerminals);
  const staying = $derived(open.filter((s) => s.survives).length + store.unseenTerminals);
  const ending = $derived(total - staying);
  const folders = $derived([...new Set(open.map((s) => s.project))].map(folderName).join(", "));
  const terminalsOpen = $derived(
    folders
      ? t(`${counted(total, "terminal is", "terminals are")} open (${folders})`, `${total} terminal terbuka (${folders})`)
      : t(`${counted(total, "terminal is", "terminals are")} open`, `${total} terminal terbuka`),
  );
  const endLabel = $derived(
    tasks && total
      ? t("End everything and quit", "Akhiri semuanya dan keluar")
      : total
        ? t("End terminals and quit", "Akhiri terminal dan keluar")
        : tasks
          ? t("Cancel tasks and quit", "Batalkan tugas dan keluar")
          : t("Quit", "Keluar"),
  );
  const quittingText = $derived(t("Quitting…", "Sedang keluar…"));

  async function quit(button: "end" | "leave") {
    pressed = button;
    failure = null;
    try {
      await api.quitApp(button === "end");
    } catch (e) {
      failure = errorText(e);
      pressed = null;
    }
  }

  function stay() {
    if (!pressed) store.confirmQuit = false;
  }
</script>

<div class="modal-back">
  <div
    class="modal small"
    role="dialog"
    aria-modal="true"
    aria-labelledby="confirm-quit-title"
    {@attach (node) => modal(node, { onEscape: stay })}
  >
    <h2 id="confirm-quit-title">{t("Quit Mandor?", "Keluar dari Mandor?")}</h2>
    {#if tasks}
      <p>
        {t(
          `${counted(store.counts.running, "task is", "tasks are")} running and ${store.counts.queued} queued. If you quit, Mandor cancels all of them and stops their process trees. The output so far is kept.`,
          `${store.counts.running} tugas berjalan dan ${store.counts.queued} antre. Kalau keluar, Mandor membatalkan semuanya dan menghentikan pohon prosesnya. Keluaran sejauh ini tetap tersimpan.`,
        )}
      </p>
    {/if}
    {#if staying > 0}
      <p>
        {t(
          `${terminalsOpen}. What runs there can go on without Mandor, but can give tasks to workers again only once Mandor is open.`,
          `${terminalsOpen}. Program di dalamnya bisa tetap jalan tanpa Mandor, tetapi baru bisa memberi tugas ke pekerja lagi setelah Mandor dibuka.`,
        )}{#if ending > 0}{t(
            ` ${counted(ending, "terminal ends", "terminals end")} with Mandor either way.`,
            ` ${ending} terminal tetap berakhir bersama Mandor.`,
          )}{/if}
      </p>
    {:else if total}
      <p>{t(`${terminalsOpen} and will end.`, `${terminalsOpen} dan akan berakhir.`)}</p>
    {/if}
    {#if failure !== null}
      <p class="bad" role="alert">{t(`Mandor did not quit: ${failure}`, `Mandor belum keluar: ${failure}`)}</p>
    {/if}
    <div class="actions">
      <button data-autofocus onclick={stay} disabled={pressed !== null}>{t("Do not quit", "Jangan keluar")}</button>
      <button class="danger" onclick={() => quit("end")} disabled={pressed !== null}>
        {pressed === "end" ? quittingText : endLabel}
      </button>
      {#if staying > 0}
        <button class="primary" onclick={() => quit("leave")} disabled={pressed !== null}>
          {pressed === "leave" ? quittingText : t("Leave terminals running and quit", "Biarkan terminal jalan dan keluar")}
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .small { width: min(560px, calc(100vw - 48px)); }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
</style>
