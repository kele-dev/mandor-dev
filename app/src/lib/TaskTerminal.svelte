<script lang="ts">
  // The terminal a helper's task runs in, with one bar that says when the task ends.
  import { onDestroy, onMount } from "svelte";
  import { api, errorText } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { barView, secondsLeft, type BarButton, type TrackedTerminal } from "./taskterm";
  import { terms } from "./terminal.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";

  // The parent keys this by terminal number, so one instance shows one terminal.
  let { info, name }: { info: TrackedTerminal; name: string } = $props();

  let host: HTMLDivElement;
  let bar: HTMLDivElement;
  let observer: ResizeObserver | null = null;
  let termKey: number | undefined;

  let now = $state(Date.now());
  $effect(() => {
    if (info.state !== "counting") return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });

  const left = $derived(secondsLeft(info.seconds, info.at, Math.max(now, info.at)));
  const view = $derived(barView(info, left, name));
  // With the seconds of the event, not the running ones: screen readers hear it once.
  const said = $derived(barView(info, secondsLeft(info.seconds, info.at, info.at), name).text);

  /** The button that was pressed, until the next event. */
  let pressed = $state<{ id: BarButton["id"]; at: number } | null>(null);

  onMount(() => {
    termKey = terms.taskKey(info.terminal);
    if (termKey === undefined) return;
    const key = termKey;
    terms.show(key, host);
    observer = new ResizeObserver(() => terms.fit(key));
    observer.observe(host);
  });

  // Another size of the letters changes how many fit.
  $effect(() => {
    void store.termSize;
    if (termKey !== undefined) terms.fit(termKey);
  });

  onDestroy(() => observer?.disconnect());

  async function press(id: BarButton["id"]) {
    pressed = { id, at: info.at };
    // The button goes away or is disabled: the focus goes where the user types.
    if (termKey !== undefined) terms.focus(termKey);
    try {
      await (id === "send" ? api.taskTerminalSend(info.task_id) : api.taskTerminalHold(info.task_id));
    } catch (e) {
      pressed = null;
      store.error = errorText(e);
    }
  }

  /** The terminal takes Tab for itself; F6 is the way from it to the buttons. */
  function toBar(e: KeyboardEvent) {
    const button = e.key === "F6" ? bar.querySelector<HTMLButtonElement>("button:enabled") : null;
    if (!button) return;
    e.preventDefault();
    e.stopPropagation();
    button.focus();
  }
</script>

<!-- Not a control of its own: it only catches F6 before the terminal does. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="task-term" onkeydowncapture={toBar}>
  <div class="screen" bind:this={host}></div>
  <div class="bar" bind:this={bar}>
    <span class="text" aria-hidden="true" {@attach tip(view.text)}>{view.text}</span>
    <span class="sr-only" role="status">{said}</span>
    {#each view.buttons as b (b.id)}
      <Button
        small variant={b.primary ? "primary" : undefined}
        {@attach tip(b.title ?? t("F6 goes here from the terminal", "F6 dari terminal ke sini"))}
        aria-keyshortcuts="F6"
        disabled={pressed?.id === b.id && pressed.at === info.at}
        onclick={() => press(b.id)}>{b.label}</Button
      >
    {/each}
  </div>
</div>

<style>
  .task-term { display: flex; flex-direction: column; height: 100%; min-width: 0; min-height: 0; container-type: inline-size; }
  .screen { flex: 1; min-height: 0; padding: 4px 0 4px 10px; overflow: hidden; }
  .screen :global(.term-host) { width: 100%; height: 100%; }
  /* One height in every state, so the terminal is not resized when the words change. */
  .bar {
    flex: none;
    display: flex;
    gap: 6px;
    align-items: center;
    height: 40px;
    padding: 0 8px 0 10px;
    --control-h: 26px;
    --control-h-sm: 26px;
    border-top: 1px solid var(--line);
    background: var(--panel);
    font-size: var(--text-xs);
  }
  /* Two lines at most: a narrow tile still says the whole sentence. */
  .text {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .bar :global(button) { flex: none; }
  /* The narrow bars leave 3px around a button. */
  .bar :global(button:focus-visible) { outline-offset: 1px; }
  /* A narrow tile puts the buttons below the words; the height goes by the width alone. */
  @container (max-width: 420px) {
    .bar { flex-wrap: wrap; align-content: center; gap: 2px 6px; height: 72px; }
    .text { flex-basis: 100%; }
  }
  /* The narrowest tiles need a third line for the longest sentence. */
  @container (max-width: 300px) {
    .bar { height: 90px; }
    .text { -webkit-line-clamp: 3; line-clamp: 3; }
  }
</style>
