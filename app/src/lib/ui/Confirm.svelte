<script lang="ts">
  import { t } from "../i18n";
  import { answer, question } from "./ask.svelte";
  import Dialog from "./Dialog.svelte";

  const current = $derived(question());
</script>

<!-- A list of one, so that each question gets a dialog of its own and keeps its words while that one goes. -->
{#each current ? [current] : [] as q (q)}
  <Dialog title={q.title} width="min(480px, calc(100vw - 48px))" onclose={() => answer(false)}>
    {#if q.text}<p class="ui-question">{q.text}</p>{/if}
    <div class="ui-actions">
      <button data-autofocus onclick={() => answer(false)}>{t("Cancel", "Batalkan")}</button>
      <button class={q.danger ? "danger" : "primary"} onclick={() => answer(true)}>{q.action}</button>
    </div>
  </Dialog>
{/each}
