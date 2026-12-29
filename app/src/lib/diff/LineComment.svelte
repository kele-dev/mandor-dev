<script lang="ts">
  // One comment on a line of the diff: a small field, or its text once it is written. DiffViewer puts it
  // under its line.
  import { onMount } from "svelte";
  import { t } from "../i18n";
  import { store } from "../store.svelte";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Textarea from "../ui/Textarea.svelte";

  let { taskId, id }: { taskId: string; id: string } = $props();

  let box: HTMLTextAreaElement | null = $state(null);
  const comment = $derived(store.comments[taskId]?.find((c) => c.id === id));
  const open = $derived(store.openComment === id);
  const where = $derived(
    !comment?.file ? t("All changes", "Semua perubahan") : comment.from === comment.to ? t(`Line ${comment.to}`, `Baris ${comment.to}`) : t(`Lines ${comment.from} to ${comment.to}`, `Baris ${comment.from} sampai ${comment.to}`),
  );

  onMount(() => box?.focus());
  $effect(() => {
    if (open) box?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    // Neither the Escape that stops a task nor a shortcut of the window.
    if (e.key !== "Escape" && !(e.key === "Enter" && !e.shiftKey && !e.isComposing)) return;
    e.preventDefault();
    // Ctrl+Enter goes on to the panel, which sends all of them.
    if (!(e.key === "Enter" && e.ctrlKey)) e.stopPropagation();
    store.closeComment(taskId, id);
  }
</script>

{#if comment}
  <div class={["comment", { open }]}>
    {#if open}
      <Textarea
        bind:ref={box}
        rows="1"
        aria-label={t(`Comment on: ${where}`, `Komentar untuk: ${where}`)}
        placeholder={t("What should change here?", "Apa yang harus diubah di sini?")}
        bind:value={() => comment.text, (v) => store.writeComment(taskId, id, v)}
        {onkeydown}
      />
      <div class="foot">
        <span class="muted">{where}</span>
        <Button small onclick={() => store.removeComment(taskId, id)}>{t("Remove", "Hapus")}</Button>
        <Button small onclick={() => store.closeComment(taskId, id)}>{t("Done", "Selesai")}</Button>
      </div>
    {:else}
      <div class="text"><span class="sr-only">{where}: </span>{comment.text}</div>
      <IconButton icon="edit" size={14} label={t("Edit the comment", "Ubah komentar")} onclick={() => (store.openComment = id)} />
      <IconButton icon="close" size={14} label={t("Remove the comment", "Hapus komentar")} onclick={() => store.removeComment(taskId, id)} />
    {/if}
  </div>
{/if}

<style>
  .comment { display: flex; align-items: flex-start; gap: 2px; margin: 4px 8px 6px; padding: 5px 4px 5px 12px; max-width: 34rem; background: var(--panel-2); border-radius: var(--radius-sm); font-family: var(--sans); font-size: var(--text-sm); line-height: 1.45; }
  .open { flex-direction: column; align-items: stretch; gap: 4px; padding: 8px 6px 5px 12px; }
  .comment :global(textarea) { padding: 0; background: transparent; border: none; resize: none; field-sizing: content; max-height: 12rem; }
  .comment :global(textarea:focus-visible) { outline: none; }
  .open:focus-within { box-shadow: 0 0 0 1px var(--line-strong); }
  .text { flex: 1; min-width: 0; padding: 2px 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .foot { display: flex; align-items: center; gap: 2px; font-size: var(--text-xs); }
  .foot > .muted { flex: 1; }
</style>
