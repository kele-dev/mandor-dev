<script lang="ts">
  // The edge of a side column: drag it, or use the left and right arrows. A double click puts it back.
  import { tip } from "./tip";

  let { side, value, label, about, onmove, onend, onreset }: {
    /** The edge of the column that the grip is on. */
    side: "left" | "right";
    value: number;
    label: string;
    about: string;
    /** While it moves. */
    onmove: (width: number) => void;
    /** Where it was let go. */
    onend: (width: number) => void;
    onreset?: () => void;
  } = $props();

  const grows = $derived(side === "right" ? 1 : -1);
  let dragging = $state(false);

  function start(e: PointerEvent) {
    if (e.button) return;
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const from = e.clientX;
    const width = value;
    let moved = false;
    dragging = true;
    const move = (ev: PointerEvent) => {
      moved = true;
      onmove(width + grows * (ev.clientX - from));
    };
    const end = () => {
      dragging = false;
      if (moved) onend(value);
      for (const [name, f] of [["pointermove", move], ["pointerup", end], ["pointercancel", end]] as const) handle.removeEventListener(name, f as EventListener);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", end);
    handle.addEventListener("pointercancel", end);
  }

  function onkeydown(e: KeyboardEvent) {
    const step = e.key === "ArrowRight" ? 24 : e.key === "ArrowLeft" ? -24 : 0;
    if (!step) return;
    e.preventDefault();
    onend(value + grows * step);
  }
</script>

<button class={["grip", side, { dragging }]} aria-label={label} {@attach tip(about)} onpointerdown={start} {onkeydown} ondblclick={onreset}></button>

<style>
  .grip {
    padding: 0;
    border: none;
    border-radius: 0;
    box-shadow: none;
    min-height: 0;
    transform: none;
    background: transparent;
    position: absolute;
    top: 0;
    bottom: 0;
    width: 24px;
    cursor: col-resize;
    touch-action: none;
    z-index: 2;
  }
  .left { left: -12px; }
  /* Narrower: the scroll bar of the list lies beside it. */
  .right { right: -6px; width: 10px; }
  .grip::before { content: ""; position: absolute; left: calc(50% - 1px); top: 0; bottom: 0; width: 2px; border-radius: 1px; transition: background-color 150ms ease-out; }
  .grip:hover::before, .dragging::before { background: var(--line-strong); }
  .grip:focus-visible::before { background: var(--text); }
  .grip:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
</style>
