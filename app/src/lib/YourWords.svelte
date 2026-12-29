<script lang="ts">
  // What you wrote. A pasted log shows its first lines only: the agent got all of it, and the answer stays in reach.
  import { counted, t } from "./i18n";
  import { holds } from "./find";
  import { firstLines } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";

  let { text, words = "" }: {
    text: string;
    /** Looked for with Ctrl+F: it unfolds when they are in the part that is not shown. */
    words?: string;
  } = $props();

  const cut = $derived(firstLines(text));
  let open = $state(false);
  $effect.pre(() => {
    if (words && cut && holds(cut.rest, words)) open = true;
  });
</script>

{#if cut}{cut.head}<div class="tail"><Fold bind:open above>
    {#snippet row(props)}
      <Button {...props} variant="bare" class="rest">
        {open
          ? t("Show less", "Ringkas")
          : cut.lines
            ? t(`Show ${counted(cut.lines, "more line", "more lines")}`, `Tampilkan ${cut.lines} baris lagi`)
            : t("Show all of it", "Tampilkan semuanya")}
      </Button>
    {/snippet}
    <div class="words">{cut.rest}</div>
  </Fold></div>{:else}{text}{/if}

<style>
  /* The space between the parts is none of your words. */
  .tail { white-space: normal; }
  .words { white-space: pre-wrap; }
  :global(.rest) { display: block; margin-top: 4px; padding: 0; background: transparent; color: var(--muted); font-size: var(--text-xs); }
  :global(.rest:hover) { color: var(--text); }
</style>
