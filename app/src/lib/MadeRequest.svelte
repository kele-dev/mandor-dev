<script lang="ts">
  // A message that Mandor wrote on a press of yours, in one line. The words the agent got open under it.
  import { holds } from "./find";
  import Fold from "./ui/Fold.svelte";

  let { line, text, words = "" }: {
    line: string;
    text: string;
    /** Looked for with Ctrl+F: it unfolds when they are in the message. */
    words?: string;
  } = $props();

  let open = $state(false);
  $effect.pre(() => {
    if (words && holds(text, words)) open = true;
  });
</script>

<Fold class="made" bind:open title={line}><div class="said">{text}</div></Fold>

<style>
  :global(.made) { max-width: 80%; font-size: var(--text-sm); }
  :global(.made > .ui-fold-title) { margin-left: auto; color: var(--muted); }
  .said { margin-top: 6px; padding: 7px 13px; background: var(--panel); border-radius: var(--radius); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
