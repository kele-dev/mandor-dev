<script lang="ts">
  // The tile of an agent that waits for a task: its text types itself like in a terminal, or a small
  // picture fits its role. Muted, with a pause button; it stops when the window is hidden and stands
  // still with reduced motion (DESIGN.md).
  import { t } from "./i18n";
  import { typed, TYPE_MS, waitingLines, type WaitingStyle } from "./waiting";
  import WaitingArt from "./ui/WaitingArt.svelte";
  import IconButton from "./ui/IconButton.svelte";

  let { name, example = null, style = "typed" }: { name: string; example?: string | null; style?: WaitingStyle } = $props();

  const KEY = "mandor.waiting.paused";

  let paused = $state(readPaused());
  let visible = $state(document.visibilityState === "visible");
  let reduced = $state(matchMedia("(prefers-reduced-motion: reduce)").matches);
  let ms = $state(0);

  const lines = $derived(waitingLines(name, example));
  const frame = $derived(typed(lines, ms));
  const animate = $derived(style === "typed" && !reduced && !paused && visible);

  function readPaused(): boolean {
    try {
      return localStorage.getItem(KEY) === "1";
    } catch {
      return false;
    }
  }

  function toggle() {
    paused = !paused;
    try {
      localStorage.setItem(KEY, paused ? "1" : "0");
    } catch {
      // The choice is only kept for the next start.
    }
  }

  $effect(() => {
    const media = matchMedia("(prefers-reduced-motion: reduce)");
    const onVisibility = () => {
      visible = document.visibilityState === "visible";
    };
    const onMotion = () => {
      reduced = media.matches;
    };
    document.addEventListener("visibilitychange", onVisibility);
    media.addEventListener("change", onMotion);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      media.removeEventListener("change", onMotion);
    };
  });

  $effect(() => {
    if (!animate) return;
    const timer = setInterval(() => {
      ms += TYPE_MS;
    }, TYPE_MS);
    return () => clearInterval(timer);
  });
</script>

<div class={["waiting", { drawn: style !== "typed" }]}>
  {#if style === "typed"}
    <div class="text mono" aria-hidden="true">
      {#each lines as line, i (i)}
        <p class={animate && i > frame.line ? "row pending" : "row"}>
          <span class="prompt">›</span>
          {#if animate && i === frame.line}
            {frame.text}<span class="cursor"></span>
          {:else}
            {line}
          {/if}
        </p>
      {/each}
    </div>
    <p class="sr-only">{lines[0]}</p>
  {:else}
    <WaitingArt art={style} still={paused} />
    <p class="ready">{lines[0]}</p>
    {#if example}<p class="hint">{lines[1]}</p>{/if}
  {/if}
  {#if !reduced}
    <div class="bar">
      <IconButton
        icon={paused ? "start" : "pause"}
        size={12}
        label={paused ? t("Play animation", "Jalankan animasi") : t("Pause animation", "Jeda animasi")}
        onclick={toggle}
      />
    </div>
  {/if}
</div>

<style>
  .waiting {
    position: relative;
    box-sizing: border-box;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    color: var(--muted);
    overflow: hidden;
  }
  .drawn { align-items: center; justify-content: center; gap: 6px; text-align: center; }
  .drawn p { margin: 0; max-width: 34ch; font-size: var(--text-xs); }
  .drawn .ready { margin-top: 6px; }
  .hint { opacity: 0.75; }
  .text {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    overflow-wrap: anywhere;
    font-size: var(--term-size, 13px);
  }
  .row { margin: 0 0 0.4em; }
  /* Kept in the layout, so the box does not change height while it types. */
  .row.pending { visibility: hidden; }
  .prompt { margin-right: 0.6em; }
  .cursor {
    display: inline-block;
    width: 0.5em;
    height: 1.1em;
    background: var(--muted);
    vertical-align: -0.2em;
  }
  /* Only when you look for it. */
  .bar { position: absolute; right: 6px; bottom: 6px; opacity: 0; transition: opacity 150ms ease-out; }
  .waiting:hover .bar, .bar:focus-within { opacity: 1; }
</style>
