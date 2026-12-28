<script lang="ts">
  import { t } from "./i18n";
  import Markdown from "./Markdown.svelte";
  import { notesOf } from "./changelog";
  import { store } from "./store.svelte";
  import { updater } from "./updater.svelte";
  import changelog from "../../../CHANGELOG.md?raw";
  import Button from "./ui/Button.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  const version = $derived(store.info?.version ?? "");
  const notes = $derived(notesOf(changelog, version));
</script>

<Scroll fill>
  <div class="page">
    <div class="head">
      <img src="/logo.svg" alt="" width="40" height="40" />
      <h2 class="name">Mandor {version}</h2>
    </div>
    <p>
      {t(
        "Mandor hands coding tasks to the coding CLIs on your computer, such as Claude Code and Codex, and you decide about the results. A task that changes files runs in a private copy, and its changes reach your folder only as a patch that you can undo. Every CLI is used within its provider's terms. A mandor is the foreman of a building site.",
        "Mandor membagi tugas coding ke CLI coding di komputermu, misalnya Claude Code dan Codex, dan kamu yang memutuskan hasilnya. Tugas yang mengubah file berjalan di salinan terpisah, dan perubahannya masuk ke folder kamu hanya sebagai patch yang bisa diurungkan. Setiap CLI dipakai sesuai ketentuan penyedianya.",
      )}
    </p>

    <h2>Update</h2>
    <p class="muted">
      {t(
        "Mandor checks the latest release on GitHub when it opens and every 6 hours. If there is a new version, a notice appears at the top of the window with the buttons Update now and Later. Mandor only installs updates signed with Mandor's release key.",
        "Mandor mengecek rilis terbaru di GitHub saat dibuka dan setiap 6 jam. Kalau ada versi baru, muncul pemberitahuan di atas jendela dengan tombol Update sekarang atau Nanti. Mandor hanya mau memasang update yang ditandatangani dengan kunci rilis Mandor.",
      )}
    </p>
    <div class="update-row">
      <Button onclick={() => updater.check()} disabled={updater.checking || updater.installing}>
        {#if updater.checking}<Spinner />{/if}{updater.checking ? t("Checking…", "Mengecek…") : t("Check for updates now", "Cek update sekarang")}
      </Button>
      {#if updater.last?.state === "up_to_date"}
        <span class="ok">{t("You have the latest version", "Kamu sudah memakai versi terbaru")} ({updater.last.current}).</span>
      {:else if updater.last?.state === "available"}
        <span class="ok">{t(`Mandor ${updater.last.version} is available.`, `Mandor ${updater.last.version} tersedia.`)}</span>
        {#if updater.dismissed === updater.last.version}
          <Button variant="primary" small onclick={() => (updater.dismissed = null)}>{t("Show", "Tampilkan")}</Button>
        {/if}
      {:else if updater.last?.state === "off"}
        <span class="muted">{updater.last.reason}</span>
      {:else if updater.last?.state === "failed"}
        <span class="bad">{updater.last.message}</span>
      {/if}
    </div>

    <h2>{t("On this computer", "Di komputer ini")}</h2>
    <dl>
      <dt>{t("Data folder", "Folder data")}</dt><dd class="mono">{store.info?.data_dir ?? t("not found", "tidak ditemukan")}</dd>
      <dt>{t("ToS table checked", "Tabel ToS dicek")}</dt><dd class="mono">{store.info?.policy_checked_on ?? "?"}</dd>
    </dl>
    <p class="muted">{t("The data folder is shared by the app and the", "Folder data dipakai bersama oleh app dan perintah")} <code>mandor</code>{t(" command. Teams are stored there, not in the repo.", ". Tim disimpan di sana, bukan di repo.")}</p>
    <Button onclick={() => (store.showFirstRun = true)}>{t("Show the first check again", "Tampilkan lagi pemeriksaan awal")}</Button>

    <h2>{t(`What's new in ${version}`, `Yang baru di ${version}`)}</h2>
    {#if notes}
      <p class="muted">
        {notes.date
          ? t(`Released on ${notes.date}.`, `Dirilis ${notes.date}. Catatan ini berbahasa Inggris.`)
          : t("Not released yet: this Mandor was built from source.", "Belum dirilis: Mandor ini dibuat dari kode sumber. Catatan ini berbahasa Inggris.")}
      </p>
      <div class="notes" lang="en"><Markdown text={notes.text} top={1} copyAll={false} /></div>
    {:else}
      <p class="muted">{t("There are no notes for this version.", "Belum ada catatan untuk versi ini.")}</p>
    {/if}
  </div>
</Scroll>

<style>
  h2 { margin-top: 24px; }
  .head { display: flex; gap: 16px; align-items: center; }
  .name { font-size: 18px; margin: 0; }
  p, .notes { max-width: var(--content-w); }
  .update-row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  dl { display: grid; grid-template-columns: 160px 1fr; gap: 6px 16px; }
  dt { color: var(--muted); }
  dd { margin: 0; word-break: break-all; }
</style>
