<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorText, folderName, type CliId, type KeyStatus, type Settings } from "./api";
  import { counted, lang, t } from "./i18n";
  import { ARCHIVE_DAYS } from "./archive";
  import LanguageChoice from "./LanguageChoice.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import Providers from "./Providers.svelte";
  import { store } from "./store.svelte";
  import { ask } from "./ui/ask.svelte";
  import Select from "./ui/Select.svelte";
  import Switch from "./ui/Switch.svelte";
  import { TERM_SIZE, TERM_SIZES } from "./termsize";
  import Loading from "./ui/Loading.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Scroll from "./ui/Scroll.svelte";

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
    const sure = await ask({
      title: t(`Remove the stored ${v} key?`, `Hapus key ${v} yang tersimpan?`),
      text: t(
        "It is removed from Credential Manager. You will need the key again from the provider.",
        "Key dihapus dari Credential Manager. Kamu perlu mengambil key-nya lagi dari provider.",
      ),
      action: t("Remove key", "Hapus key"),
      danger: true,
    });
    if (!sure) return;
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

  async function update(patch: Partial<Settings>) {
    error = null;
    try {
      await store.saveSettings(patch);
    } catch (e) {
      error = errorText(e);
    }
  }

  function toggleExperimental(cli: CliId, on: boolean) {
    const list = store.info?.settings.experimental ?? [];
    void update({ experimental: on ? [...list.filter((c) => c !== cli), cli] : list.filter((c) => c !== cli) });
  }
</script>

<Scroll fill>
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
        <Button small onclick={() => (store.view = "conversation")}>{t("Back to", "Kembali ke")} {folderName(store.current)}</Button>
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
    {#if keys.length}
      <ul class="entries">
        {#each keys as k (k.var)}
          <li>
            <div class="info">
              <div>
                {#if store.info?.key_store}
                  <Label for="key-{k.var}"><code>{k.var}</code></Label>
                {:else}
                  <code>{k.var}</code>
                {/if}
                {#if k.in_env}<span class="tag"><Dot tone="ok" /> environment</span>{/if}
                {#if k.stored}<span class="tag"><Dot tone="ok" /> {t("saved", "tersimpan")}</span>{/if}
                {#if !k.in_env && !k.stored}<span class="muted unset"><Dot tone="muted" /> {t("not set", "belum ada")}</span>{/if}
              </div>
              <div class="muted used">{t("Used by", "Dipakai")}: {k.used_by.join(", ")}</div>
            </div>
            {#if store.info?.key_store}
              <div class="buttons">
                <Input
                  id="key-{k.var}"
                  type="password"
                  autocomplete="off"
                  placeholder={k.stored ? t("Replace key", "Ganti key") : t("Paste key", "Tempel key")}
                  bind:value={drafts[k.var]}
                />
                <Button disabled={!drafts[k.var]?.trim()} aria-label={t(`Save ${k.var}`, `Simpan ${k.var}`)} onclick={() => saveKey(k.var)}>{t("Save", "Simpan")}</Button>
                {#if k.stored}
                  <Button variant="danger" aria-label={t(`Delete ${k.var}`, `Hapus ${k.var}`)} onclick={() => deleteKey(k.var)}>{t("Delete", "Hapus")}</Button>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if !error}
      <Loading text={t("Loading…", "Memuat…")} />
    {/if}

    <Providers />

    <h2>Terminal</h2>
    <div class="size">
      <span>{t("Size of the letters", "Ukuran huruf")}</span>
      <Select
        label={t("Size of the letters in the terminals", "Ukuran huruf di terminal")}
        describedby="term-size-hint"
        value={String(store.termSize)}
        options={TERM_SIZES.map((size) => ({ value: String(size), label: size === TERM_SIZE ? `${size} px (${t("usual", "biasa")})` : `${size} px` }))}
        onchange={(size) => store.setTermSize(Number(size))}
      />
      <span class="mono sample" style:font-size={`${store.termSize}px`} aria-hidden="true">npm test</span>
    </div>
    <p class="muted" id="term-size-hint">{t("For every terminal and worker panel. In the Terminal tab, Ctrl and the mouse wheel change it too.", "Berlaku untuk semua terminal dan panel pekerja. Di tab Terminal, Ctrl dan roda mouse juga mengubahnya.")}</p>

    <h2>{t("Archive", "Arsip")}</h2>
    <div class="size">
      <span>{t("Archive finished tasks", "Arsipkan tugas selesai")}</span>
      <Select
        label={t("Archive finished tasks", "Arsipkan tugas selesai")}
        describedby="archive-hint"
        value={String(store.archiveDays)}
        options={ARCHIVE_DAYS.map((days) => ({ value: String(days), label: days ? t(`after ${counted(days, "day", "days")}`, `setelah ${days} hari`) : t("never", "tidak pernah") }))}
        onchange={(days) => store.setArchiveDays(Number(days))}
      />
    </div>
    <p class="muted" id="archive-hint">{t("An archived task only leaves the list in the sidebar: it stays in the conversation, and the search finds it. A task that needs you or has changes you have not applied is never archived. The right mouse button on a task archives it or brings it back.", "Tugas yang diarsipkan hanya keluar dari daftar di sidebar: tugasnya tetap ada di percakapan dan bisa dicari. Tugas yang menunggu kamu atau punya perubahan yang belum diterapkan tidak pernah diarsipkan. Klik kanan pada tugas untuk mengarsipkan atau mengembalikannya.")}</p>

    <h2>{t("Window and tray", "Jendela dan tray")}</h2>
    <Switch checked={store.info?.settings.keep_in_tray ?? false} onchange={(on) => update({ keep_in_tray: on })}>
      {t("Stay in the tray when the window closes, even with no running task", "Tetap di tray saat jendela ditutup, juga kalau tidak ada tugas berjalan")}
    </Switch>
    <p class="muted">{t("While a task runs, closing the window always hides it to the tray, so the workers keep running.", "Selama ada tugas berjalan, menutup jendela selalu menyembunyikannya ke tray, supaya pekerja tidak ikut mati.")}</p>

    <Switch checked={!(store.info?.settings.mute_notifications ?? false)} onchange={(on) => update({ mute_notifications: !on })}>
      {t("Show Windows notifications when the window is not in front", "Tampilkan notifikasi Windows saat jendela tidak di depan")}
    </Switch>
    <Switch
      checked={store.info?.settings.hide_notification_text ?? false}
      disabled={store.info?.settings.mute_notifications ?? false}
      onchange={(on) => update({ hide_notification_text: on })}
    >
      {t("Hide the task and folder in notifications, for example while you share your screen", "Sembunyikan tugas dan folder di notifikasi, misalnya saat kamu berbagi layar")}
    </Switch>
    <p class="muted">{t("Mandor tells you when a task needs permission, changes wait for your approval, or a task finishes. Tasks through MCP only notify you when they need you.", "Mandor memberi tahu saat tugas butuh izin, perubahan menunggu persetujuanmu, atau tugas selesai. Tugas lewat MCP hanya memberi tahu kalau butuh kamu.")}</p>

    <h2>Codex</h2>
    <Switch checked={store.info?.settings.codex_app_server ?? false} onchange={(on) => update({ codex_app_server: on })}>
      {t("Run Codex through", "Jalankan Codex lewat")} <code>codex app-server</code> ({t("experimental", "percobaan")})
    </Switch>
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
      <Switch checked={store.info?.settings.experimental.includes(cli) ?? false} onchange={(on) => toggleExperimental(cli, on)}>
        {name}
      </Switch>
    {/each}
  </div>
</Scroll>

<style>
  h2 { margin-top: 24px; }
  h2:first-of-type { margin-top: 0; }
  /* As wide in every row, so that the fields stand under each other. */
  .entries .buttons { flex: 0 1 380px; flex-wrap: nowrap; }
  .buttons :global(input) { flex: 1; min-width: 0; }
  .buttons :global(button) { flex: none; }
  .size { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
  .sample { line-height: 32px; }
  .unset { margin-left: 6px; }
  .used { font-size: var(--text-xs); }
  .page :global(.ui-toggle) { margin: 6px 0; }
</style>
