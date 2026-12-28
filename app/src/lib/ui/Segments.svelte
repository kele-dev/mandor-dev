<script lang="ts" module>
  export type Segment<T extends string> = { id: T; label: string; tip?: string };
</script>

<script lang="ts" generics="T extends string">
  // One of several, side by side: tabs with their panels, or a choice. The ground of the chosen one
  // is one element that slides to it.
  import { Tabs, ToggleGroup } from "bits-ui";
  import { untrack, type Snippet } from "svelte";
  import { tip } from "./tip";

  let { items, value, onchange, label, kind, disabled = [], item, ids, small = false }: {
    items: Segment<T>[];
    value: T;
    onchange: (id: T) => void;
    label: string;
    kind: "tabs" | "choice";
    disabled?: T[];
    /** What a button shows, when that is more than its label. */
    item?: Snippet<[Segment<T>]>;
    /** Tabs only: they are `<ids>-tab-<id>` and name the panel `<ids>-panel-<id>`. */
    ids?: string;
    small?: boolean;
  } = $props();

  let frame = $state<HTMLDivElement>();
  let ground = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  let slides = $state(false);
  /** A choice has one tab stop: where the focus is, and the chosen one once it has left. */
  let focused = $state<T | null>(null);
  /** When the slide of the last choice ends. */
  let arrives = 0;

  function measure(slide: boolean) {
    const at = frame?.querySelector<HTMLElement>(`:scope > [data-value="${value}"]`);
    const next = at?.offsetWidth ? { x: at.offsetLeft, y: at.offsetTop, w: at.offsetWidth, h: at.offsetHeight } : null;
    // The same place again keeps a slide that is under way.
    if (next && ground && next.x === ground.x && next.y === ground.y && next.w === ground.w && next.h === ground.h) return;
    if (slide && ground) arrives = performance.now() + 150;
    // A dot or a number can change the size while the ground is on its way: it goes on to the new place.
    slides = !!ground && (slide || performance.now() < arrives);
    ground = next;
  }

  $effect(() => {
    void value;
    untrack(() => measure(true));
  });

  // A new size of the window, a wrapped row, another language or a number in a tab: no slide.
  $effect(() => {
    void items.length;
    if (!frame) return;
    const sizes = new ResizeObserver(() => measure(false));
    for (const el of [frame, ...frame.querySelectorAll(":scope > button")]) sizes.observe(el);
    return () => sizes.disconnect();
  });
</script>

{#snippet slider()}
  {#if ground}
    <span
      class={["seg-ground", { slides }]}
      aria-hidden="true"
      style:transform={`translate(${ground.x}px, ${ground.y}px)`}
      style:width={`${ground.w}px`}
      style:height={`${ground.h}px`}
    ></span>
  {/if}
{/snippet}

{#snippet words(i: Segment<T>)}
  {#if item}{@render item(i)}{:else}{i.label}{/if}
{/snippet}

{#if kind === "tabs"}
  <!-- The panels stay where they are in the page, so the ids and what they name are ours. -->
  <Tabs.Root bind:value={() => value, (v) => onchange(v as T)}>
    {#snippet child({ props: root })}
      <Tabs.List aria-label={label} tabindex={-1}>
        {#snippet child({ props: list })}
          <div {...root} {...list} class="seg" bind:this={frame}>
            {@render slider()}
            {#each items as i (i.id)}
              <Tabs.Trigger id={`${ids}-tab-${i.id}`} value={i.id} disabled={disabled.includes(i.id)}>
                {#snippet child({ props })}
                  <button {...props} {@attach tip(i.tip)} class={{ small }} aria-controls={`${ids}-panel-${i.id}`} tabindex={value === i.id ? 0 : -1}>
                    {@render words(i)}
                  </button>
                {/snippet}
              </Tabs.Trigger>
            {/each}
          </div>
        {/snippet}
      </Tabs.List>
    {/snippet}
  </Tabs.Root>
{:else}
  <!-- A press on the chosen one would let it go: one is always chosen. -->
  <ToggleGroup.Root type="single" bind:value={() => value, (v) => v && onchange(v as T)}>
    {#snippet child({ props: root })}
      <div
        {...root}
        class="seg"
        role="radiogroup"
        aria-label={label}
        bind:this={frame}
        onfocusout={(e) => {
          if (!frame?.contains(e.relatedTarget as Node | null)) focused = null;
        }}
      >
        {@render slider()}
        {#each items as i (i.id)}
          <ToggleGroup.Item value={i.id} disabled={disabled.includes(i.id)}>
            {#snippet child({ props })}
              <button {...props} {@attach tip(i.tip)} class={{ small }} tabindex={(focused ?? value) === i.id ? 0 : -1} onfocus={() => (focused = i.id)}>
                {@render words(i)}
              </button>
            {/snippet}
          </ToggleGroup.Item>
        {/each}
      </div>
    {/snippet}
  </ToggleGroup.Root>
{/if}
