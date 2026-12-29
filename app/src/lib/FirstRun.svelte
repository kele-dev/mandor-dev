<script lang="ts">
  import { tick, untrack } from "svelte";
  import { CLI_NAMES, errorText } from "./api";
  import { lang, t } from "./i18n";
  import LanguageChoice from "./LanguageChoice.svelte";
  import { store } from "./store.svelte";
  import WorkerTable from "./WorkerTable.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import AgentMark from "./ui/AgentMark.svelte";
  import Dot from "./ui/Dot.svelte";
  import Loading from "./ui/Loading.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  let primary = $state<HTMLElement | null>(null);

  const installed = $derived(store.detection?.report.workers.filter((w) => w.installed) ?? []);
  const absent = $derived(store.detection?.report.workers.filter((w) => !w.installed) ?? []);
  const noAgent = $derived(!!store.detection && !installed.some((w) => w.cli === "claude" || w.cli === "codex"));
  const choices = $derived((["claude", "codex"] as const).filter((cli) => store.installable(cli)));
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
      "Mandor meneruskan tugasmu ke agen koding di komputer ini, seperti Claude Code dan Codex. Mereka bekerja di folder yang kamu pilih; kamu melihat setiap perubahan dan bisa mengurungkannya.",
    )}
  </p>
  <h2>{t("On this computer", "Di komputer ini")}</h2>
  {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
  {#if store.detection}
    {#if installed.length}
      <ul>
        {#each installed as w (w.cli)}
          {const c = $derived(found(w.cli))}
          {const signedOut = $derived((w.cli === "claude" || w.cli === "codex") && c?.saved_login === false)}
          <li>
            <AgentMark cli={w.cli} />
            <span class="name">{w.name}</span>
            <span class="muted small">{signedOut ? t("not signed in yet", "belum login") : (c?.version ?? "")}</span>
            <Dot tone={signedOut ? "warn" : "ok"} />
          </li>
        {/each}
      </ul>
    {/if}
    {#if absent.length}
      <p class="muted small">{t("Not installed", "Belum terpasang")}: {absent.map((w) => w.name).join(", ")}</p>
    {/if}
    {#if noAgent && choices.length}
      <p>{t("Mandor needs Claude Code or Codex. Choose one to install:", "Mandor butuh Claude Code atau Codex. Pilih yang mau dipasang:")}</p>
      <div class="choices">
        {#each choices as cli, i (cli)}
          <Button data-autofocus={i === 0 ? "" : undefined} onclick={() => (store.installing = cli)}><AgentMark {cli} />{t(`Install ${CLI_NAMES[cli]}`, `Pasang ${CLI_NAMES[cli]}`)}</Button>
        {/each}
      </div>
    {:else if noAgent}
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
          "These are the programs Mandor found on your computer. For each one you see which ways to sign in the provider's terms allow. Mandor reads no credentials, and a Claude subscription login is never read or stored.",
          "Ini program yang Mandor temukan di komputermu. Untuk masing-masing kamu lihat cara login mana yang diizinkan aturan penyedianya. Mandor tidak membaca isi kredensial apa pun, dan login langganan Claude tidak pernah dibaca atau disimpan.",
        )}
      </p>
      {#if store.detection}
        <WorkerTable bare report={store.detection.report} detection={store.detection} />
      {/if}
    </Fold>
  </div>
  <div class="actions">
    <Button onclick={() => done(false)}>{t("Later", "Nanti saja")}</Button>
    <Button bind:ref={primary} variant={noAgent ? undefined : "primary"} data-autofocus onclick={() => done(true)}>
      {store.current ? t("Continue", "Lanjutkan") : t("Choose a project folder", "Pilih folder proyek")}
    </Button>
  </div>
</Dialog>

<style>
  h2 { margin: 16px 0 8px; }
  ul { list-style: none; margin: 0 0 8px; }
  ul { padding: 6px 14px; background: var(--panel); border-radius: var(--radius); }
  li { display: flex; gap: 10px; align-items: center; min-height: 32px; font-size: var(--text-sm); }
  .name { flex: 1; }
  .small:not(button) { font-size: var(--text-xs); }
  .choices { display: flex; flex-wrap: wrap; gap: 8px; margin: 10px 0; }
  .choices :global(button) { display: inline-flex; gap: 8px; align-items: center; }
  .rules { margin-top: 12px; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
