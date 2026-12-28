<script lang="ts">
  // The question about a folder's mandor.json. Its commands come from the repository,
  // so nothing in it is used until the user presses Use.
  import { errorText, writeModeLabel } from "./api";
  import { commandName } from "./recipient";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let busy = $state<"use" | "ignore" | null>(null);
  let failed = $state<string | null>(null);

  const file = $derived(store.projectFile);

  async function answer(useIt: boolean) {
    busy = useIt ? "use" : "ignore";
    failed = null;
    try {
      await store.answerProjectFile(useIt);
    } catch (e) {
      failed = errorText(e);
    } finally {
      busy = null;
    }
  }
</script>

{#if file}
  <div class="banner" role="region" aria-label="mandor.json">
    {#if file.error}
      <p><code>mandor.json</code> {t("in this folder cannot be used", "di folder ini tidak bisa dipakai")}: {file.error}.</p>
    {:else}
      <p>{t("This folder has a", "Folder ini punya")} <code>mandor.json</code> {t("with suggestions for tasks that write:", "dengan saran untuk tugas yang menulis:")}</p>
      <dl>
        {#if file.setup}
          <dt>{t("Setup", "Persiapan")}</dt>
          <dd><code>{file.setup}</code> <span class="muted">{t("runs in the repo copy before the agent starts", "jalan di salinan repo sebelum agen mulai")}</span></dd>
        {/if}
        {#if file.check}
          <dt>{t("Check", "Cek")}</dt>
          <dd><code>{file.check}</code> <span class="muted">{t("runs after the agent finishes", "jalan setelah agen selesai")}</span></dd>
        {/if}
        {#if file.mode}
          <dt>Mode</dt>
          <dd>{writeModeLabel(file.mode)}</dd>
        {/if}
      </dl>
      <p class="muted small">
        {t(
          "The commands come from the repo, so Mandor uses them only if you agree. You can change them later with",
          "Perintahnya berasal dari repo, jadi Mandor baru memakainya kalau kamu setuju. Bisa diubah lagi dengan",
        )}
        <code>/setup</code>, <code>/{commandName("check")}</code> {t("and", "dan")} Shift+Tab.
      </p>
    {/if}
    {#if failed}<p class="bad small" role="alert">{failed}</p>{/if}
    <div class="actions">
      {#if !file.error}
        <Button variant="primary" small disabled={busy !== null} onclick={() => answer(true)}>
          {#if busy === "use"}<Spinner />{/if}{busy === "use" ? t("Applying…", "Memakai…") : t("Use", "Pakai")}
        </Button>
      {/if}
      <Button small disabled={busy !== null} onclick={() => answer(false)}>
        {#if busy === "ignore"}<Spinner />{/if}{busy === "ignore" ? t("Saving…", "Menyimpan…") : t("Ignore", "Abaikan")}
      </Button>
    </div>
  </div>
{/if}

<style>
  .banner {
    margin: 14px 0;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    box-shadow: var(--shadow-card);
    font-size: var(--text-sm);
  }
  p { margin: 0 0 6px; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 12px; margin: 6px 0 8px; }
  dt { color: var(--muted); }
  dd { margin: 0; }
  .actions { display: flex; gap: 8px; margin-top: 6px; }
  .bad { color: var(--bad); }
  .small:not(button) { font-size: var(--text-xs); }
</style>
