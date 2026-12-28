<script lang="ts">
  // The two views of a folder: Conversation and Terminal.
  import { tick } from "svelte";
  import { terminalsSignal } from "./agentstatus";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { termKeys, termStatus } from "./termstate.svelte";
  import Dot from "./ui/Dot.svelte";

  function centerTabKey(e: KeyboardEvent) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    const tabs: ("chat" | "terminal")[] = ["chat", "terminal"];
    const now = tabs.indexOf(store.centerTab);
    const next =
      e.key === "Home"
        ? tabs[0]!
        : e.key === "End"
          ? tabs[1]!
          : tabs[(now + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length]!;
    if (next === "terminal" && !store.terminalReady) return;
    e.preventDefault();
    store.centerTab = next;
    void tick().then(() => document.getElementById(`center-tab-${next}`)?.focus());
  }

  const signal = $derived(
    store.current ? terminalsSignal(termKeys(store.current).map((key) => termStatus[key]!)) : null,
  );
  const terminalTitle = $derived(
    t("This folder's agents in terminals, you do the typing (Ctrl+`)", "Agen folder ini di terminal, kamu yang mengetik (Ctrl+`)") +
      (signal ? ` · ${signal.words}` : ""),
  );
</script>

<div class="seg" role="tablist" tabindex="-1" aria-label={t("Middle view", "Tampilan tengah")} onkeydown={centerTabKey}>
  <button
    id="center-tab-chat"
    role="tab"
    aria-controls="center-panel-chat"
    aria-selected={store.centerTab === "chat"}
    tabindex={store.centerTab === "chat" ? 0 : -1}
    onclick={() => (store.centerTab = "chat")}
  >{t("Conversation", "Percakapan")}</button>
  <button
    id="center-tab-terminal"
    role="tab"
    aria-controls="center-panel-terminal"
    aria-selected={store.centerTab === "terminal"}
    tabindex={store.centerTab === "terminal" ? 0 : -1}
    title={terminalTitle}
    disabled={!store.terminalReady}
    onclick={() => (store.centerTab = "terminal")}
  >
    {t("Terminal", "Terminal")}{#if signal}<span class="signal"><Dot tone={signal.tone} /></span><span class="sr-only">{signal.words}</span>{/if}
  </button>
</div>

<style>
  .seg { flex: none; --control-h-sm: 28px; }
  .seg > button { padding: 0 10px; font-size: var(--text-sm); }
  .signal { margin-left: 6px; }
</style>
