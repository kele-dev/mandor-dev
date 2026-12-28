<script lang="ts" module>
  // What each open dialog was opened from, by its content.
  const openers = new WeakMap<Element, HTMLElement | null>();
</script>

<script lang="ts">
  // Mounted is open: the caller puts it in an {#if}.
  import { Dialog } from "bits-ui";
  import { onDestroy, tick, type Snippet } from "svelte";

  let { title, level = 2, width, onclose, before, children }: {
    title: string;
    level?: 1 | 2;
    width?: string;
    onclose: () => void;
    before?: Snippet;
    children: Snippet;
  } = $props();

  let content = $state<HTMLElement | null>(null);

  // Opened over another dialog: that one goes or stays behind, so take over where it was opened from.
  const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const under = active?.closest("[data-dialog]");
  const opener = under ? (openers.get(under) ?? null) : active;

  $effect(() => {
    if (content) openers.set(content, opener);
  });

  onDestroy(() => {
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
    if (e.key !== "Escape" || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }
</script>

<svelte:body onkeydown={escape} />

<Dialog.Root bind:open={() => true, () => {}}>
  <Dialog.Portal>
    <!-- A click beside the dialog must not move the focus to the body. -->
    <Dialog.Overlay class="modal-back" onpointerdown={(e) => e.preventDefault()} />
    <Dialog.Content
      bind:ref={content}
      class="modal"
      style={width ? `width: ${width}` : undefined}
      data-dialog
      preventScroll={false}
      escapeKeydownBehavior="ignore"
      interactOutsideBehavior="ignore"
      onOpenAutoFocus={focusFirst}
      onCloseAutoFocus={(e) => e.preventDefault()}
    >
      {@render before?.()}
      <Dialog.Title {level}>
        {#snippet child({ props })}
          <svelte:element this={`h${level}`} {...props}>{title}</svelte:element>
        {/snippet}
      </Dialog.Title>
      {@render children()}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
