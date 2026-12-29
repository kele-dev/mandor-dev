<script lang="ts">
  // The pictures of a message, small; a press shows one in full.
  import { t } from "./i18n";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import IconButton from "./ui/IconButton.svelte";

  let { urls, onremove }: { urls: string[]; onremove?: (index: number) => void } = $props();
  let opened: number | null = $state(null);
  const label = (i: number) => t(`Picture ${i + 1}`, `Gambar ${i + 1}`);
</script>

<div class="thumbs" role="group" aria-label={t("Pictures of the message", "Gambar di pesan")}>
  {#each urls as url, i (url)}
    <span class="thumb">
      <Button variant="bare" class="open" aria-label={t(`Show picture ${i + 1}`, `Tampilkan gambar ${i + 1}`)} onclick={() => (opened = i)}><img src={url} alt="" /></Button>
      {#if onremove}
        <IconButton icon="close" size={12} label={t(`Remove picture ${i + 1}`, `Hapus gambar ${i + 1}`)} onclick={() => onremove(i)} />
      {/if}
    </span>
  {/each}
</div>

{#if opened !== null && urls[opened]}
  <Dialog title={label(opened)} onclose={() => (opened = null)}>
    <img class="full" src={urls[opened]} alt={label(opened)} />
  </Dialog>
{/if}

<style>
  .thumbs { display: flex; flex-wrap: wrap; gap: 6px; }
  .thumb { position: relative; display: block; animation: list-in-up 150ms ease-out; }
  .thumb > :global(button.open) { display: block; width: 44px; height: 44px; padding: 0; overflow: hidden; border-radius: var(--radius-sm); background: var(--panel-2); }
  .thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }
  .thumb > :global(button:not(.open)) { position: absolute; top: -5px; right: -5px; width: 18px; height: 18px; min-height: 0; border-radius: 50%; background: var(--panel-2); color: var(--text); box-shadow: var(--shadow-popover); }
  .full { display: block; max-width: 100%; }
</style>
