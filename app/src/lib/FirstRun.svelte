<script lang="ts">
  import { tick, untrack } from "svelte";
  import { errorText } from "./api";
  import { lang, t } from "./i18n";
  import LanguageChoice from "./LanguageChoice.svelte";
  import { store } from "./store.svelte";
  import WorkerTable from "./WorkerTable.svelte";
  import Icon from "./ui/Icon.svelte";
  import { modal } from "./ui/modal";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  let primary: HTMLButtonElement | undefined = $state();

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

<div class="modal-back">
  <div
    class="modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="first-run-title"
    {@attach (node) => modal(node, { onEscape: () => done(false) })}
  >
    <LanguageChoice />
    <h1 id="first-run-title">{t("Welcome to Mandor", "Selamat datang di Mandor")}</h1>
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
            <span class="ok" aria-hidden="true"><Icon name="check" size={14} /></span> {w.name} <span class="muted mono">{c?.version ?? ""}</span>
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
      <p class="muted">{t("Checking…", "Memeriksa…")}</p>
    {/if}
    {#if noAgent || store.detectError}
      <button class="small" disabled={store.detecting} onclick={checkAgain}>{t("Check again", "Periksa lagi")}</button>
    {/if}
    <details>
      <summary>{t("Login modes and rules", "Mode login dan aturannya")}</summary>
      <p class="muted">
        {t(
          "These are the CLIs Mandor found on your computer. Each pair of CLI and login mode is marked as allowed or refused according to the ToS table. Mandor reads no credentials, and a Claude subscription login is never read or stored.",
          "Ini CLI yang Mandor temukan di komputermu. Tiap pasangan CLI dan mode login ditandai boleh atau ditolak menurut tabel ToS. Mandor tidak membaca isi kredensial apa pun, dan login langganan Claude tidak pernah dibaca atau disimpan.",
        )}
      </p>
      {#if store.detection}
        <WorkerTable report={store.detection.report} detection={store.detection} />
      {/if}
    </details>
    <div class="actions">
      <button onclick={() => done(false)}>{t("Later", "Nanti saja")}</button>
      <button bind:this={primary} class="primary" data-autofocus onclick={() => done(true)}>
        {store.current ? t("Continue", "Lanjutkan") : t("Choose a project folder", "Pilih folder proyek")}
      </button>
    </div>
  </div>
</div>

<style>
  h2 { margin-top: 12px; }
  ul { list-style: none; margin: 0 0 6px; padding: 0; }
  li { display: flex; flex-wrap: wrap; gap: 2px 6px; align-items: center; }
  .small { font-size: var(--text-xs); }
  details { margin-top: 12px; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
