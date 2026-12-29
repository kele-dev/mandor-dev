<script lang="ts">
  import { t } from "../i18n";
  import { answer, question } from "./ask.svelte";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";

  const current = $derived(question());
</script>

<!-- A list of one, so that each question gets a dialog of its own and keeps its words while that one goes. -->
{#each current ? [current] : [] as q (q)}
  <Dialog alert title={q.title} description={q.text} width="min(480px, calc(100vw - 48px))" onclose={() => answer(false)}>
    <div class="ui-actions">
      <Button data-autofocus onclick={() => answer(false)}>{t("Go back", "Kembali")}</Button>
      <Button variant={q.danger ? "danger" : "primary"} onclick={() => answer(true)}>{q.action}</Button>
    </div>
  </Dialog>
{/each}
