<script lang="ts">
  // The tile of an agent that waits for a task: its text types out like a terminal. Muted, with a
  // pause button; it stops when the window is hidden and stands still with reduced motion (DESIGN.md).
  import { t } from "./i18n";
  import { typed, TYPE_MS, waitingLines } from "./waiting";
  import IconButton from "./ui/IconButton.svelte";

  let { name, example = null }: { name: string; example?: string | null } = $props();

  const KEY = "mandor.waiting.paused";

  let paused = $state(readPaused());
  let visible = $state(document.visibilityState === "visible");
  let reduced = $state(matchMedia("(prefers-reduced-motion: reduce)").matches);
  let ms = $state(0);

  const lines = $derived(waitingLines(name, example));
  const frame = $derived(typed(lines, ms));
  const animate = $derived(!reduced && !paused && visible);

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

<div class="waiting">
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
  {#if !reduced}
    <div class="bar">
      <IconButton
        icon={paused ? "start" : "pause"}
        size={14}
        label={paused ? t("Play animation", "Jalankan animasi") : t("Pause animation", "Jeda animasi")}
        onclick={toggle}
      />
    </div>
  {/if}
</div>

<style>
  .waiting {
    box-sizing: border-box;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    background: var(--bg);
    color: var(--muted);
    overflow: hidden;
  }
  .text {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    overflow-wrap: anywhere;
    font-size: var(--term-size, 13px);
  }
  .row {
    margin: 0 0 0.4em;
  }
  /* Kept in the layout, so the box does not change height while it types. */
  .row.pending {
    visibility: hidden;
  }
  .prompt {
    margin-right: 0.6em;
  }
  .cursor {
    display: inline-block;
    width: 0.6em;
    height: 1.1em;
    background: var(--muted);
    vertical-align: -0.2em;
  }
  .bar {
    display: flex;
    justify-content: flex-end;
  }
</style>
