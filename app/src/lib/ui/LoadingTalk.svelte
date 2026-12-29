<script lang="ts">
  // The place of a conversation while it is read: the words that say so over the faint shape of what
  // comes, a message at the right and the lines of an answer. One element breathes, so it costs one layer.
  import Loading from "./Loading.svelte";

  let { text }: { text: string } = $props();
</script>

<div class="talk">
  <Loading {text} />
  <div class="shape" aria-hidden="true">
    {#each [38, 54] as width (width)}
      <span class="said" style:width={`${width}%`}></span>
      <span class="line" style:width="30%"></span>
      <span class="line" style:width="92%"></span>
      <span class="line" style:width={`${width + 30}%`}></span>
    {/each}
  </div>
</div>

<style>
  /* The delay of ui/Spinner: a quick load shows neither. */
  .talk { padding-top: 16px; animation: appear 150ms ease-out 150ms backwards; }
  .talk :global(p) { margin: 0; }
  .shape { display: flex; flex-direction: column; gap: 12px; animation: breathe 1.6s ease-in-out infinite; }
  .said, .line { display: block; border-radius: var(--radius-xs); background: var(--panel-2); }
  .said { align-self: flex-end; height: 34px; margin: 20px 0 8px; border-radius: var(--radius); }
  .line { height: 10px; }
  @keyframes appear { from { opacity: 0; } }
  @keyframes breathe { 50% { opacity: 0.45; } }
</style>
