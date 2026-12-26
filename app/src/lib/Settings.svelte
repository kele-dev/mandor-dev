<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorText, folderName, type CliId, type KeyStatus, type Settings } from "./api";
  import { lang, t } from "./i18n";
  import LanguageChoice from "./LanguageChoice.svelte";
  import Providers from "./Providers.svelte";
  import { store } from "./store.svelte";
  import { updater } from "./updater.svelte";

  let keys: KeyStatus[] = $state([]);
  let drafts: Record<string, string> = $state({});
  let experimental: [CliId, string][] = $state([]);
  let error: string | null = $state(null);
  /** What was done with a key; the sentence follows the language. */
  let done: { v: string; deleted: boolean } | null = $state(null);

  async function load() {
    try {
      keys = await api.keyStatuses();
      experimental = await api.experimentalClis();
    } catch (e) {
      error = errorText(e);
    }
  }
  // Again in a new language: the names come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void load());
  });

  async function saveKey(v: string) {
    error = null;
    done = null;
    try {
      await api.saveKey(v, drafts[v] ?? "");
      drafts[v] = "";
      done = { v, deleted: false };
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function deleteKey(v: string) {
    const sure = t(
      `Remove the stored ${v} key from Credential Manager? You will need the key again from the provider.`,
      `Hapus key ${v} yang tersimpan dari Credential Manager? Kamu perlu mengambil key-nya lagi dari provider.`,
    );
    if (!window.confirm(sure)) return;
    error = null;
    done = null;
    try {
      await api.deleteKey(v);
      done = { v, deleted: true };
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  /** Saves a setting. When that fails, the checkbox shows the stored value again. */
  async function update(patch: Partial<Settings>, box: HTMLInputElement, stored: (s: Settings) => boolean) {
    error = null;
    try {
      await store.saveSettings(patch);
    } catch (e) {
      error = errorText(e);
      if (store.info) box.checked = stored(store.info.settings);
    }
  }

  function toggleExperimental(cli: CliId, box: HTMLInputElement) {
    const list = store.info?.settings.experimental ?? [];
    const on = box.checked;
    void update(
      { experimental: on ? [...list.filter((c) => c !== cli), cli] : list.filter((c) => c !== cli) },
      box,
      (s) => s.experimental.includes(cli),
    );
  }
</script>

<div class="page">
  <LanguageChoice />

  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  {#if done}
    <p class="ok" role="status">
      {done.deleted
        ? t(`${done.v} removed from Credential Manager`, `${done.v} dihapus dari Credential Manager`)
        : t(`${done.v} saved in Credential Manager`, `${done.v} tersimpan di Credential Manager`)}
    </p>
    {#if !done.deleted && store.current}
      <button class="small" onclick={() => (store.view = "conversation")}>{t("Back to", "Kembali ke")} {folderName(store.current)}</button>
    {/if}
  {/if}

  <h2>API key</h2>
  <p class="muted">
    {#if store.info?.key_store}
      {t(
        "Keys are stored in Windows Credential Manager and given to a worker when its task starts. Existing environment variables still come first. Mandor never shows a stored key.",
        "Key disimpan di Windows Credential Manager dan diberikan ke pekerja saat tugas mulai. Variabel environment yang sudah ada tetap dipakai lebih dulu. Mandor tidak pernah menampilkan key yang tersimpan.",
      )}
    {:else}
      {t("On this system Mandor reads API keys from environment variables only.", "Di sistem ini Mandor membaca API key dari variabel environment saja.")}
    {/if}
  </p>
  <table class="grid">
    <thead><tr><th>{t("Variable", "Variabel")}</th><th>{t("Used by", "Dipakai")}</th><th>Status</th><th></th></tr></thead>
    <tbody>
      {#each keys as k (k.var)}
        <tr>
          <td class="mono">{k.var}</td>
          <td class="muted">{k.used_by.join(", ")}</td>
          <td>
            {#if k.in_env}<span class="tag ok">environment</span>{/if}
            {#if k.stored}<span class="tag ok">{t("saved", "tersimpan")}</span>{/if}
            {#if !k.in_env && !k.stored}<span class="muted">{t("not set", "belum ada")}</span>{/if}
          </td>
          <td class="key-actions">
            {#if store.info?.key_store}
              <input
                type="password"
                autocomplete="off"
                aria-label={t(`API key for ${k.var}`, `API key untuk ${k.var}`)}
                placeholder={k.stored ? t("Replace key", "Ganti key") : t("Paste key", "Tempel key")}
                bind:value={drafts[k.var]}
              />
              <button class="small" disabled={!drafts[k.var]?.trim()} aria-label={t(`Save ${k.var}`, `Simpan ${k.var}`)} onclick={() => saveKey(k.var)}>{t("Save", "Simpan")}</button>
              {#if k.stored}
                <button class="small danger" aria-label={t(`Delete ${k.var}`, `Hapus ${k.var}`)} onclick={() => deleteKey(k.var)}>{t("Delete", "Hapus")}</button>
              {/if}
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  <Providers />

  <h2>{t("Window and tray", "Jendela dan tray")}</h2>
  <label class="check">
    <input
      type="checkbox"
      checked={store.info?.settings.keep_in_tray ?? false}
      onchange={(e) => update({ keep_in_tray: e.currentTarget.checked }, e.currentTarget, (s) => s.keep_in_tray)}
    />
    {t("Stay in the tray when the window closes, even with no running task", "Tetap di tray saat jendela ditutup, juga kalau tidak ada tugas berjalan")}
  </label>
  <p class="muted">{t("While a task runs, closing the window always hides it to the tray, so the workers keep running.", "Selama ada tugas berjalan, menutup jendela selalu menyembunyikannya ke tray, supaya pekerja tidak ikut mati.")}</p>

  <label class="check">
    <input
      type="checkbox"
      checked={!(store.info?.settings.mute_notifications ?? false)}
      onchange={(e) => update({ mute_notifications: !e.currentTarget.checked }, e.currentTarget, (s) => !s.mute_notifications)}
    />
    {t("Show Windows notifications when the window is not in front", "Tampilkan notifikasi Windows saat jendela tidak di depan")}
  </label>
  <p class="muted">{t("Mandor tells you when a task needs permission, changes wait for your approval, or a task finishes. Tasks through MCP only notify you when they need you.", "Mandor memberi tahu saat tugas butuh izin, perubahan menunggu persetujuanmu, atau tugas selesai. Tugas lewat MCP hanya memberi tahu kalau butuh kamu.")}</p>

  <h2>Codex</h2>
  <label class="check">
    <input
      type="checkbox"
      checked={store.info?.settings.codex_app_server ?? false}
      onchange={(e) => update({ codex_app_server: e.currentTarget.checked }, e.currentTarget, (s) => s.codex_app_server)}
    />
    <span>{t("Run Codex through", "Jalankan Codex lewat")} <code>codex app-server</code> ({t("experimental", "percobaan")})</span>
  </label>
  <p class="muted">
    {t(
      "Mandor talks to Codex in one session instead of one run at a time. This is the base for permission cards in the conversation. With an API key, the key is sent to Codex over stdin and kept only in Codex's memory, in a Codex folder that belongs to Mandor, so your own login and Codex settings are not touched. With a subscription login, Codex uses its own login as usual. It needs a Codex that has",
      "Mandor bicara dengan Codex dalam satu sesi, bukan sekali jalan. Ini dasar untuk kartu izin di percakapan. Dengan API key, key-nya dikirim ke Codex lewat stdin dan hanya disimpan di memori Codex, di folder Codex milik Mandor, jadi login dan pengaturan Codex-mu sendiri tidak disentuh. Dengan login langganan, Codex memakai login-nya sendiri seperti biasa. Butuh Codex yang punya",
    )} <code>codex app-server</code> ({t("tried with version 0.180", "dicoba dengan versi 0.180")}).
    {t("The variable", "Variabel")} <code>MANDOR_CODEX_APP_SERVER</code> {t("still comes first.", "tetap berlaku lebih dulu.")}
    {t(
      "Helpers with a custom provider always run through codex exec.",
      "Agen pembantu dengan provider kustom selalu berjalan lewat codex exec.",
    )}
  </p>

  <h2>{t("Experimental adapters", "Adapter eksperimental")}</h2>
  <p class="muted">
    {t(
      "These adapters are built from documentation and have not been tried with the real CLI. Turn one on only if you want to try it. The variable",
      "Adapter ini dibangun dari dokumentasi dan belum dicoba dengan CLI asli. Nyalakan hanya kalau kamu mau mencobanya. Variabel",
    )} <code>MANDOR_EXPERIMENTAL</code> {t("still comes first.", "tetap berlaku lebih dulu.")}
  </p>
  {#each experimental as [cli, name] (cli)}
    <label class="check">
      <input
        type="checkbox"
        checked={store.info?.settings.experimental.includes(cli) ?? false}
        onchange={(e) => toggleExperimental(cli, e.currentTarget)}
      />
      {name}
    </label>
  {/each}

  <h2>{t("About", "Tentang")}</h2>
  <dl>
    <dt>{t("Version", "Versi")}</dt><dd class="mono">{store.info?.version ?? "?"}</dd>
    <dt>{t("Data folder", "Folder data")}</dt><dd class="mono">{store.info?.data_dir ?? t("not found", "tidak ditemukan")}</dd>
    <dt>{t("ToS table checked", "Tabel ToS dicek")}</dt><dd class="mono">{store.info?.policy_checked_on ?? "?"}</dd>
  </dl>
  <p class="muted">{t("The data folder is shared by the app and the", "Folder data dipakai bersama oleh app dan perintah")} <code>mandor</code>{t(" command. Teams are stored there, not in the repo.", ". Tim disimpan di sana, bukan di repo.")}</p>
  <button onclick={() => (store.showFirstRun = true)}>{t("Show the first check again", "Tampilkan lagi pemeriksaan awal")}</button>

  <h2>Update</h2>
  <p class="muted">
    {t(
      "Mandor checks the latest release on GitHub when it opens and every 6 hours. If there is a new version, a notice appears at the top of the window with the buttons Update now and Later. Mandor only installs updates signed with Mandor's release key.",
      "Mandor mengecek rilis terbaru di GitHub saat dibuka dan setiap 6 jam. Kalau ada versi baru, muncul pemberitahuan di atas jendela dengan tombol Update sekarang atau Nanti. Mandor hanya mau memasang update yang ditandatangani dengan kunci rilis Mandor.",
    )}
  </p>
  <div class="update-row">
    <button onclick={() => updater.check()} disabled={updater.checking || updater.installing}>
      {updater.checking ? t("Checking…", "Mengecek…") : t("Check for updates now", "Cek update sekarang")}
    </button>
    {#if updater.last?.state === "up_to_date"}
      <span class="ok">{t("You have the latest version", "Kamu sudah memakai versi terbaru")} ({updater.last.current}).</span>
    {:else if updater.last?.state === "available"}
      <span class="ok">{t(`Mandor ${updater.last.version} is available.`, `Mandor ${updater.last.version} tersedia.`)}</span>
      {#if updater.dismissed === updater.last.version}
        <button class="small primary" onclick={() => (updater.dismissed = null)}>{t("Show", "Tampilkan")}</button>
      {/if}
    {:else if updater.last?.state === "off"}
      <span class="muted">{updater.last.reason}</span>
    {:else if updater.last?.state === "failed"}
      <span class="bad">{updater.last.message}</span>
    {/if}
  </div>
</div>

<style>
  h2 { margin-top: 24px; }
  h2:first-of-type { margin-top: 0; }
  .key-actions { display: flex; gap: 6px; align-items: center; }
  .key-actions input { width: 220px; }
  @media (max-width: 900px) {
    .key-actions { flex-wrap: wrap; }
    .key-actions input { width: 130px; }
  }
  .check { display: flex; gap: 8px; align-items: center; margin: 6px 0; }
  dl { display: grid; grid-template-columns: 160px 1fr; gap: 6px 16px; }
  dt { color: var(--muted); }
  dd { margin: 0; word-break: break-all; }
  .update-row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
</style>
