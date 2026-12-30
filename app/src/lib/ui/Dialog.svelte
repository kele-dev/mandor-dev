<script lang="ts" module>
  // What each open dialog was opened from, by its content.
  const openers = new WeakMap<Element, HTMLElement | null>();
  // The open dialogs, the topmost last: Escape is only for that one.
  const stack: symbol[] = [];
  export const dialogOpen = () => stack.length > 0;
</script>

<script lang="ts">
  // Mounted is open: the caller puts it in an {#if}.
  import { AlertDialog, Dialog } from "bits-ui";
  import { onDestroy, tick, type Snippet } from "svelte";
  import Scroll from "./Scroll.svelte";

  let { title, level = 2, width, onclose, alert = false, description, class: extra, scrolls = true, action, children }: {
    title: string;
    level?: 1 | 2;
    width?: string;
    onclose: () => void;
    /** A question that needs an answer: it is read as an alert, with `description` as its text. */
    alert?: boolean;
    description?: string;
    class?: string;
    /** False: something in it scrolls, not all of it. */
    scrolls?: boolean;
    /** Stands beside the title. */
    action?: Snippet;
    children: Snippet;
  } = $props();

  let content = $state<HTMLElement | null>(null);
  // Portal, overlay, title and description are the same parts in both.
  const Parts = $derived(alert ? AlertDialog : Dialog);

  // Opened over another dialog: that one goes or stays behind, so take over where it was opened from.
  const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const under = active?.closest("[data-dialog]");
  const opener = under ? (openers.get(under) ?? null) : active;

  $effect(() => {
    if (content) openers.set(content, opener);
  });

  const me = Symbol();
  stack.push(me);

  onDestroy(() => {
    stack.splice(stack.indexOf(me), 1);
    // The page behind stays inert until this update ends, and an inert element refuses focus.
    void tick().then(() => {
      if (opener?.isConnected && document.activeElement === document.body) opener.focus();
    });
  });

  function focusFirst(e: Event) {
    e.preventDefault();
    void tick().then(() => {
      const target =
        content?.querySelector<HTMLElement>("[data-autofocus]") ??
        content?.querySelector<HTMLElement>(
          'button:not(:disabled), [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
        ) ??
        content;
      target?.focus();
    });
  }

  // Stopped here, on the body, before the listeners on window: they would cancel a task.
  // A list or menu inside the dialog has already taken its own Escape.
  function escape(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented || stack.at(-1) !== me) return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }
</script>

<svelte:body onkeydown={escape} />

{#snippet heading()}
  <Dialog.Title {level}>
    {#snippet child({ props })}
      <svelte:element this={`h${level}`} {...props}>{title}</svelte:element>
    {/snippet}
  </Dialog.Title>
{/snippet}

{#snippet body()}
  {#if action}
    <div class="modal-top">{@render heading()}{@render action()}</div>
  {:else}
    {@render heading()}
  {/if}
  {#if description}
    <Dialog.Description>
      {#snippet child({ props })}
        <Scroll class="ui-question"><p {...props}>{description}</p></Scroll>
      {/snippet}
    </Dialog.Description>
  {/if}
  {@render children()}
{/snippet}

<Parts.Root bind:open={() => true, () => {}}>
  <Dialog.Portal>
    <!-- A click beside the dialog must not move the focus to the body. -->
    <Dialog.Overlay class="modal-back" onpointerdown={(e) => e.preventDefault()} />
    <Parts.Content
      bind:ref={content}
      class={["modal", extra]}
      style={width ? `width: ${width}` : undefined}
      data-dialog
      preventScroll={false}
      escapeKeydownBehavior="ignore"
      interactOutsideBehavior="ignore"
      onOpenAutoFocus={focusFirst}
      onCloseAutoFocus={(e) => e.preventDefault()}
    >
      {#if scrolls}
        <Scroll><div class="modal-body">{@render body()}</div></Scroll>
      {:else}
        {@render body()}
      {/if}
    </Parts.Content>
  </Dialog.Portal>
</Parts.Root>
