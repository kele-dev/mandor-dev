<script lang="ts" module>
  // Where the focus was before the menu. Shared, so that a menu opened over another one still knows it.
  let origin: HTMLElement | null = null;
</script>

<script lang="ts">
  // The menu on the right button. The caller puts the trigger's props on an element it has already.
  import { ContextMenu } from "bits-ui";
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import Scroll from "./Scroll.svelte";

  let { items, onpick, label, children }: {
    items: ({ id: string; label: string; danger?: boolean } | "line")[];
    onpick: (id: string) => void;
    label: string;
    children: Snippet<[HTMLAttributes<HTMLElement>]>;
  } = $props();

  let open = $state(false);
  let content = $state<HTMLElement | null>(null);
  /** Opened and used with the pointer so far: then no focus ring, as in any menu of the system. */
  let pointer = $state(false);
  let picked = false;

  const back = () => origin?.isConnected && origin.focus();

  function trigger(props: Record<string, unknown>): HTMLAttributes<HTMLElement> {
    // Not its tabindex and disabled: the element keeps its own.
    const { tabindex: _, disabled: __, ...rest } = props;
    const show = rest.oncontextmenu as (e: unknown) => void;
    return {
      ...rest,
      // The right button leaves the focus where it is.
      onpointerdown: (e: PointerEvent) => e.button === 2 && e.preventDefault(),
      oncontextmenu: (e: MouseEvent) => {
        const active = document.activeElement as HTMLElement | null;
        if (!active?.closest('[role="menu"]')) origin = active;
        picked = false;
        // Shift+F10 and the menu key have no button: open at the element that has the focus.
        pointer = e.button === 2;
        if (pointer) return show(e);
        const r = (e.target as Element).getBoundingClientRect();
        e.preventDefault();
        show({ clientX: r.left + 24, clientY: r.bottom, preventDefault() {} });
      },
      onkeydown: escape,
    };
  }

  // Stopped on the element, before the listeners on window: they would cancel a task.
  function escape(e: KeyboardEvent) {
    pointer = false;
    if (e.key !== "Escape" || !open) return;
    e.preventDefault();
    e.stopPropagation();
    open = false;
    back();
  }

  // What was picked may move the focus or ask a question: it gets the focus back first, then acts.
  function pick(id: string) {
    picked = true;
    back();
    onpick(id);
  }

  function closed(e: Event) {
    e.preventDefault();
    const active = document.activeElement;
    // Elsewhere means that someone has taken it meanwhile.
    if (!picked && (active === document.body || content?.contains(active))) back();
  }

  function opened(e: Event) {
    if (pointer) return;
    e.preventDefault();
    content?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  }
</script>

<ContextMenu.Root bind:open>
  <ContextMenu.Trigger>
    {#snippet child({ props })}
      {@render children(trigger(props))}
    {/snippet}
  </ContextMenu.Trigger>
  <ContextMenu.Portal>
    <ContextMenu.Content
      bind:ref={content}
      class="ui-list ui-context"
      data-pointer={pointer ? "" : undefined}
      aria-label={label}
      strategy="fixed"
      collisionPadding={8}
      preventScroll={false}
      onkeydown={escape}
      onOpenAutoFocus={opened}
      onCloseAutoFocus={closed}
    >
      <Scroll>
        {#each items as item, i (item === "line" ? i : item.id)}
          {#if item === "line"}
            <ContextMenu.Separator class="ui-line" />
          {:else}
            <ContextMenu.Item class={["ui-item", { danger: item.danger }]} onSelect={() => pick(item.id)}>
              <span class="ui-value">{item.label}</span>
            </ContextMenu.Item>
          {/if}
        {/each}
      </Scroll>
    </ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
