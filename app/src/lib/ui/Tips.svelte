<script lang="ts" module>
  // Only Tab puts the focus here by hand. A script that returns it (after a dialog or a panel) must not
  // open the tooltip, and :focus-visible cannot tell the two apart after a key press.
  let tabbed = false;
  addEventListener("keydown", (e) => (tabbed = e.key === "Tab"), true);
  addEventListener("pointerdown", () => (tabbed = false), true);
</script>

<script lang="ts">
  // One tooltip of Bits UI for all elements with `tip()`, anchored to the one it speaks of. A Bits
  // trigger would have to be a component around each of them, so the delay is counted here.
  import { Tooltip } from "bits-ui";
  import { flushSync, onDestroy, untrack } from "svelte";
  import { plain, showing, texts, watchTips } from "./tip";

  let { disabled = false }: { disabled?: boolean } = $props();

  const DELAY = 500;
  /** So soon after one has closed, the next one opens at once. */
  const SKIP = 300;

  let open = $state(false);
  let anchor = $state.raw<Element | null>(null);
  let text = $state("");
  /** Above and below the edge of a column there is no room in the window. */
  const side = $derived(anchor && anchor.getBoundingClientRect().height > innerHeight / 2 ? "right" : "bottom");

  let pending: Element | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let closedAt = -Infinity;
  /** Pressed: it stays silent until the pointer has been elsewhere. */
  let quiet: Element | null = null;
  let byFocus = false;
  /** The scroll that brings a focused element into view must not close its tooltip. */
  let revealing = false;

  function isCut(e: Element) {
    const { overflowX, overflowY } = getComputedStyle(e);
    return (overflowX !== "visible" && e.scrollWidth > e.clientWidth) || (overflowY === "hidden" && e.scrollHeight > e.clientHeight + 1);
  }

  /** Is the text in `shown`, or in what holds it up to `el`, not all to be seen? */
  function cut(shown: Element, el: Element) {
    if ([shown, ...shown.querySelectorAll("*")].some(isCut)) return true;
    for (let e = shown; e !== el && e.parentElement; e = e.parentElement) if (isCut(e.parentElement)) return true;
    return false;
  }

  function wanted(el: Element) {
    const words = plain(texts.get(el));
    if (!words || (disabled && !el.closest("[data-dialog]"))) return false;
    // Not over its own open list or menu.
    const list = "[aria-haspopup][aria-expanded=true]";
    if (el.matches(list) || el.querySelector(list)) return false;
    const own = showing(el, words).filter((e) => !e.closest(".sr-only") && e.checkVisibility({ visibilityProperty: true }));
    return !own.length || own.some((e) => cut(e, el));
  }

  function find(target: EventTarget | null) {
    for (let e = target instanceof Element ? target : null; e; e = e.parentElement) if (texts.has(e) && wanted(e)) return e;
    return null;
  }

  function hide() {
    clearTimeout(timer);
    pending = null;
    byFocus = false;
    if (open) closedAt = performance.now();
    open = false;
  }

  function show(el: Element) {
    clearTimeout(timer);
    pending = null;
    if (!el.isConnected || !wanted(el)) return hide();
    anchor = el;
    text = texts.get(el)!;
    open = true;
  }

  function over(e: PointerEvent) {
    // A button held down is a drag or a selection.
    if (e.pointerType === "touch" || e.buttons) return;
    const el = find(e.target);
    if (el && el === quiet) return;
    quiet = null;
    if (!el) {
      if (!byFocus) hide();
      return;
    }
    if (el === pending || (open && el === anchor)) return;
    byFocus = false;
    if (open || performance.now() - closedAt < SKIP) return show(el);
    hide();
    pending = el;
    timer = setTimeout(() => show(el), DELAY);
  }

  function press(e: Event) {
    quiet = find(e.target);
    hide();
  }

  // Bits UI would call preventDefault on the Escape that closes a tooltip. Closing it first, and at
  // once, leaves the key to the window as if there were no tooltip.
  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      const was = open;
      hide();
      if (was) flushSync();
    } else if (e.key === "Enter" || e.key === " " || e.key.startsWith("Arrow") || e.ctrlKey || e.metaKey) hide();
  }

  function focus(e: FocusEvent) {
    const el = tabbed ? find(e.target) : null;
    if (!el) return;
    show(el);
    byFocus = true;
    revealing = true;
    requestAnimationFrame(() => (revealing = false));
  }

  function blur(e: FocusEvent) {
    if (byFocus && anchor?.contains(e.target as Node)) hide();
  }

  function scroll(e: Event) {
    const at = pending ?? (open ? anchor : null);
    if (at && !revealing && (e.target as Node).contains(at)) hide();
  }

  function changed(el: Element) {
    queueMicrotask(() => {
      if (el === pending && !el.isConnected) hide();
      if (el !== anchor) return;
      if (!el.isConnected) {
        hide();
        anchor = null;
      } else if (open) {
        if (wanted(el)) text = texts.get(el)!;
        else hide();
      }
    });
  }

  onDestroy(watchTips(changed));

  $effect(() => {
    if (disabled) untrack(() => anchor?.closest("[data-dialog]") || hide());
  });
</script>

<svelte:window
  onpointerovercapture={over}
  onpointerout={(e) => !e.relatedTarget && !byFocus && hide()}
  onpointerdowncapture={press}
  onclickcapture={press}
  onkeydowncapture={key}
  onfocusin={focus}
  onfocusout={blur}
  onscrollcapture={scroll}
/>

<Tooltip.Root bind:open>
  <Tooltip.Portal>
    <Tooltip.Content class="ui-tip" {side} sideOffset={6} collisionPadding={8} customAnchor={anchor as HTMLElement | null} aria-hidden="true">
      <span class="ui-tip-text">{text}</span>
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
