<script lang="ts">
  // The box for a quick task, a small window over any program (quick.rs). It knows nothing of the app: the main
  // window says what can be chosen, and sends what is written here.
  import { invoke } from "@tauri-apps/api/core";
  import { emitTo, listen } from "@tauri-apps/api/event";
  import { onMount, tick } from "svelte";
  import { mentionLabel, t } from "./i18n";
  import { applyLang } from "./i18n.svelte";
  import { DONE, HELLO, OPEN, SEND, STATE, startAt, type QuickDone, type QuickState, type QuickTask } from "./quick";
  import Button from "./ui/Button.svelte";
  import Icon from "./ui/Icon.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Label from "./ui/Label.svelte";
  import Select from "./ui/Select.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import TooltipProvider from "./ui/TooltipProvider.svelte";

  /** What a list needs under the box, so that the window does not cut it. */
  const LIST = 220;
  /** The main window answers at once, unless it hangs. */
  const PATIENCE = 10_000;
  /** How long to wait for the main window's initial STATE before offering Open Mandor. */
  const CONNECT_TIMEOUT = 4_000;

  let known = $state<QuickState | null>(null);
  let loadTimedOut = $state(false);
  let loadTimer: ReturnType<typeof setTimeout> | undefined;
  let to = $state<{ folder: string; agent: string } | null>(null);
  let text = $state("");
  let problem: string | null = $state(null);
  let sending = $state(false);
  let waiting: ReturnType<typeof setTimeout> | undefined;
  let box = $state<HTMLTextAreaElement | null>(null);
  let height = $state(0);
  let folderOpen = $state(false);
  let agentOpen = $state(false);

  const folder = $derived(known?.folders.find((f) => f.path === to?.folder));

  $effect(() => {
    if (height) void invoke("quick_height", { height: height + (folderOpen || agentOpen ? LIST : 0) });
  });

  onMount(() => {
    const ask = () => {
      if (!known && !loadTimer) {
        loadTimer = setTimeout(() => {
          loadTimer = undefined;
          if (!known) loadTimedOut = true;
        }, CONNECT_TIMEOUT);
      }
      void emitTo("main", HELLO);
      box?.focus();
    };
    const stops = [
      listen<QuickState>(STATE, async ({ payload }) => {
        clearTimeout(loadTimer);
        loadTimer = undefined;
        loadTimedOut = false;
        applyLang(payload.lang);
        known = payload;
        to = startAt(payload, to);
        await tick();
        box?.focus();
      }),
      listen<QuickDone>(DONE, ({ payload }) => {
        cancelWait();
        problem = payload.problem;
        if (problem) return;
        text = "";
        void invoke("quick_hide");
      }),
    ];
    void Promise.all(stops).then(ask);
    window.addEventListener("focus", ask);
    return () => {
      clearTimeout(loadTimer);
      loadTimer = undefined;
      cancelWait();
      window.removeEventListener("focus", ask);
      for (const s of stops) void s.then((stop) => stop());
    };
  });

  function cancelWait() {
    clearTimeout(waiting);
    waiting = undefined;
    sending = false;
  }

  const task = (): QuickTask | null => (to ? { ...to, text } : null);
  function send() {
    const now = task();
    if (!now || !text.trim() || sending) return;
    sending = true;
    problem = null;
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      waiting = undefined;
      sending = false;
      problem = t("Mandor does not answer. Look in its window whether the task is there.", "Mandor tidak menjawab. Lihat di jendelanya apakah tugasnya sudah ada.");
    }, PATIENCE);
    void emitTo("main", SEND, now);
  }
  function toMain() {
    cancelWait();
    void emitTo("main", OPEN, task());
    text = "";
    problem = null;
    void invoke("quick_to_main");
  }
  function onKey(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      leaving = true;
    } else if (e.key === "Enter" && !e.shiftKey && e.target === box) {
      e.preventDefault();
      send();
    }
  }
  /** Away once the key is up: a window that hides while a key is down can lose the next letter. */
  let leaving = false;
  function onKeyUp(e: KeyboardEvent) {
    if (e.key !== "Escape" || !leaving) return;
    leaving = false;
    void invoke("quick_hide");
  }
</script>

<svelte:window onkeydown={onKey} onkeyup={onKeyUp} />

<TooltipProvider>
  <main bind:offsetHeight={height}>
    {#if known && !known.folders.length}
      <p>{t("No folder has a team yet.", "Belum ada folder yang punya Tim.")}</p>
      <div class="row"><Button small onclick={toMain}>{t("Open Mandor", "Buka Mandor")}</Button></div>
    {:else}
      <Label class="sr-only" for="quick">{t("Quick task", "Tugas cepat")}</Label>
      <div class="prompt">
        <Textarea
          bind:ref={box}
          id="quick"
          bind:value={() => text, (v) => { text = v; problem = null; }}
          rows={Math.min(6, Math.max(1, text.split("\n").length))}
          placeholder={t("What should be done?", "Apa yang dikerjakan?")}
          aria-describedby={problem ? "quick-problem" : undefined}
        />
      </div>
      {#if problem}
        <div class="problem"><span class="bad" id="quick-problem" role="alert">{problem}</span><Button small onclick={toMain}>{t("Open in Mandor", "Buka di Mandor")}</Button></div>
      {/if}
      <div class="row">
        {#if known && folder && to}
          <Icon name="folder" size={13} />
          <Select quiet small bind:open={folderOpen} label={t("Folder", "Folder")} tip={folder.path} value={folder.path} options={known.folders.map((f) => ({ value: f.path, label: f.name }))} onchange={(path) => { to = startAt(known!, { folder: path, agent: to!.agent }); box?.focus(); }} />
          <Select quiet small bind:open={agentOpen} label={t("Who does it", "Siapa yang mengerjakan")} value={to.agent} options={folder.agents.map((a) => ({ value: a, label: `@${mentionLabel(a)}` }))} onchange={(agent) => { to = { folder: folder.path, agent }; box?.focus(); }} />
        {:else if loadTimedOut}
          <span class="bad" role="alert">{t("Main window did not answer.", "Jendela utama tidak menjawab.")}</span>
          <Button small onclick={toMain}>{t("Open Mandor", "Buka Mandor")}</Button>
        {:else if !known}
          <span class="loading" role="status"><Spinner />{t("Connecting to Mandor…", "Menghubungkan ke Mandor…")}</span>
        {/if}
        <span class="spacer"></span>
        {#if sending}<Spinner />{/if}
        <IconButton icon="send" size={15} class="send" label={t("Send (Enter)", "Kirim (Enter)")} disabled={!text.trim() || sending || !to} onclick={send} />
      </div>
    {/if}
  </main>
</TooltipProvider>

<style>
  :global(html), :global(body) { height: 100%; background: var(--panel); overflow: hidden; }
  :global(body)::after { content: ""; position: fixed; inset: 0; border: 1px solid var(--line); pointer-events: none; }
  main { display: flex; flex-direction: column; gap: 6px; padding: 12px 10px 8px 14px; }
  .prompt { border: 1px solid transparent; border-radius: var(--radius-sm); padding: 2px 6px; transition: border-color 150ms ease-out; }
  .prompt:focus-within { border-color: var(--line-input); }
  main :global(textarea) { width: 100%; padding: 2px 0; border: none; outline: none; background: transparent; resize: none; font-size: var(--text-md, 14px); line-height: 20px; box-shadow: none; }
  .row { display: flex; align-items: center; gap: 4px; min-height: 28px; color: var(--muted); }
  .loading { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-xs); }
  .spacer { flex: 1; }
  .row :global(.send) { flex: none; border-radius: 50%; background: var(--accent); color: var(--on-accent); }
  .row :global(.send:disabled) { background: var(--panel-2); color: var(--muted); }
  .problem { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: var(--text-sm); }
  .problem :global(button) { flex: none; }
  p { margin: 4px 0; font-size: var(--text-sm); }
</style>
