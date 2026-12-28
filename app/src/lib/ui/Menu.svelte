<script lang="ts">
  // Starts something; unlike a select it holds no value.
  import { DropdownMenu } from "bits-ui";
  import Icon from "./Icon.svelte";
  import Scroll from "./Scroll.svelte";
  import { tip as attachTip } from "./tip";

  let { text, label, items, onpick, tip, disabled = false, small = false }: {
    text: string;
    label: string;
    items: { id: string; label: string }[];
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
  <DropdownMenu.Trigger bind:ref={trigger} class={["ui-menu", { small }]} {@attach attachTip(tip)} {disabled} aria-label={label} onkeydown={escape}>
    <span class="ui-value">{text}</span>
    <Icon name="chevronDown" size={14} />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <!-- What was picked may take the focus; the trigger must not take it back. -->
    <DropdownMenu.Content
      class="ui-list"
      strategy="fixed"
      align="start"
      sideOffset={4}
      collisionPadding={8}
      preventScroll={false}
      onkeydown={escape}
      onCloseAutoFocus={(e) => picked && e.preventDefault()}
    >
      <Scroll>
        {#each items as item (item.id)}
          <DropdownMenu.Item class="ui-item" onSelect={() => pick(item.id)}>{item.label}</DropdownMenu.Item>
        {/each}
      </Scroll>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
