<script lang="ts">
  // The two views of a folder: Conversation and Terminal.
  import { terminalsSignal } from "./agentstatus";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { termKeys, termStatus } from "./termstate.svelte";
  import Dot from "./ui/Dot.svelte";
  import Segments from "./ui/Segments.svelte";

  const signal = $derived(
    store.current ? terminalsSignal(termKeys(store.current).map((key) => termStatus[key]!)) : null,
  );
  const terminalTitle = $derived(
    t("This folder's agents in terminals, you do the typing (Ctrl+`)", "Agen folder ini di terminal, kamu yang mengetik (Ctrl+`)") +
      (signal ? ` · ${signal.words}` : ""),
  );
</script>

<div class="center-tabs">
  <Segments
    kind="tabs"
    ids="center"
    label={t("Middle view", "Tampilan tengah")}
    value={store.centerTab}
    onchange={(id) => (store.centerTab = id)}
    items={[
      { id: "chat", label: t("Conversation", "Percakapan") },
      { id: "terminal", label: t("Terminal", "Terminal"), tip: terminalTitle },
    ]}
    disabled={store.terminalReady ? [] : ["terminal"]}
  >
    {#snippet item(i)}
      {i.label}{#if i.id === "terminal" && signal}<span class="signal"><Dot tone={signal.tone} /></span><span class="sr-only">{signal.words}</span>{/if}
    {/snippet}
  </Segments>
</div>

<style>
  .center-tabs { flex: none; --control-h-sm: 28px; }
  .center-tabs :global(.seg > button) { padding: 0 10px; font-size: var(--text-sm); }
  .signal { margin-left: 6px; }
</style>
