<script lang="ts">
  // What you wrote. A pasted log shows its first lines only: the agent got all of it, and the answer stays in reach.
  import { counted, t } from "./i18n";
  import { firstLines } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";

  let { text }: { text: string } = $props();

  const cut = $derived(firstLines(text));
  let open = $state(false);
</script>

{#if cut}{cut.head}<Fold bind:open above>
    {#snippet row(props)}
      <Button {...props} variant="bare" class="rest">
        {open
          ? t("Show less", "Ringkas")
          : cut.lines
            ? t(`Show ${counted(cut.lines, "more line", "more lines")}`, `Tampilkan ${cut.lines} baris lagi`)
            : t("Show all of it", "Tampilkan semuanya")}
      </Button>
    {/snippet}
    {cut.rest}
  </Fold>{:else}{text}{/if}

<style>
  :global(.rest) { display: block; margin-top: 4px; padding: 0; background: transparent; color: var(--muted); font-size: var(--text-xs); }
  :global(.rest:hover) { color: var(--text); }
</style>
