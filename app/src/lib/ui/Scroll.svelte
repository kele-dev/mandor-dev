<script lang="ts" module>
  // One observer for all blocks with a label: an answer has many, and most never overflow.
  const changed = new WeakMap<Element, () => void>();
  let sizes: ResizeObserver | undefined;

  function watchSize(els: Element[], change: () => void) {
    sizes ??= new ResizeObserver((entries) => {
      for (const run of new Set(entries.map((e) => changed.get(e.target)))) run?.();
    });
    for (const el of els) {
      changed.set(el, change);
      sizes.observe(el);
    }
    return () => {
      for (const el of els) {
        changed.delete(el);
        sizes!.unobserve(el);
      }
    };
  }
</script>

<script lang="ts">
  // What is too large for its place scrolls in here. The viewport is what scrolls: attributes and
  // events go to it, `class` and `style` to the box round it and its bars.
  import { ScrollArea } from "bits-ui";
  import type { HTMLAttributes } from "svelte/elements";

  let { axis = "y", label, fill = false, over = false, viewport = $bindable(null), class: extra, style, children, ...rest }:
    HTMLAttributes<HTMLDivElement> & {
      axis?: "y" | "both";
      /** The name of a block that nothing else makes reachable by keyboard: a tab stop only while it overflows. */
      label?: string;
      /** Takes the room that is left in a column, and what is in it is at least as high. */
      fill?: boolean;
      /** The bar lies over the content, which leaves 10 px at the right for it itself. */
      over?: boolean;
      viewport?: HTMLElement | null;
    } = $props();

  let overflows = $state(false);
  // One that has the focus keeps it, also when it no longer overflows.
  let focused = $state(false);
  // The parts of Bits UI cost time. A block with a label gets them when it overflows for the first time.
  // svelte-ignore state_referenced_locally
  let real = $state(!label);
  const box = $derived(["ui-scroll", { fill, over, plain: !real }, extra]);

  $effect(() => {
    const el = viewport;
    if (!label || !el) return;
    return watchSize([el, el.firstElementChild!], () => {
      overflows = el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight;
      if (overflows) real = true;
    });
  });

  const stop = $derived(label && (overflows || focused) ? { tabindex: 0, role: "group", "aria-label": label } : {});
</script>

{#snippet bar(orientation: "vertical" | "horizontal")}
  <!-- A press on the bar leaves the focus where it is. -->
  <ScrollArea.Scrollbar {orientation} class="ui-bar" onmousedown={(e) => e.preventDefault()}>
    <ScrollArea.Thumb class="ui-bar-thumb" />
  </ScrollArea.Scrollbar>
{/snippet}

{#if real}
  <ScrollArea.Root type="auto" class={box} {style}>
    <ScrollArea.Viewport
      onfocus={() => (focused = true)}
      onblur={() => (focused = false)}
      {...(rest as object)}
      {...stop}
      class="ui-scroll-view"
      bind:ref={viewport}
    >
      {@render children?.()}
    </ScrollArea.Viewport>
    {@render bar("vertical")}
    {#if axis === "both"}
      {@render bar("horizontal")}
      <ScrollArea.Corner />
    {/if}
  </ScrollArea.Root>
{:else}
  <div class={box} {style} bind:this={viewport}><div class={axis === "both" ? "wide" : undefined}>{@render children?.()}</div></div>
{/if}
