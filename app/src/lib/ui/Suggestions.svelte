<script lang="ts" module>
  /** The element of a suggestion, for `aria-activedescendant` of the field. */
  export const suggestionId = (list: string, index: number) => `${list}-${index}`;
</script>

<script lang="ts">
  // What can be put in a field, above it. The focus and the keys stay with the field, and so does
  // the choice of what matches: `index` says which one is highlighted.
  import { Command } from "bits-ui";
  import Icon, { type IconName } from "./Icon.svelte";
  import Scroll from "./Scroll.svelte";

  let { id, label, title, items, index, onpick }: {
    /** Of the list, for `aria-controls` of the field. */
    id: string;
    label: string;
    /** A line above them. */
    title?: string;
    /** With an icon the label is words, and the help stands at the right. */
    items: { label: string; help: string; icon?: IconName }[];
    index: number;
    onpick: (index: number) => void;
  } = $props();

  let view = $state<HTMLElement | null>(null);

  // The same label can come twice.
  const valueOf = (i: number) => `${i} ${items[i]?.label ?? ""}`;

  // Only the list scrolls, not the page round it.
  $effect(() => {
    void items;
    const at = document.getElementById(suggestionId(id, index))?.getBoundingClientRect();
    if (!view || !at) return;
    const { top, bottom } = view.getBoundingClientRect();
    if (index === 0) view.scrollTop = 0;
    else if (at.top < top) view.scrollTop -= top - at.top;
    else if (at.bottom > bottom) view.scrollTop += at.bottom - bottom;
  });
</script>

<!-- Bits UI would highlight the first one, or the one under the pointer, by itself: `index` decides. -->
<Command.Root shouldFilter={false} disablePointerSelection bind:value={() => valueOf(index), () => {}}>
  {#snippet child({ props })}
    <!-- Only a frame: not the application with a tab stop that Bits UI makes of it. A press leaves the focus in the field. -->
    <div {...props} {...{ role: "none", tabindex: undefined }} class="ui-suggest" onmousedown={(e) => e.preventDefault()}>
      {@render list()}
    </div>
  {/snippet}
</Command.Root>

{#snippet list()}
  <Command.List {id} aria-label={label}>
    {#snippet child({ props })}
      <Scroll {...props} bind:viewport={view}>
        {#if title}<div class="ui-suggest-title">{title}</div>{/if}
        <Command.Viewport>
          {#each items as item, i (i + item.label)}
            <Command.Item id={suggestionId(id, i)} value={valueOf(i)} class="ui-suggestion" onmousedown={() => onpick(i)}>
              {#if item.icon}
                <Icon name={item.icon} size={15} /><span class="words">{item.label}</span>
                {#if item.help}<span class="muted side">{item.help}</span>{/if}
              {:else}
                <span class="mono">{item.label}</span>
                {#if item.help}<span class="muted">{item.help}</span>{/if}
              {/if}
            </Command.Item>
          {/each}
        </Command.Viewport>
      </Scroll>
    {/snippet}
  </Command.List>
{/snippet}
