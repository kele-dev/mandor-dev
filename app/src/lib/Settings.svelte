<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { api, errorText, folderName, type CliId, type KeyStatus, type Settings } from "./api";
  import { counted, lang, t } from "./i18n";
  import { ARCHIVE_DAYS } from "./archive";
  import LanguageChoice from "./LanguageChoice.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Dot from "./ui/Dot.svelte";
  import About from "./About.svelte";
  import Programs from "./Programs.svelte";
  import Providers from "./Providers.svelte";
  import { store } from "./store.svelte";
  import { ask } from "./ui/ask.svelte";
  import { splitKeys } from "./used";
  import Select from "./ui/Select.svelte";
  import Switch from "./ui/Switch.svelte";
  import { TERM_SIZES, WINDOW_SIZES } from "./termsize";
  import Loading from "./ui/Loading.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Scroll from "./ui/Scroll.svelte";

  /** Whose key it is; the variable stands beside it. */
  const KEY_NAMES: Record<string, string> = {
    ANTHROPIC_API_KEY: "Anthropic",
    CODEX_API_KEY: "OpenAI (Codex)",
    OPENAI_API_KEY: "OpenAI",
    GEMINI_API_KEY: "Google Gemini",
    GOOGLE_GENERATIVE_AI_API_KEY: "Google Gemini (OpenCode)",
    OPENROUTER_API_KEY: "OpenRouter",
  };
  const keyName = (v: string) => KEY_NAMES[v] ?? v;

  let keys: KeyStatus[] = $state([]);
  const sorted = $derived(splitKeys(keys, store.teams.teams, store.keyFor));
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
  $effect(() => () => void (store.keyFor = null));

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
      title: t(`Remove the stored ${keyName(v)} key?`, `Hapus key ${keyName(v)} yang tersimpan?`),
      text: t(
        "It is removed from Credential Manager. You will need the key again from the provider.",
        "Key dihapus dari Credential Manager. Kamu perlu mengambil key-nya lagi dari penyedia.",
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

  let quickKeys: string[] = $state([]);
  let quickProblem: string | null = $state(null);
  /** What was picked last, also when it could not be kept. */
  let quickKey = $state("");
  $effect(() => {
    void lang();
    untrack(() => {
      quickKey = store.info?.settings.quick_task ?? "";
      void api.quickKeys().then((q) => {
        quickKeys = q.keys;
        quickProblem = quickKey && !q.works ? t(`Another program already uses ${quickKey}. Choose another shortcut`, `${quickKey} sudah dipakai program lain. Pilih tombol pintas lain`) : null;
      }, () => {});
    });
  });
  async function setQuick(key: string) {
    const previous = quickKey;
    quickKey = key;
    quickProblem = null;
    try {
      await store.saveSettings({ quick_task: key || null });
    } catch (e) {
      quickKey = store.info?.settings.quick_task ?? previous;
      quickProblem = errorText(e);
    }
  }

  function toggleExperimental(cli: CliId, on: boolean) {
    const list = store.info?.settings.experimental ?? [];
    void update({ experimental: on ? [...list.filter((c) => c !== cli), cli] : list.filter((c) => c !== cli) });
  }
</script>

{#snippet pair(label: string, hint: string, id: string, control: Snippet)}
  <div class="row">
    <div class="words">{label}<span class="hint" id={id}>{hint}</span></div>
    {@render control()}
  </div>
{/snippet}

{#snippet keyRow(k: KeyStatus)}
  <div class="row">
    <div class="words">
      {#if store.info?.key_store}
        <Label for="key-{k.var}">{keyName(k.var)}</Label>
      {:else}
        {keyName(k.var)}
      {/if}
      <span class="hint">
        {#if k.stored}<Dot tone="ok" /> {t("saved", "tersimpan")}{" · "}{/if}{#if k.in_env}<Dot tone="ok" /> environment{" · "}{/if}{#if !k.in_env && !k.stored}{t("not set", "belum ada")}{" · "}{/if}{k.used_by.join(", ")}{" · "}{k.var}
      </span>
    </div>
    {#if store.info?.key_store}
      <div class="key">
        <Input
          id="key-{k.var}"
          type="password"
          autocomplete="off"
          placeholder={k.stored ? t("Replace key", "Ganti key") : t("Paste key", "Tempel key")}
          bind:value={drafts[k.var]}
        />
        {#if drafts[k.var]?.trim()}
          <Button variant="primary" aria-label={t(`Save ${keyName(k.var)}`, `Simpan ${keyName(k.var)}`)} onclick={() => saveKey(k.var)}>{t("Save", "Simpan")}</Button>
        {:else if k.stored}
          <Button variant="danger" aria-label={t(`Delete ${keyName(k.var)}`, `Hapus ${keyName(k.var)}`)} onclick={() => deleteKey(k.var)}>{t("Delete", "Hapus")}</Button>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<Scroll fill>
  <div class="page">
    <div class="group"><div class="row"><LanguageChoice /></div></div>

    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if done}
      <p class="ok" role="status">
        {done.deleted
          ? t(`The ${keyName(done.v)} key was removed from Credential Manager`, `Key ${keyName(done.v)} dihapus dari Credential Manager`)
          : t(`The ${keyName(done.v)} key is saved in Credential Manager`, `Key ${keyName(done.v)} tersimpan di Credential Manager`)}
        {#if !done.deleted && store.current}
          <Button small onclick={() => (store.view = "conversation")}>{t("Back to", "Kembali ke")} {folderName(store.current)}</Button>
        {/if}
      </p>
    {/if}

    <Programs />

    <h2 class="group-title">API key</h2>
    {#if keys.length}
      <div class="group">{#each sorted.first as k (k.var)}{@render keyRow(k)}{/each}</div>
      {#if sorted.rest.length}
        <Fold class="others" title={t("Other providers", "Penyedia lain")}>
          <div class="group">{#each sorted.rest as k (k.var)}{@render keyRow(k)}{/each}</div>
        </Fold>
      {/if}
    {:else if !error}
      <Loading text={t("Loading…", "Memuat…")} />
    {/if}
    <p class="hint foot">
      {#if store.info?.key_store}
        {t(
          "Kept in Windows Credential Manager and given to an agent when its task starts. Environment variables come first. Mandor never shows a stored key.",
          "Disimpan di Windows Credential Manager dan diberikan ke agen saat tugas mulai. Variabel environment dipakai lebih dulu. Mandor tidak pernah menampilkan key yang tersimpan.",
        )}
      {:else}
        {t("On this system Mandor reads API keys from environment variables only.", "Di sistem ini Mandor membaca API key dari variabel environment saja.")}
      {/if}
    </p>

    <Providers />

    <h2 class="group-title">{t("Window", "Jendela")}</h2>
    <div class="group">
      {#snippet zoom()}
        <Select
          label={t("Size of the window's text", "Ukuran tulisan di jendela")}
          describedby="zoom-hint"
          value={String(store.windowSize)}
          options={WINDOW_SIZES.map((n) => ({ value: String(n), label: `${n}%` }))}
          onchange={(n) => store.setWindowSize(Number(n))}
        />
      {/snippet}
      {@render pair(t("Size of the text", "Ukuran tulisan"), t("Also with Ctrl and + or -. Ctrl+0 is the usual size.", "Bisa juga dengan Ctrl dan + atau -. Ctrl+0 untuk ukuran biasa."), "zoom-hint", zoom)}
      {#snippet size()}
        <Select
          label={t("Size of the letters in the terminals", "Ukuran huruf di terminal")}
          describedby="term-size-hint"
          value={String(store.termSize)}
          options={TERM_SIZES.map((px) => ({ value: String(px), label: `${px} px` }))}
          onchange={(px) => store.setTermSize(Number(px))}
        />
      {/snippet}
      {@render pair(t("Letters in the terminals", "Ukuran huruf terminal"), t("Also with Ctrl and the mouse wheel in the Terminal tab.", "Bisa juga dengan Ctrl dan roda mouse di tab Terminal."), "term-size-hint", size)}
      {#snippet days()}
        <Select
          label={t("Archive finished tasks", "Arsipkan tugas selesai")}
          describedby="archive-hint"
          value={String(store.archiveDays)}
          options={ARCHIVE_DAYS.map((n) => ({ value: String(n), label: n ? t(`after ${counted(n, "day", "days")}`, `setelah ${n} hari`) : t("never", "tidak pernah") }))}
          onchange={(n) => store.setArchiveDays(Number(n))}
        />
      {/snippet}
      {@render pair(t("Archive finished tasks", "Arsipkan tugas selesai"), t("They only leave the sidebar's list. The search finds them, and the right mouse button brings them back.", "Hanya keluar dari daftar di sidebar. Tetap bisa dicari, dan klik kanan untuk mengembalikannya."), "archive-hint", days)}
      <div class="row" data-editors>
        <div class="words">{t("Open files in", "Buka file di")}<span class="hint" id="editor-hint">{store.editors.length
          ? t("With the right mouse button or Ctrl and a click on a file in an answer, a card or a diff.", "Dengan klik kanan, atau Ctrl dan klik, di file dalam jawaban, kartu, atau diff.")
          : t("No editor found. Mandor knows VS Code, Cursor, Windsurf, Zed, Sublime Text and Notepad++.", "Belum ada editor yang ditemukan. Mandor mengenal VS Code, Cursor, Windsurf, Zed, Sublime Text, dan Notepad++.")}</span></div>
        {#if store.editor}
          <Select
            label={t("Open files in", "Buka file di")}
            describedby="editor-hint"
            value={store.editor.id}
            options={store.editors.map((e) => ({ value: e.id, label: e.name }))}
            onchange={(id) => void update({ editor: id })}
          />
        {/if}
      </div>
      <div class="row">
        <div class="words">{t("Quick task from any program", "Tugas cepat dari program apa pun")}<span class="hint" id="quick-hint">{t("A shortcut opens a small box: write a task, press Enter, and go on. While Mandor is open or beside the clock.", "Satu tombol pintas membuka kotak kecil: tulis tugasnya, tekan Enter, lalu lanjut. Selama Mandor terbuka atau ada di dekat jam.")}</span>
          {#if quickProblem}<span class="hint bad" id="quick-problem" role="alert">{quickProblem}</span>{/if}
        </div>
        <Select
          label={t("Quick task from any program", "Tugas cepat dari program apa pun")}
          describedby={quickProblem ? "quick-hint quick-problem" : "quick-hint"}
          invalid={!!quickProblem}
          value={quickKey}
          options={[{ value: "", label: t("Off", "Mati") }, ...quickKeys.map((k) => ({ value: k, label: k }))]}
          onchange={(k) => void setQuick(k)}
        />
      </div>
      <div class="row">
        <Switch checked={store.info?.settings.keep_in_tray ?? false} onchange={(on) => update({ keep_in_tray: on })}>
          {t("Stay beside the clock when the window closes", "Tetap ada di dekat jam saat jendela ditutup")}
          <span class="hint">{t("While a task runs it always does, so the agents keep running.", "Selama ada tugas berjalan selalu begitu, supaya agennya tidak ikut mati.")}</span>
        </Switch>
      </div>
      <div class="row">
        <Switch checked={!(store.info?.settings.mute_notifications ?? false)} onchange={(on) => update({ mute_notifications: !on })}>
          {t("Windows notifications", "Notifikasi Windows")}
          <span class="hint">{t("When a task needs you or finishes and the window is not in front. Tasks from the main agent only when they need you.", "Saat tugas butuh kamu atau selesai dan jendela tidak di depan. Tugas dari agen utama hanya kalau butuh kamu.")}</span>
        </Switch>
      </div>
      <div class="row">
        <Switch
          checked={store.info?.settings.hide_notification_text ?? false}
          disabled={store.info?.settings.mute_notifications ?? false}
          onchange={(on) => update({ hide_notification_text: on })}
        >
          {t("Hide the task and folder in notifications", "Sembunyikan tugas dan folder di notifikasi")}
          <span class="hint">{t("For example while you share your screen.", "Misalnya saat kamu berbagi layar.")}</span>
        </Switch>
      </div>
    </div>

    <h2 class="group-title">{t("Experimental", "Eksperimental")}</h2>
    <div class="group">
      <div class="row">
        <Switch checked={store.info?.settings.codex_app_server ?? false} onchange={(on) => update({ codex_app_server: on })}>
          {t("Run Codex through", "Jalankan Codex lewat")} <code>codex app-server</code>
          <span class="hint">{t("One session instead of one run at a time, with permission cards in the conversation.", "Satu sesi, bukan sekali kerja, dengan kartu izin di percakapan.")}</span>
        </Switch>
      </div>
      {#each experimental as [cli, name] (cli)}
        <div class="row">
          <Switch checked={store.info?.settings.experimental.includes(cli) ?? false} onchange={(on) => toggleExperimental(cli, on)}>
            {name}
            <span class="hint">{t("Built from its documentation, not tried with the real CLI yet.", "Dibangun dari dokumentasinya, belum dicoba dengan CLI asli.")}</span>
          </Switch>
        </div>
      {/each}
    </div>
    <Fold class="more" title={t("More about these", "Selengkapnya")}>
      <p class="hint">
        {t(
          "With an API key, the key is sent to Codex over stdin and kept only in Codex's memory, in a Codex folder that belongs to Mandor, so your own login and Codex settings are not touched. With a subscription login, Codex uses its own login as usual. It needs a Codex that has",
          "Dengan API key, key-nya dikirim ke Codex lewat stdin dan hanya disimpan di memori Codex, di folder Codex milik Mandor, jadi login dan pengaturan Codex-mu sendiri tidak disentuh. Dengan login langganan, Codex memakai login-nya sendiri seperti biasa. Butuh Codex yang punya",
        )} <code>codex app-server</code> ({t("tried with version 0.180", "dicoba dengan versi 0.180")}).
        {t(
          "Agents with a custom provider always run through codex exec.",
          "Agen dengan penyedia sendiri selalu berjalan lewat codex exec.",
        )}
        {t("The variables", "Variabel")} <code>MANDOR_CODEX_APP_SERVER</code> {t("and", "dan")} <code>MANDOR_EXPERIMENTAL</code> {t("still come first.", "tetap berlaku lebih dulu.")}
      </p>
    </Fold>

    <About />
  </div>
</Scroll>

<style>
  .key { display: flex; gap: 6px; flex: 0 1 300px; }
  .key :global(input) { flex: 1; min-width: 0; }
  .key :global(button) { flex: none; }
  .foot { margin: 8px 14px 0; }
  .page :global(.others) { margin: 8px 0 0; }
  .page :global(.others > .ui-fold-title) { margin-left: 14px; }
  .page :global(.others > .ui-fold-content) { margin-top: 6px; }
  .page :global(.more) { margin: 8px 14px 0; color: var(--muted); font-size: var(--text-xs); }
</style>
