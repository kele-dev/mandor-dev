<script lang="ts">
  // The last section of Settings: what Mandor is, its version, its updates and what is new in it.
  import { t } from "./i18n";
  import Markdown from "./Markdown.svelte";
  import { newest, notesOf } from "./changelog";
  import { store } from "./store.svelte";
  import { updater } from "./updater.svelte";
  import changelog from "../../../CHANGELOG.md?raw";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Spinner from "./ui/Spinner.svelte";

  const version = $derived(store.info?.version ?? "");
  const notes = $derived(notesOf(changelog, version));
  const NEWEST = 5;
  const first = $derived(notes ? newest(notes.text, NEWEST) : "");
</script>

<h2 class="group-title" data-about>{t("About", "Tentang")}</h2>
<div class="group">
  <div class="row">
    <img src="/logo.svg" alt="" width="28" height="28" />
    <div class="words">
      Mandor {version}
      <span class="hint">{t(
        "Hands coding tasks to the coding CLIs on your computer, and you decide about the results. Every CLI is used within its provider's terms. A mandor is the foreman of a building site.",
        "Membagi tugas coding ke CLI coding di komputermu, dan kamu yang memutuskan hasilnya. Setiap CLI dipakai sesuai ketentuan penyedianya.",
      )}</span>
    </div>
  </div>
  <div class="row">
    <div class="words" role="status">
      {#if updater.last?.state === "up_to_date"}
        {t("You have the latest version", "Kamu sudah memakai versi terbaru")} ({updater.last.current})
      {:else if updater.last?.state === "available"}
        {t(`Mandor ${updater.last.version} is available`, `Mandor ${updater.last.version} tersedia`)}
      {:else if updater.last?.state === "off"}
        {updater.last.reason}
      {:else if updater.last?.state === "failed"}
        <span class="bad">{updater.last.message}</span>
      {:else}
        {t("New versions", "Versi baru")}
      {/if}
      <span class="hint">{t("Checked when Mandor opens and every 6 hours. Only updates signed with Mandor's release key are installed.", "Dicek saat Mandor dibuka dan setiap 6 jam. Hanya update yang ditandatangani kunci rilis Mandor yang dipasang.")}</span>
    </div>
    {#if updater.last?.state === "available" && updater.dismissed === updater.last.version}
      <Button variant="primary" onclick={() => (updater.dismissed = null)}>{t("Show", "Tampilkan")}</Button>
    {/if}
    <Button onclick={() => updater.check()} disabled={updater.checking || updater.installing}>
      {#if updater.checking}<Spinner />{/if}{updater.checking ? t("Checking…", "Mengecek…") : t("Check now", "Cek sekarang")}
    </Button>
  </div>
  <div class="row">
    <div class="words">{t("Data folder", "Folder data")}<span class="hint">{t("Shared with the command", "Dipakai bersama perintah")} <code>mandor</code></span></div>
    <span class="muted value">{store.info?.data_dir ?? t("not found", "tidak ditemukan")}</span>
  </div>
  <div class="row">
    <div class="words">
      {t("Providers' terms checked", "Aturan penyedia dicek")}
      {#if store.info?.policy_expires_in_days !== undefined && store.info.policy_expires_in_days <= 14}
        <span class="hint bad" role="status">
          {#if store.info.policy_expires_in_days > 1}
            {t(`Expires in ${store.info.policy_expires_in_days} days. Update Mandor to keep subscription mode enabled.`, `Kedaluwarsa dalam ${store.info.policy_expires_in_days} hari. Perbarui Mandor agar mode langganan tetap aktif.`)}
          {:else if store.info.policy_expires_in_days === 1}
            {t("Expires in 1 day. Update Mandor to keep subscription mode enabled.", "Kedaluwarsa dalam 1 hari. Perbarui Mandor agar mode langganan tetap aktif.")}
          {:else if store.info.policy_expires_in_days === 0}
            {t("Expires after today. Update Mandor to keep subscription mode enabled.", "Kedaluwarsa setelah hari ini. Perbarui Mandor agar mode langganan tetap aktif.")}
          {:else}
            {t("Expired. Subscription mode is off until Mandor is updated.", "Kedaluwarsa. Mode langganan mati sampai Mandor diperbarui.")}
          {/if}
        </span>
      {/if}
    </div>
    <span class="muted value">{store.info?.policy_checked_on ?? "?"}</span>
  </div>
  <div class="row">
    <span>{t("First check", "Pemeriksaan awal")}</span>
    <Button onclick={() => (store.showFirstRun = true)}>{t("Show again", "Tampilkan lagi")}</Button>
  </div>
</div>
<p class="hint inset">
  {t(
    "The names and logos of the programs belong to their makers: Anthropic, OpenAI, Google and Anomaly. Mandor is not made, sponsored or endorsed by them.",
    "Nama dan logo tiap program milik pembuatnya: Anthropic, OpenAI, Google, dan Anomaly. Mandor tidak dibuat, disponsori, atau didukung oleh mereka.",
  )}
</p>

<h2 class="group-title">{t(`What's new in ${version}`, `Yang baru di ${version}`)}</h2>
{#if notes}
  <p class="hint inset">
    {notes.date
      ? t(`Released on ${notes.date}.`, `Dirilis ${notes.date}. Catatan ini berbahasa Inggris.`)
      : t("Not released yet: this Mandor was built from source.", "Belum dirilis: Mandor ini dibuat dari kode sumber. Catatan ini berbahasa Inggris.")}
  </p>
  {#if first}<div class="inset" lang="en"><Markdown text={first} top={1} /></div>{/if}
  <Fold class="all" title={t("All changes", "Semua perubahan")}>
    <div class="inset" lang="en"><Markdown text={notes.text} top={1} /></div>
  </Fold>
{:else}
  <p class="hint inset">{t("There are no notes for this version.", "Belum ada catatan untuk versi ini.")}</p>
{/if}

<style>
  .row img { flex: none; }
  .inset { margin: 0; padding: 0 14px; }
  .group + .inset { margin-top: 8px; }
  .value { overflow-wrap: anywhere; }
</style>
