<script lang="ts">
  // One agent in a terminal, typed in by the user.
  import { onDestroy, onMount, tick, type Snippet } from "svelte";
  import { terminalSignal } from "./agentstatus";
  import { errorText } from "./api";
  import { store } from "./store.svelte";
  import { t } from "./i18n";
  import { terms } from "./terminal.svelte";
  import { termStatus } from "./termstate.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let {
    termKey,
    name,
    alone,
    extra,
  }: { termKey: number; name: string; alone: boolean; extra?: Snippet } = $props();

  let host: HTMLDivElement;
  let observer: ResizeObserver | null = null;
  /** One action at a time. */
  let busy = $state<"restart" | "close" | null>(null);

  const status = $derived(termStatus[termKey]);
  const signal = $derived(status ? terminalSignal(status) : null);
  const authText = $derived(
    status?.auth === "subscription"
      ? t("subscription login", "login langganan")
      : status?.auth === "api_key"
        ? "API key"
        : "",
  );
  const about = $derived(status?.cliName ? `${status.cliName} · ${authText}` : "");
  const exitText = $derived(
    status?.state !== "exited"
      ? ""
      : status.code === null
        ? t("The program stopped.", "Program berhenti.")
        : t(`The program ended (code ${status.code}).`, `Program selesai (kode ${status.code}).`),
  );
  const hint = $derived(
    alone ? t("You type here, Ctrl+` goes back", "Kamu yang mengetik, Ctrl+` kembali") : "",
  );
  const endsText = $derived(t("ends with Mandor", "berakhir bersama Mandor"));
  const closeLabel = $derived(t(`End and close ${name}`, `Akhiri dan tutup ${name}`));

  onMount(() => {
    terms.show(termKey, host);
    observer = new ResizeObserver(() => terms.fit(termKey));
    observer.observe(host);
  });

  // Another size of the letters changes how many fit.
  $effect(() => {
    void store.termSize;
    terms.fit(termKey);
  });

  onDestroy(() => observer?.disconnect());

  async function restart() {
    if (busy) return;
    busy = "restart";
    const done = terms.restart(termKey, host);
    // The button that was pressed hides while the program starts.
    terms.focus(termKey);
    try {
      await done;
      terms.focus(termKey);
    } catch (e) {
      store.error = errorText(e);
    } finally {
      busy = null;
    }
  }

  /** The tile goes away with its focus: it moves to another terminal, or to the first agent button. */
  async function close() {
    if (busy) return;
    busy = "close";
    const key = termKey;
    const project = status?.project;
    try {
      await terms.close(key);
    } catch (e) {
      store.error = errorText(e);
      return;
    } finally {
      busy = null;
    }
    await tick();
    // Ending takes a moment: focus that the user has put elsewhere in that time stays there.
    if (termStatus[key] || (document.activeElement && document.activeElement !== document.body)) return;
    const next = project ? terms.last(project) : undefined;
    if (next !== undefined) terms.focus(next);
    else document.querySelector<HTMLElement>("[data-after-close]")?.focus();
  }
</script>

<div class="wrap">
  <!-- One line with a button that is always there: the bar keeps its height, and so does the terminal. -->
  <div class="bar">
    <strong class="keep" {@attach tip(name)}>{name}</strong>
    {#if about}<span class="text muted" {@attach tip(about)}>· <span>{about}</span></span>{/if}
    {#if signal}
      <Badge tone={signal.tone}>{signal.words}</Badge>
    {/if}
    {#if exitText}<span class="text muted" {@attach tip(exitText)}>{exitText}</span>{/if}
    {#if status?.state === "running" && !status.survives}
      <span class="text muted" {@attach tip(status.note ?? endsText)}>{endsText}</span>
    {/if}
    {#if hint}<span class="text muted hint" {@attach tip(hint)}>{hint}</span>{:else}<span class="spacer"></span>{/if}
    {@render extra?.()}
    <Button small class={["keep", { waiting: !status || status.state === "starting" || status.state === "failed" || busy !== null }]} onclick={restart}>
      {status?.state === "exited" ? t("Run again", "Jalankan lagi") : t("Restart", "Mulai ulang")}
    </Button>
    <IconButton icon="close" size={14} class="keep" label={closeLabel} disabled={busy !== null} onclick={close} />
  </div>
  {#if status?.state === "failed"}
    <div class="failed">
      <Scroll>
        <div class="pad">
          <p>{status.message}</p>
          <div class="row">
            <Button variant="primary" small onclick={restart}>{t("Try again", "Coba lagi")}</Button>
            {#if !store.team && status.agent === "utama"}
              <span class="muted">{t("The terminal runs the main agent of this folder's team.", "Terminal menjalankan agen utama Tim folder ini.")}</span>
            {/if}
          </div>
        </div>
      </Scroll>
    </div>
  {/if}
  <div class="screen" bind:this={host}></div>
</div>

<style>
  /* A column, so that the screen takes the rest also without the failure box: xterm is fit
     to the host's size, which must not come from xterm itself. */
  .wrap { display: flex; flex-direction: column; height: 100%; min-width: 0; min-height: 0; }
  .bar {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 4px 8px 4px 12px;
    --control-h-sm: 26px;
    border-bottom: 1px solid var(--line);
    transition: border-color 150ms ease-out;
    font-size: var(--text-sm);
    white-space: nowrap;
    container-type: inline-size;
  }
  /* Which terminal takes the keys: one line, beside its own full cursor. */
  .wrap:focus-within .bar { border-bottom-color: var(--text); }
  .text { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .spacer { flex: 1; }
  .bar :global(.keep) { flex: none; }
  .bar :global(:where(.waiting)) { visibility: hidden; }
  /* Only the room that is left: what the bar says about the program comes first. */
  .hint { flex: 1; text-align: right; font-size: var(--text-xs); }
  /* Narrower than this, only a letter or two of it would fit. */
  @container (max-width: 800px) { .hint { visibility: hidden; } }
  .failed { display: flex; flex-direction: column; min-height: 0; margin: 12px 16px; border: 1px solid var(--bad); border-radius: var(--radius); }
  .pad { padding: 10px 12px; }
  .failed p { margin: 0 0 8px; }
  .row { display: flex; gap: 10px; align-items: center; }
  .screen { flex: 1; min-height: 0; padding: 6px 0 6px 12px; overflow: hidden; }
  .screen :global(.term-host) { width: 100%; height: 100%; }
</style>
