<script lang="ts">
  // The maker's own installer, or the program's own sign-in, run where the user can see it. An install starts
  // only with the button under its command. The login is typed by the user, in the program itself or in the
  // browser that it opens; Mandor only looks afterwards whether there is one.
  import { onDestroy, onMount, tick } from "svelte";
  import { CLI_NAMES, errorText, type CliId } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { termStatus } from "./termstate.svelte";
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import WebLink from "./ui/WebLink.svelte";
  import { webAddress } from "./web";

  let { cli, login = false, onclose }: { cli: CliId; login?: boolean; onclose: () => void } = $props();

  const MAKERS: Partial<Record<CliId, string>> = { claude: "Anthropic", codex: "OpenAI", agy: "Google" };
  const name = $derived(CLI_NAMES[cli]);
  const maker = $derived(MAKERS[cli] ?? name);
  const how = $derived(store.detection?.installers.find((i) => i.cli === cli));
  const installed = $derived(!!store.detection?.report.workers.find((w) => w.cli === cli)?.installed);
  /** What it was for is there now. */
  const there = $derived(login ? store.detection?.clis.find((c) => c.cli === cli)?.saved_login !== false : installed);

  let key = $state<number | null>(null);
  let host = $state<HTMLDivElement | null>(null);
  let error = $state<string | null>(null);
  let main = $state<HTMLElement | null>(null);
  /** The program ended, and Mandor has looked for it since. */
  let looked = $state(false);
  let observer: ResizeObserver | null = null;

  const status = $derived(key === null ? null : termStatus[key]);
  const running = $derived(status?.state === "starting" || status?.state === "running");
  const failure = $derived(error ?? (status?.state === "failed" ? status.message : null));

  async function start() {
    error = null;
    looked = false;
    try {
      const { terms } = await import("./terminal.svelte");
      if (key !== null) await terms.close(key);
      key = terms.program(cli, login);
      await tick();
      if (!host) return;
      observer?.disconnect();
      const mine = key, at = host;
      terms.show(mine, at);
      observer = new ResizeObserver(() => terms.fit(mine));
      observer.observe(at);
      // An installer may ask something: the keys go to it.
      terms.focus(mine);
    } catch (e) {
      error = errorText(e);
    }
  }

  // The press on Sign in was the start of it.
  onMount(() => {
    if (login) void start();
  });

  $effect(() => {
    if (status?.state !== "exited" || looked) return;
    void store.detect().then(async () => {
      looked = true;
      await tick();
      main?.focus();
    });
  });

  async function stop() {
    if (key === null) return;
    const { terms } = await import("./terminal.svelte");
    try {
      await terms.close(key);
      key = null;
      error = null;
    } catch (e) {
      // The session stays when it cannot be ended, so Stop does too.
      error = errorText(e);
    }
  }

  // While it runs only Stop ends it: Escape belongs to the terminal.
  function leave() {
    if (!running) onclose();
  }

  onDestroy(() => {
    observer?.disconnect();
    const mine = key;
    if (mine !== null) void import("./terminal.svelte").then(({ terms }) => terms.close(mine)).catch(() => {});
  });
</script>

<Dialog title={login ? t(`Sign in to ${name}`, `Masuk ke ${name}`) : t(`Install ${name}`, `Pasang ${name}`)} width="min(620px, calc(100vw - 48px))" onclose={leave}>
  {#if looked && there}
    <p class="done"><AgentMark {cli} />{login ? t(`You are signed in to ${name}.`, `Kamu sudah masuk ke ${name}.`) : t(`${name} is installed. You sign in yourself, in ${name}.`, `${name} sudah terpasang. Kamu masuk sendiri nanti, di ${name}.`)}</p>
  {:else if login}
    <p class="muted">
      {t(
        `You sign in yourself, in ${name} below or in the browser that it opens. Mandor neither reads nor keeps your password.`,
        `Kamu masuk sendiri, di ${name} di bawah ini atau di browser yang dibukanya. Mandor tidak membaca atau menyimpan kata sandimu.`,
      )}
    </p>
  {:else}
    <p class="muted">
      {t(
        `This is ${maker}'s own command. It installs ${name} for your Windows user only, and Mandor asks for no admin rights.`,
        `Ini perintah resmi dari ${maker}. ${name} dipasang hanya untuk akun Windows-mu, dan Mandor tidak meminta izin admin.`,
      )}
    </p>
    {#if how}
      <p class="command"><code>{how.command}</code></p>
      <p class="muted small">{t("From", "Dari")} <span class="addr">{#if webAddress(how.page)}<WebLink href={webAddress(how.page)!}>{how.page}</WebLink>{:else}{how.page}{/if}</span></p>
    {/if}
  {/if}

  {#if key !== null}<div class="screen" bind:this={host}></div>{/if}

  <p class={["small", { bad: failure || (looked && !there) }]} role="status">
    {#if failure}
      {failure}
    {:else if running}
      {login ? t("Waiting until you have signed in.", "Menunggu sampai kamu selesai masuk.") : t("Installing. This may take a few minutes.", "Sedang memasang. Ini bisa beberapa menit.")}
    {:else if status && !looked}
      {login ? t("Looking for your login…", "Mencari login-mu…") : t("Looking for it on this computer…", "Mencarinya di komputer ini…")}
    {:else if looked && !there}
      {login ? t("Mandor does not find a login yet. The last lines above say why.", "Mandor belum menemukan login-nya. Baris terakhir di atas menyebut sebabnya.") : t(`Mandor does not find ${name} yet. The last lines above say why.`, `Mandor belum menemukan ${name}. Baris terakhir di atas menyebut sebabnya.`)}
    {/if}
  </p>

  <div class="actions">
    {#if running}
      <Button variant="danger" onclick={stop}>{t("Stop", "Hentikan")}</Button>
    {:else if looked && there}
      <Button bind:ref={main} variant="primary" onclick={onclose}>{t("Done", "Selesai")}</Button>
    {:else}
      <Button onclick={onclose}>{t("Go back", "Kembali")}</Button>
      <Button bind:ref={main} variant="primary" data-autofocus disabled={(!login && !how) || (!!status && !looked && !failure)} onclick={start}>
        {#if status && !looked && !failure}<Spinner />{/if}{status ? t("Try again", "Coba lagi") : login ? t("Sign in", "Masuk") : t("Install", "Pasang")}
      </Button>
    {/if}
  </div>
</Dialog>

<style>
  .done { display: flex; gap: 10px; align-items: center; }
  .command { padding: 9px 12px; background: var(--bg); border-radius: var(--radius-sm); overflow-wrap: anywhere; user-select: text; }
  .command code { padding: 0; background: transparent; }
  .addr { overflow-wrap: anywhere; user-select: text; }
  .screen { height: 230px; margin-top: 12px; padding: 8px 4px 8px 12px; overflow: hidden; background: var(--bg); border-radius: var(--radius-sm); }
  .screen :global(.term-host) { width: 100%; height: 100%; }
  .small { min-height: 1lh; margin-top: 8px; font-size: var(--text-xs); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
</style>
