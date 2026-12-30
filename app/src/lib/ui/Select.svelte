<script lang="ts" module>
  /** `short`: what a quiet one shows in place of the label once it is chosen. */
  type Option<T> = { value: T; label: string; short?: string };
  type Group<T> = { label: string; options: Option<T>[] };
</script>

<script lang="ts" generics="T extends string">
  import { Select } from "bits-ui";
  import Icon from "./Icon.svelte";
  import Scroll from "./Scroll.svelte";
  import { tip as attachTip } from "./tip";

  let { value, options, onchange, label, id, tip, disabled = false, invalid = false, describedby, small = false, quiet = false, open = $bindable(false) }: {
    value: T;
    options: (Option<T> | Group<T>)[];
    onchange: (value: T) => void;
    label: string;
    id?: string;
    tip?: string;
    disabled?: boolean;
    invalid?: boolean;
    describedby?: string;
    small?: boolean;
    /** In a bar: without a frame, and as wide as its value. */
    quiet?: boolean;
    /** Whether its list shows. */
    open?: boolean;
  } = $props();

  let trigger = $state<HTMLElement | null>(null);

  const all = $derived(options.flatMap((o) => ("options" in o ? o.options : [o])));
  const chosen = $derived(all.find((o) => o.value === value));
  const shown = $derived((quiet && chosen?.short) || (chosen?.label ?? value));

  // Stopped on the element, before the listeners on window: they would cancel a task.
  function escape(e: KeyboardEvent) {
    if (e.key !== "Escape" || !open) return;
    e.preventDefault();
    e.stopPropagation();
    open = false;
    trigger?.focus();
  }
</script>

{#snippet item(o: Option<string>)}
  <Select.Item class="ui-item" value={o.value} label={o.label}>
    {#snippet children({ selected })}
      <span>{o.label}</span>
      {#if selected}<Icon name="check" size={14} />{/if}
    {/snippet}
  </Select.Item>
{/snippet}

<Select.Root type="single" {disabled} bind:open bind:value={() => value, (v) => onchange(v as T)}>
  <Select.Trigger
    bind:ref={trigger}
    class={["ui-select", { small, quiet }]}
    {id}
    {@attach attachTip(tip)}
    aria-label={label}
    aria-invalid={invalid || undefined}
    aria-describedby={describedby}
    onkeydown={escape}
  >
    <span class="ui-value-box">
      <span class="ui-value">{shown}</span>
      <!-- As wide as the longest option, like a native select. -->
      <span class="ui-sizer" aria-hidden="true">
        {#each all as o (o.value)}<span>{o.label}</span>{/each}
      </span>
    </span>
    <Icon name="chevronDown" size={14} />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content class="ui-list" strategy="fixed" align="start" sideOffset={4} collisionPadding={8} onkeydown={escape}>
      <!-- Named to Bits UI, which scrolls the highlighted option into view in it. -->
      <Select.Viewport>
        {#snippet child({ props })}
          <Scroll {...props} style={undefined}>
            {#each options as o ("options" in o ? `group:${o.label}` : `option:${o.value}`)}
              {#if "options" in o}
                <Select.Group>
                  <Select.GroupHeading class="ui-heading">{o.label}</Select.GroupHeading>
                  {#each o.options as inner (inner.value)}{@render item(inner)}{/each}
                </Select.Group>
              {:else}
                {@render item(o)}
              {/if}
            {/each}
          </Scroll>
        {/snippet}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
