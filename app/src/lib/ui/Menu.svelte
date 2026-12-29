<script lang="ts">
  // Starts something, or turns a few options of a view on and off (`checked`); one value of many is a select.
  import { DropdownMenu } from "bits-ui";
  import Icon from "./Icon.svelte";
  import Scroll from "./Scroll.svelte";
  import type { IconName } from "./Icon.svelte";
  import { tip as attachTip } from "./tip";

  let { text, icon, label, items, onpick, tip, disabled = false, small = false }: {
    text?: string;
    /** A square button with only this icon; its name is the label. */
    icon?: IconName;
    label: string;
    items: { id: string; label: string; help?: string; checked?: boolean; disabled?: boolean }[];
    onpick: (id: string) => void;
    tip?: string;
    disabled?: boolean;
    small?: boolean;
  } = $props();

  let open = $state(false);
  let trigger = $state<HTMLElement | null>(null);
  let picked = false;

  // Stopped on the element, before the listeners on window: they would cancel a task.
  function escape(e: KeyboardEvent) {
    if (e.key !== "Escape" || !open) return;
    e.preventDefault();
    e.stopPropagation();
    open = false;
    trigger?.focus();
  }

  function pick(id: string) {
    picked = true;
    onpick(id);
  }
</script>

<DropdownMenu.Root bind:open onOpenChange={(o) => o && (picked = false)}>
  <DropdownMenu.Trigger bind:ref={trigger} class={icon ? "icon-btn" : ["ui-menu", { small }]} {@attach attachTip(tip ?? (icon && label))} {disabled} aria-label={label} onkeydown={escape}>
    {#if icon}<Icon name={icon} />{:else}<span class="ui-value">{text}</span><Icon name="chevronDown" size={14} />{/if}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <!-- What was picked may take the focus; the trigger must not take it back. -->
    <DropdownMenu.Content
      class="ui-list"
      strategy="fixed"
      align={icon ? "end" : "start"}
      sideOffset={4}
      collisionPadding={8}
      preventScroll={false}
      onkeydown={escape}
      onCloseAutoFocus={(e) => picked && e.preventDefault()}
    >
      <Scroll>
        {#each items as item (item.id)}
          {#if item.checked === undefined}
            <DropdownMenu.Item class="ui-item" disabled={item.disabled} onSelect={() => pick(item.id)}>
              <span>{item.label}{#if item.help}<span class="hint">{item.help}</span>{/if}</span>
            </DropdownMenu.Item>
          {:else}
            <DropdownMenu.CheckboxItem class="ui-item" checked={item.checked} disabled={item.disabled} onSelect={() => pick(item.id)}>
              <span>{item.label}{#if item.help}<span class="hint">{item.help}</span>{/if}</span>
              {#if item.checked}<Icon name="check" size={14} />{/if}
            </DropdownMenu.CheckboxItem>
          {/if}
        {/each}
      </Scroll>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
