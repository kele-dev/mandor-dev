<script lang="ts">
  import { tick, untrack } from "svelte";
  import { errorText } from "./api";
  import { lang, t } from "./i18n";
  import LanguageChoice from "./LanguageChoice.svelte";
  import { store } from "./store.svelte";
  import WorkerTable from "./WorkerTable.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Dot from "./ui/Dot.svelte";
  import Loading from "./ui/Loading.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  let primary = $state<HTMLElement | null>(null);

  const installed = $derived(store.detection?.report.workers.filter((w) => w.installed) ?? []);
  const absent = $derived(store.detection?.report.workers.filter((w) => !w.installed) ?? []);
  const noAgent = $derived(!!store.detection && !installed.some((w) => w.cli === "claude" || w.cli === "codex"));
  const found = (cli: string) => store.detection?.clis.find((c) => c.cli === cli);

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });

  async function checkAgain() {
    await store.detect();
    await tick();
    if (document.activeElement === document.body) primary?.focus();
  }

  async function done(start: boolean) {
    // The window is gone after showFirstRun changes.
    const pick = onPickFolder;
    try {
      await store.saveSettings({ first_run_done: true });
    } catch (e) {
      store.error = errorText(e);
    }
    store.showFirstRun = false;
    store.view = "conversation";
    await tick();
    // Before the picker: it gives focus back to this button when nothing is chosen.
    const target = store.current
      ? document.querySelector<HTMLElement>("textarea[role='combobox']")
      : document.querySelector<HTMLElement>("[data-after-forget]");
    target?.focus();
    if (start && !store.current) pick();
  }
</script>

{#snippet language()}<LanguageChoice bare />{/snippet}

<Dialog title={t("Welcome to Mandor", "Selamat datang di Mandor")} level={1} action={language} onclose={() => done(false)}>
  <p class="muted">
    {t(
      "Mandor hands your tasks to the coding agents on this computer, such as Claude Code and Codex. They work in the folder you choose; you see every change and can undo it.",
      "Mandor meneruskan tugasmu ke agen koding di komputer ini, seperti Claude Code dan Codex. Mereka bekerja di folder yang kamu pilih; kamu melihat setiap perubahan dan bisa meng-undo-nya.",
    )}
  </p>
  <h2>{t("On this computer", "Di komputer ini")}</h2>
  {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
  {#if store.detection}
    <ul>
      {#each installed as w (w.cli)}
        {const c = $derived(found(w.cli))}
        <li>
          <Dot tone={(w.cli === "claude" || w.cli === "codex") && c?.saved_login === false ? "warn" : "ok"} /> {w.name} <span class="muted mono">{c?.version ?? ""}</span>
          {#if (w.cli === "claude" || w.cli === "codex") && c && c.saved_login !== null}
            <span class="muted">· {c.saved_login ? t("signed in", "sudah login") : t("not signed in yet", "belum login")}</span>
          {/if}
        </li>
      {/each}
    </ul>
    {#if absent.length}
      <p class="muted small">{t("Not installed", "Belum terpasang")}: {absent.map((w) => w.name).join(", ")}</p>
    {/if}
    {#if noAgent}
      <p class="warn">
        {t(
          "Mandor needs Claude Code or Codex. In a terminal, install one of them:",
          "Mandor butuh Claude Code atau Codex. Di terminal, pasang salah satunya:",
        )}
      </p>
      <p><code>npm install -g @anthropic-ai/claude-code</code><br /><code>npm install -g @openai/codex</code></p>
    {/if}
  {:else if !store.detectError}
    <Loading text={t("Checking…", "Memeriksa…")} />
  {/if}
  {#if noAgent || store.detectError}
    <Button small disabled={store.detecting} onclick={checkAgain}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
  {/if}
  <div class="rules">
    <Fold title={t("Login modes and rules", "Mode login dan aturannya")}>
      <p class="muted">
        {t(
          "These are the CLIs Mandor found on your computer. Each pair of CLI and login mode is marked as allowed or refused according to the ToS table. Mandor reads no credentials, and a Claude subscription login is never read or stored.",
          "Ini CLI yang Mandor temukan di komputermu. Tiap pasangan CLI dan mode login ditandai boleh atau ditolak menurut tabel ToS. Mandor tidak membaca isi kredensial apa pun, dan login langganan Claude tidak pernah dibaca atau disimpan.",
        )}
      </p>
      {#if store.detection}
        <WorkerTable report={store.detection.report} detection={store.detection} />
      {/if}
    </Fold>
  </div>
  <div class="actions">
    <Button onclick={() => done(false)}>{t("Later", "Nanti saja")}</Button>
    <Button bind:ref={primary} variant="primary" data-autofocus onclick={() => done(true)}>
      {store.current ? t("Continue", "Lanjutkan") : t("Choose a project folder", "Pilih folder proyek")}
    </Button>
  </div>
</Dialog>

<style>
  h2 { margin-top: 12px; }
  ul { list-style: none; margin: 0 0 6px; padding: 0; }
  li { display: flex; flex-wrap: wrap; gap: 2px 6px; align-items: center; }
  .small:not(button) { font-size: var(--text-xs); }
  .rules { margin-top: 12px; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
